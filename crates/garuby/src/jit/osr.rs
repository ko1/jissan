//! The function that the body of a loop is built from (OSR, docs/jit.md 5.11): the BASSAN of
//! the loop alone, entered at its header from a frame the interpreter is running.
//!
//! Block 0 is the entry: its parameters are the values that are in their registers when the
//! interpreter is at the header's `loop_head` op (what is live there, and one value for each
//! of the header's parameters), and it jumps to the header.  Every way into the machine code
//! is an edge (docs/jit-opt.md 2).  The blocks of the loop are the function's, unchanged
//! (same numbers, so `LowerMap` stays theirs).  A block outside the loop that the loop
//! reaches is copied up to its first instruction that has an op, where the body leaves
//! (`Leave`: the pc of that op and what is in which register there); a block with no op at
//! all is copied whole and its terminator followed, as `lower` looks through such blocks
//! (no pc is known to be at a block's start once `lower` has compacted the ops).  The values
//! a copy defines are new ones, so that a value has one definition.

use crate::code::{Code, LowerMap, NO_PC, NO_REG, live_values};
use crate::insn::Insn;
use bassan::{ArgList, Block, BlockData, Cfg, Edge, Func, Inst, Liveness, Term, Value};
use std::collections::HashMap;

/// Where a body leaves at the end of a copied block.
pub struct Leave {
    /// The op the interpreter does next.
    pub pc: u32,
    /// (register, value): what the interpreter reads from there on.
    pub frame: Vec<(u32, Value)>,
}

pub struct Osr {
    pub f: Func<Insn>,
    pub map: LowerMap,
    /// `live_values` of the original; the values made here are live.
    pub live: Vec<bool>,
    /// By block.
    pub leave: Vec<Option<Leave>>,
    /// The instructions of the loop.
    pub insts: usize,
}

fn list(pool: &mut Vec<Value>, vals: &[Value]) -> ArgList {
    let start = pool.len() as u32;
    pool.extend_from_slice(vals);
    ArgList { start, len: vals.len() as u32 }
}

struct Maker<'a> {
    /// The function without the parameters nothing reads (as `build` sees it).
    p: &'a Func<Insn>,
    /// `p` for liveness: an `opt_*_imm` op does not read its literal's register.
    q: &'a Func<Insn>,
    lv: &'a Liveness,
    map: &'a LowerMap,
    inside: &'a [bool],
    header: usize,
    out: Vec<BlockData<Insn>>,
    pool: Vec<Value>,
    leave: Vec<Option<Leave>>,
    reg: Vec<u32>,
    /// `LowerMap::named`: a copy's value is a variable's if the one it stands for is.
    named: Vec<bool>,
    inst_base: Vec<u32>,
    inst_pc: Vec<u32>,
    /// The values the entry block defines.
    in_entry: Vec<bool>,
    /// By block of `p`: its copy.
    copy_of: Vec<Option<usize>>,
    /// By value that a copied block defines: the block, and the value in the copy.
    fresh_of: HashMap<u32, (usize, Value)>,
    work: Vec<usize>,
}

