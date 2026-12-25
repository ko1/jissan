//! The SSA verifier: structure, single definition, and definitions dominating uses.

use crate::{ArgList, Block, Cfg, Func, Inst, Term, Value};

pub fn verify<I: Inst>(f: &Func<I>) -> Result<(), Vec<String>> {
    let mut errs = Vec::new();
    let nblocks = f.blocks.len();
    if nblocks == 0 {
        return Err(vec!["no blocks".into()]);
    }
    let list_ok = |l: ArgList| (l.start as usize + l.len as usize) <= f.pool.len();

    // Structure: lists inside the pool, edges to existing non-entry blocks with the right arity.
    for (bi, b) in f.blocks.iter().enumerate() {
        if !b.lines.is_empty() && b.lines.len() != b.insts.len() + 1 {
            errs.push(format!("b{bi}: {} lines for {} instructions and the terminator", b.lines.len(), b.insts.len()));
        }
        let try_inst = match &b.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        };
        for (i, inst) in b.insts.iter().chain(try_inst).enumerate() {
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
            }
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }

    // Handler blocks are entered only by handler edges, which pass all parameters but the first
    // (the exception).  The normal successor of a `Try` has no other predecessor.
    let handler = f.handler_blocks();
    let mut npreds = vec![0usize; nblocks];
    for b in &f.blocks {
        for e in b.term.edges() {
            npreds[e.block.index()] += 1;
        }
    }
    for (bi, b) in f.blocks.iter().enumerate() {
        for e in b.term.edges() {
            let is_handler_edge = b.term.handler().is_some_and(|h| std::ptr::eq(h, e));
            let target = &f.blocks[e.block.index()];
            if handler[e.block.index()] != is_handler_edge {
                errs.push(format!("b{bi}: {} is entered both as a handler and as an ordinary block", e.block));
            } else if is_handler_edge && target.params.is_empty() {
                errs.push(format!("b{bi}: handler {} has no parameter for the exception", e.block));
            } else if e.args.len as usize + is_handler_edge as usize != target.params.len() {
                errs.push(format!(
                    "b{bi}: edge to {} passes {} values for {} parameters",
                    e.block,
                    e.args.len,
                    target.params.len() - is_handler_edge as usize
                ));
            }
        }
        if let Term::Try { to, .. } = &b.term && npreds[to[0].block.index()] != 1 {
            errs.push(format!("b{bi}: the normal successor {} of a try has other predecessors", to[0].block));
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
        // The value of a `Try` is defined on entry to its normal successor.
        if let Term::Try { inst, to } = &b.term && let Some(d) = inst.def() {
            define(d, to[0].block, 0, &mut errs);
        }
    }

    // Each use is dominated by its definition (reachable blocks only).
    let cfg = Cfg::new(f);
    for &blk in &cfg.rpo {
        let b = &f.blocks[blk.index()];
        // (the place as a text only for an error)
        let what = |pos: usize| if pos > b.insts.len() { "terminator".to_string() } else { format!("inst {}", pos - 1) };
        let check = |v: Value, pos: usize, errs: &mut Vec<String>| {
            match def_at.get(v.index()).copied().flatten() {
                None => errs.push(format!("{blk}: {} uses undefined {v}", what(pos))),
                Some((db, dpos)) => {
                    let ok = if db == blk { dpos < pos } else { cfg.reachable(db) && cfg.dominates(db, blk) };
                    if !ok {
                        errs.push(format!("{blk}: {} uses {v}, whose definition in {db} does not dominate it", what(pos)));
                    }
                }
            }
        };
        for (i, inst) in b.insts.iter().enumerate() {
            f.inst_uses(inst, &mut |v| check(v, i + 1, &mut errs));
        }
        f.term_uses(&b.term, &mut |v| check(v, b.insts.len() + 1, &mut errs));
    }

    if errs.is_empty() { Ok(()) } else { Err(errs) }
}
