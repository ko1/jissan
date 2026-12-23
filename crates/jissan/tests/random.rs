//! Random TOSSAN against the reference evaluator, with fixed seeds.
//!
//! Each program has branches, loops with block parameters, helper calls, guards and overflow
//! exits, values with homes (reused once their value is dead) and without, doubles, loads and
//! stores, and keeps many values alive: more than there are registers.  What is compared is in
//! tests/support: the result, every helper call and exit with the frame it saw (the slots of
//! the homed values live across the call among them), the frame and its record at the end.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod support;

use jissan::{Options, Place};
use jissan::tossan::*;
use std::collections::{HashMap, HashSet};
use support::*;

const HOMES: u32 = 40;
const INPUTS: u32 = 8;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len() as u64) as usize]
    }
    fn interesting(&mut self) -> u64 {
        match self.below(8) {
            0 => self.below(16),
            1 => (self.below(16) as i64 - 8) as u64,
            2 => i64::MAX as u64 - self.below(3),
            3 => i64::MIN as u64 + self.below(3),
            4 => 1 << self.below(64),
            5 => self.next() >> 32,
            _ => self.next(),
        }
    }
}

struct G<'a> {
    r: Rng,
    f: Func,
    h: &'a mut Harness,
    ints: Vec<Val>,
    floats: Vec<Val>,
    cur: Block,
    free_homes: Vec<u32>,
    retired: HashSet<Val>,
    def_loop: HashMap<Val, u32>,
    loop_id: u32,
    loops: u32,
    budget: i32,
    depth: u32,
    exits: i64,
    /// Exits store doubles too (the seeds of `random_programs_d`).
    fexits: bool,
    fstores: usize,
}

const CONDS: [Cond; 10] =
    [Cond::Eq, Cond::Ne, Cond::Lt, Cond::Le, Cond::Gt, Cond::Ge, Cond::Ult, Cond::Ule, Cond::Ugt, Cond::Uge];
const FCONDS: [FCond; 6] = [FCond::Eq, FCond::Ne, FCond::Lt, FCond::Le, FCond::Gt, FCond::Ge];
const BINS: [BinOp; 11] =
    [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::And, BinOp::Or, BinOp::Xor, BinOp::Shl, BinOp::Shr, BinOp::Sar, BinOp::Rol, BinOp::Ror];

