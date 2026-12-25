//! The IR builder.  It turns reads and writes of mutable variables into SSA values and block
//! parameters while the code is emitted, without a dominance computation (Braun, Buchwald, Hack,
//! Leißa, Mallon, Zwinkau: "Simple and Efficient Construction of Static Single Assignment Form",
//! CC 2013).
//!
//! Rules for the caller: a block is *sealed* once all the edges into it have been emitted
//! (`seal`); every block must be sealed before `finish`.  A variable must be written on every
//! path that reaches a read of it.  Unreachable blocks are dropped by `finish`.
//!
//! Exceptions: `new_handler_block` makes a handler, `try_ins` / `try_push` emit an instruction
//! that continues there if it raises.  In the handler a variable has the value it had at the
//! instruction that raised.

use crate::{ArgList, Assign, Block, BlockData, Edge, Func, Inst, Term, Value};
use std::collections::HashMap;

/// A mutable variable of the source program (or a compiler temporary that crosses blocks).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Var(pub u32);

/// For `Var`s, which are small numbers in order.
#[derive(Default)]
struct VarHasher(u64);

impl std::hash::Hasher for VarHasher {
    fn write(&mut self, _: &[u8]) { unreachable!("only for a Var") }
    fn write_u32(&mut self, i: u32) { self.0 = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15); }
    fn finish(&self) -> u64 { self.0 }
}

const PENDING: Value = Value(u32::MAX);

struct BEdge {
    block: Block,
    args: Vec<Value>,
}

enum BTerm<I> {
    Jump(BEdge),
    Branch(Value, [BEdge; 2]),
    BranchNil(Value, [BEdge; 2]),
    Return(Value),
    Try(I, [BEdge; 2]),
    Unreachable,
}

impl<I> BTerm<I> {
    fn edges(&self) -> &[BEdge] {
        match self {
            BTerm::Jump(e) => std::slice::from_ref(e),
            BTerm::Branch(_, to) | BTerm::BranchNil(_, to) | BTerm::Try(_, to) => to,
            BTerm::Return(_) | BTerm::Unreachable => &[],
        }
    }
    fn edges_mut(&mut self) -> &mut [BEdge] {
        match self {
            BTerm::Jump(e) => std::slice::from_mut(e),
            BTerm::Branch(_, to) | BTerm::BranchNil(_, to) | BTerm::Try(_, to) => to,
            BTerm::Return(_) | BTerm::Unreachable => &mut [],
        }
    }
}

struct BBlock<I> {
    params: Vec<Value>,
    /// The leading parameters that edges do not pass: the function's arguments in the entry,
    /// the exception in a handler.
    fixed: usize,
    insts: Vec<I>,
    term: Option<BTerm<I>>,
    /// The line of each instruction, then of the terminator.
    lines: Vec<u32>,
    /// (predecessor, index of the edge in its terminator)
    preds: Vec<(Block, usize)>,
    sealed: bool,
    defs: HashMap<Var, Value, std::hash::BuildHasherDefault<VarHasher>>,
    /// Parameters created while unsealed: (variable, parameter index).
    incomplete: Vec<(Var, usize)>,
}

impl<I> BBlock<I> {
    fn new() -> Self {
        BBlock { params: Vec::new(), fixed: 0, lines: Vec::new(), insts: Vec::new(), term: None, preds: Vec::new(), sealed: false, defs: HashMap::default(), incomplete: Vec::new() }
    }
}

pub struct Builder<I: Inst> {
    name: String,
    blocks: Vec<BBlock<I>>,
    pool: Vec<Value>,
    next_value: u32,
    cur: Block,
    line: u32,
    /// By variable: `name_var`.
    named_vars: Vec<bool>,
    assigns: Vec<(Block, usize, Var, Value)>,
}

impl<I: Inst> Builder<I> {
    /// Starts a function with `nparams` arguments, positioned in its (sealed) entry block.
    pub fn new(name: &str, nparams: usize) -> Self {
        let mut b = Builder { name: name.to_string(), blocks: vec![BBlock::new()], pool: Vec::new(), next_value: 0, cur: Block(0), line: 0, named_vars: Vec::new(), assigns: Vec::new() };
        for _ in 0..nparams {
            let v = b.new_value();
            b.blocks[0].params.push(v);
        }
        b.blocks[0].fixed = nparams;
        b.blocks[0].sealed = true;
        b
    }

    /// The `i`-th argument of the function.
    pub fn param(&self, i: usize) -> Value { self.blocks[0].params[i] }

    pub fn new_value(&mut self) -> Value {
        let v = Value(self.next_value);
        self.next_value += 1;
        v
    }

