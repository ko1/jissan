//! The SSA verifier: structure, single definition, and definitions dominating uses.

use crate::{ArgList, Block, Cfg, Func, Inst, Value};

pub fn verify<I: Inst>(f: &Func<I>) -> Result<(), Vec<String>> {
    let mut errs = Vec::new();
    let nblocks = f.blocks.len();
    if nblocks == 0 {
        return Err(vec!["no blocks".into()]);
    }
    let list_ok = |l: ArgList| (l.start as usize + l.len as usize) <= f.pool.len();

    // Structure: lists inside the pool, edges to existing non-entry blocks with the right arity.
    for (bi, b) in f.blocks.iter().enumerate() {
        for (i, inst) in b.insts.iter().enumerate() {
            if inst.arg_list().is_some_and(|l| !list_ok(l)) {
                errs.push(format!("b{bi}: inst {i}: argument list outside the pool"));
            }
        }
        for e in b.term.edges() {
            if e.block.index() >= nblocks {
                errs.push(format!("b{bi}: edge to missing {}", e.block));
            } else if e.block.index() == 0 {
                errs.push(format!("b{bi}: edge to the entry block"));
            } else if !list_ok(e.args) {
                errs.push(format!("b{bi}: edge arguments outside the pool"));
            } else if e.args.len as usize != f.blocks[e.block.index()].params.len() {
                errs.push(format!(
                    "b{bi}: edge to {} passes {} values for {} parameters",
                    e.block,
                    e.args.len,
                    f.blocks[e.block.index()].params.len()
                ));
            }
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }

    // Each value is defined once.  Position 0 is a block parameter, i + 1 is instruction i.
    let mut def_at: Vec<Option<(Block, usize)>> = vec![None; f.num_values as usize];
    let mut define = |v: Value, b: Block, pos: usize, errs: &mut Vec<String>| {
        match def_at.get_mut(v.index()) {
            None => errs.push(format!("{b}: {v} is out of range (num_values = {})", f.num_values)),
            Some(Some(_)) => errs.push(format!("{b}: {v} is defined more than once")),
            Some(slot) => *slot = Some((b, pos)),
        }
    };
    for (bi, b) in f.blocks.iter().enumerate() {
        let blk = Block(bi as u32);
        for &p in &b.params {
            define(p, blk, 0, &mut errs);
        }
        for (i, inst) in b.insts.iter().enumerate() {
            if let Some(d) = inst.def() {
                define(d, blk, i + 1, &mut errs);
            }
        }
    }

    // Each use is dominated by its definition (reachable blocks only).
    let cfg = Cfg::new(f);
    for &blk in &cfg.rpo {
        let b = &f.blocks[blk.index()];
        let check = |v: Value, pos: usize, what: &str, errs: &mut Vec<String>| {
            match def_at.get(v.index()).copied().flatten() {
                None => errs.push(format!("{blk}: {what} uses undefined {v}")),
                Some((db, dpos)) => {
                    let ok = if db == blk { dpos < pos } else { cfg.reachable(db) && cfg.dominates(db, blk) };
                    if !ok {
                        errs.push(format!("{blk}: {what} uses {v}, whose definition in {db} does not dominate it"));
                    }
                }
            }
        };
        for (i, inst) in b.insts.iter().enumerate() {
            f.inst_uses(inst, &mut |v| check(v, i + 1, &format!("inst {i}"), &mut errs));
        }
        f.term_uses(&b.term, &mut |v| check(v, b.insts.len() + 1, "terminator", &mut errs));
    }

    if errs.is_empty() { Ok(()) } else { Err(errs) }
}
