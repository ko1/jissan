//! The IR builder.  It turns reads and writes of mutable variables into SSA values and block
//! parameters while the code is emitted, without a dominance computation (Braun, Buchwald, Hack,
//! Leißa, Mallon, Zwinkau: "Simple and Efficient Construction of Static Single Assignment Form",
//! CC 2013).
//!
//! Rules for the caller: a block is *sealed* once all the edges into it have been emitted
//! (`seal`); every block must be sealed before `finish`.  A variable must be written on every
//! path that reaches a read of it.  Unreachable blocks are dropped by `finish`.

use crate::{ArgList, Block, BlockData, Edge, Func, Inst, Term, Value};
use std::collections::HashMap;

/// A mutable variable of the source program (or a compiler temporary that crosses blocks).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Var(pub u32);

const PENDING: Value = Value(u32::MAX);

struct BEdge {
    block: Block,
    args: Vec<Value>,
}

enum BTerm {
    Jump(BEdge),
    Branch(Value, [BEdge; 2]),
    Return(Value),
}

impl BTerm {
    fn edges(&self) -> &[BEdge] {
        match self {
            BTerm::Jump(e) => std::slice::from_ref(e),
            BTerm::Branch(_, to) => to,
            BTerm::Return(_) => &[],
        }
    }
    fn edges_mut(&mut self) -> &mut [BEdge] {
        match self {
            BTerm::Jump(e) => std::slice::from_mut(e),
            BTerm::Branch(_, to) => to,
            BTerm::Return(_) => &mut [],
        }
    }
}

struct BBlock<I> {
    params: Vec<Value>,
    insts: Vec<I>,
    term: Option<BTerm>,
    /// (predecessor, index of the edge in its terminator)
    preds: Vec<(Block, usize)>,
    sealed: bool,
    defs: HashMap<Var, Value>,
    /// Parameters created while unsealed: (variable, parameter index).
    incomplete: Vec<(Var, usize)>,
}

impl<I> BBlock<I> {
    fn new() -> Self {
        BBlock { params: Vec::new(), insts: Vec::new(), term: None, preds: Vec::new(), sealed: false, defs: HashMap::new(), incomplete: Vec::new() }
    }
}

pub struct Builder<I: Inst> {
    name: String,
    blocks: Vec<BBlock<I>>,
    pool: Vec<Value>,
    next_value: u32,
    cur: Block,
}

impl<I: Inst> Builder<I> {
    /// Starts a function with `nparams` arguments, positioned in its (sealed) entry block.
    pub fn new(name: &str, nparams: usize) -> Self {
        let mut b = Builder { name: name.to_string(), blocks: vec![BBlock::new()], pool: Vec::new(), next_value: 0, cur: Block(0) };
        for _ in 0..nparams {
            let v = b.new_value();
            b.blocks[0].params.push(v);
        }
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

    pub fn current(&self) -> Block { self.cur }
    pub fn switch_to(&mut self, b: Block) { self.cur = b; }
    pub fn is_terminated(&self) -> bool { self.blocks[self.cur.index()].term.is_some() }

    /// Appends an instruction that defines no value.
    pub fn push(&mut self, inst: I) {
        assert!(!self.is_terminated(), "{} is already terminated", self.cur);
        self.blocks[self.cur.index()].insts.push(inst);
    }

    /// Appends an instruction that defines a new value, which `make` receives.
    pub fn ins(&mut self, make: impl FnOnce(Value) -> I) -> Value {
        let v = self.new_value();
        self.push(make(v));
        v
    }

    pub fn list(&mut self, vals: &[Value]) -> ArgList {
        let start = self.pool.len() as u32;
        self.pool.extend_from_slice(vals);
        ArgList { start, len: vals.len() as u32 }
    }

    pub fn def_var(&mut self, var: Var, v: Value) { self.blocks[self.cur.index()].defs.insert(var, v); }

    pub fn use_var(&mut self, var: Var) -> Value { self.read(var, self.cur) }

    pub fn jump(&mut self, to: Block) { self.terminate(BTerm::Jump(BEdge { block: to, args: Vec::new() })); }

    pub fn branch(&mut self, cond: Value, then_to: Block, else_to: Block) {
        self.terminate(BTerm::Branch(cond, [BEdge { block: then_to, args: Vec::new() }, BEdge { block: else_to, args: Vec::new() }]));
    }

    pub fn ret(&mut self, v: Value) { self.terminate(BTerm::Return(v)); }

    fn terminate(&mut self, t: BTerm) {
        assert!(!self.is_terminated(), "{} is already terminated", self.cur);
        for (slot, e) in t.edges().iter().enumerate() {
            let target = &mut self.blocks[e.block.index()];
            assert!(!target.sealed, "edge from {} to {}, which is sealed", self.cur, e.block);
            target.preds.push((self.cur, slot));
        }
        self.blocks[self.cur.index()].term = Some(t);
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
                for (k, &param) in self.blocks[b].params.iter().enumerate() {
                    if dead[b][k] {
                        continue;
                    }
                    let mut same: Option<Value> = None;
                    let mut trivial = true;
                    for &(p, slot) in self.blocks[b].preds.iter().filter(|&&(p, _)| reach[p.index()]) {
                        let arg = self.blocks[p.index()].term.as_ref().unwrap().edges()[slot].args[k];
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
            for v in params.chain(blk.insts.iter().filter_map(|i| i.def())) {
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

        let old_pool = std::mem::take(&mut self.pool);
        let mut pool = Vec::with_capacity(old_pool.len());
        let mut blocks = Vec::with_capacity(nb as usize);
        for b in (0..n).filter(|&b| reach[b]) {
            let blk = std::mem::replace(&mut self.blocks[b], BBlock::new());
            let params = blk.params.iter().enumerate().filter(|&(k, _)| !dead[b][k]).map(|(_, &p)| map(p)).collect();
            let mut insts = blk.insts;
            for inst in &mut insts {
                if let Some(d) = inst.def_mut() {
                    *d = map(*d);
                }
                inst.operands_mut(&mut |v| *v = map(*v));
                if let Some(l) = inst.arg_list_mut() {
                    let start = pool.len() as u32;
                    pool.extend(l.get(&old_pool).iter().map(|&v| map(v)));
                    l.start = start;
                }
            }
            let mut edge = |e: &BEdge| {
                let start = pool.len() as u32;
                let live = e.args.iter().enumerate().filter(|&(k, _)| !dead[e.block.index()][k]);
                pool.extend(live.map(|(_, &v)| map(v)));
                Edge { block: Block(bmap[e.block.index()]), args: ArgList { start, len: pool.len() as u32 - start } }
            };
            let term = match blk.term.unwrap() {
                BTerm::Jump(e) => Term::Jump(edge(&e)),
                BTerm::Branch(c, [t, e]) => Term::Branch { cond: map(c), to: [edge(&t), edge(&e)] },
                BTerm::Return(v) => Term::Return(map(v)),
            };
            blocks.push(BlockData { params, insts, term });
        }
        Func { name: self.name, blocks, pool, num_values: nv }
    }
}