impl G<'_> {
    /// A new integer value, not yet defined: often with a home.
    fn new_int(&mut self) -> Val {
        let v = match self.free_homes.pop() {
            Some(h) if self.r.chance(45) => self.f.homed(h),
            Some(h) => {
                self.free_homes.push(h);
                self.f.val(Class::I64)
            }
            None => self.f.val(Class::I64),
        };
        self.def_loop.insert(v, self.loop_id);
        v
    }

    fn int(&mut self, op: Op) -> Val {
        let d = self.new_int();
        self.f.ins_to(self.cur, d, op);
        self.ints.push(d);
        d
    }

    fn val(&mut self) -> Val {
        self.r.pick(&self.ints)
    }

    fn opnd(&mut self) -> Opnd {
        match self.r.below(100) {
            0..75 => self.val().into(),
            75..90 => Opnd::Imm(self.r.below(17) as i64 - 8),
            90..95 => Opnd::Imm(self.r.interesting() as i64),
            _ => self.r.pick(&[Pin::Vm, Pin::Regs, Pin::Frame]).into(),
        }
    }

    fn test(&mut self) -> Test {
        match self.r.below(100) {
            0..60 => Test::Cmp(self.r.pick(&CONDS), self.opnd(), self.opnd()),
            60..85 => Test::Bits(self.r.chance(50), self.opnd(), self.opnd()),
            _ if self.floats.is_empty() => Test::Cmp(Cond::Ne, self.opnd(), Opnd::Imm(3)),
            _ => Test::FCmp(self.r.pick(&FCONDS), self.r.pick(&self.floats), self.r.pick(&self.floats)),
        }
    }

    /// An exit that stores some values: to free slots, or a homed value to its home (what a
    /// snapshot does).
    fn exit(&mut self) -> ExitId {
        let mut stores: Vec<(u32, Opnd)> = Vec::new();
        for _ in 0..self.r.below(4) {
            let v = self.val();
            let s = match self.f.info(v).home {
                Some(h) if self.r.chance(50) => (h, v.into()),
                _ => ((EXPL0 as u64 + self.r.below(EXPLN as u64)) as u32, self.opnd()),
            };
            if stores.iter().all(|(slot, _)| *slot != s.0) {
                stores.push(s);
            }
        }
        if self.fexits && !self.floats.is_empty() {
            for _ in 0..self.r.below(3) {
                let s = ((EXPL0 as u64 + self.r.below(EXPLN as u64)) as u32, self.r.pick(&self.floats).into());
                if stores.iter().all(|(slot, _)| *slot != s.0) {
                    stores.push(s);
                    self.fstores += 1;
                }
            }
        }
        self.exits += 1;
        self.h.exit(&mut self.f, self.exits, &stores)
    }

    /// The value is not used from here on, and its home is free for another.
    fn retire(&mut self) {
        let v = self.val();
        if self.def_loop[&v] != self.loop_id || self.ints.len() < 4 {
            return;
        }
        self.ints.retain(|x| *x != v);
        self.retired.insert(v);
        if let Some(h) = self.f.info(v).home {
            self.free_homes.insert(0, h);
        }
    }

    fn stmt(&mut self) {
        self.budget -= 1;
        let b = self.cur;
        match self.r.below(100) {
            0..4 => {
                // a divisor that is not 0, and not -1 under i64::MIN
                let (x, y) = (self.opnd(), self.opnd());
                let t = self.f.ins(b, Op::Bin(BinOp::Shr, y, Opnd::Imm(1 + self.r.below(63) as i64)));
                let mut by: Opnd = self.f.ins(b, Op::Bin(BinOp::Or, t.into(), Opnd::Imm(1))).into();
                let mut x = x;
                match self.r.below(4) {
                    0 => {
                        by = self.f.ins(b, Op::Un(UnOp::Neg, by)).into();
                        x = self.f.ins(b, Op::Bin(BinOp::Sar, x, Opnd::Imm(1))).into();
                    }
                    1 => by = Opnd::Imm([1, 3, -7, 1 << 40][self.r.below(4) as usize]),
                    _ => {}
                }
                let op = self.r.pick(&[BinOp::Div, BinOp::Rem]);
                self.int(Op::Bin(op, x, by));
            }
            4..28 => {
                let op = self.r.pick(&BINS);
                let (x, mut y) = (self.opnd(), self.opnd());
                if let (BinOp::Shl | BinOp::Shr | BinOp::Sar | BinOp::Rol | BinOp::Ror, Opnd::Imm(n)) = (op, y) {
                    y = Opnd::Imm(n & 63);
                }
                self.int(Op::Bin(op, x, y));
            }
            28..36 => {
                let e = self.exit();
                let op = self.r.pick(&[BinOp::Add, BinOp::Sub, BinOp::Mul]);
                let (x, y) = (self.opnd(), self.opnd());
                self.int(Op::BinOvf(op, x, y, e));
            }
            36..42 => {
                // mostly passes
                let e = self.exit();
                let t = if self.r.chance(85) {
                    Test::Cmp(Cond::Ne, self.val().into(), Opnd::Imm(self.r.interesting() as i64))
                } else {
                    self.test()
                };
                self.f.effect(b, Op::Guard(t, e));
            }
            42..48 => {
                let t = self.test();
                self.int(Op::Set(t));
            }
            48..52 => {
                let (op, x) = (self.r.pick(&[UnOp::Neg, UnOp::Not]), self.opnd());
                self.int(Op::Un(op, x));
            }
            52..55 => {
                let x = self.opnd();
                self.int(Op::Mov(x));
            }
            55..60 => {
                let (s, x) = (EXPL0 as u32 + self.r.below(EXPLN as u64) as u32, self.opnd());
                self.f.effect(b, Op::StoreSlot(s, x));
            }
            60..64 => {
                let s = if self.r.chance(50) { HOMES + self.r.below(INPUTS as u64) as u32 } else { EXPL0 as u32 + self.r.below(EXPLN as u64) as u32 };
                self.int(Op::LoadSlot(s));
            }
            64..67 => {
                // a value to its own home ahead of a call that reads the frame
                let v = self.val();
                if let Some(h) = self.f.info(v).home {
                    self.f.effect(b, Op::StoreSlot(h, v.into()));
                }
            }
            67..72 => {
                let w = self.r.pick(&[Width::W8, Width::W32, Width::W64]);
                let m = Mem::new(Pin::Frame, self.r.below(FRAME_BYTES as u64 - 8) as i32);
                if self.r.chance(50) {
                    let x = self.opnd();
                    self.f.effect(b, Op::Store(m, x, w));
                } else {
                    self.int(Op::Load(m, w));
                }
            }
            72..75 => {
                // through a derived address: used at once, never across a call
                let p = self.f.derived();
                let off = self.r.below(FRAME_BYTES as u64 - 16) as i32;
                self.f.ins_to(b, p, Op::Lea(Mem::new(Pin::Frame, off)));
                if self.r.chance(50) {
                    let x = self.opnd();
                    self.f.effect(b, Op::Store(Mem::new(p, 8), x, Width::W64));
                } else {
                    self.int(Op::Load(Mem::new(p, 4), Width::W32));
                }
            }
            75..87 => {
                let (kind, n) = (self.r.below(3) as u32, self.r.below(7) as usize);
                let args = (0..n).map(|_| self.opnd()).collect();
                let helper = self.h.helper(kind, n);
                if self.r.chance(80) {
                    self.int(Op::CallRt { helper, args });
                } else {
                    self.f.effect(b, Op::CallRt { helper, args });
                }
            }
            87..95 => {
                let op = match self.r.below(5) {
                    _ if self.floats.len() < 2 => Op::IntToFloat(self.opnd()),
                    4 => Op::FSqrt(self.r.pick(&self.floats)),
                    0 => Op::IntToFloat(self.opnd()),
                    1 => {
                        let x = self.r.pick(&self.floats);
                        self.int(Op::FloatToInt(x));
                        return;
                    }
                    _ => {
                        let op = self.r.pick(&[FBinOp::Add, FBinOp::Sub, FBinOp::Mul, FBinOp::Div]);
                        Op::FBin(op, self.r.pick(&self.floats), self.r.pick(&self.floats))
                    }
                };
                let d = self.f.ins(b, op);
                self.floats.push(d);
            }
            _ => self.retire(),
        }
    }

    fn restore(&mut self, saved: &(Vec<Val>, Vec<Val>)) {
        self.ints = saved.0.iter().copied().filter(|v| !self.retired.contains(v)).collect();
        self.floats = saved.1.clone();
    }

    /// Arguments for the parameters of a join: integers, then one double if `float`.
    fn args(&mut self, n: usize, float: bool) -> Vec<Opnd> {
        let mut a: Vec<Opnd> = (0..n).map(|_| self.opnd()).collect();
        if float {
            a.push(self.r.pick(&self.floats).into());
        }
        a
    }

    fn params(&mut self, b: Block, n: usize, float: bool) {
        for _ in 0..n {
            let p = self.new_int();
            self.f.param(b, p);
            self.ints.push(p);
        }
        if float {
            let p = self.f.val(Class::F64);
            self.f.param(b, p);
            self.floats.push(p);
        }
    }

    fn branch(&mut self) {
        let t = self.test();
        let join = self.f.block();
        let (n, float) = (self.r.below(4) as usize, !self.floats.is_empty() && self.r.chance(30));
        if self.r.chance(25) {
            // both edges straight to the join
            let (a1, a2) = (self.args(n, float), self.args(n, float));
            self.f.term(self.cur, Term::Br(t, Edge { to: join, args: a1 }, Edge { to: join, args: a2 }));
        } else {
            let (yes, no) = (self.f.block(), self.f.block());
            self.f.term(self.cur, Term::Br(t, yes.into(), no.into()));
            let saved = (self.ints.clone(), self.floats.clone());
            for arm in [yes, no] {
                self.cur = arm;
                self.body();
                let args = self.args(n, float);
                self.f.term(self.cur, Term::Jmp(Edge { to: join, args }));
                self.restore(&saved);
            }
        }
        self.cur = join;
        self.params(join, n, float);
    }

    fn a_loop(&mut self) {
        let (head, body, out) = (self.f.block(), self.f.block(), self.f.block());
        let (n, float) = (self.r.below(4) as usize, !self.floats.is_empty() && self.r.chance(30));
        let mut init = vec![Opnd::Imm(0)];
        init.extend(self.args(n, float));
        self.f.term(self.cur, Term::Jmp(Edge { to: head, args: init }));
        let outer = self.loop_id;
        self.loops += 1;
        self.loop_id = self.loops;
        let i = self.f.val(Class::I64);
        self.f.param(head, i);
        self.params(head, n, float);
        let turns = Opnd::Imm(1 + self.r.below(4) as i64);
        self.f.term(head, Term::Br(Test::Cmp(Cond::Lt, i.into(), turns), body.into(), out.into()));
        let saved = (self.ints.clone(), self.floats.clone());
        self.cur = body;
        self.body();
        let i2 = self.f.ins(self.cur, Op::Bin(BinOp::Add, i.into(), Opnd::Imm(1)));
        let mut next = vec![i2.into()];
        next.extend(self.args(n, float));
        self.f.term(self.cur, Term::Jmp(Edge { to: head, args: next }));
        self.restore(&saved);
        self.loop_id = outer;
        self.cur = out;
    }

    fn body(&mut self) {
        self.depth += 1;
        for _ in 0..1 + self.r.below(8) {
            if self.budget <= 0 {
                break;
            }
            match self.r.below(100) {
                0..10 if self.depth < 4 => self.branch(),
                10..16 if self.depth < 4 => self.a_loop(),
                _ => self.stmt(),
            }
        }
        self.depth -= 1;
    }
}

