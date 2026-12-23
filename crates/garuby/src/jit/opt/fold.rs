//! Typed ops on constants (docs/jit-opt.md 4.3): the op becomes the constant if the result is
//! of its class (else the op stays, and leaves when it runs).  Division is left alone.

use crate::jit::kassan::{Arith, Kassan, Kfunc, Num};
use crate::value::Value as V;
use bassan::Term;

fn fixnum(op: Arith, a: u64, b: u64) -> Option<u64> {
    let (x, y) = ((a as i64) >> 1, (b as i64) >> 1);
    let r = match op {
        Arith::Add => x.checked_add(y)?,
        Arith::Sub => x.checked_sub(y)?,
        Arith::Mul => x.checked_mul(y)?,
        Arith::And => x & y,
        Arith::Or => x | y,
        Arith::Xor => x ^ y,
        Arith::Shr if (0..=62).contains(&y) => x >> y,
        Arith::Div | Arith::Mod | Arith::Shr => return None,
    };
    V::fixnum(r).map(|v| v.raw())
}

fn flonum(op: Arith, a: u64, b: u64) -> Option<u64> {
    let (x, y) = (V::from_raw(a).as_flonum(), V::from_raw(b).as_flonum());
    let r = match op {
        Arith::Add => x + y,
        Arith::Sub => x - y,
        Arith::Mul => x * y,
        _ => return None,
    };
    V::flonum(r).map(|v| v.raw())
}

/// Returns how many ops became constants.
pub fn run(k: &mut Kfunc) -> u32 {
    let mut consts: Vec<Option<u64>> = vec![None; k.f.num_values as usize];
    // A branch tests a value in a register or a comparison, not an immediate.
    let mut cond = vec![false; k.f.num_values as usize];
    for b in &k.f.blocks {
        for i in &b.insts {
            if let Kassan::Const(d, bits) = *i {
                consts[d.index()] = Some(bits);
            }
        }
        if let Term::Branch { cond: c, .. } | Term::BranchNil { cond: c, .. } = b.term {
            cond[c.index()] = true;
        }
    }
    let mut folded = 0;
    // (reverse postorder is not needed: a constant operand is defined by a `Const` already,
    // and a folded op's uses are met again in a later run)
    for b in &mut k.f.blocks {
        for i in &mut b.insts {
            let (dst, bits) = match *i {
                Kassan::FixnumArith { op, dst, a, b, .. } => match (consts[a.index()], consts[b.index()]) {
                    (Some(x), Some(y)) if Num::Fix.is(x) && Num::Fix.is(y) => (dst, fixnum(op, x, y)),
                    _ => continue,
                },
                Kassan::FloatArith { op, dst, a, b, .. } => match (consts[a.index()], consts[b.index()]) {
                    (Some(x), Some(y)) if Num::Flo.is(x) && Num::Flo.is(y) => (dst, flonum(op, x, y)),
                    _ => continue,
                },
                _ => continue,
            };
            if let Some(bits) = bits.filter(|_| !cond[dst.index()]) {
                *i = Kassan::Const(dst, bits);
                consts[dst.index()] = Some(bits);
                folded += 1;
            }
        }
    }
    folded
}
