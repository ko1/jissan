//! Passes over KASSAN (docs/jit-opt.md): run between the builder and the lowering, unless
//! `GARUBY_JIT_OPT=0`.  A pass keeps the rules of docs/jit-opt.md 2; `kassan::verify` runs
//! again after them.

use super::kassan::{Kassan, Kfunc};
use bassan::{BlockData, Cfg};
use std::fmt;

mod dce;
mod fold;
mod redef;
mod repr;
mod shapes;
mod types;

/// What the passes did to a function.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stats {
    /// `guard_fixnum` / `guard_flonum` removed.
    pub type_guards: u32,
    /// `guard_not_redefined` removed.
    pub redef_guards: u32,
    /// Typed ops that became constants.
    pub folded: u32,
    /// Values and snapshots nothing reads, removed.
    pub dead: u32,
    /// Float results kept as doubles, with no word.
    pub doubles: u32,
    /// Shape tests of an object that was tested before, removed; `guard_shape`s made for that.
    pub shapes: u32,
    pub shapes_again: u32,
}

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "types -{}, redef -{}, folded {}, dead -{}, doubles {}, shapes -{} +{}", self.type_guards, self.redef_guards, self.folded, self.dead, self.doubles, self.shapes, self.shapes_again) }
}

/// `patchable`: the body's redefinition guards will be patch points (`redef`).
pub fn run(k: &mut Kfunc, patchable: bool) -> Stats {
    let folded = fold::run(k);
    let (shapes, shapes_again) = shapes::run(k);
    // (removing instructions leaves the blocks and their edges as they are)
    let guards = k.f.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(i, Kassan::GuardFixnum { .. } | Kassan::GuardFlonum { .. } | Kassan::GuardNotRedefined { .. } | Kassan::GuardMethod { .. } | Kassan::GuardRoom { .. } | Kassan::NumToFloat { .. })));
    let (type_guards, redef_guards) = if guards {
        let cfg = Cfg::new(&k.f);
        (types::run(k, &cfg), redef::run(k, &cfg, patchable))
    } else {
        (0, 0)
    };
    let dead = dce::run(k);
    let doubles = repr::run(k);
    Stats { type_guards, redef_guards, folded, dead, doubles, shapes, shapes_again }
}

