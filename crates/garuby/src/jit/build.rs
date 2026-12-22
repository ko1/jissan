//! BASSAN -> KASSAN, one to one (docs/jit.md 2.2, stage 2): a Fixnum `opt_*` becomes guards and
//! a typed op under a snapshot, everything else is `Interp`.  Parameters that `lower` does not
//! keep (nothing reads them) are dropped with their arguments, so that a value is live here
//! where it is live for the interpreter.
//!
//! Guards that a loop of typed ops alone would run on every turn are run once, at the end of
//! each block that enters it (`Pre`, docs/jit.md 5.4).

use super::SAW_FIXNUM;
use super::kassan::{Arith, Cmp, Entry, Kassan, Kfunc, Place, Snap};
use crate::code::{Code, LowerMap, NO_PC, NO_REG, live_values};
use crate::insn::{BinaryOp, Insn};
use bassan::{ArgList, BlockData, Cfg, Edge, Func, Inst, Liveness, Term, Value};

enum Typed {
    Arith(Arith),
    Cmp(Cmp),
}

fn typed(op: BinaryOp) -> Option<Typed> {
    Some(match op {
        BinaryOp::Plus => Typed::Arith(Arith::Add),
        BinaryOp::Minus => Typed::Arith(Arith::Sub),
        BinaryOp::Mult => Typed::Arith(Arith::Mul),
        BinaryOp::Div => Typed::Arith(Arith::Div),
        BinaryOp::Mod => Typed::Arith(Arith::Mod),
        BinaryOp::And => Typed::Arith(Arith::And),
        BinaryOp::Or => Typed::Arith(Arith::Or),
        BinaryOp::Lt => Typed::Cmp(Cmp::Lt),
        BinaryOp::Le => Typed::Cmp(Cmp::Le),
        BinaryOp::Gt => Typed::Cmp(Cmp::Gt),
        BinaryOp::Ge => Typed::Cmp(Cmp::Ge),
        BinaryOp::Eq => Typed::Cmp(Cmp::Eq),
        BinaryOp::Neq => Typed::Cmp(Cmp::Neq),
        _ => return None,
    })
}

/// At the end of a block that jumps into a loop of typed ops alone: the guards of the loop,
/// under a snapshot of the frame as the header's `loop_head` op expects it.
struct Pre {
    header: usize,
    /// Of the header's `loop_head` op.
    pc: u32,
    /// The operators (bits by `BinaryOp`) that the loop needs not redefined.
    ops: u64,
    /// What the loop needs to be Fixnums: this edge's arguments, and values from outside.
    vals: Vec<Value>,
}

struct Build<'a> {
    func: &'a Func<Insn>,
    map: &'a LowerMap,
    code: &'a Code,
    /// `Jit::profile`.
    profile: &'a [u8],
    /// Type nothing whose send ran; else what saw two Fixnums only stays typed (an overflow).
    strict: bool,
    live: Vec<bool>,
    pool: Vec<Value>,
    snaps: Vec<Snap>,
    num_values: u32,
    /// The bits of a `Const`.
    consts: Vec<Option<u64>>,
    /// A typed op made it: a Fixnum wherever it is read.
    fixnum: Vec<bool>,
    /// The blocks of the `GuardFixnum`s of the value (for a value guarded before a loop, its
    /// header): a Fixnum wherever one of them dominates.
    proved: Vec<Vec<bassan::Block>>,
    /// The operators known not to be redefined here: guarded, and no `Interp` since.
    redef: u64,
    /// By block, at its end (None: not built yet).
    redef_out: Vec<Option<u64>>,
    /// By header: what the blocks that enter its loop guard.
    hoisted: Vec<u64>,
    pre: Vec<Vec<Pre>>,
    /// The snapshots of `Pre`s: (snapshot, header).
    edge_snaps: Vec<(u32, usize)>,
}