fn generate(h: &mut Harness, seed: u64, fexits: bool) -> (Func, usize) {
    let mut g = G {
        fexits,
        fstores: 0,
        r: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
        f: Func::new(&format!("random{seed}"), NSLOTS as u32),
        h,
        ints: Vec::new(),
        floats: Vec::new(),
        cur: Block(0),
        free_homes: (0..HOMES).collect(),
        retired: HashSet::new(),
        def_loop: HashMap::new(),
        loop_id: 0,
        loops: 0,
        budget: 0,
        depth: 0,
        exits: 0,
    };
    g.cur = g.f.block();
    g.budget = 20 + g.r.below(100) as i32;
    for i in 0..INPUTS {
        g.int(Op::LoadSlot(HOMES + i));
    }
    // values that are at home from the start
    for _ in 0..g.r.below(4) {
        let h = g.free_homes.pop().unwrap();
        let v = g.f.homed(h);
        g.def_loop.insert(v, 0);
        g.f.ins_to(g.cur, v, Op::LoadSlot(h));
        g.ints.push(v);
    }
    // More doubles than float registers, alive to the end: some are in the native frame.
    let many: Vec<Val> = if fexits && g.r.chance(50) {
        (0..17)
            .map(|_| {
                let x = g.opnd();
                g.f.ins(g.cur, Op::IntToFloat(x))
            })
            .collect()
    } else {
        Vec::new()
    };
    g.floats.extend(&many);
    while g.budget > 0 {
        g.body();
    }
    if !many.is_empty() {
        let stores: Vec<(u32, Opnd)> = many.iter().take(EXPLN).enumerate().map(|(i, v)| ((EXPL0 + i) as u32, (*v).into())).collect();
        g.exits += 1;
        g.fstores += stores.len();
        let e = g.h.exit(&mut g.f, g.exits, &stores);
        let t = g.test();
        g.f.effect(g.cur, Op::Guard(t, e));
    }
    if g.r.chance(10) {
        let e = g.exit();
        g.f.term(g.cur, Term::Exit(e));
    } else {
        let x = g.opnd();
        g.f.term(g.cur, Term::Ret(x));
    }
    (g.f, g.fstores)
}

