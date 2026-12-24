//! Which values are Fixnums or flonums at each point, and the guards that proves
//! (docs/jit-opt.md 4.1).
//!
//! A fact "v is a Fixnum" is made by a constant or a typed op's result (true wherever v is
//! read), by a guard (true after it), and for a block's parameter by its arguments: it holds
//! if every edge into the block passes a value that has it at the end of its block.  The facts
//! at the start of a block are those that hold at the end of every predecessor.  Solved from
//! "everything holds" downwards over the reachable blocks, so a loop's parameter that is
//! entered with a Fixnum and stepped by `fixnum_add` is one.
//!
//! A `num_to_float` of a value known to be one of the two becomes the conversion of that one
//! (`int_to_float`, or the Float itself).

use super::retain;
use crate::jit::kassan::{Kassan, Kfunc, Num, Unary};
use bassan::{Cfg, Edge, Inst, Value};

const NONE: u32 = u32::MAX;

struct Facts {
    /// By value: its number among the values facts are kept for (guarded values and block
    /// parameters), or `NONE`.
    idx: Vec<u32>,
    /// By value: the classes (bit `Num as u8`) it is of wherever it is read.
    base: Vec<u8>,
    words: usize,
}

type Set = Vec<u64>;

impl Facts {
    fn has(&self, s: &Set, v: Value, n: Num) -> bool {
        let i = self.idx[v.index()];
        self.base[v.index()] >> n as u8 & 1 == 1 || i != NONE && s[(2 * i as usize + n as usize) / 64] >> ((2 * i as usize + n as usize) % 64) & 1 == 1
    }
    fn put(&self, s: &mut Set, v: Value, n: Num, on: bool) {
        let i = self.idx[v.index()];
        if i != NONE {
            let bit = 2 * i as usize + n as usize;
            if on {
                s[bit / 64] |= 1 << (bit % 64);
            } else {
                s[bit / 64] &= !(1 << (bit % 64));
            }
        }
    }
    /// A value is defined: what was known of its last one is not known of this one.
    fn forget(&self, s: &mut Set, v: Value) {
        self.put(s, v, Num::Fix, false);
        self.put(s, v, Num::Flo, false);
    }
    fn inst(&self, s: &mut Set, inst: &Kassan) {
        if let Some(d) = inst.def() {
            self.forget(s, d);
        }
        match *inst {
            Kassan::GuardFixnum { v, .. } => self.put(s, v, Num::Fix, true),
            Kassan::GuardFlonum { v, .. } => self.put(s, v, Num::Flo, true),
            _ => {}
        }
    }
    /// What holds at the start of `e.block` when it is entered by `e` with `s` at the end of
    /// the edge's block: its parameters are the edge's arguments (the first parameter of a
    /// handler has none: nothing is known of it).
    fn along(&self, s: &Set, e: &Edge, k: &Kfunc) -> Set {
        let params = &k.f.blocks[e.block.index()].params;
        let args = e.args.get(&k.f.pool);
        let mut t = s.clone();
        let Some(fixed) = params.len().checked_sub(args.len()) else {
            return vec![0; self.words];
        };
        let of: Vec<[bool; 2]> = args.iter().map(|&a| [self.has(s, a, Num::Fix), self.has(s, a, Num::Flo)]).collect();
        params.iter().for_each(|&p| self.forget(&mut t, p));
        for (&p, f) in params[fixed..].iter().zip(of) {
            self.put(&mut t, p, Num::Fix, f[0]);
            self.put(&mut t, p, Num::Flo, f[1]);
        }
        t
    }
}

