//! Values nothing reads (docs/jit-opt.md 4.3): constants, the results of typed ops, and
//! snapshots no guard names.  A snapshot's list is a use: a value only an exit reads stays.
//! A typed op that is removed takes its way out with it (the interpreter would compute a
//! value nobody reads); its guards stay.  A Fixnum division or remainder stays: a zero
//! divisor raises (and so may a negative width of `>>`).  So do `float_sqrt`, `float_to_int` and `num_to_float`: where they
//! leave, the builtin may raise (a negative number, NaN, what is no number).

use super::retain;
use crate::jit::kassan::{Arith, Kassan, Kfunc, Unary};
use bassan::Inst;

/// Returns how many instructions were removed.
pub fn run(k: &mut Kfunc) -> u32 {
    let mut removed = 0;
    loop {
        let mut uses = vec![0u32; k.f.num_values as usize];
        k.f.clears.iter().for_each(|v| uses[v.index()] += 1);
        for b in &k.f.blocks {
            b.insts.iter().for_each(|i| k.f.inst_uses(i, &mut |v| uses[v.index()] += 1));
            k.f.term_uses(&b.term, &mut |v| uses[v.index()] += 1);
        }
        let mut n = 0;
        for b in &mut k.f.blocks {
            let pure = |i: &Kassan| match i {
                Kassan::FixnumArith { op, .. } => !matches!(op, Arith::Div | Arith::Mod | Arith::Shr),
                // (`Float#%` raises too; today no typed op is one)
                Kassan::FloatArith { op, .. } => !matches!(op, Arith::Mod),
                Kassan::FloatUn { op, .. } => !matches!(op, Unary::Sqrt),
                Kassan::Const(..) | Kassan::LoadConst { .. } | Kassan::Snapshot { .. } | Kassan::FixnumCmp { .. } | Kassan::FloatCmp { .. } | Kassan::IntToFloat { .. } => true,
                Kassan::IterElem { .. } | Kassan::IterNext { .. } => true,
                _ => false,
            };
            let keep: Vec<bool> = b.insts.iter().map(|i| !(pure(i) && i.def().is_some_and(|d| uses[d.index()] == 0))).collect();
            n += retain(b, &keep);
        }
        if n == 0 {
            return removed;
        }
        removed += n;
    }
}
