//! Block order and liveness of TOSSAN.

use crate::tossan::{Block, Func, Inst, Opnd, Term, Val};

/// A set of small integers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Set {
    w: Vec<u64>,
}

impl Set {
    pub fn new(n: usize) -> Set {
        Set { w: vec![0; n.div_ceil(64)] }
    }
    pub fn insert(&mut self, i: u32) {
        self.w[i as usize / 64] |= 1 << (i % 64);
    }
    pub fn remove(&mut self, i: u32) {
        self.w[i as usize / 64] &= !(1 << (i % 64));
    }
    pub fn contains(&self, i: u32) -> bool {
        self.w[i as usize / 64] & (1 << (i % 64)) != 0
    }
    /// Returns whether `self` grew.
    pub fn union_with(&mut self, o: &Set) -> bool {
        let mut grew = false;
        for (a, b) in self.w.iter_mut().zip(&o.w) {
            let n = *a | *b;
            grew |= n != *a;
            *a = n;
        }
        grew
    }
    pub fn intersect_with(&mut self, o: &Set) {
        for (a, b) in self.w.iter_mut().zip(&o.w) {
            *a &= *b;
        }
    }
    pub fn fill(&mut self) {
        self.w.iter_mut().for_each(|w| *w = !0);
    }
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.w.iter().enumerate().flat_map(|(i, &w)| {
            let mut w = w;
            std::iter::from_fn(move || {
                if w == 0 {
                    return None;
                }
                let b = w.trailing_zeros();
                w &= w - 1;
                Some(i as u32 * 64 + b)
            })
        })
    }
}

/// The reachable blocks in reverse postorder: a block comes after its dominators.
pub fn rpo(f: &Func) -> Vec<Block> {
    let n = f.blocks.len();
    let mut seen = vec![false; n];
    let mut post = Vec::with_capacity(n);
    if n == 0 {
        return post;
    }
    let succs = |b: usize| -> Vec<usize> {
        match &f.blocks[b].term {
            Some(t) => t.edges().iter().map(|e| e.to.0 as usize).filter(|&s| s < n).collect(),
            None => Vec::new(),
        }
    };
    // (block, next successor to visit)
    let mut stack = vec![(0usize, 0usize)];
    seen[0] = true;
    while let Some(top) = stack.last_mut() {
        let (b, i) = *top;
        let ss = succs(b);
        // the second edge first, so that the first one (the taken branch's fallthrough) is laid
        // out right after its block
        if i < ss.len() {
            top.1 += 1;
            let s = ss[ss.len() - 1 - i];
            if !seen[s] {
                seen[s] = true;
                stack.push((s, 0));
            }
        } else {
            post.push(Block(b as u32));
            stack.pop();
        }
    }
    post.reverse();
    post
}

/// The values an instruction reads, with those its exit stores.
pub fn inst_uses(f: &Func, inst: &Inst, cb: &mut dyn FnMut(Val)) {
    inst.op.uses(&mut |o| {
        if let Opnd::Val(v) = o {
            cb(v)
        }
    });
    if let Some(e) = inst.op.exit() {
        f.exit_uses(e, cb);
    }
}

/// The values a terminator reads, with the edge arguments and those its exit stores.
pub fn term_uses(f: &Func, t: &Term, cb: &mut dyn FnMut(Val)) {
    t.uses(&mut |o| {
        if let Opnd::Val(v) = o {
            cb(v)
        }
    });
    if let Some(e) = t.exit() {
        f.exit_uses(e, cb);
    }
}

pub struct Liveness {
    /// Reverse postorder of the reachable blocks.
    pub order: Vec<Block>,
    /// Indexed by block number; a block's own parameters are not in its `live_in`.
    pub live_in: Vec<Set>,
    pub live_out: Vec<Set>,
}

impl Liveness {
    /// The function must have passed the structural checks of the verifier (every reachable
    /// block has a terminator, every value number is in range).
    pub fn new(f: &Func) -> Liveness {
        let order = rpo(f);
        let nv = f.vals.len();
        let nb = f.blocks.len();
        let mut l = Liveness { order, live_in: vec![Set::new(nv); nb], live_out: vec![Set::new(nv); nb] };
        loop {
            let mut changed = false;
            for &b in l.order.clone().iter().rev() {
                let bd = f.bd(b);
                let mut out = Set::new(nv);
                if let Some(t) = &bd.term {
                    for e in t.edges() {
                        out.union_with(&l.live_in[e.to.0 as usize]);
                    }
                }
                let mut live = out.clone();
                l.live_out[b.0 as usize] = out;
                l.walk_from(f, b, &mut live, &mut |_, _| {});
                for p in &bd.params {
                    live.remove(p.0);
                }
                changed |= l.live_in[b.0 as usize].union_with(&live);
            }
            if !changed {
                return l;
            }
        }
    }

    fn walk_from(&self, f: &Func, b: Block, live: &mut Set, visit: &mut dyn FnMut(usize, &Set)) {
        let bd = f.bd(b);
        if let Some(t) = &bd.term {
            term_uses(f, t, &mut |v| live.insert(v.0));
        }
        for (i, inst) in bd.insts.iter().enumerate().rev() {
            if let Some(d) = inst.dst {
                live.remove(d.0);
            }
            visit(i, live);
            inst_uses(f, inst, &mut |v| live.insert(v.0));
        }
    }

    /// Walks the instructions of `b` backwards.  `visit(i, live)` gets the values live after
    /// instruction `i`, without the one it defines.  Returns the values live before the first
    /// instruction (the used parameters among them).
    pub fn walk(&self, f: &Func, b: Block, visit: &mut dyn FnMut(usize, &Set)) -> Set {
        let mut live = self.live_out[b.0 as usize].clone();
        self.walk_from(f, b, &mut live, visit);
        live
    }
}
