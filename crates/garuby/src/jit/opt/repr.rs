//! Which values the lowering keeps as doubles (docs/jit-opt.md 4.4, 8): a `FloatArith`'s
//! result that nothing reads as a word.  Float ops read its double; a snapshot's place for
//! it becomes `Place::Double`, and the exit makes the Float.  Its op does not leave: the
//! double need not have a flonum, since no word is made of it in machine code.

use crate::jit::kassan::{Kassan, Kfunc, Place, Repr};

/// Returns how many values became doubles.
pub fn run(k: &mut Kfunc) -> u32 {
    let mut double = vec![false; k.f.num_values as usize];
    let mut any = false;
    for i in k.f.blocks.iter().flat_map(|b| &b.insts) {
        if let Kassan::FloatArith { dst, .. } = i {
            double[dst.index()] = true;
            any = true;
        }
    }
    if !any {
        return 0;
    }
    for b in &k.f.blocks {
        for i in &b.insts {
            // (a float op's other operand is its snapshot)
            if !matches!(i, Kassan::Snapshot { .. } | Kassan::FloatArith { .. } | Kassan::FloatCmp { .. }) {
                k.f.inst_uses(i, &mut |v| double[v.index()] = false);
            }
        }
        k.f.term_uses(&b.term, &mut |v| double[v.index()] = false);
    }
    for i in k.f.blocks.iter().flat_map(|b| &b.insts) {
        if let Kassan::Snapshot { id, vals, .. } = i {
            let vals = vals.get(&k.f.pool);
            for e in &mut k.snaps[*id as usize].entries {
                if let Place::Val(n) = e.place && double[vals[n as usize].index()] {
                    e.place = Place::Double(n);
                }
            }
        }
    }
    let mut n = 0;
    for (r, d) in k.repr.iter_mut().zip(&double) {
        if *d {
            *r = Repr::Double;
            n += 1;
        }
    }
    n
}