    pub fn new_block(&mut self) -> Block {
        self.blocks.push(BBlock::new());
        Block(self.blocks.len() as u32 - 1)
    }

    /// A block entered when an instruction raises (`try_ins`, `try_push`), and the exception.
    pub fn new_handler_block(&mut self) -> (Block, Value) {
        let b = self.new_block();
        let exc = self.new_value();
        self.blocks[b.index()].params.push(exc);
        self.blocks[b.index()].fixed = 1;
        (b, exc)
    }

    pub fn current(&self) -> Block { self.cur }

    /// The source line of what is emitted from now on; returns the previous one.
    pub fn set_line(&mut self, line: u32) -> u32 { std::mem::replace(&mut self.line, line) }
    pub fn switch_to(&mut self, b: Block) { self.cur = b; }
    pub fn is_terminated(&self) -> bool { self.blocks[self.cur.index()].term.is_some() }
    /// The instructions of the current block so far.
    pub fn current_insts(&self) -> &[I] { &self.blocks[self.cur.index()].insts }

    /// Appends an instruction that defines no value.
    pub fn push(&mut self, inst: I) {
        assert!(!self.is_terminated(), "{} is already terminated", self.cur);
        let b = &mut self.blocks[self.cur.index()];
        b.insts.push(inst);
        b.lines.push(self.line);
    }

    /// Appends an instruction that defines a new value, which `make` receives.
    pub fn ins(&mut self, make: impl FnOnce(Value) -> I) -> Value {
        let v = self.new_value();
        self.push(make(v));
        v
    }

    /// Like `ins`, but if the instruction raises, control goes to `handler`.  The current block
    /// ends here; what follows is emitted into a new one.
    pub fn try_ins(&mut self, handler: Block, make: impl FnOnce(Value) -> I) -> Value {
        let v = self.new_value();
        self.try_push(handler, make(v));
        v
    }

    /// Like `push`, with a handler as `try_ins`.
    pub fn try_push(&mut self, handler: Block, inst: I) {
        assert!(self.blocks[handler.index()].fixed == 1, "{handler} is not a handler block");
        let next = self.new_block();
        self.terminate(BTerm::Try(inst, [BEdge { block: next, args: Vec::new() }, BEdge { block: handler, args: Vec::new() }]));
        self.seal(next);
        self.switch_to(next);
    }

    pub fn list(&mut self, vals: &[Value]) -> ArgList {
        let start = self.pool.len() as u32;
        self.pool.extend_from_slice(vals);
        ArgList { start, len: vals.len() as u32 }
    }

    pub fn def_var(&mut self, var: Var, v: Value) {
        self.assign(var, v);
        self.blocks[self.cur.index()].defs.insert(var, v);
    }

    /// `var` is one of the program's: `Func::assigns` tells its values.
    pub fn name_var(&mut self, var: Var) {
        let i = var.0 as usize;
        if self.named_vars.len() <= i {
            self.named_vars.resize(i + 1, false);
        }
        self.named_vars[i] = true;
    }

    fn is_named(&self, var: Var) -> bool { self.named_vars.get(var.0 as usize).is_some_and(|&n| n) }

    fn assign(&mut self, var: Var, v: Value) {
        if !self.is_named(var) {
            return;
        }
        // As early as nothing can tell: `a, b = nil, nil` writes `a` before it makes the second nil.
        let insts = &self.blocks[self.cur.index()].insts;
        let from = self.assigns.iter().rev().find(|a| a.0 == self.cur && a.2 == var).map_or(0, |a| a.1);
        let quiet = |i: &I| {
            let mut reads = i.arg_list().is_some();
            i.operands(&mut |_| reads = true);
            !reads && !i.can_raise() && i.def() != Some(v)
        };
        let mut at = insts.len();
        while at > from && quiet(&insts[at - 1]) {
            at -= 1;
        }
        self.assigns.push((self.cur, at, var, v));
    }

    /// `var` is the parameter `v` where `b` is entered.
    fn enter(&mut self, b: Block, var: Var, v: Value) {
        if self.is_named(var) {
            self.assigns.push((b, 0, var, v));
        }
    }

    pub fn use_var(&mut self, var: Var) -> Value { self.read(var, self.cur) }

    pub fn jump(&mut self, to: Block) { self.terminate(BTerm::Jump(BEdge { block: to, args: Vec::new() })); }

    pub fn branch(&mut self, cond: Value, then_to: Block, else_to: Block) {
        self.terminate(BTerm::Branch(cond, [BEdge { block: then_to, args: Vec::new() }, BEdge { block: else_to, args: Vec::new() }]));
    }