fn run_seeds(seeds: std::ops::Range<u64>) {
    run(seeds, false);
}

/// `fexits`: the exits store doubles too, and exits were taken whose stubs have one in a float
/// register, and one in the native frame.
fn run(seeds: std::ops::Range<u64>, fexits: bool) {
    let mut h = Harness::new();
    let checked: Vec<usize> = (HOMES as usize..NSLOTS).collect();
    let (mut exits, mut calls, mut bytes) = (0, 0, 0);
    let (mut in_reg, mut in_frame) = (0, 0);
    for seed in seeds {
        let (f, fstores) = generate(&mut h, seed, fexits);
        assert!(fexits || fstores == 0);
        let check_mem = seed % 5 == 0;
        let opts = Options { check_mem: check_mem.then_some(h.check_helper), ..Options::default() };
        let code = h.compile_with(&f, &opts);
        bytes += code.bytes.len();
        let mut r = Rng(seed ^ 0xABCD_EF01_2345_6789);
        for input in 0..4 {
            let slots: Vec<u64> = (0..NSLOTS).map(|_| if input == 0 { r.below(8) } else { r.interesting() }).collect();
            let frame: Vec<u8> = (0..FRAME_BYTES).map(|_| r.next() as u8).collect();
            match h.compare(&code, &slots, &frame, &checked, check_mem) {
                Ok(run) => {
                    for e in run.exits() {
                        // (stub numbers are not known here: the places of the exit's stubs)
                        let of = |p: fn(&Place) -> bool| code.stubs.iter().filter(|st| f.exits[st.exit.0 as usize].arg as u64 == e).flat_map(|st| &st.moves).filter(|m| p(&m.1)).count();
                        in_reg += of(|p| matches!(p, Place::Xmm(_)));
                        in_frame += of(|p| matches!(p, Place::StackF64(_)));
                    }
                    exits += run.exits().len();
                    calls += run.calls().len();
                }
                Err(e) => panic!("seed {seed}, input {input}: {e}\nslots {slots:x?}\n{f}"),
            }
        }
    }
    // the programs did something
    assert!(exits > 20 && calls > 200 && bytes > 10_000, "{exits} exits, {calls} calls, {bytes} bytes");
    assert!(!fexits || (in_reg > 20 && in_frame > 20), "{in_reg} doubles in registers, {in_frame} in the frame at exits taken");
}

#[test]
fn random_programs_a() {
    run_seeds(0..400);
}

#[test]
fn random_programs_b() {
    run_seeds(400..800);
}

#[test]
fn random_programs_c() {
    run_seeds(800..1200);
}

#[test]
fn random_programs_d() {
    run(1200..1700, true);
}
