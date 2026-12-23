//! Which values the lowering keeps as doubles (docs/jit-opt.md 4.4, 9): the most that
//! `kassan::Doubles` allows together.  A snapshot's place for one becomes `Place::Double`,
//! and the exit makes the Float.

use crate::jit::kassan::{Doubles, Kassan, Kfunc, Place, Repr};
use bassan::{Term, Value};

/// Returns how many values became doubles.
pub fn run(k: &mut Kfunc) -> u32 {
    if !k.f.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(i, Kassan::FloatArith { .. } | Kassan::IntToFloat { .. } | Kassan::NumToFloat { .. } | Kassan::FloatUn { .. }))) {
        return 0;
    }
    let rules = Doubles::new(k);
    let mut double = rules.candidates();
    // (each round takes values out, so it ends)
    loop {
        let mut bad: Vec<usize> = rules.faults(k, &double).into_iter().map(|(v, _)| v).collect();
        if bad.is_empty() {
            // A parameter that no double comes into gains nothing: its arguments have words.
            let mut fed = vec![false; double.len()];
            for b in &k.f.blocks {
                for e in b.term.edges() {
                    let (params, args) = (&k.f.blocks[e.block.index()].params, e.args.get(&k.f.pool));
                    let fixed = params.len().saturating_sub(args.len());
                    params[fixed..].iter().zip(args).filter(|(_, a)| double[a.index()]).for_each(|(p, _)| fed[p.index()] = true);
                }
            }
            bad = k.f.blocks.iter().skip(1).flat_map(|b| &b.params).map(|p| p.index()).filter(|p| double[*p] && !fed[*p]).collect();
            // A result whose word the interpreter reads has it from its op (which leaves
            // if there is no flonum): made later, it would be by a call, and a call costs
            // every value that is live across where it stands (jissan cuts their ranges).
            // A parameter's word is made late: what goes round a loop pays once, after it.
            let mut word = |v: Value| {
                if double[v.index()] && rules.result(v.index()) {
                    bad.push(v.index());
                }
            };
            for b in &k.f.blocks {
                b.insts.iter().filter(|i| matches!(i, Kassan::Interp { .. } | Kassan::Call { .. } | Kassan::Attr { .. } | Kassan::FloatOrInterp { .. })).for_each(|i| k.f.inst_uses(i, &mut word));
                match &b.term {
                    Term::Return(v) => word(*v),
                    Term::Try { inst, .. } => k.f.inst_uses(inst, &mut word),
                    _ => {}
                }
            }
            if bad.is_empty() {
                break;
            }
        }
        bad.iter().for_each(|v| double[*v] = false);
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
