//! TOSSAN built by hand, compiled and run; each result is also compared with the reference
//! evaluator (tests/support).
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod support;

use jissan::tossan::*;
use jissan::mem::MemError;
use jissan::verify::verify;
use jissan::{Error, Jit, Options};
use support::*;

fn imm(i: i64) -> Opnd {
    Opnd::Imm(i)
}

/// All the slots: for functions without homed values.
fn all() -> Vec<usize> {
    (0..NSLOTS).collect()
}

/// Ruby-like `a + b` on tagged integers (2n+1): guards on the tags, overflow leaves.
fn fixnum_add(h: &Harness) -> Func {
    let mut f = Func::new("fixnum_add", 8);
    let b = f.block();
    let (a, c) = (f.homed(0), f.homed(1));
    f.ins_to(b, a, Op::LoadSlot(0));
    f.ins_to(b, c, Op::LoadSlot(1));
    let not_fix = h.exit(&mut f, 1, &[]);
    f.effect(b, Op::Guard(Test::Bits(true, a.into(), imm(1)), not_fix));
    f.effect(b, Op::Guard(Test::Bits(true, c.into(), imm(1)), not_fix));
    let ovf = h.exit(&mut f, 2, &[(0, a.into()), (1, c.into())]);
    let t = f.ins(b, Op::Bin(BinOp::Sub, a.into(), imm(1)));
    let r = f.ins(b, Op::BinOvf(BinOp::Add, t.into(), c.into(), ovf));
    f.term(b, Term::Ret(r.into()));
    f
}

#[test]
fn arithmetic_with_overflow_guard() {
    let mut h = Harness::new();
    let f = fixnum_add(&h);
    let code = h.compile(&f);
    let fix = |n: i64| (2 * n + 1) as u64;
    let r = h.check(&code, &[fix(20), fix(22)], &[], &[]);
    assert_eq!(r.ret, fix(42));
    assert!(r.log.is_empty());
    let r = h.check(&code, &[fix(-5), fix(3)], &[], &[]);
    assert_eq!(r.ret, fix(-2));
    // not a fixnum: the first exit
    let r = h.check(&code, &[fix(1), 8], &[], &[]);
    assert_eq!((r.ret, r.exits()), (exit_ret(1), vec![1]));
    // overflow: the second, with both operands back in their slots
    let big = fix((1 << 62) - 1);
    let r = h.check(&code, &[big, fix(1)], &[], &[]);
    assert_eq!((r.ret, r.exits()), (exit_ret(2), vec![2]));
    assert_eq!(r.slots[0..2], [big, fix(1)]);
}

#[test]
fn overflow_of_sub_and_mul() {
    let mut h = Harness::new();
    for op in [BinOp::Add, BinOp::Sub, BinOp::Mul] {
        let mut f = Func::new("ovf", 8);
        let b = f.block();
        let x = f.ins(b, Op::LoadSlot(0));
        let y = f.ins(b, Op::LoadSlot(1));
        let e = h.exit(&mut f, 9, &[(2, x.into()), (3, y.into())]);
        let r = f.ins(b, Op::BinOvf(op, x.into(), y.into(), e));
        // with an immediate and with the operands the other way round
        let r2 = f.ins(b, Op::BinOvf(op, r.into(), imm(3), e));
        let r3 = f.ins(b, Op::BinOvf(op, imm(1 << 40), r2.into(), e));
        f.term(b, Term::Ret(r3.into()));
        let code = h.compile(&f);
        for (x, y) in [(5i64, 7i64), (i64::MAX, 1), (i64::MIN, 1), (i64::MIN, -1), (1 << 40, 1 << 30), (-3, 2), (0, 0)] {
            let r = h.check(&code, &[x as u64, y as u64], &[], &all());
            let want = match op {
                BinOp::Add => x.checked_add(y).and_then(|r| r.checked_add(3)).and_then(|r| (1i64 << 40).checked_add(r)),
                BinOp::Sub => x.checked_sub(y).and_then(|r| r.checked_sub(3)).and_then(|r| (1i64 << 40).checked_sub(r)),
                _ => x.checked_mul(y).and_then(|r| r.checked_mul(3)).and_then(|r| (1i64 << 40).checked_mul(r)),
            };
            match want {
                Some(w) => assert_eq!(r.ret, w as u64, "{op:?} {x} {y}"),
                None => assert_eq!((r.ret, &r.slots[2..4]), (exit_ret(9), &[x as u64, y as u64][..]), "{op:?} {x} {y}"),
            }
        }
    }
}

const CONDS: [Cond; 10] =
    [Cond::Eq, Cond::Ne, Cond::Lt, Cond::Le, Cond::Gt, Cond::Ge, Cond::Ult, Cond::Ule, Cond::Ugt, Cond::Uge];

fn holds(c: Cond, a: u64, b: u64) -> bool {
    let (sa, sb) = (a as i64, b as i64);
    match c {
        Cond::Eq => a == b,
        Cond::Ne => a != b,
        Cond::Lt => sa < sb,
        Cond::Le => sa <= sb,
        Cond::Gt => sa > sb,
        Cond::Ge => sa >= sb,
        Cond::Ult => a < b,
        Cond::Ule => a <= b,
        Cond::Ugt => a > b,
        Cond::Uge => a >= b,
    }
}

