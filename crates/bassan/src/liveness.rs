//! SSA liveness: which values are needed after a given point.

use crate::{BitSet, Cfg, Func, Inst, Term};

pub struct Liveness {
    /// Values live on entry to each block, not counting what the edge into it defines: its
    /// parameters and, after a `Try`, that instruction's value.
    pub live_in: Vec<BitSet>,
    /// Values live after each block's terminator has read its operands and edge arguments.
    pub live_out: Vec<BitSet>,
}

impl Liveness {
    pub fn new<I: Inst>(f: &Func<I>, cfg: &Cfg) -> Self {
        let nv = f.num_values as usize;
        let n = f.blocks.len();
        // gen: read before any definition in the block; kill: defined in the block.
        let mut gens = Vec::with_capacity(n);
        let mut kills = Vec::with_capacity(n);
        // The value of a `Try` is defined on entry to its normal successor, like a parameter.
        let mut edge_defs: Vec<Option<crate::Value>> = vec![None; n];
        for b in &f.blocks {
            if let Term::Try { inst, to } = &b.term {
                edge_defs[to[0].block.index()] = inst.def();
            }
        }
        for (bi, b) in f.blocks.iter().enumerate() {
            let mut g = BitSet::new(nv);
            let mut k = BitSet::new(nv);
            f.term_uses(&b.term, &mut |v| g.insert(v.index()));
            for inst in b.insts.iter().rev() {
                if let Some(d) = inst.def() {
                    g.remove(d.index());
                    k.insert(d.index());
                }
                f.inst_uses(inst, &mut |v| g.insert(v.index()));
            }
            for &p in b.params.iter().chain(&edge_defs[bi]) {
                g.remove(p.index());
                k.insert(p.index());
            }
            gens.push(g);
            kills.push(k);
        }

        let mut live_in: Vec<BitSet> = gens.clone();
        let mut live_out = vec![BitSet::new(nv); n];
        let mut changed = true;
        while changed {
            changed = false;
            for &blk in cfg.rpo.iter().rev() {
                let bi = blk.index();
                let mut out = std::mem::replace(&mut live_out[bi], BitSet::new(0));
                for e in f.blocks[bi].term.edges() {
                    out.union_with(&live_in[e.block.index()]);
                }
                let mut inn = out.clone();
                inn.subtract(&kills[bi]);
                live_out[bi] = out;
                changed |= live_in[bi].union_with(&inn);
            }
        }
        Liveness { live_in, live_out }
    }

    /// The values a collector must treat as roots while instruction `idx` of `block` runs: those
    /// live after it (without its own result) and its own operands.
    pub fn live_across<I: Inst>(&self, f: &Func<I>, block: usize, idx: usize) -> BitSet {
        let b = &f.blocks[block];
        let mut live = self.live_out[block].clone();
        f.term_uses(&b.term, &mut |v| live.insert(v.index()));
        for inst in b.insts[idx + 1..].iter().rev() {
            if let Some(d) = inst.def() {
                live.remove(d.index());
            }
            f.inst_uses(inst, &mut |v| live.insert(v.index()));
        }
        if let Some(d) = b.insts[idx].def() {
            live.remove(d.index());
        }
        f.inst_uses(&b.insts[idx], &mut |v| live.insert(v.index()));
        live
    }

    /// The same while the instruction of `block`'s `Try` terminator runs.
    pub fn live_across_term<I: Inst>(&self, f: &Func<I>, block: usize) -> BitSet {
        let mut live = self.live_out[block].clone();
        f.term_uses(&f.blocks[block].term, &mut |v| live.insert(v.index()));
        live
    }
}