impl Maker<'_> {
    /// A value that stands for `v`.
    fn fresh(&mut self, v: Value) -> Value {
        self.reg.push(self.map.reg[v.index()]);
        self.named.push(self.map.named.get(v.index()) == Some(&true));
        Value(self.reg.len() as u32 - 1)
    }

    /// `v` as the copy of block `x` reads it: the copy's own definition, the entry's value
    /// (what a block that dominates the header defined), or another copy's.
    fn subst(&self, v: Value, x: usize) -> Value {
        match self.fresh_of.get(&v.0) {
            Some(&(b, f)) if b == x || !self.in_entry[v.index()] => f,
            _ => v,
        }
    }

    /// The copy of block `x` (made at the first edge to it).
    fn copy(&mut self, x: usize) -> Block {
        if let Some(c) = self.copy_of[x] {
            return Block(c as u32);
        }
        let c = self.out.len();
        let mut params = Vec::new();
        for i in 0..self.p.blocks[x].params.len() {
            let v = self.p.blocks[x].params[i];
            let f = self.fresh(v);
            self.fresh_of.insert(v.0, (x, f));
            params.push(f);
        }
        self.out.push(BlockData { params, insts: Vec::new(), term: Term::Unreachable, lines: Vec::new() });
        self.leave.push(None);
        self.inst_base.push(self.inst_pc.len() as u32);
        self.copy_of[x] = Some(c);
        self.work.push(x);
        Block(c as u32)
    }

    /// What the interpreter reads from registers at instruction `i` of block `x` and after.
    fn frame(&self, x: usize, i: usize) -> Vec<(u32, Value)> {
        let bd = &self.q.blocks[x];
        let mut live: std::collections::BTreeSet<usize> = self.lv.live_out[x].iter().collect();
        self.q.term_uses(&bd.term, &mut |v| {
            live.insert(v.index());
        });
        for inst in bd.insts[i..].iter().rev() {
            if let Some(d) = inst.def() {
                live.remove(&d.index());
            }
            self.q.inst_uses(inst, &mut |v| {
                live.insert(v.index());
            });
        }
        live.into_iter().filter(|&v| self.map.reg[v] != NO_REG).map(|v| (self.map.reg[v], self.subst(Value(v as u32), x))).collect()
    }

    /// An edge of the copy of block `x`.
    fn out_edge(&mut self, e: &Edge, x: usize) -> Result<Edge, String> {
        let args: Vec<Value> = e.args.get(&self.p.pool).iter().map(|a| self.subst(*a, x)).collect();
        let t = e.block.index();
        let block = match self.inside[t] {
            true if t == self.header => e.block,
            true => return Err("the loop is entered past its header".to_string()),
            false => self.copy(t),
        };
        Ok(Edge { block, args: list(&mut self.pool, &args) })
    }

    /// Fills the copy of block `x`.
    fn fill(&mut self, x: usize) -> Result<(), String> {
        let c = self.copy_of[x].expect("a copy");
        let (p, map) = (self.p, self.map);
        let bd = &p.blocks[x];
        // A loop of its own: its `loop_head` is the block's first op.
        if let Some(&(_, pc)) = map.loop_heads.iter().find(|l| l.0 as usize == x) {
            self.leave[c] = Some(Leave { pc, frame: self.frame(x, 0) });
            return Ok(());
        }
        let mut at = None;
        for (i, inst) in bd.insts.iter().enumerate() {
            let pc = map.inst_pc[map.inst(x, i)];
            if pc != NO_PC {
                at = Some((i, pc));
                break;
            }
            // Without an op: a literal (in `opt_*_imm` ops, or nil from the frame's start).
            let Insn::Lit(d, v) = inst else { return Err(format!("an instruction without an op after the loop: {inst:?}")) };
            let f = self.fresh(*d);
            self.fresh_of.insert(d.0, (x, f));
            self.out[c].insts.push(Insn::Lit(f, *v));
            self.inst_pc.push(NO_PC);
        }
        if at.is_none() && matches!(bd.term, Term::Try { .. }) {
            match map.inst_pc[map.inst(x, bd.insts.len())] {
                NO_PC => return Err("a try without an op".to_string()),
                pc => at = Some((bd.insts.len(), pc)),
            }
        }
        if let Some((i, pc)) = at {
            self.leave[c] = Some(Leave { pc, frame: self.frame(x, i) });
            return Ok(());
        }
        let term = match &bd.term {
            Term::Return(v) => Term::Return(self.subst(*v, x)),
            Term::Jump(e) => Term::Jump(self.out_edge(e, x)?),
            Term::Branch { cond, to } => Term::Branch { cond: self.subst(*cond, x), to: [self.out_edge(&to[0], x)?, self.out_edge(&to[1], x)?] },
            Term::BranchNil { cond, to } => Term::BranchNil { cond: self.subst(*cond, x), to: [self.out_edge(&to[0], x)?, self.out_edge(&to[1], x)?] },
            Term::Unreachable | Term::Try { .. } => Term::Unreachable,
        };
        self.out[c].term = term;
        Ok(())
    }
}