#[test]
fn compares_and_branches() {
    let mut h = Harness::new();
    let pairs: [(u64, u64); 7] = [(1, 2), (2, 1), (3, 3), (u64::MAX, 1), (1, u64::MAX), (i64::MIN as u64, 0), (0, 0)];
    for c in CONDS {
        // one bit from a branch, one from `set`, one from a guard, one against an immediate,
        // one against memory (slot 1)
        let mut f = Func::new("cmp", 8);
        let (b0, yes, no, join) = (f.block(), f.block(), f.block(), f.block());
        let x = f.ins(b0, Op::LoadSlot(0));
        let y = f.ins(b0, Op::LoadSlot(1));
        f.term(b0, Term::Br(Test::Cmp(c, x.into(), y.into()), yes.into(), no.into()));
        f.term(yes, Term::Jmp(Edge::new(join, &[imm(1)])));
        f.term(no, Term::Jmp(Edge::new(join, &[imm(0)])));
        let p = f.val(Class::I64);
        f.param(join, p);
        let s = f.ins(join, Op::Set(Test::Cmp(c, x.into(), y.into())));
        let s3 = f.ins(join, Op::Set(Test::Cmp(c, x.into(), imm(3))));
        let s2 = f.ins(join, Op::Bin(BinOp::Shl, s.into(), imm(1)));
        let s4 = f.ins(join, Op::Bin(BinOp::Shl, s3.into(), imm(2)));
        let r = f.ins(join, Op::Bin(BinOp::Or, p.into(), s2.into()));
        let r = f.ins(join, Op::Bin(BinOp::Or, r.into(), s4.into()));
        let s5 = f.ins(join, Op::Set(Test::CmpMem(c, x.into(), Mem::new(Pin::Regs, 8))));
        let s5 = f.ins(join, Op::Bin(BinOp::Shl, s5.into(), imm(3)));
        let r = f.ins(join, Op::Bin(BinOp::Or, r.into(), s5.into()));
        let e = h.exit(&mut f, 5, &[(4, r.into())]);
        f.effect(join, Op::Guard(Test::Cmp(c, x.into(), y.into()), e));
        f.term(join, Term::Ret(r.into()));
        let code = h.compile(&f);
        for (x, y) in pairs {
            let r = h.check(&code, &[x, y], &[], &all());
            let t = holds(c, x, y) as u64;
            let bits = t | t << 1 | (holds(c, x, 3) as u64) << 2 | t << 3;
            if t == 1 {
                assert_eq!(r.ret, bits, "{c:?} {x} {y}");
            } else {
                assert_eq!((r.ret, r.slots[4]), (exit_ret(5), bits), "{c:?} {x} {y}");
            }
        }
    }
    // `bits` / `nobits`, a 64-bit immediate, a compare of two values kept in memory, a compare
    // of a value kept in memory with memory, of an immediate with memory
    let mut f = Func::new("bits", 8);
    let (b0, yes, no) = (f.block(), f.block(), f.block());
    let (x, y) = (f.homed(0), f.homed(1));
    f.ins_to(b0, x, Op::LoadSlot(0));
    f.ins_to(b0, y, Op::LoadSlot(1));
    let c = f.ins(b0, Op::CallRt { helper: h.helper(0, 0), args: vec![] });
    let s1 = f.ins(b0, Op::Set(Test::Bits(true, x.into(), y.into())));
    let s2 = f.ins(b0, Op::Set(Test::Bits(false, x.into(), imm(6))));
    let s3 = f.ins(b0, Op::Set(Test::Cmp(Cond::Ugt, x.into(), imm(0x1_0000_0000))));
    let s4 = f.ins(b0, Op::Set(Test::Cmp(Cond::Lt, imm(5), y.into())));
    let s5 = f.ins(b0, Op::Set(Test::CmpMem(Cond::Lt, x.into(), Mem::new(Pin::Regs, 8))));
    // an immediate with memory: one instruction, the condition turned round
    let s6 = f.ins(b0, Op::Set(Test::CmpMem(Cond::Gt, imm(5), Mem::new(Pin::Regs, 8))));
    let s7 = f.ins(b0, Op::Set(Test::CmpMem(Cond::Ule, imm(8), Mem::new(Pin::Regs, 8))));
    let mut r = f.ins(b0, Op::Bin(BinOp::And, c.into(), imm(0)));
    for (i, s) in [(0, s1), (1, s2), (2, s3), (3, s4), (5, s5), (6, s6), (7, s7)] {
        let t = f.ins(b0, Op::Bin(BinOp::Shl, s.into(), imm(i)));
        r = f.ins(b0, Op::Bin(BinOp::Or, r.into(), t.into()));
    }
    f.term(b0, Term::Br(Test::Cmp(Cond::Lt, x.into(), y.into()), Edge::new(yes, &[]), Edge::new(no, &[])));
    let r1 = f.ins(yes, Op::Bin(BinOp::Or, r.into(), imm(16)));
    f.term(yes, Term::Ret(r1.into()));
    f.term(no, Term::Ret(r.into()));
    let code = h.compile(&f);
    for (x, y, want) in [(1u64, 1u64, 1 | 2 | 64), (6, 9, 8 | 16 | 32 | 128), (1 << 40, 8, 2 | 4 | 8 | 128), (8, 3, 2 | 64)] {
        assert_eq!(h.check(&code, &[x, y], &[], &[]).ret, want, "{x} {y}");
    }
}