/// Keeps the instructions of `b` marked in `keep` (and their lines).  Returns how many went.
fn retain(b: &mut BlockData<Kassan>, keep: &[bool]) -> u32 {
    let gone = keep.iter().filter(|k| !**k).count() as u32;
    if gone > 0 {
        if !b.lines.is_empty() {
            let mut it = keep.iter().chain(std::iter::once(&true));
            b.lines.retain(|_| *it.next().unwrap());
        }
        let mut it = keep.iter();
        b.insts.retain(|_| *it.next().unwrap());
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::insn::BinaryOp;
    use crate::jit::kassan::{Arith, Cmp, Entry, Num, Place, Repr, Snap, verify};
    use bassan::{ArgList, Block, Edge, Func, Term, Value};

    const FLO: u64 = 0x8000_0000_0000_0002; // 0.0

    /// A function under construction: value `n` has register `n`.
    #[derive(Default)]
    struct T {
        blocks: Vec<BlockData<Kassan>>,
        pool: Vec<Value>,
        snaps: Vec<Snap>,
        deps: Vec<(u32, u32)>,
    }

    fn v(n: u32) -> Value { Value(n) }

    impl T {
        fn list(&mut self, vals: &[u32]) -> ArgList {
            let start = self.pool.len() as u32;
            self.pool.extend(vals.iter().map(|&n| Value(n)));
            ArgList { start, len: vals.len() as u32 }
        }
        /// `dst = snapshot [vals]`, each value in its own register.
        fn snap(&mut self, dst: u32, vals: &[u32]) -> Kassan {
            let entries = vals.iter().enumerate().map(|(i, &n)| Entry { frame: 0, slot: n, place: Place::Val(i as u32) }).collect();
            self.snaps.push(Snap { pc: 1, frames: Vec::new(), entries });
            Kassan::Snapshot { dst: v(dst), id: self.snaps.len() as u32 - 1, vals: self.list(vals) }
        }
        fn interp(&mut self, dst: u32, uses: &[u32]) -> Kassan { Kassan::Interp { dst: Some(v(dst)), inst: 0, uses: self.list(uses) } }
        fn edge(&mut self, b: u32, args: &[u32]) -> Edge { Edge { block: Block(b), args: self.list(args) } }
        fn block(&mut self, params: &[u32], insts: Vec<Kassan>, term: Term<Kassan>) {
            self.blocks.push(BlockData { params: params.iter().map(|&n| Value(n)).collect(), insts, term, lines: Vec::new() });
        }
        fn done(self, nv: u32) -> Kfunc {
            let f = Func { name: "t".to_string(), blocks: self.blocks, pool: self.pool, num_values: nv, assigns: Vec::new(), clears: Vec::new() };
            let k = Kfunc { f, snaps: self.snaps, reg: (0..nv).collect(), repr: vec![Repr::Word; nv as usize], nregs: nv, frame: nv, window: nv + 1, depth: 0, after: Vec::new(), outer: Vec::new(), clones: Vec::new(), calls: Vec::new(), attr_sites: Vec::new(), self_class: None, self_heap: false, attrs: Default::default(), builtins: Default::default(), leaves: Default::default(), deps: self.deps, yield_to: None, yields: Default::default(), sym_sends: Default::default(), plain: Vec::new() };
            assert_eq!(verify(&k), Ok(()), "{k}");
            k
        }
    }

    fn gfix(n: u32, s: u32) -> Kassan { Kassan::GuardFixnum { v: v(n), state: v(s) } }
    fn gflo(n: u32, s: u32) -> Kassan { Kassan::GuardFlonum { v: v(n), state: v(s) } }
    fn redef(op: BinaryOp, s: u32) -> Kassan { Kassan::GuardNotRedefined { op, class: Num::Fix, state: v(s) } }
    fn add(dst: u32, a: u32, b: u32, s: u32) -> Kassan { Kassan::FixnumArith { op: Arith::Add, dst: v(dst), a: v(a), b: v(b), state: v(s) } }

    /// The function after the passes, verified.
    fn opt(mut k: Kfunc, patchable: bool) -> (String, Stats) {
        let s = run(&mut k, patchable);
        assert_eq!(verify(&k), Ok(()), "{k}");
        (k.to_string(), s)
    }

    /// `i = <first>; loop { guard i; x = interp; i = <next> }`: v2 is the loop's parameter,
    /// v4 the interpreter's result, v7 = v2 + 1.
    fn counter(first: u32, next: u32) -> Kfunc {
        let mut t = T::default();
        let e = t.edge(1, &[first]);
        t.block(&[0], vec![Kassan::Const(v(1), 1)], Term::Jump(e));
        let (s1, s2) = (t.snap(3, &[0, 2]), t.snap(6, &[0, 2, 4]));
        let i = t.interp(4, &[2]);
        let (back, out) = (t.edge(1, &[next]), t.edge(2, &[]));
        t.block(&[2], vec![s1, gfix(2, 3), i, Kassan::Const(v(5), 3), s2, add(7, 2, 5, 6)], Term::Branch { cond: v(4), to: [back, out] });
        t.block(&[], vec![], Term::Return(v(0)));
        t.done(8)
    }

    #[test]
    fn a_loop_counter_is_a_fixnum() {
        // entered with a constant, stepped by fixnum_add: the guard and its snapshot go
        let (s, st) = opt(counter(1, 7), true);
        assert!(!s.contains("guard_fixnum") && !s.contains("v3 = snapshot") && s.contains("v7 = fixnum_add v2, v5 @v6"), "{s}");
        assert_eq!(st, Stats { type_guards: 1, redef_guards: 0, folded: 0, dead: 1, doubles: 0, ..Stats::default() });
        // the back edge passes the interpreter's result: not known
        let (s, st) = opt(counter(1, 4), true);
        assert!(s.contains("guard_fixnum v2 @v3"), "{s}");
        assert_eq!(st.type_guards, 0);
        // entered with the function's parameter: not known
        let (s, _) = opt(counter(0, 7), true);
        assert!(s.contains("guard_fixnum v2 @v3"), "{s}");
    }

    #[test]
    fn a_guard_before_the_back_edge_types_the_parameter() {
        // b1(v2): guard_flonum v2; v4 = interp; guard_flonum v4; jump b1(v4), entered with 0.0
        let build = |first: u32| {
            let mut t = T::default();
            let e = t.edge(1, &[first]);
            t.block(&[0], vec![Kassan::Const(v(1), FLO)], Term::Jump(e));
            let (s1, s2) = (t.snap(3, &[0, 2]), t.snap(5, &[0, 4]));
            let i = t.interp(4, &[2]);
            let (back, out) = (t.edge(1, &[4]), t.edge(2, &[]));
            t.block(&[2], vec![s1, gflo(2, 3), i, s2, gflo(4, 5)], Term::Branch { cond: v(4), to: [back, out] });
            t.block(&[], vec![], Term::Return(v(0)));
            t.done(6)
        };
        let (s, st) = opt(build(1), true);
        assert!(!s.contains("guard_flonum v2") && s.contains("guard_flonum v4 @v5"), "{s}");
        assert_eq!(st.type_guards, 1);
        let (s, _) = opt(build(0), true);
        assert!(s.contains("guard_flonum v2 @v3") && s.contains("guard_flonum v4 @v5"), "{s}");
    }

    #[test]
    fn guards_on_every_way_in() {
        // b0: branch v0 ? b1 : b2; each guards v1 (or only b1 does); b3 guards it again
        let build = |both: bool| {
            let mut t = T::default();
            let (a, b) = (t.edge(1, &[]), t.edge(2, &[]));
            t.block(&[0, 1], vec![], Term::Branch { cond: v(0), to: [a, b] });
            let (s1, e1) = (t.snap(2, &[0, 1]), t.edge(3, &[]));
            t.block(&[], vec![s1, gfix(1, 2)], Term::Jump(e1));
            let (s2, e2) = (t.snap(3, &[0, 1]), t.edge(3, &[]));
            t.block(&[], if both { vec![s2, gfix(1, 3)] } else { vec![s2] }, Term::Jump(e2));
            let s3 = t.snap(4, &[0, 1]);
            // a flonum guard of the same value is another fact
            t.block(&[], vec![s3, gfix(1, 4), gflo(0, 4)], Term::Return(v(1)));
            t.done(5)
        };
        let (s, st) = opt(build(true), true);
        assert!(!s.contains("guard_fixnum v1 @v4") && s.contains("guard_flonum v0 @v4") && s.contains("guard_fixnum v1 @v2") && s.contains("guard_fixnum v1 @v3"), "{s}");
        assert_eq!((st.type_guards, st.dead), (1, 0));
        let (s, st) = opt(build(false), true);
        assert!(s.contains("guard_fixnum v1 @v4"), "{s}");
        assert_eq!((st.type_guards, st.dead), (0, 1), "the snapshot of b2");
    }

    #[test]
    fn a_fact_is_of_one_definition() {
        // b1: v2 = interp; guard_fixnum v2; jump b1: each turn's v2 is another value
        let mut t = T::default();
        let e = t.edge(1, &[]);
        t.block(&[0], vec![], Term::Jump(e));
        let (i, s, back, out) = (t.interp(2, &[0]), t.snap(3, &[0, 2]), t.edge(1, &[]), t.edge(2, &[]));
        t.block(&[], vec![i, s, gfix(2, 3)], Term::Branch { cond: v(2), to: [back, out] });
        t.block(&[], vec![], Term::Return(v(0)));
        let (s, st) = opt(t.done(4), true);
        assert!(s.contains("guard_fixnum v2 @v3"), "{s}");
        assert_eq!(st, Stats::default());
    }

    /// `guard a; guard b; [interp;] guard c` under snapshots v1 and v3.
    fn three(a: BinaryOp, b: BinaryOp, effect: bool, c: BinaryOp) -> Kfunc {
        let mut t = T::default();
        let (s1, i, s2) = (t.snap(1, &[0]), t.interp(2, &[0]), t.snap(3, &[0]));
        let mut insts = vec![s1, redef(a, 1), redef(b, 1)];
        if effect {
            insts.push(i);
        }
        insts.extend([s2, redef(c, 3)]);
        t.block(&[0], insts, Term::Return(v(0)));
        t.done(4)
    }

    #[test]
    fn redefinition_guards() {
        use BinaryOp::{Lt, Minus, Plus};
        // patch points: the first covers the others until an effect
        let (s, st) = opt(three(Plus, Minus, false, Lt), true);
        assert!(s.contains("guard_not_redefined Plus @v1") && !s.contains("Minus") && !s.contains("Lt") && !s.contains("v3 = snapshot"), "{s}");
        assert_eq!((st.redef_guards, st.dead), (2, 1));
        let (s, st) = opt(three(Plus, Minus, true, Lt), true);
        assert!(!s.contains("Minus") && s.contains("guard_not_redefined Lt @v3"), "{s}");
        assert_eq!(st.redef_guards, 1);
        // loads and tests: only a guard of the same operator covers
        let (s, st) = opt(three(Plus, Minus, false, Lt), false);
        assert!(s.contains("Plus") && s.contains("Minus") && s.contains("Lt"), "{s}");
        assert_eq!(st.redef_guards, 0);
        let (s, st) = opt(three(Plus, Plus, false, Plus), false);
        assert_eq!((s.matches("guard_not_redefined Plus").count(), st.redef_guards), (1, 2), "{s}");
        let (s, st) = opt(three(Plus, Plus, true, Plus), false);
        assert_eq!((s.matches("guard_not_redefined Plus").count(), st.redef_guards), (2, 1), "{s}");
        // Float's operator is another one
        let mut t = T::default();
        let s1 = t.snap(1, &[0]);
        t.block(&[0], vec![s1, redef(Plus, 1), Kassan::GuardNotRedefined { op: Plus, class: Num::Flo, state: v(1) }], Term::Return(v(0)));
        let (s, st) = opt(t.done(2), false);
        assert!(s.contains("guard_not_redefined Float Plus @v1"), "{s}");
        assert_eq!(st.redef_guards, 0);
    }

    #[test]
    fn a_redefinition_guard_in_a_loop() {
        // b0: guard Lt; jump b1.  b1: guard Lt; [interp;] branch b1 / b2
        let build = |effect: bool| {
            let mut t = T::default();
            let (s0, e) = (t.snap(1, &[0]), t.edge(1, &[]));
            t.block(&[0], vec![s0, redef(BinaryOp::Lt, 1)], Term::Jump(e));
            let (s1, i, back, out) = (t.snap(2, &[0]), t.interp(3, &[0]), t.edge(1, &[]), t.edge(2, &[]));
            let mut insts = vec![s1, redef(BinaryOp::Lt, 2)];
            if effect {
                insts.push(i);
            }
            t.block(&[], insts, Term::Branch { cond: v(0), to: [back, out] });
            t.block(&[], vec![], Term::Return(v(0)));
            t.done(4)
        };
        for patchable in [false, true] {
            let (s, st) = opt(build(false), patchable);
            assert!(s.contains("guard_not_redefined Lt @v1") && !s.contains("@v2"), "{s}");
            assert_eq!(st.redef_guards, 1);
            // the back edge comes from an effect
            let (s, st) = opt(build(true), patchable);
            assert!(s.contains("guard_not_redefined Lt @v2"), "{s}");
            assert_eq!(st.redef_guards, 0);
        }
    }

    #[test]
    fn constants_and_dead_values() {
        let max = crate::value::Value::fixnum(crate::value::Value::FIXNUM_MAX).unwrap().raw();
        let f = |d: f64| crate::value::Value::flonum(d).unwrap().raw();
        let mut t = T::default();
        let s = t.snap(1, &[0]);
        let (i, s2) = (t.interp(12, &[4, 9]), t.snap(13, &[0, 6]));
        let insts = vec![
            Kassan::Const(v(2), 3),
            Kassan::Const(v(3), 5),
            Kassan::Const(v(5), max),
            Kassan::Const(v(7), f(1.5)),
            Kassan::Const(v(8), f(2.0)),
            s,
            redef(BinaryOp::Plus, 1),
            // 1 + 2: read by the interpreter
            add(4, 2, 3, 1),
            // max + 1 is no Fixnum: stays, read by a snapshot only
            add(6, 5, 2, 1),
            // 1.5 * 2.0: read by the interpreter
            Kassan::FloatArith { op: Arith::Mul, dst: v(9), a: v(7), b: v(8), state: v(1) },
            // nothing reads these
            Kassan::FixnumArith { op: Arith::Sub, dst: v(10), a: v(0), b: v(2), state: v(1) },
            Kassan::FixnumCmp { op: Cmp::Lt, dst: v(11), a: v(0), b: v(2) },
            i,
            s2,
            gfix(0, 13),
        ];
        t.block(&[0], insts, Term::Return(v(0)));
        let (s, st) = opt(t.done(14), true);
        assert!(s.contains("v4 = const 0x7") && s.contains("v6 = fixnum_add v5, v2 @v1") && s.contains(&format!("v9 = const {:#x}", f(3.0))), "{s}");
        assert!(!s.contains("v10 =") && !s.contains("v11 =") && !s.contains("v3 = const") && !s.contains("v7 = const") && s.contains("v2 = const") && s.contains("v13 = snapshot s1 [v0, v6]"), "{s}");
        assert_eq!(st, Stats { type_guards: 0, redef_guards: 0, folded: 2, dead: 5, doubles: 0, ..Stats::default() });
        // a division nothing reads stays (a zero divisor raises); a product goes
        for (op, stays) in [(Arith::Div, true), (Arith::Mod, true), (Arith::Mul, false)] {
            let mut t = T::default();
            let s = t.snap(1, &[0]);
            t.block(&[0, 2], vec![s, Kassan::FixnumArith { op, dst: v(3), a: v(0), b: v(2), state: v(1) }], Term::Return(v(0)));
            let (s, st) = opt(t.done(4), true);
            assert_eq!((s.contains("v3 = "), st.dead), (stays, if stays { 0 } else { 2 }), "{s}");
        }
        // 2^32 * 2^32 wraps to 0 in 64 bits: no constant
        let big = crate::value::Value::fixnum(1 << 32).unwrap().raw();
        let mut t = T::default();
        let (s, i) = (t.snap(1, &[0]), t.interp(4, &[3]));
        let insts = vec![Kassan::Const(v(2), big), s, Kassan::FixnumArith { op: Arith::Mul, dst: v(3), a: v(2), b: v(2), state: v(1) }, i];
        t.block(&[0], insts, Term::Return(v(0)));
        let (s, st) = opt(t.done(5), true);
        assert!(s.contains("v3 = fixnum_mul v2, v2 @v1"), "{s}");
        assert_eq!(st.folded, 0);
        // a folded value is not a branch's condition
        let mut t = T::default();
        let (s, a, b) = (t.snap(1, &[0]), t.edge(1, &[]), t.edge(1, &[]));
        t.block(&[0], vec![Kassan::Const(v(2), 3), s, add(3, 2, 2, 1)], Term::Branch { cond: v(3), to: [a, b] });
        t.block(&[], vec![], Term::Return(v(0)));
        let (s, st) = opt(t.done(4), true);
        assert!(s.contains("v3 = fixnum_add v2, v2 @v1"), "{s}");
        assert_eq!(st.folded, 0);
    }

    /// One test of a shape until an effect; after an op that is an effect on its slow path only,
    /// the shape is tested again there if something relies on it.
    #[test]
    fn shapes() {
        use crate::jit::kassan::HeapOp;
        // v0: self.  Op `n`: `@a` (shape 8), the set of `@b`, `@a` for the shape 9.
        let op = |n: u32| match n {
            0 => HeapOp::GetIvar { shape: 8, slot: Some(0), known: true, checked: false },
            1 => HeapOp::SetIvar { shape: 8, slot: 1, known: true, checked: false },
            _ => HeapOp::GetIvar { shape: 9, slot: Some(0), known: true, checked: false },
        };
        // G, S, O: these; I: an `interp`; P: a plain one; K: one with a `keep`
        let line = |t: &mut T, next: &mut u32, what: &str| -> Vec<Kassan> {
            let mut out = Vec::new();
            let mut fresh = || {
                *next += 1;
                *next - 1
            };
            for c in what.chars() {
                match c {
                    'G' | 'S' | 'O' => {
                        let (s, n) = (fresh(), "GSO".find(c).unwrap() as u32);
                        out.push(t.snap(s, &[0]));
                        let dst = (n != 1).then(|| v(fresh()));
                        let uses = t.list(if n == 1 { &[0, 1] } else { &[0] });
                        out.push(Kassan::Ivar { op: op(n), dst, inst: 7, uses, state: v(s) });
                    }
                    _ => {
                        let d = fresh();
                        let uses = t.list(&[1]);
                        out.push(Kassan::Interp { dst: Some(v(d)), inst: (c == 'P') as u32, uses });
                        if c == 'K' {
                            let s = fresh();
                            out.push(t.snap(s, &[0, d]));
                            out.push(Kassan::Keep { state: v(s) });
                        }
                    }
                }
            }
            out
        };
        // each op as a letter: tested and leaving, `c` not tested, `i` the interpreter's, `g` a guard
        let show = |k: &Kfunc| -> String {
            let one = |i: &Kassan| match i {
                Kassan::Heap { op, .. } => Some(if op.checked() { 'c' } else { 'T' }),
                Kassan::Interp { .. } => Some('i'),
                Kassan::GuardShape { .. } => Some('g'),
                Kassan::Ivar { .. } | Kassan::Keep { .. } => Some('?'),
                _ => None,
            };
            k.f.blocks.iter().map(|b| b.insts.iter().filter_map(one).collect::<String>()).collect::<Vec<_>>().join(" ")
        };
        let done = |t: T, n: u32| -> (String, Stats) {
            let mut k = t.done(n);
            k.plain = vec![false, true];
            let st = run(&mut k, true);
            assert_eq!(verify(&k), Ok(()), "{k}");
            (show(&k), st)
        };
        let straight = |what: &str| {
            let (mut t, mut n) = (T::default(), 2);
            let insts = line(&mut t, &mut n, what);
            t.block(&[0, 1], insts, Term::Return(v(0)));
            done(t, n).0
        };
        for (what, want) in [
            // one use alone does not leave
            ("G", "i"), ("S", "i"), ("GG", "Tc"), ("GSG", "Tcc"), ("SG", "Tc"),
            // an effect ends it, a plain op does not
            ("GIG", "iii"), ("GGIGS", "TciTc"), ("GPG", "Tic"),
            // (the last set is an effect if it is the interpreter's: nothing is after it)
            ("GKG", "Tigc"), ("GKKG", "Tigigc"), ("KG", "ii"), ("GK", "ii"), ("GKIG", "iiii"), ("GKIGG", "iiiTc"),
            // another shape is another fact; both are said to hold, one of the tests leaves
            ("GOGO", "TTcc"),
        ] {
            assert_eq!(straight(what), want, "{what}");
        }
        // b0: <first>, branch b1 / b2; both jump to b3
        let diamond = |parts: [&str; 4]| {
            let (mut t, mut n) = (T::default(), 2);
            let b: Vec<_> = parts.iter().map(|p| line(&mut t, &mut n, p)).collect();
            let (x, y, z, w) = (t.edge(1, &[]), t.edge(2, &[]), t.edge(3, &[]), t.edge(3, &[]));
            let mut b = b.into_iter();
            t.block(&[0, 1], b.next().unwrap(), Term::Branch { cond: v(1), to: [x, y] });
            t.block(&[], b.next().unwrap(), Term::Jump(z));
            t.block(&[], b.next().unwrap(), Term::Jump(w));
            t.block(&[], b.next().unwrap(), Term::Return(v(0)));
            done(t, n).0
        };
        for (parts, want) in [
            (["G", "", "", "G"], "T   c"), (["G", "I", "", "G"], "i i  i"), (["G", "K", "", "G"], "T ig  c"), (["", "G", "G", "G"], " T T c"), (["", "G", "", "G"], " i  i"),
            // relied on along one way only
            (["G", "G", "I", ""], "T c i "), (["K", "G", "", "G"], "i i  i"),
        ] {
            assert_eq!(diamond(parts), want, "{parts:?}");
        }
        // b0: <first>; b1: <turn>, branch b1 / b2
        let looped = |first: &str, turn: &str| {
            let (mut t, mut n) = (T::default(), 2);
            let (a, b) = (line(&mut t, &mut n, first), line(&mut t, &mut n, turn));
            let (e, back, out) = (t.edge(1, &[]), t.edge(1, &[]), t.edge(2, &[]));
            t.block(&[0, 1], a, Term::Jump(e));
            t.block(&[], b, Term::Branch { cond: v(1), to: [back, out] });
            t.block(&[], vec![], Term::Return(v(0)));
            done(t, n).0
        };
        for (first, turn, want) in [("G", "G", "T c "), ("", "G", " i "), ("G", "GI", "i ii "), ("G", "GK", "T cig "), ("G", "GIG", "T ciT "), ("G", "IGG", "i iTc ")] {
            assert_eq!(looped(first, turn), want, "{first} / {turn}");
        }
        // b0: <first>, and an op in a `begin`, whose handler (b2) does not come back; b1: `@a`
        let tried = |plain: bool| {
            let (mut t, mut n) = (T::default(), 3);
            let (a, b) = (line(&mut t, &mut n, "G"), line(&mut t, &mut n, "G"));
            let uses = t.list(&[1]);
            let inst = Kassan::Interp { dst: None, inst: plain as u32, uses };
            let (on, handler) = (t.edge(1, &[]), t.edge(2, &[]));
            t.block(&[0, 1], a, Term::Try { inst, to: [on, handler] });
            t.block(&[], b, Term::Return(v(0)));
            t.block(&[2], vec![], Term::Return(v(0)));
            done(t, n).0
        };
        assert_eq!((tried(false).as_str(), tried(true).as_str()), ("i i ", "T c "));
        // The verifier: an op or a guard that relies on a test not made.
        let bad = |checked: &[usize], what: &str| {
            let (mut t, mut n) = (T::default(), 2);
            let mut insts = line(&mut t, &mut n, what);
            for (nth, i) in insts.iter_mut().filter(|i| matches!(i, Kassan::Ivar { .. })).enumerate() {
                let Kassan::Ivar { mut op, dst, uses, state, .. } = *i else { unreachable!() };
                if checked.contains(&nth) {
                    op.check_not_needed();
                }
                *i = Kassan::Heap { op, dst, uses, state };
            }
            for i in &mut insts {
                if let Kassan::Keep { state } = *i {
                    *i = Kassan::GuardShape { v: v(0), shape: 8, class: None, state };
                }
            }
            let f = { t.block(&[0, 1], insts, Term::Return(v(0))); Func { name: "t".to_string(), blocks: t.blocks, pool: t.pool, num_values: n, assigns: Vec::new(), clears: Vec::new() } };
            let mut k = straight_shell(f, t.snaps, n);
            k.plain = vec![false, true];
            verify(&k).err().map_or(String::new(), |e| e.join("; "))
        };
        for (checked, what, ok) in [(&[1][..], "GG", true), (&[0], "GG", false), (&[1], "GIG", false), (&[1], "GPG", true), (&[1], "GKG", true), (&[], "KG", false), (&[], "GKG", true), (&[1], "GO", false), (&[1], "GSG", true)] {
            let e = bad(checked, what);
            assert_eq!(e.contains("the shape was not tested before"), !ok, "{checked:?} {what}: {e}");
        }
    }

    /// A function that is not verified.
    fn straight_shell(f: Func<Kassan>, snaps: Vec<Snap>, nv: u32) -> Kfunc {
        let mut t = T::default();
        t.block(&[0], vec![], Term::Return(v(0)));
        let mut k = t.done(1);
        (k.f, k.snaps, k.reg, k.repr) = (f, snaps, (0..nv).collect(), vec![Repr::Word; nv as usize]);
        (k.nregs, k.frame, k.window) = (nv, nv, nv + 1);
        k
    }

    /// A float result that float ops and snapshots alone read is a double, and its places
    /// say so; one whose word something reads stays a word.
    #[test]
    fn doubles() {
        use crate::jit::kassan::FloatOp;
        let mul = |dst, a, b, s| Kassan::FloatArith { op: Arith::Mul, dst: v(dst), a: v(a), b: v(b), state: v(s) };
        // v3 = v0 * v1; v4 = v3 * v0 (the interpreter reads it); v8 = v3 < v0; `word`: one more reader of v3
        let build = |word: u32| {
            let mut t = T::default();
            let (s1, s2) = (t.snap(2, &[0, 1]), t.snap(5, &[0, 1, 3, 4]));
            let i = t.interp(6, &if word == 1 { vec![4, 3] } else { vec![4] });
            let s3 = t.snap(7, &[0, 3]);
            let mut insts = vec![s1, gflo(0, 2), gflo(1, 2), mul(3, 0, 1, 2), mul(4, 3, 0, 2), s2, redef(BinaryOp::Plus, 5), i, s3, redef(BinaryOp::Lt, 7)];
            if word == 2 {
                let uses = t.list(&[0]);
                insts.push(Kassan::FloatOrInterp { op: FloatOp::Arith(Arith::Add), bop: BinaryOp::Plus, dst: v(9), a: v(3), b: v(0), inst: 0, uses });
            }
            insts.push(Kassan::FloatCmp { op: Cmp::Lt, dst: v(8), a: v(3), b: v(0) });
            let (a, b) = (t.edge(1, &if word == 3 { vec![3] } else { vec![0] }), t.edge(1, &[0]));
            t.block(&[0, 1], insts, Term::Branch { cond: v(8), to: [a, b] });
            t.block(&[10], vec![], Term::Return(v(10)));
            t.done(11)
        };
        let mut k = build(0);
        let st = run(&mut k, true);
        assert_eq!(verify(&k), Ok(()), "{k}");
        let s = k.to_string();
        // (v4: the interpreter reads it, so its op makes its word; v10: no double comes in)
        assert_eq!((st.doubles, k.repr[3], k.repr[4], k.repr[10]), (1, Repr::Double, Repr::Word, Repr::Word), "{s}");
        assert!(s.contains("[r0 <- #0, r1 <- #1, r3 <- double #2, r4 <- #3]") && s.contains("[r0 <- #0, r3 <- double #1]"), "{s}");
        // the interpreter, or an op that may be the interpreter's, before the last reader
        for word in 1..=2 {
            let mut k = build(word);
            run(&mut k, true);
            assert_eq!(verify(&k), Ok(()), "{k}");
            assert_eq!((k.repr[3], k.repr[4]), (Repr::Word, Repr::Word), "{word}: {k}");
        }
        // an edge into a parameter that `return` alone reads (the other edge: a guarded
        // flonum): the parameter's word is made at the return
        let mut k = build(3);
        let st = run(&mut k, true);
        assert_eq!(verify(&k), Ok(()), "{k}");
        assert_eq!((st.doubles, k.repr[3], k.repr[4], k.repr[10]), (2, Repr::Double, Repr::Word, Repr::Double), "{k}");
    }

    /// Builtins done as instructions (docs/jit-opt.md 10): one that leaves where the
    /// builtin may raise stays when nothing reads it; a `num_to_float` of a value known to
    /// be a Fixnum or a flonum is that one's conversion; a patch point covers the next ones
    /// up to an effect.
    #[test]
    fn known_sends() {
        use crate::jit::kassan::Unary;
        let un = |op, dst, a, s| Kassan::FloatUn { op, dst: v(dst), a: v(a), state: v(s) };
        let gm = |dep, s| Kassan::GuardMethod { dep, state: v(s) };
        // v1: a number, v2: Math.  v4 = the double of v1; v5 = sqrt v4; [interp;] v6 = abs v5
        // and v7 = to_i v5, which nothing reads
        let build = |guard: u8, effect: bool| {
            let mut t = T { deps: vec![(1, 2), (3, 4)], ..T::default() };
            let s1 = t.snap(3, &[0, 1, 2]);
            let mut insts = vec![s1, gm(0, 3), Kassan::GuardIs { v: v(2), bits: 0x2c, state: v(3) }];
            match guard {
                1 => insts.push(gfix(1, 3)),
                2 => insts.push(gflo(1, 3)),
                _ => {}
            }
            insts.extend([gm(1, 3), Kassan::NumToFloat { dst: v(4), v: v(1), state: v(3) }, un(Unary::Sqrt, 5, 4, 3)]);
            if effect {
                insts.push(t.interp(9, &[0]));
            }
            let s2 = t.snap(8, &[0, 5]);
            insts.extend([s2, gm(0, 8), un(Unary::Abs, 6, 5, 8), Kassan::FloatToInt { dst: v(7), a: v(5), state: v(8) }]);
            t.block(&[0, 1, 2], insts, Term::Return(v(0)));
            t.done(10)
        };
        let (s, st) = opt(build(0, false), true);
        assert!(s.contains("guard_method d0 @v3") && s.contains("guard_is v2, 0x2c @v3") && !s.contains("guard_method d1") && !s.contains("guard_method d0 @v8"), "{s}");
        assert!(s.contains("v4 = num_to_float v1 @v3") && s.contains("v5 = float_sqrt v4 @v3") && !s.contains("float_abs") && s.contains("v7 = float_to_int v5 @v8"), "{s}");
        assert!(s.contains("d0: class 1, :") && s.contains("d1: class 3, :"), "{s}");
        assert_eq!((st.redef_guards, st.dead), (2, 1), "{s}");
        let (s, st) = opt(build(0, true), true);
        assert!(s.contains("guard_method d0 @v3") && s.contains("guard_method d0 @v8"), "{s}");
        assert_eq!(st.redef_guards, 1, "{s}");
        let (s, _) = opt(build(1, false), true);
        assert!(s.contains("v4 = int_to_float v1 @v3") && !s.contains("num_to_float"), "{s}");
        let (s, _) = opt(build(2, false), true);
        assert!(s.contains("v4 = float_same v1 @v3") && !s.contains("num_to_float"), "{s}");
        // nothing reads them: the pure ones go
        let mut t = T::default();
        let s1 = t.snap(3, &[0, 1, 2]);
        let insts = vec![s1, gflo(1, 3), un(Unary::Sqrt, 4, 1, 3), un(Unary::Neg, 5, 1, 3), un(Unary::Same, 6, 1, 3), Kassan::FloatToInt { dst: v(7), a: v(1), state: v(3) }, Kassan::NumToFloat { dst: v(8), v: v(2), state: v(3) }];
        t.block(&[0, 1, 2], insts, Term::Return(v(0)));
        let (s, st) = opt(t.done(9), true);
        assert!(s.contains("float_sqrt") && s.contains("float_to_int") && s.contains("num_to_float") && !s.contains("float_neg") && !s.contains("float_same"), "{s}");
        assert_eq!(st.dead, 2, "{s}");
    }
}