impl Build<'_> {
    fn list(&mut self, vals: &[Value]) -> ArgList {
        let start = self.pool.len() as u32;
        self.pool.extend_from_slice(vals);
        ArgList { start, len: vals.len() as u32 }
    }

    /// The edge without the arguments of parameters nothing reads.  `fixed`: 1 for a handler
    /// edge (its first parameter is the exception).
    fn edge(&mut self, e: &Edge, fixed: usize) -> Edge {
        let params = &self.func.blocks[e.block.index()].params[fixed..];
        let args: Vec<Value> = params.iter().zip(e.args.get(&self.func.pool)).filter(|(p, _)| self.live[p.index()]).map(|(_, a)| *a).collect();
        Edge { block: e.block, args: self.list(&args) }
    }

    /// The values the interpreter reads from registers for `inst`.
    fn reads(&self, inst: &Insn) -> Vec<Value> {
        let mut v = Vec::new();
        self.func.inst_uses(inst, &mut |x| {
            if self.map.reg[x.index()] != NO_REG && !v.contains(&x) {
                v.push(x)
            }
        });
        v
    }

    fn interp(&mut self, inst: &Insn, n: usize) -> Result<Kassan, String> {
        if self.map.inst_pc[n] == NO_PC {
            return Err(format!("instruction {n} has no op"));
        }
        // it may redefine anything
        self.redef = 0;
        let uses = self.reads(inst);
        Ok(Kassan::Interp { dst: inst.def(), inst: n as u32, uses: self.list(&uses) })
    }

    /// The typed form of instruction `n`, if it has one: its op is the `opt_*` op, and the
    /// profile has seen nothing but Fixnums there (a guard that fails costs far more than the
    /// typed op saves, docs/jit-survey.md C8).
    fn typed_at(&self, inst: &Insn, n: usize) -> Option<(BinaryOp, Typed)> {
        let pc = self.map.inst_pc[n];
        match *inst {
            Insn::Binary { op, .. } if pc != NO_PC && self.code.ops[pc as usize].get().binary_op() == Some(op) => {
                let saw = self.code.ops[pc as usize].get().binary_site().and_then(|s| self.profile.get(s as usize)).copied().unwrap_or(0);
                if saw & !(if self.strict { 0 } else { SAW_FIXNUM }) != 0 {
                    return None;
                }
                typed(op).map(|t| (op, t))
            }
            _ => None,
        }
    }

    fn known(&self, x: Value, blk: bassan::Block, cfg: &Cfg) -> bool {
        let i = x.index();
        self.consts[i].is_some_and(|b| b & 1 == 1) || self.fixnum[i] || self.proved[i].iter().any(|&p| p == blk || cfg.dominates(p, blk))
    }

    fn snapshot(&mut self, pc: u32, out: &mut Vec<Kassan>) -> Value {
        let state = Value(self.num_values);
        self.num_values += 1;
        out.push(Kassan::Snapshot { dst: state, id: self.snaps.len() as u32, vals: ArgList::default() });
        self.snaps.push(Snap { pc, entries: Vec::new() });
        state
    }

    fn inst(&mut self, inst: &Insn, n: usize, blk: bassan::Block, cfg: &Cfg, out: &mut Vec<Kassan>) -> Result<(), String> {
        let pc = self.map.inst_pc[n];
        match *inst {
            Insn::Lit(d, v) if !v.is_object() => out.push(Kassan::Const(d, v.raw())),
            // Nothing reads it (a heap literal has no immediate form).
            Insn::Lit(..) if pc == NO_PC => {}
            Insn::Binary { op, dst, recv, arg, .. } if let Some((_, t)) = self.typed_at(inst, n) => {
                let bit = 1u64 << op as u32;
                let guarded: Vec<Value> = [recv, arg].into_iter().filter(|&x| !self.known(x, blk, cfg)).collect();
                // A comparison that needs no guard cannot leave.
                if matches!(t, Typed::Arith(_)) || self.redef & bit == 0 || !guarded.is_empty() {
                    let state = self.snapshot(pc, out);
                    if self.redef & bit == 0 {
                        out.push(Kassan::GuardNotRedefined { op, state });
                        self.redef |= bit;
                    }
                    for x in guarded {
                        if !self.known(x, blk, cfg) {
                            out.push(Kassan::GuardFixnum { v: x, state });
                            self.proved[x.index()].push(blk);
                        }
                    }
                    if let Typed::Arith(op) = t {
                        out.push(Kassan::FixnumArith { op, dst, a: recv, b: arg, state });
                    }
                }
                if let Typed::Cmp(op) = t {
                    out.push(Kassan::FixnumCmp { op, dst, a: recv, b: arg });
                }
            }
            _ => out.push(self.interp(inst, n)?),
        }
        Ok(())
    }

    /// The guards of the loops that block `bi` enters, at its end.
    fn pre(&mut self, bi: usize, cfg: &Cfg, out: &mut Vec<Kassan>) {
        let blk = bassan::Block(bi as u32);
        for pre in std::mem::take(&mut self.pre[bi]) {
            let ops = pre.ops & !self.redef;
            if ops == 0 && pre.vals.iter().all(|&x| self.known(x, blk, cfg)) {
                continue;
            }
            let state = self.snapshot(pre.pc, out);
            self.edge_snaps.push((self.snaps.len() as u32 - 1, pre.header));
            for op in BinaryOp::ALL {
                if ops & 1 << op as u32 != 0 {
                    out.push(Kassan::GuardNotRedefined { op, state });
                }
            }
            self.redef |= ops;
            for x in pre.vals {
                if !self.known(x, blk, cfg) {
                    out.push(Kassan::GuardFixnum { v: x, state });
                    self.proved[x.index()].push(blk);
                }
            }
        }
    }

    /// Finds the loops whose guards can be run before them (`Pre`), and what is a Fixnum for
    /// that: a loop whose instructions are all typed ops (nothing in it redefines an operator
    /// or has an effect that leaving early would repeat), entered by jumps only.
    fn hoist(&mut self, cfg: &Cfg) {
        let (func, map) = (self.func, self.map);
        let nb = func.blocks.len();
        const OUT: usize = usize::MAX;
        let mut def_block = vec![OUT; func.num_values as usize];
        for (bi, bd) in func.blocks.iter().enumerate() {
            bd.params.iter().for_each(|p| def_block[p.index()] = bi);
            let try_inst = match &bd.term {
                Term::Try { inst, .. } => Some(inst),
                _ => None,
            };
            for (i, inst) in bd.insts.iter().chain(try_inst).enumerate() {
                let Some(d) = inst.def() else { continue };
                def_block[d.index()] = bi;
                match *inst {
                    Insn::Lit(_, v) if !v.is_object() => self.consts[d.index()] = Some(v.raw()),
                    _ if i < bd.insts.len() && matches!(self.typed_at(inst, map.inst(bi, i)), Some((_, Typed::Arith(_)))) => self.fixnum[d.index()] = true,
                    _ => {}
                }
            }
        }
        for &(h, pc) in &map.loop_heads {
            let h = h as usize;
            let hb = bassan::Block(h as u32);
            if h == 0 || !cfg.reachable(hb) {
                continue;
            }
            let preds: Vec<usize> = cfg.preds[h].iter().filter(|p| cfg.reachable(**p)).map(|p| p.index()).collect();
            let (back, enter): (Vec<usize>, Vec<usize>) = preds.iter().partition(|&&p| cfg.dominates(hb, bassan::Block(p as u32)));
            if back.is_empty() || enter.is_empty() || enter.iter().any(|&p| !matches!(func.blocks[p].term, Term::Jump(_))) {
                continue;
            }
            // the natural loop
            let mut inside = vec![false; nb];
            inside[h] = true;
            let mut work = back.clone();
            while let Some(b) = work.pop() {
                if !std::mem::replace(&mut inside[b], true) {
                    work.extend(cfg.preds[b].iter().filter(|p| cfg.reachable(**p)).map(|p| p.index()));
                }
            }
            let (mut ops, mut used, mut pure) = (0u64, Vec::new(), true);
            for (bi, bd) in func.blocks.iter().enumerate().filter(|(bi, _)| inside[*bi]) {
                pure &= !matches!(bd.term, Term::Try { .. });
                for (i, inst) in bd.insts.iter().enumerate() {
                    match *inst {
                        Insn::Lit(_, v) if !v.is_object() || map.inst_pc[map.inst(bi, i)] == NO_PC => {}
                        Insn::Binary { op, recv, arg, .. } if self.typed_at(inst, map.inst(bi, i)).is_some() => {
                            ops |= 1 << op as u32;
                            used.extend([recv, arg]);
                        }
                        _ => pure = false,
                    }
                }
            }
            if !pure || ops == 0 {
                continue;
            }
            // The arguments of the edges from `from` for the header's parameter `i`.
            let params = &func.blocks[h].params;
            let args = |from: &[usize], i: usize| -> Vec<Value> { from.iter().flat_map(|&p| func.blocks[p].term.edges().iter().filter(|e| e.block == hb).map(move |e| e.args.get(&func.pool)[i])).collect() };
            let no_fixnum = |s: &Self, a: Value| s.consts[a.index()].is_some_and(|b| b & 1 == 0);
            let outside = |a: Value| def_block[a.index()] != OUT && !inside[def_block[a.index()]];
            // Which parameters are Fixnums on every turn if they are on entry: the most that
            // hold together.
            let mut is_fix: Vec<bool> = params.iter().enumerate().map(|(i, p)| self.live[p.index()] && !args(&enter, i).iter().any(|&a| no_fixnum(self, a))).collect();
            loop {
                let before = is_fix.clone();
                for i in 0..params.len() {
                    is_fix[i] &= args(&back, i).iter().all(|&a| {
                        let ai = a.index();
                        self.consts[ai].is_some_and(|b| b & 1 == 1) || self.fixnum[ai] || params.iter().position(|p| *p == a).is_some_and(|j| before[j]) || (outside(a) && self.consts[ai].is_none())
                    });
                }
                if is_fix == before {
                    break;
                }
            }
            // What the typed ops read of them, and what those need in turn.
            let mut need = vec![false; params.len()];
            let mut invariant: Vec<Value> = Vec::new();
            let mut work = used;
            while let Some(a) = work.pop() {
                if let Some(j) = params.iter().position(|p| *p == a) {
                    if is_fix[j] && !std::mem::replace(&mut need[j], true) {
                        work.extend(args(&back, j));
                    }
                } else if outside(a) && self.consts[a.index()].is_none() && !self.fixnum[a.index()] && !invariant.contains(&a) {
                    invariant.push(a);
                }
            }
            for (j, p) in params.iter().enumerate() {
                if need[j] {
                    self.fixnum[p.index()] = true;
                }
            }
            invariant.iter().for_each(|v| self.proved[v.index()].push(hb));
            self.hoisted[h] = ops;
            for &p in &enter {
                let Term::Jump(e) = &func.blocks[p].term else { unreachable!("checked") };
                let mut vals: Vec<Value> = e.args.get(&func.pool).iter().zip(&need).filter(|(_, n)| **n).map(|(a, _)| *a).collect();
                vals.extend(&invariant);
                self.pre[p].push(Pre { header: h, pc, ops, vals });
            }
        }
    }
}

