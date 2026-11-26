//! Predecessors, reverse postorder and the dominator tree.

use crate::{Block, Func};

pub struct Cfg {
    pub preds: Vec<Vec<Block>>,
    /// Reachable blocks in reverse postorder; `rpo[0]` is the entry.
    pub rpo: Vec<Block>,
    /// Immediate dominator; the entry's is itself, an unreachable block's is `None`.
    idom: Vec<Option<Block>>,
}

impl Cfg {
    /// Edge targets must be in range (the verifier checks that first).
    pub fn new<I>(f: &Func<I>) -> Self {
        let n = f.blocks.len();
        let mut preds = vec![Vec::new(); n];
        for (i, b) in f.blocks.iter().enumerate() {
            for e in b.term.edges() {
                preds[e.block.index()].push(Block(i as u32));
            }
        }

        let mut post = Vec::with_capacity(n);
        let mut seen = vec![false; n];
        let mut stack = vec![(Block(0), 0usize)];
        seen[0] = true;
        while let Some(top) = stack.last_mut() {
            let (b, k) = *top;
            let edges = f.blocks[b.index()].term.edges();
            if k < edges.len() {
                top.1 += 1;
                let s = edges[k].block;
                if !seen[s.index()] {
                    seen[s.index()] = true;
                    stack.push((s, 0));
                }
            } else {
                post.push(b);
                stack.pop();
            }
        }
        let rpo: Vec<Block> = post.into_iter().rev().collect();

        // Cooper, Harvey, Kennedy: "A Simple, Fast Dominance Algorithm".
        let mut num = vec![usize::MAX; n];
        for (i, b) in rpo.iter().enumerate() {
            num[b.index()] = i;
        }
        let mut idom: Vec<Option<Block>> = vec![None; n];
        idom[0] = Some(Block(0));
        let mut changed = true;
        while changed {
            changed = false;
            for &b in &rpo[1..] {
                let mut new: Option<Block> = None;
                for &p in &preds[b.index()] {
                    if idom[p.index()].is_none() {
                        continue;
                    }
                    new = Some(match new {
                        None => p,
                        Some(mut a) => {
                            let mut c = p;
                            while a != c {
                                while num[a.index()] > num[c.index()] {
                                    a = idom[a.index()].unwrap();
                                }
                                while num[c.index()] > num[a.index()] {
                                    c = idom[c.index()].unwrap();
                                }
                            }
                            a
                        }
                    });
                }
                if idom[b.index()] != new {
                    idom[b.index()] = new;
                    changed = true;
                }
            }
        }
        Cfg { preds, rpo, idom }
    }

    pub fn reachable(&self, b: Block) -> bool { self.idom[b.index()].is_some() }

    pub fn idom(&self, b: Block) -> Option<Block> { self.idom[b.index()] }

    /// Does `a` dominate `b`?  (A block dominates itself.)  Both must be reachable.
    pub fn dominates(&self, a: Block, mut b: Block) -> bool {
        loop {
            if a == b {
                return true;
            }
            let up = self.idom[b.index()].expect("unreachable block");
            if up == b {
                return false;
            }
            b = up;
        }
    }
}
