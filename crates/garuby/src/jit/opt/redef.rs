//! Redefinition guards that an earlier one covers (docs/jit-opt.md 4.2).
//!
//! An operator is redefined only inside an instruction with an effect.  So a
//! `guard_not_redefined` holds from where it is checked to the next effect, and a second
//! guard of the same operator and class in between is not needed.  When the body's guards are
//! patch points (`patchable`: no operator it names is redefined when it is compiled,
//! docs/jit.md 5.8), an invalidation patches every one of the body's, so any guard covers
//! every other until the next effect.  A `guard_method` is a patch point always: one, or a
//! patched `guard_not_redefined`, covers it.  The body's dependencies are taken from the KASSAN
//! before this pass (jit/mod.rs): removing a guard removes no dependency.

use super::retain;
use crate::insn::BinaryOp;
use crate::jit::kassan::{Kassan, Kfunc, Num};
use bassan::Cfg;

/// The guards checked with no effect since: a bit per (operator, class), and "a patch point".
#[derive(Clone, Copy, PartialEq, Eq)]
struct Avail {
    ops: u64,
    any: bool,
    /// `guard_room` for as many frames passed: for good, the frame and the limit are the same
    /// as long as the body runs.
    room: u32,
    /// `guard_cref` passed: for good too, a frame's scope does not change.
    cref: bool,
}

const ALL: Avail = Avail { ops: !0, any: true, room: u32::MAX, cref: true };
const NOTHING: Avail = Avail { ops: 0, any: false, room: 0, cref: false };

fn bit(op: BinaryOp, class: Num) -> u64 { 1 << (op as u32 + 32 * class as u32) }

/// The state after `inst`, and whether it is a guard that the state before covers.
fn step(a: &mut Avail, inst: &Kassan, patchable: bool) -> bool {
    if let Kassan::GuardNotRedefined { op, class, .. } = *inst {
        let covered = a.ops & bit(op, class) != 0 || patchable && a.any;
        a.ops |= bit(op, class);
        a.any |= patchable;
        return covered;
    }
    if let Kassan::GuardMethod { .. } = *inst {
        return std::mem::replace(&mut a.any, true);
    }
    if let Kassan::GuardRoom { depth, .. } = *inst {
        let covered = a.room >= depth;
        a.room = a.room.max(depth);
        return covered;
    }
    if let Kassan::GuardCref { .. } = *inst {
        return std::mem::replace(&mut a.cref, true);
    }
    if inst.has_effect() {
        *a = Avail { room: a.room, cref: a.cref, ..NOTHING };
    }
    false
}

/// Removes the covered guards.  Returns how many.
pub fn run(k: &mut Kfunc, cfg: &Cfg, patchable: bool) -> u32 {
    let nb = k.f.blocks.len();
    if !k.f.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(i, Kassan::GuardNotRedefined { .. } | Kassan::GuardMethod { .. } | Kassan::GuardRoom { .. } | Kassan::GuardCref { .. }))) {
        return 0;
    }
    // None: not reached yet (everything holds).
    let mut ins: Vec<Option<Avail>> = vec![None; nb];
    let mut outs: Vec<Option<Avail>> = vec![None; nb];
    loop {
        let mut changed = false;
        for &blk in &cfg.rpo {
            let bi = blk.index();
            let at = if bi == 0 {
                NOTHING
            } else {
                let mut at = ALL;
                let mut reached = false;
                for o in cfg.preds[bi].iter().filter_map(|p| outs[p.index()]) {
                    at = Avail { ops: at.ops & o.ops, any: at.any && o.any, room: at.room.min(o.room), cref: at.cref && o.cref };
                    reached = true;
                }
                if !reached {
                    continue;
                }
                at
            };
            let mut a = at;
            let bd = &k.f.blocks[bi];
            for i in &bd.insts {
                step(&mut a, i, patchable);
            }
            if let bassan::Term::Try { inst, .. } = &bd.term {
                step(&mut a, inst, patchable);
            }
            ins[bi] = Some(at);
            if outs[bi] != Some(a) {
                outs[bi] = Some(a);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut removed = 0;
    for bi in 0..nb {
        let Some(mut a) = ins[bi] else { continue };
        let keep: Vec<bool> = k.f.blocks[bi].insts.iter().map(|i| !step(&mut a, i, patchable)).collect();
        removed += retain(&mut k.f.blocks[bi], &keep);
    }
    removed
}