/// The KASSAN of `func`, whose code is `code` and whose map is `map`.  Err: why it has none.
/// `profile`, `strict`: which `opt_*` ops are not typed (`Build::typed_at`).
pub fn build(func: &Func<Insn>, map: &LowerMap, code: &Code, profile: &[u8], strict: bool) -> Result<Kfunc, String> {
    let nv = func.num_values as usize;
    let nb = func.blocks.len();
    let mut b = Build {
        func,
        map,
        code,
        profile,
        strict,
        live: live_values(func),
        pool: Vec::new(),
        snaps: Vec::new(),
        num_values: func.num_values,
        consts: vec![None; nv],
        fixnum: vec![false; nv],
        proved: vec![Vec::new(); nv],
        redef: 0,
        redef_out: vec![None; nb],
        hoisted: vec![0; nb],
        pre: (0..nb).map(|_| Vec::new()).collect(),
        edge_snaps: Vec::new(),
    };
    let cfg = Cfg::new(func);
    b.hoist(&cfg);
    let mut blocks: Vec<BlockData<Kassan>> = func
        .blocks
        .iter()
        .enumerate()
        .map(|(bi, bd)| BlockData { params: bd.params.iter().copied().filter(|p| bi == 0 || b.live[p.index()]).collect(), insts: Vec::new(), term: Term::Unreachable, lines: Vec::new() })
        .collect();
    // Dominators first: a guard is known where its block dominates.
    for &blk in &cfg.rpo {
        let bi = blk.index();
        let bd = &func.blocks[bi];
        // What every way in has guarded; a header with a turn not built yet: what was guarded
        // before its loop.
        b.redef = if bi == 0 { 0 } else { cfg.preds[bi].iter().filter(|p| cfg.reachable(**p)).try_fold(!0u64, |m, p| b.redef_out[p.index()].map(|o| m & o)).unwrap_or(b.hoisted[bi]) };
        let mut insts = Vec::new();
        for (i, inst) in bd.insts.iter().enumerate() {
            b.inst(inst, map.inst(bi, i), blk, &cfg, &mut insts)?;
        }
        b.pre(bi, &cfg, &mut insts);
        let term = match &bd.term {
            Term::Jump(e) => Term::Jump(b.edge(e, 0)),
            Term::Branch { cond, to } => Term::Branch { cond: *cond, to: [b.edge(&to[0], 0), b.edge(&to[1], 0)] },
            Term::BranchNil { cond, to } => Term::BranchNil { cond: *cond, to: [b.edge(&to[0], 0), b.edge(&to[1], 0)] },
            Term::Return(v) => Term::Return(*v),
            Term::Unreachable => Term::Unreachable,
            Term::Try { inst, to } => Term::Try { inst: b.interp(inst, map.inst(bi, bd.insts.len()))?, to: [b.edge(&to[0], 0), b.edge(&to[1], 1)] },
        };
        blocks[bi].insts = insts;
        blocks[bi].term = term;
        b.redef_out[bi] = Some(b.redef);
    }
    let mut f = Func { name: func.name.clone(), blocks, pool: std::mem::take(&mut b.pool), num_values: b.num_values };
    let mut reg = map.reg.clone();
    reg.resize(f.num_values as usize, NO_REG);

    // What is live at each snapshot, and across each `Try`: the interpreter reads it if the
    // frame goes on there.
    let lv = Liveness::new(&f, &Cfg::new(&f));
    let has_reg = |v: usize| reg[v] != NO_REG;
    for bi in 0..f.blocks.len() {
        // a sorted set of the few live values: a bit set is read whole at every snapshot
        let mut live: std::collections::BTreeSet<usize> = lv.live_out[bi].iter().collect();
        f.term_uses(&f.blocks[bi].term, &mut |v| {
            live.insert(v.index());
        });
        if let Term::Try { .. } = &f.blocks[bi].term {
            let uses: Vec<Value> = live.iter().copied().filter(|&v| has_reg(v)).map(|v| Value(v as u32)).collect();
            let start = f.pool.len() as u32;
            f.pool.extend_from_slice(&uses);
            let Term::Try { inst: Kassan::Interp { uses: l, .. }, .. } = &mut f.blocks[bi].term else { unreachable!("a try of an interp") };
            *l = ArgList { start, len: uses.len() as u32 };
        }
        for i in (0..f.blocks[bi].insts.len()).rev() {
            let inst = f.blocks[bi].insts[i].clone();
            if let Some(d) = inst.def() {
                live.remove(&d.index());
            }
            if let Kassan::Snapshot { id, .. } = inst {
                let mut vals = Vec::new();
                // (register, value): what the interpreter reads if it goes on there
                let mut frame: Vec<(u32, usize)> = Vec::new();
                match b.edge_snaps.iter().find(|(s, _)| *s == id) {
                    // After the jump: the header's parameters are this edge's arguments.
                    Some(&(_, h)) => {
                        let Term::Jump(e) = &f.blocks[bi].term else { unreachable!("a loop is entered by jumps") };
                        frame.extend(f.blocks[h].params.iter().zip(e.args.get(&f.pool)).filter(|(p, _)| has_reg(p.index())).map(|(p, a)| (reg[p.index()], a.index())));
                        frame.extend(lv.live_in[h].iter().filter(|&v| has_reg(v)).map(|v| (reg[v], v)));
                    }
                    None => frame.extend(live.iter().copied().filter(|&v| has_reg(v)).map(|v| (reg[v], v))),
                }
                for (slot, v) in frame {
                    let place = match b.consts[v] {
                        Some(bits) => Place::Const(bits),
                        None => Place::Val(vals.iter().position(|x| *x == Value(v as u32)).unwrap_or_else(|| {
                            vals.push(Value(v as u32));
                            vals.len() - 1
                        }) as u32),
                    };
                    // Several `lit nil` share a register that nothing else writes (`lower`).
                    let e = Entry { frame: 0, slot, place };
                    if !(matches!(place, Place::Const(_)) && b.snaps[id as usize].entries.contains(&e)) {
                        b.snaps[id as usize].entries.push(e);
                    }
                }
                let start = f.pool.len() as u32;
                f.pool.extend_from_slice(&vals);
                let Kassan::Snapshot { vals: l, .. } = &mut f.blocks[bi].insts[i] else { unreachable!() };
                *l = ArgList { start, len: vals.len() as u32 };
            }
            f.inst_uses(&inst, &mut |v| {
                live.insert(v.index());
            });
        }
    }
    Ok(Kfunc { f, snaps: b.snaps, reg, nregs: code.nregs })
}
