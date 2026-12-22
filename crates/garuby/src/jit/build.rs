//! BASSAN -> KASSAN, one to one (docs/jit.md 2.2, stage 2): a Fixnum `opt_*` becomes guards and
//! a typed op under a snapshot, everything else is `Interp`.  Parameters that `lower` does not
//! keep (nothing reads them) are dropped with their arguments, so that a value is live here
//! where it is live for the interpreter.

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

struct Build<'a> {
    func: &'a Func<Insn>,
    map: &'a LowerMap,
    code: &'a Code,
    live: Vec<bool>,
    pool: Vec<Value>,
    snaps: Vec<Snap>,
    num_values: u32,
    /// The bits of a `Const`.
    consts: Vec<Option<u64>>,
    /// A typed op made it: a Fixnum wherever it is read.
    fixnum: Vec<bool>,
    /// The block of a `GuardFixnum` of the value: a Fixnum wherever that block dominates.
    proved: Vec<Option<bassan::Block>>,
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
        let uses = self.reads(inst);
        Ok(Kassan::Interp { dst: inst.def(), inst: n as u32, uses: self.list(&uses) })
    }

    fn inst(&mut self, inst: &Insn, n: usize, blk: bassan::Block, cfg: &Cfg, out: &mut Vec<Kassan>) -> Result<(), String> {
        let pc = self.map.inst_pc[n];
        match *inst {
            Insn::Lit(d, v) if !v.is_object() => {
                self.consts[d.index()] = Some(v.raw());
                out.push(Kassan::Const(d, v.raw()));
            }
            // Nothing reads it (a heap literal has no immediate form).
            Insn::Lit(..) if pc == NO_PC => {}
            Insn::Binary { op, dst, recv, arg, .. } if pc != NO_PC && self.code.ops[pc as usize].get().binary_op() == Some(op) && let Some(t) = typed(op) => {
                let state = Value(self.num_values);
                self.num_values += 1;
                out.push(Kassan::Snapshot { dst: state, id: self.snaps.len() as u32, vals: ArgList::default() });
                self.snaps.push(Snap { pc, entries: Vec::new() });
                out.push(Kassan::GuardNotRedefined { op, state });
                for x in [recv, arg] {
                    let i = x.index();
                    let known = self.consts[i].is_some_and(|b| b & 1 == 1) || self.fixnum[i] || self.proved[i].is_some_and(|p| p == blk || cfg.dominates(p, blk));
                    if !known {
                        out.push(Kassan::GuardFixnum { v: x, state });
                        self.proved[i] = Some(blk);
                    }
                }
                match t {
                    Typed::Arith(op) => {
                        self.fixnum[dst.index()] = true;
                        out.push(Kassan::FixnumArith { op, dst, a: recv, b: arg, state })
                    }
                    Typed::Cmp(op) => out.push(Kassan::FixnumCmp { op, dst, a: recv, b: arg }),
                }
            }
            _ => out.push(self.interp(inst, n)?),
        }
        Ok(())
    }
}

/// The KASSAN of `func`, whose code is `code` and whose map is `map`.  Err: why it has none.
pub fn build(func: &Func<Insn>, map: &LowerMap, code: &Code) -> Result<Kfunc, String> {
    let nv = func.num_values as usize;
    let mut b = Build { func, map, code, live: live_values(func), pool: Vec::new(), snaps: Vec::new(), num_values: func.num_values, consts: vec![None; nv], fixnum: vec![false; nv], proved: vec![None; nv] };
    let cfg = Cfg::new(func);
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
        let mut insts = Vec::new();
        for (i, inst) in bd.insts.iter().enumerate() {
            b.inst(inst, map.inst(bi, i), blk, &cfg, &mut insts)?;
        }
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
                for v in live.iter().copied().filter(|&v| has_reg(v)) {
                    let place = match b.consts[v] {
                        Some(bits) => Place::Const(bits),
                        None => {
                            vals.push(Value(v as u32));
                            Place::Val(vals.len() as u32 - 1)
                        }
                    };
                    // Several `lit nil` share a register that nothing else writes (`lower`).
                    let e = Entry { frame: 0, slot: reg[v], place };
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