#[test]
fn loop_with_block_parameters() {
    let mut h = Harness::new();
    // sum of 1..=n
    let mut f = Func::new("sum", 8);
    let (b0, head, body, done) = (f.block(), f.block(), f.block(), f.block());
    let n = f.ins(b0, Op::LoadSlot(0));
    f.term(b0, Term::Jmp(Edge::new(head, &[imm(0), imm(0)])));
    let (i, acc) = (f.val(Class::I64), f.val(Class::I64));
    f.param(head, i);
    f.param(head, acc);
    f.term(head, Term::Br(Test::Cmp(Cond::Lt, i.into(), n.into()), body.into(), done.into()));
    let i2 = f.ins(body, Op::Bin(BinOp::Add, i.into(), imm(1)));
    let acc2 = f.ins(body, Op::Bin(BinOp::Add, acc.into(), i2.into()));
    f.term(body, Term::Jmp(Edge::new(head, &[i2.into(), acc2.into()])));
    f.term(done, Term::Ret(acc.into()));
    let code = h.compile(&f);
    for n in [0u64, 1, 10, 1000] {
        assert_eq!(h.check(&code, &[n], &[], &all()).ret, n * (n + 1) / 2);
    }

    // the back edge swaps two parameters and rotates three: parallel moves with cycles
    let mut f = Func::new("rotate", 8);
    let (b0, head, body, done) = (f.block(), f.block(), f.block(), f.block());
    let n = f.ins(b0, Op::LoadSlot(0));
    f.term(b0, Term::Jmp(Edge::new(head, &[imm(0), imm(1), imm(2), imm(3), imm(4), imm(5)])));
    let p: Vec<Val> = (0..6).map(|_| f.val(Class::I64)).collect();
    p.iter().for_each(|&v| {
        f.param(head, v);
    });
    f.term(head, Term::Br(Test::Cmp(Cond::Lt, p[0].into(), n.into()), body.into(), done.into()));
    let i2 = f.ins(body, Op::Bin(BinOp::Add, p[0].into(), imm(1)));
    f.term(body, Term::Jmp(Edge::new(head, &[i2.into(), p[2].into(), p[1].into(), p[4].into(), p[5].into(), p[3].into()])));
    let mut r = f.ins(done, Op::Mov(imm(0)));
    for &v in &p[1..] {
        let t = f.ins(done, Op::Bin(BinOp::Mul, r.into(), imm(10)));
        r = f.ins(done, Op::Bin(BinOp::Add, t.into(), v.into()));
    }
    f.term(done, Term::Ret(r.into()));
    let code = h.compile(&f);
    for (n, want) in [(0u64, 12345u64), (1, 21453), (2, 12534), (3, 21345), (6, 12345)] {
        assert_eq!(h.check(&code, &[n], &[], &all()).ret, want, "{n} turns");
    }
}

#[test]
fn calls_to_rust() {
    let mut h = Harness::new();
    let mut f = Func::new("calls", 16);
    let b = f.block();
    let a = f.homed(2);
    f.ins_to(b, a, Op::LoadSlot(2));
    let raw = f.ins(b, Op::Bin(BinOp::Add, a.into(), imm(100))); // no home: the native frame
    let boxed = f.homed(3);
    f.ins_to(b, boxed, Op::Bin(BinOp::Mul, a.into(), imm(3))); // a home it is not yet in
    let h3 = h.helper(0, 3);
    let r1 = f.ins(b, Op::CallRt { helper: h3, args: vec![Pin::Vm.into(), a.into(), imm(5)] });
    // six arguments, in an order that makes the argument registers a puzzle
    let h6 = h.helper(0, 6);
    let args = vec![r1.into(), boxed.into(), raw.into(), a.into(), imm(-1), Pin::Regs.into()];
    let r2 = f.ins(b, Op::CallRt { helper: h6, args });
    // a helper that changes the frame, and one whose result is not used
    let old = f.ins(b, Op::CallRt { helper: h.helper(1, 3), args: vec![Pin::Vm.into(), imm(1), r2.into()] });
    f.effect(b, Op::CallRt { helper: h.helper(2, 2), args: vec![Pin::Vm.into(), imm(1)] });
    let mut r = f.ins(b, Op::Bin(BinOp::Xor, r1.into(), r2.into()));
    for v in [old, raw, boxed, a] {
        r = f.ins(b, Op::Bin(BinOp::Add, r.into(), v.into()));
    }
    f.term(b, Term::Ret(r.into()));
    let code = h.compile(&f);

    let mut slots = vec![0u64; 64];
    slots[2] = 7;
    slots[EXPL0 + 1] = 1000;
    let explicit: Vec<usize> = (EXPL0..EXPL0 + EXPLN).collect();
    let run = h.check(&code, &slots, &[], &explicit);
    let calls = run.calls();
    assert_eq!(calls.len(), 4);
    let vm = calls[0].1[0];
    assert_eq!(calls[0], (0, vec![vm, 7, 5]));
    let r1 = mix(&[vm, 7, 5]);
    assert_eq!(calls[1].1[..5], [r1, 21, 107, 7, u64::MAX]);
    let r2 = mix(&calls[1].1);
    assert_eq!(calls[2], (1, vec![vm, 1, r2]));
    assert_eq!(run.ret, (r1 ^ r2).wrapping_add(1000 + 107 + 21 + 7));
    assert_eq!(run.slots[EXPL0 + 1], r2);
    // docs/jit.md 3.1: at each call the values live across it are in their slots
    for e in &run.log {
        let Event::Call { slots, .. } = e else { panic!() };
        assert_eq!(slots[2..4], [7, 21]);
    }
}