    /// To `nil_to` if `v` is `nil`, else to `else_to`.
    pub fn branch_nil(&mut self, v: Value, nil_to: Block, else_to: Block) {
        self.terminate(BTerm::BranchNil(v, [BEdge { block: nil_to, args: Vec::new() }, BEdge { block: else_to, args: Vec::new() }]));
    }

    pub fn ret(&mut self, v: Value) { self.terminate(BTerm::Return(v)); }

    /// Ends the block where control cannot arrive (after an instruction that does not return).
    pub fn unreachable(&mut self) { self.terminate(BTerm::Unreachable); }

    fn terminate(&mut self, t: BTerm<I>) {
        assert!(!self.is_terminated(), "{} is already terminated", self.cur);
        for (slot, e) in t.edges().iter().enumerate() {
            let target = &mut self.blocks[e.block.index()];
            assert!(!target.sealed, "edge from {} to {}, which is sealed", self.cur, e.block);
            target.preds.push((self.cur, slot));
        }
        let b = &mut self.blocks[self.cur.index()];
        b.term = Some(t);
        b.lines.push(self.line);
    }

    /// Declares that every edge into `b` has been emitted.
    pub fn seal(&mut self, b: Block) {
        assert!(!self.blocks[b.index()].sealed, "{b} is already sealed");
        self.blocks[b.index()].sealed = true;
        for (var, idx) in std::mem::take(&mut self.blocks[b.index()].incomplete) {
            self.add_param_operands(b, var, idx);
        }
    }

    fn read(&mut self, var: Var, b: Block) -> Value {
        if let Some(&v) = self.blocks[b.index()].defs.get(&var) {
            return v;
        }
        let blk = &self.blocks[b.index()];
        let v = if !blk.sealed {
            let (v, idx) = self.new_param(b);
            self.enter(b, var, v);
            self.blocks[b.index()].incomplete.push((var, idx));
            v
        } else if blk.preds.len() == 1 {
            let p = blk.preds[0].0;
            self.read(var, p)
        } else if blk.preds.is_empty() {
            assert!(b.index() != 0, "{var:?} is read in {} before it is written", self.name);
            self.new_value() // unreachable block: any value will do, `finish` drops the block
        } else {
            let (v, idx) = self.new_param(b);
            self.enter(b, var, v);
            self.blocks[b.index()].defs.insert(var, v); // breaks the cycle of a loop
            self.add_param_operands(b, var, idx);
            v
        };
        self.blocks[b.index()].defs.insert(var, v);
        v
    }

    fn new_param(&mut self, b: Block) -> (Value, usize) {
        let v = self.new_value();
        let params = &mut self.blocks[b.index()].params;
        params.push(v);
        (v, params.len() - 1)
    }

    fn add_param_operands(&mut self, b: Block, var: Var, idx: usize) {
        let idx = idx - self.blocks[b.index()].fixed; // the index among the edge's arguments
        for (p, slot) in self.blocks[b.index()].preds.clone() {
            let v = self.read(var, p);
            let args = &mut self.blocks[p.index()].term.as_mut().unwrap().edges_mut()[slot].args;
            if args.len() <= idx {
                args.resize(idx + 1, PENDING);
            }
            args[idx] = v;
        }
    }

