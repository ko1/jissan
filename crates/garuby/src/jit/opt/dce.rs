//! Values nothing reads (docs/jit-opt.md 4.3): constants, the results of typed ops, and
//! snapshots no guard names.  A snapshot's list is a use: a value only an exit reads stays.
//! A typed op that is removed takes its way out with it (the interpreter would compute a
//! value nobody reads); its guards stay.

use super::retain;
use crate::jit::kassan::{Kassan, Kfunc};
use bassan::Inst;

/// Returns how many instructions were removed.
pub fn run(k: &mut Kfunc) -> u32 {
    let mut removed = 0;
    loop {
        let mut uses = vec![0u32; k.f.num_values as usize];
        for b in &k.f.blocks {
            b.insts.iter().for_each(|i| k.f.inst_uses(i, &mut |v| uses[v.index()] += 1));
            k.f.term_uses(&b.term, &mut |v| uses[v.index()] += 1);
        }
        let mut n = 0;
        for b in &mut k.f.blocks {
            let keep: Vec<bool> = b.insts.iter().map(|i| !(matches!(i, Kassan::Const(..) | Kassan::Snapshot { .. } | Kassan::FixnumArith { .. } | Kassan::FixnumCmp { .. } | Kassan::FloatArith { .. } | Kassan::FloatCmp { .. }) && i.def().is_some_and(|d| uses[d.index()] == 0))).collect();
            n += retain(b, &keep);
        }
        if n == 0 {
            return removed;
        }
        removed += n;
    }
}