#[test]
fn side_exit_reports_the_guard_and_the_values() {
    let mut h = Harness::new();
    let mut f = Func::new("exits", 16);
    let (b0, b1) = (f.block(), f.block());
    let a = f.homed(0);
    f.ins_to(b0, a, Op::LoadSlot(0));
    let t = f.ins(b0, Op::Bin(BinOp::Mul, a.into(), imm(2)));
    let u = f.homed(9);
    f.ins_to(b0, u, Op::Bin(BinOp::Add, a.into(), imm(1)));
    // u is in memory (its home) at the exits, t in a register, a is at home already
    f.effect(b0, Op::CallRt { helper: h.helper(0, 0), args: vec![] });
    let stores = [(5, a.into()), (6, imm(42)), (7, t.into()), (8, u.into()), (9, imm(-1))];
    let e1 = h.exit(&mut f, 11, &stores);
    let e2 = h.exit(&mut f, 22, &stores[..3]);
    let e3 = h.exit(&mut f, 33, &[(10, u.into()), (9, t.into()), (11, a.into())]);
    f.effect(b0, Op::Guard(Test::Cmp(Cond::Ne, a.into(), imm(1)), e1));
    f.effect(b0, Op::Guard(Test::Cmp(Cond::Ne, a.into(), imm(2)), e2));
    f.term(b0, Term::Br(Test::Cmp(Cond::Ne, a.into(), imm(3)), b1.into(), b1.into()));
    f.effect(b1, Op::Guard(Test::Cmp(Cond::Ne, a.into(), imm(4)), e3));
    let r = f.ins(b1, Op::Bin(BinOp::Add, t.into(), u.into()));
    f.term(b1, Term::Ret(r.into()));
    let code = h.compile(&f);

    let run = h.check(&code, &[7], &[], &[]);
    assert_eq!((run.ret, run.exits()), (14 + 8, vec![]));
    let run = h.check(&code, &[1], &[], &[]);
    assert_eq!((run.ret, run.exits()), (exit_ret(11), vec![11]));
    assert_eq!(run.slots[5..10], [1, 42, 2, 2, u64::MAX]);
    let run = h.check(&code, &[2], &[], &[]);
    assert_eq!((run.ret, run.exits()), (exit_ret(22), vec![22]));
    assert_eq!(run.slots[5..8], [2, 42, 4]);
    // u leaves its home for slot 10 while t moves in
    let run = h.check(&code, &[4], &[], &[]);
    assert_eq!((run.ret, run.exits()), (exit_ret(33), vec![33]));
    assert_eq!(run.slots[9..12], [8, 5, 4]);

    // an unconditional exit as a terminator
    let mut f = Func::new("leave", 8);
    let b = f.block();
    let x = f.ins(b, Op::LoadSlot(0));
    let y = f.ins(b, Op::Bin(BinOp::Add, x.into(), imm(1)));
    let e = h.exit(&mut f, 44, &[(0, y.into()), (1, x.into())]);
    f.term(b, Term::Exit(e));
    let code = h.compile(&f);
    let run = h.check(&code, &[10], &[], &all());
    assert_eq!((run.ret, &run.slots[0..2]), (exit_ret(44), &[11, 10][..]));
}

#[test]
fn patched_jump() {
    let mut h = Harness::new();
    let mut f = Func::new("patch", 8);
    let b = f.block();
    let x = f.ins(b, Op::LoadSlot(0));
    let y = f.ins(b, Op::Bin(BinOp::Add, x.into(), imm(1)));
    let e = h.exit(&mut f, 77, &[(1, y.into())]);
    f.effect(b, Op::PatchPoint(e));
    f.term(b, Term::Ret(y.into()));
    let code = h.compile(&f);
    let site = code.patch_points[0];
    assert_eq!((code.patch_points.len(), site.exit), (1, e));
    assert_eq!(code.bytes[site.at - code.entry..][..5], [0x0f, 0x1f, 0x44, 0x00, 0x00]);

    let before = h.run(&code, &[5], &[]);
    assert_eq!((before.ret, before.exits(), before.slots[1]), (6, vec![], 0));
    h.jit.patch(&site).unwrap();
    let after = h.run(&code, &[5], &[]);
    assert_eq!((after.ret, after.exits(), after.slots[1]), (exit_ret(77), vec![77], 6));
    h.jit.unpatch(&site).unwrap();
    assert_eq!(h.run(&code, &[5], &[]).ret, 6);
    // a jump to anywhere: over the patch point's own five bytes is the same as not patching
    h.jit.patch_jump(site.at, site.at + 5).unwrap();
    assert_eq!(h.run(&code, &[8], &[]).ret, 9);

    assert_eq!(h.jit.patch_jump(8, site.stub), Err(Error::Mem(MemError::Range)));
    assert_eq!(h.jit.patch_jump(h.jit.mem().base() + h.jit.mem().used() - 2, site.stub), Err(Error::Mem(MemError::Range)));
}

#[test]
fn more_values_than_registers() {
    let mut h = Harness::new();
    for with_call in [false, true] {
        let mut f = Func::new("many", 48);
        let b = f.block();
        // 40 values live at once, every third with a home
        let vals: Vec<Val> = (0..40u32)
            .map(|i| {
                let x = f.ins(b, Op::LoadSlot(i));
                let d = if i % 3 == 0 { f.homed(i) } else { f.val(Class::I64) };
                f.ins_to(b, d, Op::Bin(BinOp::Mul, x.into(), imm(i as i64 + 1)))
            })
            .collect();
        if with_call {
            f.effect(b, Op::CallRt { helper: h.helper(0, 1), args: vec![vals[5].into()] });
        }
        let mut r = f.ins(b, Op::Mov(imm(0)));
        for (i, &v) in vals.iter().enumerate() {
            let op = if i % 2 == 0 { BinOp::Add } else { BinOp::Sub };
            r = f.ins(b, Op::Bin(op, r.into(), v.into()));
        }
        // and all of them once more, so that none dies early
        for &v in &vals {
            r = f.ins(b, Op::Bin(BinOp::Xor, r.into(), v.into()));
        }
        f.term(b, Term::Ret(r.into()));
        let code = h.compile(&f);
        let slots: Vec<u64> = (0..40).map(|i| 1000 + 7 * i).collect();
        let run = h.check(&code, &slots, &[], &[]);
        let vs: Vec<u64> = slots.iter().enumerate().map(|(i, s)| s * (i as u64 + 1)).collect();
        let mut want = 0u64;
        for (i, v) in vs.iter().enumerate() {
            want = if i % 2 == 0 { want.wrapping_add(*v) } else { want.wrapping_sub(*v) };
        }
        vs.iter().for_each(|v| want ^= v);
        assert_eq!(run.ret, want);
    }
}