    /// Completes the function: drops unreachable blocks and parameters that always carry the same
    /// value, and renumbers blocks and values densely in layout order.
    pub fn finish(mut self) -> Func<I> {
        let n = self.blocks.len();
        for (i, b) in self.blocks.iter().enumerate() {
            assert!(b.sealed, "b{i} of {} is not sealed", self.name);
        }

        let mut reach = vec![false; n];
        let mut work = vec![0usize];
        reach[0] = true;
        while let Some(b) = work.pop() {
            let t = self.blocks[b].term.as_ref().unwrap_or_else(|| panic!("b{b} of {} is not terminated", self.name));
            for e in t.edges() {
                if !std::mem::replace(&mut reach[e.block.index()], true) {
                    work.push(e.block.index());
                }
            }
        }

        // A parameter whose arguments are all one value (or itself) is that value.
        let mut alias: Vec<Option<Value>> = vec![None; self.next_value as usize];
        let resolve = |alias: &[Option<Value>], mut v: Value| {
            while let Some(a) = alias[v.index()] {
                v = a;
            }
            v
        };
        let mut dead: Vec<Vec<bool>> = self.blocks.iter().map(|b| vec![false; b.params.len()]).collect();
        let mut changed = true;
        while changed {
            changed = false;
            for b in (1..n).filter(|&b| reach[b]) {
                let fixed = self.blocks[b].fixed;
                for (k, &param) in self.blocks[b].params.iter().enumerate().skip(fixed) {
                    if dead[b][k] {
                        continue;
                    }
                    let mut same: Option<Value> = None;
                    let mut trivial = true;
                    for &(p, slot) in self.blocks[b].preds.iter().filter(|&&(p, _)| reach[p.index()]) {
                        let arg = self.blocks[p.index()].term.as_ref().unwrap().edges()[slot].args[k - fixed];
                        assert!(arg != PENDING);
                        let arg = resolve(&alias, arg);
                        if arg == param || Some(arg) == same {
                            continue;
                        }
                        if same.is_some() {
                            trivial = false;
                            break;
                        }
                        same = Some(arg);
                    }
                    if trivial {
                        alias[param.index()] = Some(same.expect("block parameter without arguments"));
                        dead[b][k] = true;
                        changed = true;
                    }
                }
            }
        }

        let mut bmap = vec![u32::MAX; n];
        let mut vmap = vec![u32::MAX; self.next_value as usize];
        let (mut nb, mut nv) = (0u32, 0u32);
        for b in (0..n).filter(|&b| reach[b]) {
            bmap[b] = nb;
            nb += 1;
            let blk = &self.blocks[b];
            let params = blk.params.iter().enumerate().filter(|&(k, _)| !dead[b][k]).map(|(_, &p)| p);
            let try_def = match &blk.term {
                Some(BTerm::Try(inst, _)) => inst.def(),
                _ => None,
            };
            for v in params.chain(blk.insts.iter().filter_map(|i| i.def())).chain(try_def) {
                vmap[v.index()] = nv;
                nv += 1;
            }
        }
        let name = &self.name;
        let map = |v: Value| {
            let m = vmap[resolve(&alias, v).index()];
            assert!(m != u32::MAX, "{v} is used in {name} but never defined");
            Value(m)
        };

        let fixed_of: Vec<usize> = self.blocks.iter().map(|b| b.fixed).collect();
        let old_pool = std::mem::take(&mut self.pool);
        let mut pool = Vec::with_capacity(old_pool.len());
        let mut blocks = Vec::with_capacity(nb as usize);
        for b in (0..n).filter(|&b| reach[b]) {
            let blk = std::mem::replace(&mut self.blocks[b], BBlock::new());
            let params = blk.params.iter().enumerate().filter(|&(k, _)| !dead[b][k]).map(|(_, &p)| map(p)).collect();
            let rewrite = |inst: &mut I, pool: &mut Vec<Value>| {
                if let Some(d) = inst.def_mut() {
                    *d = map(*d);
                }
                inst.operands_mut(&mut |v| *v = map(*v));
                if let Some(l) = inst.arg_list_mut() {
                    let start = pool.len() as u32;
                    pool.extend(l.get(&old_pool).iter().map(|&v| map(v)));
                    l.start = start;
                }
            };
            let mut insts = blk.insts;
            for inst in &mut insts {
                rewrite(inst, &mut pool);
            }
            let edge = |e: &BEdge, pool: &mut Vec<Value>| {
                let start = pool.len() as u32;
                let live = e.args.iter().enumerate().filter(|&(k, _)| !dead[e.block.index()][k + fixed_of[e.block.index()]]);
                pool.extend(live.map(|(_, &v)| map(v)));
                Edge { block: Block(bmap[e.block.index()]), args: ArgList { start, len: pool.len() as u32 - start } }
            };
            let term = match blk.term.unwrap() {
                BTerm::Jump(e) => Term::Jump(edge(&e, &mut pool)),
                BTerm::Branch(c, [t, e]) => Term::Branch { cond: map(c), to: [edge(&t, &mut pool), edge(&e, &mut pool)] },
                BTerm::BranchNil(c, [t, e]) => Term::BranchNil { cond: map(c), to: [edge(&t, &mut pool), edge(&e, &mut pool)] },
                BTerm::Return(v) => Term::Return(map(v)),
                BTerm::Unreachable => Term::Unreachable,
                BTerm::Try(mut inst, [t, e]) => {
                    rewrite(&mut inst, &mut pool);
                    Term::Try { inst, to: [edge(&t, &mut pool), edge(&e, &mut pool)] }
                }
            };
            blocks.push(BlockData { params, insts, term, lines: blk.lines });
        }
        let mut assigns: Vec<Assign> = self.assigns.iter().filter(|a| reach[a.0.index()]).map(|&(b, at, var, v)| Assign { block: Block(bmap[b.index()]), at: at as u32, var: var.0, value: map(v) }).collect();
        assigns.sort_by_key(|a| (a.block.0, a.at));
        Func { name: self.name, blocks, pool, num_values: nv, assigns, clears: Vec::new() }
    }
}