/// The function for the loop whose header has its `loop_head` op at `head` in `code`.  Err:
/// why there is none.
pub fn osr(func: &Func<Insn>, map: &LowerMap, code: &Code, head: u32) -> Result<Osr, String> {
    let Some(&(h, _)) = map.loop_heads.iter().find(|l| l.1 == head) else { return Err(format!("no loop_head at {head}")) };
    let h = h as usize;
    let live = live_values(func);
    // `p`: without the parameters nothing reads, and their arguments.
    let mut pool = func.pool.clone();
    let mut prune = |e: &Edge, fixed: usize| -> Edge {
        let params = &func.blocks[e.block.index()].params[fixed..];
        let args: Vec<Value> = params.iter().zip(e.args.get(&func.pool)).filter(|(p, _)| live[p.index()]).map(|(_, a)| *a).collect();
        Edge { block: e.block, args: list(&mut pool, &args) }
    };
    let mut blocks = Vec::with_capacity(func.blocks.len());
    for (bi, bd) in func.blocks.iter().enumerate() {
        let term = match &bd.term {
            Term::Jump(e) => Term::Jump(prune(e, 0)),
            Term::Branch { cond, to } => Term::Branch { cond: *cond, to: [prune(&to[0], 0), prune(&to[1], 0)] },
            Term::BranchNil { cond, to } => Term::BranchNil { cond: *cond, to: [prune(&to[0], 0), prune(&to[1], 0)] },
            Term::Try { inst, to } => Term::Try { inst: inst.clone(), to: [prune(&to[0], 0), prune(&to[1], 1)] },
            Term::Return(v) => Term::Return(*v),
            Term::Unreachable => Term::Unreachable,
        };
        blocks.push(BlockData { params: bd.params.iter().copied().filter(|p| bi == 0 || live[p.index()]).collect(), insts: bd.insts.clone(), term, lines: bd.lines.clone() });
    }
    let p = Func { name: func.name.clone(), blocks, pool, num_values: func.num_values, assigns: Vec::new(), clears: func.clears.clone() };
    let (nb, nv) = (p.blocks.len(), p.num_values as usize);
    let cfg = Cfg::new(&p);
    let hb = Block(h as u32);
    if h == 0 || !cfg.reachable(hb) || p.handler_blocks()[h] {
        return Err("the header is the entry, a handler, or not reached".to_string());
    }
    // The natural loop: what reaches a back edge without passing the header.
    let mut inside = vec![false; nb];
    inside[h] = true;
    let mut work: Vec<usize> = cfg.preds[h].iter().filter(|b| cfg.reachable(**b) && cfg.dominates(hb, **b)).map(|b| b.index()).collect();
    if work.is_empty() {
        return Err("no edge back to the header from a block it dominates".to_string());
    }
    while let Some(b) = work.pop() {
        if !std::mem::replace(&mut inside[b], true) {
            work.extend(cfg.preds[b].iter().filter(|q| cfg.reachable(**q)).map(|q| q.index()));
        }
    }
    if (0..nb).any(|b| inside[b] && (!cfg.reachable(Block(b as u32)) || !cfg.dominates(hb, Block(b as u32)))) {
        return Err("the loop is entered past its header".to_string());
    }
    // `q`: for liveness, an `opt_*_imm` op reads its receiver only.
    let mut q = p.clone();
    for (bi, bd) in q.blocks.iter_mut().enumerate() {
        let n = bd.insts.len();
        let try_inst = match &mut bd.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        };
        for (i, inst) in bd.insts.iter_mut().enumerate().chain(try_inst.map(|t| (n, t))) {
            let pc = map.inst_pc[map.inst(bi, i)];
            if let Insn::Binary { recv, arg, .. } = inst && pc != NO_PC && code.ops[pc as usize].get().has_imm() {
                *arg = *recv;
            }
        }
    }
    let lv = Liveness::new(&q, &cfg);
    // Where each value is defined in the loop, and the literals.
    let mut in_loop = vec![false; nv];
    let mut lits: HashMap<u32, crate::value::Value> = HashMap::new();
    let mut used: Vec<usize> = lv.live_in[h].iter().collect();
    let mut insts = 0;
    for (bi, bd) in p.blocks.iter().enumerate() {
        for inst in &bd.insts {
            if let Insn::Lit(d, v) = inst {
                lits.insert(d.0, *v);
            }
        }
        if inside[bi] {
            insts += bd.insts.len() + 1;
            bd.params.iter().for_each(|v| in_loop[v.index()] = true);
            bd.insts.iter().filter_map(|i| i.def()).for_each(|d| in_loop[d.index()] = true);
            if let Some(d) = Func::term_def(&bd.term) {
                in_loop[d.index()] = true;
            }
            bd.insts.iter().for_each(|i| p.inst_uses(i, &mut |v| used.push(v.index())));
            p.term_uses(&bd.term, &mut |v| used.push(v.index()));
        }
    }
    let mut m = Maker {
        p: &p,
        q: &q,
        lv: &lv,
        map,
        inside: &inside,
        header: h,
        out: (0..nb).map(|_| BlockData { params: Vec::new(), insts: Vec::new(), term: Term::Unreachable, lines: Vec::new() }).collect(),
        pool: p.pool.clone(),
        leave: (0..nb).map(|_| None).collect(),
        reg: map.reg.clone(),
        named: map.named.clone(),
        inst_base: map.inst_base.clone(),
        inst_pc: map.inst_pc.clone(),
        in_entry: vec![false; nv],
        copy_of: vec![None; nb],
        fresh_of: HashMap::new(),
        work: Vec::new(),
    };
    m.reg.resize(nv, NO_REG);
    m.named.resize(nv, false);
    // The entry: `self` first (`build` and `lower` know it by that), what the loop reads of
    // the values defined before it (a literal is made again: its register may be another
    // value's where only `opt_*_imm` ops read it), and the header's parameters.
    let (mut params, mut entry) = (Vec::new(), Vec::new());
    if let Some(&s) = p.blocks[0].params.first() && map.reg[s.index()] == 0 {
        params.push(s);
        m.in_entry[s.index()] = true;
    }
    for v in used {
        if in_loop[v] || std::mem::replace(&mut m.in_entry[v], true) {
            continue;
        }
        match lits.get(&(v as u32)) {
            Some(l) if !l.is_object() => entry.push(Insn::Lit(Value(v as u32), *l)),
            _ if lv.live_in[h].contains(v) && map.reg[v] != NO_REG => params.push(Value(v as u32)),
            _ => return Err(format!("v{v} is read in the loop and is in no register at its header")),
        }
    }
    let mut args = Vec::new();
    for i in 0..p.blocks[h].params.len() {
        let a = m.fresh(p.blocks[h].params[i]);
        params.push(a);
        args.push(a);
    }
    m.inst_base[0] = m.inst_pc.len() as u32;
    m.inst_pc.resize(m.inst_pc.len() + entry.len(), NO_PC);
    let to = Edge { block: hb, args: list(&mut m.pool, &args) };
    m.out[0] = BlockData { params, insts: entry, term: Term::Jump(to), lines: Vec::new() };
    // The loop's blocks, their edges out of it to copies.
    for b in (0..nb).filter(|b| inside[*b]) {
        let bd = &p.blocks[b];
        let out = |m: &mut Maker, e: &Edge| if inside[e.block.index()] { *e } else { Edge { block: m.copy(e.block.index()), args: e.args } };
        let term = match &bd.term {
            Term::Jump(e) => Term::Jump(out(&mut m, e)),
            Term::Branch { cond, to } => Term::Branch { cond: *cond, to: [out(&mut m, &to[0]), out(&mut m, &to[1])] },
            Term::BranchNil { cond, to } => Term::BranchNil { cond: *cond, to: [out(&mut m, &to[0]), out(&mut m, &to[1])] },
            Term::Try { inst, to } => Term::Try { inst: inst.clone(), to: [out(&mut m, &to[0]), out(&mut m, &to[1])] },
            Term::Return(v) => Term::Return(*v),
            Term::Unreachable => Term::Unreachable,
        };
        m.out[b] = BlockData { params: bd.params.clone(), insts: bd.insts.clone(), term, lines: bd.lines.clone() };
    }
    while let Some(x) = m.work.pop() {
        m.fill(x)?;
    }
    let num_values = m.reg.len() as u32;
    let mut live = live;
    live.resize(num_values as usize, true);
    let f = Func { name: p.name.clone(), blocks: m.out, pool: m.pool, num_values, assigns: Vec::new(), clears: p.clears.clone() };
    let map = LowerMap { reg: m.reg, inst_base: m.inst_base, inst_pc: m.inst_pc, named: m.named, loop_heads: map.loop_heads.clone() };
    Ok(Osr { f, map, live, leave: m.leave, insts })
}