#[test]
fn more_floats_than_registers() {
    let mut h = Harness::new();
    for with_call in [false, true] {
        let mut f = Func::new("many_floats", 32);
        let b = f.block();
        let half = f.ins(b, Op::Fconst(0.5f64.to_bits()));
        let vals: Vec<Val> = (0..24u32)
            .map(|i| {
                let x = f.ins(b, Op::LoadSlot(i));
                let x = f.ins(b, Op::IntToFloat(x.into()));
                f.ins(b, Op::FBin(FBinOp::Mul, x, half))
            })
            .collect();
        if with_call {
            f.effect(b, Op::CallRt { helper: h.helper(0, 0), args: vec![] });
        }
        let mut r = f.ins(b, Op::Fconst(0));
        for (i, &v) in vals.iter().enumerate() {
            r = f.ins(b, Op::FBin(if i % 3 == 0 { FBinOp::Sub } else { FBinOp::Add }, r, v));
        }
        for &v in &vals {
            r = f.ins(b, Op::FBin(FBinOp::Add, r, v));
        }
        let r = f.ins(b, Op::FloatToInt(r));
        f.term(b, Term::Ret(r.into()));
        let code = h.compile(&f);
        let slots: Vec<u64> = (0..24).map(|i| 100 + 2 * i).collect();
        let run = h.check(&code, &slots, &[], &all());
        let mut want = 0.0;
        for (i, s) in slots.iter().enumerate() {
            let v = *s as f64 * 0.5;
            want = if i % 3 == 0 { want - v } else { want + v };
        }
        slots.iter().for_each(|s| want += *s as f64 * 0.5);
        assert_eq!(run.ret, want as u64);
    }
}

#[test]
fn call_jit() {
    let mut h = Harness::new();
    // the callee doubles its slot 0 and adds a byte of its frame record
    let mut g = Func::new("callee", 8);
    let b = g.block();
    let x = g.ins(b, Op::LoadSlot(0));
    let t = g.ins(b, Op::Load(Mem::new(Pin::Frame, 0), Width::W8));
    let r = g.ins(b, Op::Bin(BinOp::Mul, x.into(), imm(2)));
    let r = g.ins(b, Op::Bin(BinOp::Add, r.into(), t.into()));
    g.effect(b, Op::CallRt { helper: h.helper(0, 1), args: vec![r.into()] });
    g.term(b, Term::Ret(r.into()));
    let callee = h.compile(&g);

    let mut f = Func::new("caller", 16);
    let b = f.block();
    let a = f.homed(1);
    f.ins_to(b, a, Op::LoadSlot(1));
    let raw = f.ins(b, Op::Bin(BinOp::Add, a.into(), imm(1)));
    f.effect(b, Op::StoreSlot(8, a.into())); // the callee's slot 0
    let target = f.ins(b, Op::Mov(imm(callee.entry as i64)));
    let r1 = f.ins(b, Op::CallJit { target: target.into(), regs_adv: 64, frame_adv: 16 });
    f.effect(b, Op::StoreSlot(8, r1.into()));
    // through a word in memory (of the caller's record, by an address taken before the call)
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 8), imm(callee.entry as i64), Width::W64));
    let p = f.derived();
    f.ins_to(b, p, Op::Lea(Mem::new(Pin::Frame, 4)));
    let r2 = f.ins(b, Op::CallJitMem { cell: Mem::new(p, 4), regs_adv: 64, frame_adv: 16 });
    // the pins are back: a's home and the caller's record are read with them
    let own = f.ins(b, Op::Load(Mem::new(Pin::Frame, 0), Width::W8));
    let mut r = f.ins(b, Op::Bin(BinOp::Add, r1.into(), r2.into()));
    for v in [a, raw, own] {
        r = f.ins(b, Op::Bin(BinOp::Add, r.into(), v.into()));
    }
    f.term(b, Term::Ret(r.into()));
    let code = h.compile(&f);
    let mut frame = [0u8; 32];
    (frame[0], frame[16]) = (100, 3);
    let run = h.check(&code, &[0, 10], &frame, &[]);
    assert_eq!(run.ret, 23 + 49 + 10 + 11 + 100);
    assert_eq!(run.calls(), vec![(0, vec![23]), (0, vec![49])]);
}

