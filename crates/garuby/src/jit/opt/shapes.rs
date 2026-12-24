//! One test of an object's shape until something may change it (docs/jit-opt.md 12).
//!
//! Which facts hold where, if every `ivar` op leaves for another shape and every `keep` tests
//! all of them again, is `kassan::Shapes`' to say.  Then, backwards: which of them an op relies
//! on.  An `ivar` becomes a `heap` op only if one does, and a `keep` tests only those.

use crate::jit::kassan::{HeapOp, Kassan, Kfunc, Known, Shapes};
use crate::code::NO_REG;
use bassan::{ArgList, Cfg, Inst, Term};

/// The facts that the ops of block `bi` rely on, at its start: `need` are those relied on at
/// its end.  `each`: called for each instruction, the last first, with the facts before it and
/// those relied on after it.
fn back(k: &Kfunc, s: &Shapes, bi: usize, now: u64, mut need: u64, each: &mut dyn FnMut(usize, Known, u64)) -> u64 {
    let b = &k.f.blocks[bi];
    let mut at = Vec::with_capacity(b.insts.len());
    let mut a = Known { now, before: 0 };
    for i in &b.insts {
        at.push(a);
        s.step(k, &mut a, i, true);
    }
    let plain = |i: &Kassan| matches!(i, Kassan::Interp { inst, .. } if k.plain.get(*inst as usize).is_some_and(|p| *p));
    if let Term::Try { inst, .. } = &b.term {
        if !plain(inst) {
            need = 0;
        }
    }
    // What a `keep` is asked for, until the op before it.
    let mut kept = 0;
    for (n, i) in b.insts.iter().enumerate().rev() {
        each(n, at[n], need);
        if let Some(d) = i.def() {
            let mut d_of = Known { now: need, before: kept };
            s.defined(&mut d_of, d);
            (need, kept) = (d_of.now, d_of.before);
        }
        match i {
            Kassan::Keep { .. } => (need, kept) = (0, need),
            Kassan::Snapshot { .. } => {}
            Kassan::Heap { .. } | Kassan::Ivar { .. } => {
                if let Some(t) = Shapes::tested(k, i) {
                    need = if at[n].now & s.bit(t) != 0 { need | s.bit(t) } else { need & !s.says(t) };
                }
            }
            _ if i.has_effect() && !plain(i) && !matches!(i, Kassan::IterNew { .. }) => (need, kept) = (kept, 0),
            _ => {}
        }
    }
    let mut p = Known { now: need, before: 0 };
    b.params.iter().for_each(|v| s.defined(&mut p, *v));
    p.now
}

/// Returns how many tests were removed, and how many guards were made after ops.
pub fn run(k: &mut Kfunc) -> (u32, u32) {
    if !k.f.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(i, Kassan::Ivar { .. } | Kassan::Keep { .. } | Kassan::Heap { .. }))) {
        return (0, 0);
    }
    let s = Shapes::new(k);
    let cfg = Cfg::new(&k.f);
    let nb = k.f.blocks.len();
    let ins = if s.is_empty() { vec![Some(0); nb] } else { s.solve(k, &cfg, true) };
    let mut needs = vec![0u64; nb];
    let ends = |needs: &[u64], k: &Kfunc, bi: usize| k.f.blocks[bi].term.edges().iter().fold(0, |n, e| n | needs[e.block.index()]);
    let mut changed = !s.is_empty();
    while std::mem::take(&mut changed) {
        for blk in cfg.rpo.iter().rev() {
            let bi = blk.index();
            let n = back(k, &s, bi, ins[bi].unwrap_or(0), ends(&needs, k, bi), &mut |_, _, _| {});
            changed |= n != needs[bi];
            needs[bi] = n;
        }
    }
    let (mut removed, mut made) = (0, 0);
    for bi in 0..nb {
        let mut plan = vec![(Known::default(), 0u64); k.f.blocks[bi].insts.len()];
        back(k, &s, bi, ins[bi].unwrap_or(0), ends(&needs, k, bi), &mut |n, at, need| plan[n] = (at, need));
        let old = std::mem::take(&mut k.f.blocks[bi].insts);
        let mut lines = std::mem::take(&mut k.f.blocks[bi].lines).into_iter();
        let (mut insts, mut kept_lines) = (Vec::with_capacity(old.len()), Vec::new());
        for (mut i, (at, need)) in old.into_iter().zip(plan) {
            let line = lines.next();
            let before = insts.len();
            let covered = Shapes::tested(k, &i).is_some_and(|t| at.now & s.bit(t) != 0);
            match i {
                Kassan::Keep { state } => {
                    let mut bits = need & at.before;
                    while bits != 0 {
                        let (v, shape, class) = s.fact(bits.trailing_zeros());
                        bits &= bits - 1;
                        // (the one with the class says it)
                        if class.is_none() && (0..64).any(|n| bits >> n & 1 == 1 && matches!(s.fact(n), (w, t, Some(_)) if (w, t) == (v, shape))) {
                            continue;
                        }
                        insts.push(Kassan::GuardShape { v, shape, class, state });
                        made += 1;
                    }
                }
                Kassan::Ivar { mut op, dst, inst, uses, state } => {
                    // A set that is not a `heap` op may change any object's shape.
                    let leaves = match op {
                        HeapOp::SetIvar { .. } => need != 0,
                        _ => Shapes::tested(k, &i).is_some_and(|t| need & s.says(t) != 0),
                    };
                    insts.push(if covered || leaves {
                        if covered {
                            op.check_not_needed();
                            removed += 1;
                        }
                        Kassan::Heap { op, dst, uses, state }
                    } else {
                        // (`self` is no operand of the interpreter's op; a value without a
                        // register is none that it reads)
                        let read: Vec<_> = uses.get(&k.f.pool)[1..].iter().copied().filter(|v| k.reg[v.index()] != NO_REG).collect();
                        let start = k.f.pool.len() as u32;
                        k.f.pool.extend_from_slice(&read);
                        Kassan::Interp { dst, inst, uses: ArgList { start, len: read.len() as u32 } }
                    });
                }
                Kassan::Heap { ref mut op, .. } if covered => {
                    op.check_not_needed();
                    removed += 1;
                    insts.push(i);
                }
                _ => insts.push(i),
            }
            kept_lines.extend(line.into_iter().cycle().take(insts.len() - before));
        }
        k.f.blocks[bi].insts = insts;
        k.f.blocks[bi].lines = kept_lines;
    }
    (removed, made)
}