/// Removes the `guard_fixnum` / `guard_flonum` of values known to pass (returns how many),
/// and narrows the `num_to_float`s.
pub fn run(k: &mut Kfunc, cfg: &Cfg) -> u32 {
    let nv = k.f.num_values as usize;
    let nb = k.f.blocks.len();
    let mut fx = Facts { idx: vec![NONE; nv], base: vec![0; nv], words: 0 };
    let mut n = 0u32;
    let mut track = |fx: &mut Facts, v: Value| {
        if fx.idx[v.index()] == NONE {
            fx.idx[v.index()] = n;
            n += 1;
        }
    };
    let mut guards = 0;
    for b in &k.f.blocks {
        b.params.iter().for_each(|&p| track(&mut fx, p));
        for inst in &b.insts {
            match *inst {
                Kassan::Const(d, bits) => fx.base[d.index()] = (Num::Fix.is(bits) as u8) << Num::Fix as u8 | (Num::Flo.is(bits) as u8) << Num::Flo as u8,
                Kassan::FixnumArith { dst, .. } | Kassan::FloatToInt { dst, .. } | Kassan::IterNext { dst, .. } => fx.base[dst.index()] = 1 << Num::Fix as u8,
                Kassan::FloatArith { dst, .. } | Kassan::IntToFloat { dst, .. } | Kassan::FloatUn { dst, .. } => fx.base[dst.index()] = 1 << Num::Flo as u8,
                Kassan::NumToFloat { dst, v, .. } => {
                    fx.base[dst.index()] = 1 << Num::Flo as u8;
                    track(&mut fx, v);
                    guards += 1;
                }
                Kassan::GuardFixnum { v, .. } | Kassan::GuardFlonum { v, .. } => {
                    track(&mut fx, v);
                    guards += 1;
                }
                _ => {}
            }
        }
    }
    if guards == 0 {
        return 0;
    }
    fx.words = (2 * n as usize).div_ceil(64);
    // None: not reached yet, everything holds.
    let mut ins: Vec<Option<Set>> = vec![None; nb];
    let mut outs: Vec<Option<Set>> = vec![None; nb];
    loop {
        let mut changed = false;
        for &blk in &cfg.rpo {
            let bi = blk.index();
            let mut at: Option<Set> = (bi == 0).then(|| vec![0; fx.words]);
            if bi != 0 {
                let mut preds: Vec<usize> = cfg.preds[bi].iter().map(|p| p.index()).collect();
                preds.sort_unstable();
                preds.dedup();
                for p in preds {
                    let Some(o) = &outs[p] else { continue };
                    for e in k.f.blocks[p].term.edges().iter().filter(|e| e.block == blk) {
                        let t = fx.along(o, e, k);
                        match &mut at {
                            Some(a) => a.iter_mut().zip(&t).for_each(|(x, y)| *x &= *y),
                            None => at = Some(t),
                        }
                    }
                }
            }
            let Some(at) = at else { continue };
            let mut s = at.clone();
            let bd = &k.f.blocks[bi];
            bd.insts.iter().for_each(|i| fx.inst(&mut s, i));
            if let Some(d) = bassan::Func::term_def(&bd.term) {
                fx.forget(&mut s, d);
            }
            ins[bi] = Some(at);
            if outs[bi].as_ref() != Some(&s) {
                outs[bi] = Some(s);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut removed = 0;
    for bi in 0..nb {
        let Some(mut s) = ins[bi].clone() else { continue };
        let keep: Vec<bool> = k.f.blocks[bi]
            .insts
            .iter()
            .map(|inst| {
                let known = match *inst {
                    Kassan::GuardFixnum { v, .. } => fx.has(&s, v, Num::Fix),
                    Kassan::GuardFlonum { v, .. } => fx.has(&s, v, Num::Flo),
                    _ => false,
                };
                fx.inst(&mut s, inst);
                !known
            })
            .collect();
        let mut s = ins[bi].clone().unwrap();
        for inst in &mut k.f.blocks[bi].insts {
            if let Kassan::NumToFloat { dst, v, state } = *inst {
                if fx.has(&s, v, Num::Fix) {
                    *inst = Kassan::IntToFloat { dst, v, state };
                } else if fx.has(&s, v, Num::Flo) {
                    *inst = Kassan::FloatUn { op: Unary::Same, dst, a: v, state };
                }
            }
            fx.inst(&mut s, inst);
        }
        removed += retain(&mut k.f.blocks[bi], &keep);
    }
    removed
}