#[test]
fn floats() {
    let mut h = Harness::new();
    let mut f = Func::new("floats", 8);
    let (b0, lt, ge, join) = (f.block(), f.block(), f.block(), f.block());
    let xb = f.ins(b0, Op::LoadSlot(0));
    let x = f.ins(b0, Op::BitsToFloat(xb.into()));
    let n = f.ins(b0, Op::LoadSlot(1));
    let y = f.ins(b0, Op::IntToFloat(n.into()));
    let c = f.ins(b0, Op::Fconst(1.5f64.to_bits()));
    let s = f.ins(b0, Op::FBin(FBinOp::Mul, x, c));
    let s = f.ins(b0, Op::FBin(FBinOp::Add, s, y));
    // x, y and s are live across the call: doubles go to the native frame
    f.effect(b0, Op::CallRt { helper: h.helper(0, 1), args: vec![n.into()] });
    let d = f.ins(b0, Op::FBin(FBinOp::Sub, y, s)); // the right operand dies: not commutative
    let q = f.ins(b0, Op::FBin(FBinOp::Div, s, d));
    f.effect(b0, Op::Store(Mem::new(Pin::Frame, 8), q.into(), Width::W64));
    let back = f.val(Class::F64);
    f.ins_to(b0, back, Op::Load(Mem::new(Pin::Frame, 8), Width::W64));
    let qi = f.ins(b0, Op::FloatToInt(back));
    f.effect(b0, Op::StoreSlot(4, qi.into()));
    let bits = f.ins(b0, Op::FloatToBits(s));
    f.effect(b0, Op::StoreSlot(5, bits.into()));
    // every float condition as a bit
    let mut m = f.ins(b0, Op::Mov(imm(0)));
    for (i, c) in [FCond::Eq, FCond::Ne, FCond::Lt, FCond::Le, FCond::Gt, FCond::Ge].into_iter().enumerate() {
        let t = f.ins(b0, Op::Set(Test::FCmp(c, x, y)));
        let t = f.ins(b0, Op::Bin(BinOp::Shl, t.into(), imm(i as i64)));
        m = f.ins(b0, Op::Bin(BinOp::Or, m.into(), t.into()));
    }
    f.effect(b0, Op::StoreSlot(6, m.into()));
    f.term(b0, Term::Br(Test::FCmp(FCond::Lt, x, y), Edge::new(lt, &[]), Edge::new(ge, &[])));
    f.term(lt, Term::Jmp(Edge::new(join, &[x.into(), imm(1)])));
    f.term(ge, Term::Br(Test::FCmp(FCond::Eq, x, y), Edge::new(join, &[y.into(), imm(2)]), Edge::new(join, &[s.into(), imm(3)])));
    let (pf, pi) = (f.val(Class::F64), f.val(Class::I64));
    f.param(join, pf);
    f.param(join, pi);
    let e = h.exit(&mut f, 3, &[(7, pi.into())]);
    f.effect(join, Op::Guard(Test::FCmp(FCond::Ne, pf, c), e));
    let r = f.ins(join, Op::FloatToInt(pf));
    let r = f.ins(join, Op::Bin(BinOp::Add, r.into(), pi.into()));
    f.term(join, Term::Ret(r.into()));
    let code = h.compile(&f);

    for (x, n) in [(2.0f64, 10i64), (10.0, 10), (20.5, -3), (f64::NAN, 1), (1.5, 2), (1e300, 5), (-0.0, 0)] {
        let run = h.check(&code, &[x.to_bits(), n as u64], &[], &all());
        let y = n as f64;
        let s = x * 1.5 + y;
        assert_eq!(run.slots[4], float_to_int(s / (y - s)) as u64, "{x} {n}");
        assert_eq!(run.slots[5], s.to_bits(), "{x} {n}");
        let conds = [x == y, x != y, x < y, x <= y, x > y, x >= y];
        assert_eq!(run.slots[6], conds.iter().enumerate().map(|(i, c)| (*c as u64) << i).sum::<u64>(), "{x} {n}");
        let (pf, pi) = if x < y { (x, 1) } else if x == y { (y, 2) } else { (s, 3) };
        if pf != 1.5 {
            assert_eq!(run.ret, (float_to_int(pf) + pi) as u64, "{x} {n}");
        } else {
            assert_eq!((run.ret, run.slots[7]), (exit_ret(3), pi as u64), "{x} {n}");
        }
    }
}

/// Loads and stores of each width, `lea`, shifts by a variable, `neg` / `not`, 64-bit immediates.
fn memory_func(h: &mut Harness) -> Func {
    let mut f = Func::new("memory", 8);
    let b = f.block();
    let x = f.ins(b, Op::LoadSlot(0));
    let n = f.ins(b, Op::LoadSlot(1));
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 0), x.into(), Width::W64));
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 8), x.into(), Width::W32));
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 12), x.into(), Width::W8));
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 16), imm(-2), Width::W64));
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 24), imm(0x1234_5678_9abc_def0), Width::W64));
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 32), imm(0x8765_4321), Width::W32));
    f.effect(b, Op::Store(Mem::new(Pin::Frame, 36), imm(0x1ff), Width::W8));
    let p = f.derived();
    f.ins_to(b, p, Op::Lea(Mem::new(Pin::Frame, 8)));
    let l8 = f.ins(b, Op::Load(Mem::new(p, -8), Width::W8));
    let l32 = f.ins(b, Op::Load(Mem::new(p, -6), Width::W32));
    let l64 = f.ins(b, Op::Load(Mem::new(p, 16), Width::W64));
    f.effect(b, Op::Store(Mem::new(p, 32), l64.into(), Width::W64));
    // through the frame itself: slot 3 by address
    let q = f.ins(b, Op::Lea(Mem::new(Pin::Regs, 16)));
    f.effect(b, Op::Store(Mem::new(q, 8), l32.into(), Width::W64));
    // a call, so that what follows works on values in memory
    f.effect(b, Op::CallRt { helper: h.helper(0, 2), args: vec![l8.into(), l32.into()] });
    let s1 = f.ins(b, Op::Bin(BinOp::Shl, x.into(), n.into()));
    let s2 = f.ins(b, Op::Bin(BinOp::Shr, x.into(), n.into()));
    let s3 = f.ins(b, Op::Bin(BinOp::Sar, x.into(), n.into()));
    let s4 = f.ins(b, Op::Bin(BinOp::Sar, x.into(), imm(3)));
    let s5 = f.ins(b, Op::Bin(BinOp::Shl, imm(1), n.into()));
    let u1 = f.ins(b, Op::Un(UnOp::Neg, x.into()));
    let u2 = f.ins(b, Op::Un(UnOp::Not, n.into()));
    let big = f.ins(b, Op::Bin(BinOp::Add, x.into(), imm(0x1_0000_0000_0000)));
    let sub = f.ins(b, Op::Bin(BinOp::Sub, imm(1000), n.into()));
    let and = f.ins(b, Op::Bin(BinOp::And, x.into(), imm(0x00ff_ff00_ff00_ff00)));
    let mut r = f.ins(b, Op::Mov(l8.into()));
    for v in [l32, l64, s1, s2, s3, s4, s5, u1, u2, big, sub, and] {
        let t = f.ins(b, Op::Bin(BinOp::Mul, r.into(), imm(31)));
        r = f.ins(b, Op::Bin(BinOp::Xor, t.into(), v.into()));
    }
    f.term(b, Term::Ret(r.into()));
    f
}

#[test]
fn memory_and_shifts() {
    let mut h = Harness::new();
    let f = memory_func(&mut h);
    let code = h.compile(&f);
    for (x, n) in [(0x1122_3344_5566_7788u64, 4u64), (u64::MAX, 63), (0x8000_0000_0000_0001, 1), (5, 64), (0, 0)] {
        let run = h.check(&code, &[x, n], &[], &all());
        assert_eq!(run.frame[0..8], x.to_le_bytes());
        assert_eq!(run.frame[8..13], [x as u8, (x >> 8) as u8, (x >> 16) as u8, (x >> 24) as u8, x as u8]);
        assert_eq!(run.frame[16..24], (-2i64).to_le_bytes());
        assert_eq!(run.frame[32..37], [0x21, 0x43, 0x65, 0x87, 0xff]);
        assert_eq!(run.frame[40..48], 0x1234_5678_9abc_def0u64.to_le_bytes());
        assert_eq!(run.slots[3], (x >> 16) & 0xffff_ffff);
        assert_eq!(run.calls(), vec![(0, vec![x & 0xff, (x >> 16) & 0xffff_ffff])]);
    }
}

#[test]
fn checked_emit() {
    // docs/jit.md 4.6: with the check on, every load and store reports its address first
    let mut h = Harness::new();
    let f = memory_func(&mut h);
    let code = h.compile_with(&f, &Options { check_mem: Some(h.check_helper), ..Options::default() });
    let run = h.compare(&code, &[0x1122_3344_5566_7788, 4], &[], &all(), true).unwrap_or_else(|e| panic!("{e}\n{f}"));
    let checks: Vec<(u64, u64)> = run
        .log
        .iter()
        .filter_map(|e| match e {
            Event::Check { addr, kind } => Some((*addr, *kind)),
            _ => None,
        })
        .collect();
    let base = checks[0].0;
    let want = [(0, 256 + 8), (8, 256 + 4), (12, 256 + 1), (16, 256 + 8), (24, 256 + 8), (32, 256 + 4), (36, 256 + 1)];
    assert_eq!(checks[..7], want.map(|(o, k)| (base + o, k)));
    assert_eq!(checks[7..10], [(base, 1), (base + 2, 4), (base + 24, 8)]);
    assert_eq!(checks.len(), 12);
    // the same result as without the checks
    let plain = h.compile(&f);
    assert_eq!(h.run(&plain, &[0x1122_3344_5566_7788, 4], &[]).ret, run.ret);
}

#[test]
fn branches_with_arguments_on_both_edges() {
    let mut h = Harness::new();
    // both edges of a branch go to the same block with different arguments, and to a block
    // with other predecessors (critical edges)
    let mut f = Func::new("edges", 8);
    let (b0, b1, b2, out) = (f.block(), f.block(), f.block(), f.block());
    let x = f.ins(b0, Op::LoadSlot(0));
    let y = f.ins(b0, Op::LoadSlot(1));
    f.term(b0, Term::Br(Test::Cmp(Cond::Lt, x.into(), y.into()), Edge::new(b1, &[x.into(), y.into()]), Edge::new(b1, &[y.into(), x.into()])));
    let (lo, hi) = (f.val(Class::I64), f.val(Class::I64));
    f.param(b1, lo);
    f.param(b1, hi);
    let d = f.ins(b1, Op::Bin(BinOp::Sub, hi.into(), lo.into()));
    f.term(b1, Term::Br(Test::Cmp(Cond::Gt, d.into(), imm(10)), Edge::new(out, &[d.into(), lo.into()]), Edge::new(b2, &[])));
    let d2 = f.ins(b2, Op::Bin(BinOp::Mul, d.into(), imm(100)));
    f.term(b2, Term::Br(Test::Bits(true, d.into(), imm(1)), Edge::new(out, &[hi.into(), d2.into()]), Edge::new(out, &[d2.into(), hi.into()])));
    let (p, q) = (f.val(Class::I64), f.val(Class::I64));
    f.param(out, p);
    f.param(out, q);
    let r = f.ins(out, Op::Bin(BinOp::Shl, p.into(), imm(16)));
    let r = f.ins(out, Op::Bin(BinOp::Or, r.into(), q.into()));
    f.term(out, Term::Ret(r.into()));
    let code = h.compile(&f);
    for (x, y, want) in [(1u64, 50u64, 49 << 16 | 1), (50, 1, 49 << 16 | 1), (3, 6, 6 << 16 | 300), (6, 2, 400 << 16 | 6)] {
        assert_eq!(h.check(&code, &[x, y], &[], &all()).ret, want, "{x} {y}");
    }
}

#[test]
fn verifier_rejects() {
    let h = Harness::new();
    let bad = |f: &Func, what: &str| {
        let e = verify(f, 6).expect_err(what);
        assert!(e.contains(what), "{e}: expected `{what}`");
    };
    let start = |limit: u32| {
        let mut f = Func::new("bad", limit);
        let b = f.block();
        (f, b)
    };

    let (mut f, b) = start(4);
    let x = f.ins(b, Op::LoadSlot(4));
    f.term(b, Term::Ret(x.into()));
    bad(&f, "outside the frame's limit");

    let (mut f, b) = start(4);
    let e = h.exit(&mut f, 0, &[(9, imm(1))]);
    f.term(b, Term::Exit(e));
    bad(&f, "outside the frame's limit");

    let (mut f, b) = start(4);
    let p = f.derived();
    f.ins_to(b, p, Op::Lea(Mem::new(Pin::Vm, 8)));
    f.effect(b, Op::CallRt { helper: 1, args: vec![] });
    let x = f.ins(b, Op::Load(Mem::new(p, 0), Width::W64));
    f.term(b, Term::Ret(x.into()));
    bad(&f, "live across a call");

    let (mut f, b) = start(4);
    let (x, y) = (f.homed(1), f.homed(1));
    f.ins_to(b, x, Op::LoadSlot(0));
    f.ins_to(b, y, Op::LoadSlot(2));
    let r = f.ins(b, Op::Bin(BinOp::Add, x.into(), y.into()));
    f.term(b, Term::Ret(r.into()));
    bad(&f, "same home 1");

    let (mut f, b) = start(4);
    let x = f.homed(1);
    f.ins_to(b, x, Op::LoadSlot(0));
    f.effect(b, Op::StoreSlot(1, imm(5)));
    f.term(b, Term::Ret(x.into()));
    bad(&f, "slot 1 is the home of the live v0");

    let (mut f, b) = start(4);
    let x = f.val(Class::I64);
    let y = f.ins(b, Op::Bin(BinOp::Add, x.into(), imm(1)));
    f.ins_to(b, x, Op::LoadSlot(0));
    f.term(b, Term::Ret(y.into()));
    bad(&f, "does not reach");

    // defined on one path only
    let (mut f, b) = start(4);
    let (l, r, j) = (f.block(), f.block(), f.block());
    let c = f.ins(b, Op::LoadSlot(0));
    f.term(b, Term::Br(Test::Cmp(Cond::Eq, c.into(), imm(0)), l.into(), r.into()));
    let x = f.ins(l, Op::Mov(imm(1)));
    f.term(l, Term::Jmp(j.into()));
    f.term(r, Term::Jmp(j.into()));
    f.term(j, Term::Ret(x.into()));
    bad(&f, "does not reach");

    let (mut f, b) = start(4);
    let x = f.ins(b, Op::Fconst(0));
    f.term(b, Term::Ret(x.into()));
    bad(&f, "not an integer");

    let (mut f, b) = start(4);
    let x = f.ins(b, Op::LoadSlot(0));
    f.ins_to(b, x, Op::LoadSlot(1));
    f.term(b, Term::Ret(x.into()));
    bad(&f, "defined twice");

    let (mut f, b) = start(4);
    let j = f.block();
    let p = f.val(Class::I64);
    f.param(j, p);
    f.term(b, Term::Jmp(j.into()));
    f.term(j, Term::Ret(p.into()));
    bad(&f, "takes 1 arguments");

    let (mut f, b) = start(4);
    f.effect(b, Op::CallRt { helper: 1, args: vec![imm(0); 7] });
    f.term(b, Term::Ret(imm(0)));
    bad(&f, "7 arguments");

    let (mut f, b) = start(4);
    let x = f.ins(b, Op::BinOvf(BinOp::And, imm(1), imm(2), ExitId(0)));
    f.term(b, Term::Ret(x.into()));
    bad(&f, "exit0 does not exist");

    let (mut f, b) = start(4);
    let x = f.ins(b, Op::Bin(BinOp::Shl, imm(1), imm(64)));
    f.term(b, Term::Ret(x.into()));
    bad(&f, "shift count");

    let (mut f, b) = start(4);
    let x = f.ins(b, Op::CallJitMem { cell: Mem::new(Pin::Frame, 8), regs_adv: 8, frame_adv: 16 });
    f.term(b, Term::Ret(x.into()));
    bad(&f, "a call target read from a pin that the call advances");

    let (mut f, b) = start(4);
    let _ = f.ins(b, Op::LoadSlot(0));
    bad(&f, "terminator: missing");

    // and the compiler refuses what the verifier refuses
    let mut jit = Jit::new(1 << 16).unwrap();
    assert!(matches!(jit.compile(&f, &Options::default()), Err(Error::Verify(_))));
}

#[test]
fn code_memory() {
    let mut h = Harness::new();
    let f = fixnum_add(&h);
    // a region of one page fills up; what was compiled before still runs
    let mut jit = Jit::new(4096).unwrap();
    let mut n = 0;
    let err = loop {
        match jit.compile(&f, &Options::default()) {
            Ok(_) => n += 1,
            Err(e) => break e,
        }
        assert!(n < 1000);
    };
    assert_eq!(err, Error::Mem(MemError::Full));
    assert!(n > 5 && jit.mem().used() <= 4096, "{n} functions in {} bytes", jit.mem().used());
    // code on a page that was written to again later (the harness has compiled several things)
    let code = h.compile(&f);
    for _ in 0..50 {
        h.compile(&f);
    }
    assert_eq!(h.run(&code, &[3, 5], &[]).ret, 7);
    // the printer shows what was compiled
    let text = f.to_string();
    assert!(text.contains("v0@0 = load_slot 0") && text.contains("add_ovf v2, v1 exit1"), "{text}");
}
