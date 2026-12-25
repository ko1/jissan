//! Test support: a reference evaluator of TOSSAN, and a harness that runs compiled TOSSAN and compares
//! the two (the result, every helper call with its arguments and the frame it saw, the frame at
//! the end).
//!
//! The helpers are Rust functions that keep their state in a thread-local `World`; generated
//! code reaches them through a wrapper that afterwards overwrites every caller-saved register,
//! so a value wrongly kept in a register across a call shows.

#![allow(dead_code)]

use jissan::tossan::*;
use jissan::live::Liveness;
use jissan::x64::asm::*;
use jissan::{Code, Jit, Options, Place, SAVED_WORDS, XMM_WORD};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub const NSLOTS: usize = 64;
pub const FRAME_BYTES: usize = 64;
/// The slots the helpers of kind 1 and 2 touch.
pub const EXPL0: usize = 48;
pub const EXPLN: usize = 16;

pub fn mix(args: &[u64]) -> u64 {
    args.iter().fold(0x9E37_79B9_7F4A_7C15, |h, a| (h ^ a).wrapping_mul(0x1_0000_01B3).rotate_left(17))
}

pub fn exit_ret(arg: u64) -> u64 {
    0xE000_0000 + arg
}

// ---- what a helper does, for the real frame and for the model ----

pub trait Env {
    fn slot(&self, i: usize) -> u64;
    fn set_slot(&mut self, i: usize, v: u64);
}

/// Kind 0: a pure function of the arguments.  Kind 1: writes argument 2 to a slot chosen by
/// argument 1 and returns what was there (a helper that changes the frame).  Kind 2: reads
/// such a slot.
pub fn helper_sem(kind: u32, args: &[u64], env: &mut dyn Env) -> u64 {
    let arg = |i: usize| args.get(i).copied().unwrap_or(0);
    let slot = EXPL0 + arg(1) as usize % EXPLN;
    match kind {
        0 => mix(args),
        1 => {
            let old = env.slot(slot);
            env.set_slot(slot, arg(2));
            old
        }
        _ => env.slot(slot) ^ mix(args),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    Call { kind: u32, args: Vec<u64>, slots: Vec<u64>, must: Vec<(usize, u64)> },
    Exit { arg: u64, slots: Vec<u64>, must: Vec<(usize, u64)> },
    Check { addr: u64, kind: u64 },
}

// ---- the real side ----

pub struct World {
    pub slots: Vec<Cell<u64>>,
    pub frame: Vec<Cell<u8>>,
    pub log: RefCell<Vec<Event>>,
}

impl World {
    fn snapshot(&self) -> Vec<u64> {
        self.slots.iter().map(|c| c.get()).collect()
    }
}

impl Env for &World {
    fn slot(&self, i: usize) -> u64 {
        self.slots[i].get()
    }
    fn set_slot(&mut self, i: usize, v: u64) {
        self.slots[i].set(v)
    }
}

thread_local! {
    static WORLD: RefCell<Option<Rc<World>>> = const { RefCell::new(None) };
}

fn world() -> Rc<World> {
    WORLD.with(|w| w.borrow().clone().expect("no world"))
}

extern "sysv64" fn helper<const K: u32, const N: usize>(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> u64 {
    let w = world();
    let args = [a, b, c, d, e, f][..N].to_vec();
    let slots = w.snapshot();
    let r = helper_sem(K, &args, &mut &*w);
    w.log.borrow_mut().push(Event::Call { kind: K, args, slots, must: Vec::new() });
    r
}

thread_local! {
    /// By stub number: the exit's argument, the stub's moves.
    static STUBS: RefCell<Vec<(u64, Vec<(u32, Place)>)>> = const { RefCell::new(Vec::new()) };
}

/// Does the stub's stores from the saved registers, as the backend says an exit's helper must.
#[allow(unsafe_code)]
extern "sysv64" fn exit_helper(vm: u64, stub: u64, saved: *const u64) -> u64 {
    let w = world();
    let (arg, moves) = STUBS.with(|s| s.borrow()[stub as usize].clone());
    let vals: Vec<(u32, u64)> = moves
        .iter()
        .map(|&(slot, p)| {
            let v = match p {
                // the words the stub's code pushed, and the native frame above them
                Place::Reg(n) => unsafe { *saved.add(n as usize) },
                Place::Stack(k) | Place::StackF64(k) => unsafe { *saved.add(SAVED_WORDS + k as usize) },
                Place::Xmm(n) => unsafe { *saved.add(XMM_WORD + n as usize) },
                Place::Slot(s) => w.slots[s as usize].get(),
                Place::Imm(i) => i as u64,
                Place::Pin(Pin::Vm) => vm,
                Place::Pin(Pin::Regs) => w.slots.as_ptr() as u64,
                Place::Pin(Pin::Frame) => w.frame.as_ptr() as u64,
            };
            (slot, v)
        })
        .collect();
    vals.iter().for_each(|&(slot, v)| w.slots[slot as usize].set(v));
    w.log.borrow_mut().push(Event::Exit { arg, slots: w.snapshot(), must: Vec::new() });
    exit_ret(arg)
}

extern "sysv64" fn check_helper(_vm: u64, addr: u64, kind: u64) {
    world().log.borrow_mut().push(Event::Check { addr, kind });
}

fn helper_fn(kind: u32, nargs: usize) -> usize {
    macro_rules! table {
        ($($k:literal)*) => {
            match (kind, nargs) {
                $(($k, 0) => helper::<$k, 0> as *const () as usize, ($k, 1) => helper::<$k, 1> as *const () as usize,
                  ($k, 2) => helper::<$k, 2> as *const () as usize, ($k, 3) => helper::<$k, 3> as *const () as usize,
                  ($k, 4) => helper::<$k, 4> as *const () as usize, ($k, 5) => helper::<$k, 5> as *const () as usize,
                  ($k, 6) => helper::<$k, 6> as *const () as usize,)*
                _ => panic!("no helper {kind}/{nargs}"),
            }
        };
    }
    table!(0 1 2)
}

pub struct Harness {
    pub jit: Jit,
    /// wrapper address -> (kind, number of arguments)
    helpers: HashMap<usize, (u32, usize)>,
    /// entry -> the TOSSAN it was compiled from (for `call_jit` in the model)
    funcs: HashMap<usize, Func>,
    pub exit_helper: usize,
    pub check_helper: usize,
}

pub struct Run {
    pub ret: u64,
    pub log: Vec<Event>,
    pub slots: Vec<u64>,
    pub frame: Vec<u8>,
}

impl Run {
    /// The (kind, arguments) of the helper calls and the arguments of the exits, in order.
    pub fn calls(&self) -> Vec<(u32, Vec<u64>)> {
        self.log
            .iter()
            .filter_map(|e| match e {
                Event::Call { kind, args, .. } => Some((*kind, args.clone())),
                _ => None,
            })
            .collect()
    }
    pub fn exits(&self) -> Vec<u64> {
        self.log
            .iter()
            .filter_map(|e| match e {
                Event::Exit { arg, .. } => Some(*arg),
                _ => None,
            })
            .collect()
    }
}

impl Harness {
    pub fn new() -> Harness {
        let mut h = Harness {
            jit: Jit::new(16 << 20).unwrap(),
            helpers: HashMap::new(),
            funcs: HashMap::new(),
            exit_helper: 0,
            check_helper: 0,
        };
        h.exit_helper = h.wrap(exit_helper as *const () as usize);
        h.check_helper = h.wrap(check_helper as *const () as usize);
        h
    }

    /// Code that calls `target` and then fills every caller-saved register but `rax` with junk.
    /// It traps if generated code calls it with a stack that is not aligned as System V asks.
    fn wrap(&mut self, target: usize) -> usize {
        let mut a = Asm::new();
        a.push(RBP);
        let aligned = a.label();
        a.mov_rr(RAX, RSP);
        a.test_ri(RAX, 15);
        a.jcc(CC::E, aligned);
        a.ud2();
        a.bind(aligned);
        a.movabs(RAX, target as i64);
        a.call_r(RAX);
        for (i, r) in [RCX, RDX, RSI, RDI, R8, R9, R10, R11].into_iter().enumerate() {
            a.movabs(r, 0x0BAD_0000_0000_0000 + i as i64);
        }
        for i in 0..16 {
            a.movq_xr(Xmm(i), RCX);
        }
        a.pop(RBP);
        a.ret();
        self.jit.install(&a.finish().unwrap()).unwrap()
    }

    /// The address of a helper of `kind` taking `nargs` arguments, for `Op::CallRt`.
    pub fn helper(&mut self, kind: u32, nargs: usize) -> usize {
        if let Some((&a, _)) = self.helpers.iter().find(|(_, v)| **v == (kind, nargs)) {
            return a;
        }
        let a = self.wrap(helper_fn(kind, nargs));
        self.helpers.insert(a, (kind, nargs));
        a
    }

    /// An exit that stores `stores` and reports `arg`.
    pub fn exit(&self, f: &mut Func, arg: i64, stores: &[(u32, Opnd)]) -> ExitId {
        f.exit(Exit { helper: self.exit_helper, arg, stores: stores.to_vec() })
    }

    pub fn compile(&mut self, f: &Func) -> Code {
        self.compile_with(f, &Options::default())
    }

    pub fn compile_with(&mut self, f: &Func, opts: &Options) -> Code {
        let opts = &Options { stub_base: STUBS.with(|s| s.borrow().len() as u64), ..*opts };
        let code = self.jit.compile(f, opts).unwrap_or_else(|e| panic!("{e}\n{f}"));
        STUBS.with(|s| s.borrow_mut().extend(code.stubs.iter().map(|st| (f.exits[st.exit.0 as usize].arg as u64, st.moves.clone()))));
        self.funcs.insert(code.entry, f.clone());
        code
    }

    fn new_world(slots: &[u64], frame: &[u8]) -> Rc<World> {
        let mut s = slots.to_vec();
        s.resize(NSLOTS, 0);
        let mut fr = frame.to_vec();
        fr.resize(FRAME_BYTES, 0);
        Rc::new(World {
            slots: s.into_iter().map(Cell::new).collect(),
            frame: fr.into_iter().map(Cell::new).collect(),
            log: RefCell::new(Vec::new()),
        })
    }

    /// Runs the compiled code only.
    pub fn run_world(&self, entry: usize, w: &Rc<World>) -> Run {
        WORLD.with(|x| *x.borrow_mut() = Some(w.clone()));
        let (vm, regs, frame) = (Rc::as_ptr(w) as usize, w.slots.as_ptr() as usize, w.frame.as_ptr() as usize);
        // The one place the tests enter generated code.
        #[allow(unsafe_code)]
        let ret = unsafe { self.jit.mem().enter(entry, vm, regs, frame) };
        WORLD.with(|x| *x.borrow_mut() = None);
        Run {
            ret,
            log: w.log.borrow().clone(),
            slots: w.snapshot(),
            frame: w.frame.iter().map(|c| c.get()).collect(),
        }
    }

    pub fn run(&self, code: &Code, slots: &[u64], frame: &[u8]) -> Run {
        self.run_world(code.entry, &Self::new_world(slots, frame))
    }

    /// Runs the compiled code and the reference evaluator on the same input and compares them.
    /// `checked`: the slots whose content is defined at every call and at the end (no value has
    /// its home there).  Returns the real run, or what differs.
    pub fn compare(&self, code: &Code, slots: &[u64], frame: &[u8], checked: &[usize], check_mem: bool) -> Result<Run, String> {
        let w = Self::new_world(slots, frame);
        let mut m = Model {
            h: self,
            slots: w.snapshot(),
            frame: w.frame.iter().map(|c| c.get()).collect(),
            log: Vec::new(),
            regs_addr: w.slots.as_ptr() as u64,
            frame_addr: w.frame.as_ptr() as u64,
            vm_addr: Rc::as_ptr(&w) as u64,
            check_mem,
            fuel: 2_000_000,
        };
        let want = m.eval(&self.funcs[&code.entry], 0, 0);
        let got = self.run_world(code.entry, &w);
        if got.ret != want {
            return Err(format!("result: compiled {:#x}, evaluator {:#x}", got.ret, want));
        }
        if got.log.len() != m.log.len() {
            return Err(format!("{} events compiled, {} evaluated", got.log.len(), m.log.len()));
        }
        let slots_eq = |n: usize, real: &[u64], model: &[u64], must: &[(usize, u64)]| -> Result<(), String> {
            for &i in checked {
                if real[i] != model[i] {
                    return Err(format!("event {n}: slot {i} is {:#x}, evaluator {:#x}", real[i], model[i]));
                }
            }
            for &(i, v) in must {
                if real[i] != v {
                    return Err(format!("event {n}: slot {i} is {:#x}, must be {v:#x}", real[i]));
                }
            }
            Ok(())
        };
        for (n, (g, e)) in got.log.iter().zip(&m.log).enumerate() {
            match (g, e) {
                (Event::Call { kind, args, slots, .. }, Event::Call { kind: k, args: a, slots: s, must })
                    if kind == k && args == a =>
                {
                    slots_eq(n, slots, s, must)?
                }
                (Event::Exit { arg, slots, .. }, Event::Exit { arg: a, slots: s, must }) if arg == a => {
                    slots_eq(n, slots, s, must)?
                }
                (Event::Check { .. }, Event::Check { .. }) if g == e => {}
                _ => return Err(format!("event {n}: compiled {g:x?}\nevaluator {e:x?}")),
            }
        }
        slots_eq(usize::MAX, &got.slots, &m.slots, &[])?;
        if got.frame != m.frame {
            return Err(format!("frame record: compiled {:x?}, evaluator {:x?}", got.frame, m.frame));
        }
        Ok(got)
    }

    /// `compare`, panicking with the TOSSAN if they differ.
    pub fn check(&self, code: &Code, slots: &[u64], frame: &[u8], checked: &[usize]) -> Run {
        match self.compare(code, slots, frame, checked, false) {
            Ok(r) => r,
            Err(e) => panic!("{e}\n{}", self.funcs[&code.entry]),
        }
    }
}

// ---- the reference evaluator ----

pub struct Model<'a> {
    h: &'a Harness,
    pub slots: Vec<u64>,
    pub frame: Vec<u8>,
    pub log: Vec<Event>,
    regs_addr: u64,
    frame_addr: u64,
    vm_addr: u64,
    check_mem: bool,
    fuel: u64,
}

impl Env for Model<'_> {
    fn slot(&self, i: usize) -> u64 {
        self.slots[i]
    }
    fn set_slot(&mut self, i: usize, v: u64) {
        self.slots[i] = v
    }
}

fn width(w: Width) -> usize {
    match w {
        Width::W8 => 1,
        Width::W32 => 4,
        Width::W64 => 8,
    }
}

pub fn float_to_int(x: f64) -> i64 {
    if x.is_nan() || x >= 9223372036854775808.0 || x < -9223372036854775808.0 { i64::MIN } else { x as i64 }
}

struct Frame<'f> {
    f: &'f Func,
    vals: Vec<u64>,
    /// in slots / bytes
    regs_off: usize,
    frame_off: usize,
}

impl Model<'_> {
    /// (is it a slot, index): the address must be in the frame or its record.
    fn place(&self, addr: u64) -> (bool, usize) {
        let r = addr.wrapping_sub(self.regs_addr) as usize;
        let f = addr.wrapping_sub(self.frame_addr) as usize;
        if r < 8 * NSLOTS {
            (true, r)
        } else if f < FRAME_BYTES {
            (false, f)
        } else {
            panic!("the TOSSAN reads or writes {addr:#x}: outside the frame and its record")
        }
    }

    fn load(&self, addr: u64, n: usize) -> u64 {
        (0..n).fold(0, |v, i| {
            let byte = match self.place(addr + i as u64) {
                (true, r) => (self.slots[r / 8] >> (8 * (r % 8))) as u8,
                (false, f) => self.frame[f],
            };
            v | (byte as u64) << (8 * i)
        })
    }

    fn store(&mut self, addr: u64, n: usize, v: u64) {
        for i in 0..n {
            let byte = (v >> (8 * i)) as u8;
            match self.place(addr + i as u64) {
                (true, r) => {
                    let sh = 8 * (r % 8);
                    self.slots[r / 8] = self.slots[r / 8] & !(0xff << sh) | (byte as u64) << sh;
                }
                (false, f) => self.frame[f] = byte,
            }
        }
    }

    fn opnd(&self, fr: &Frame, o: Opnd) -> u64 {
        match o {
            Opnd::Val(v) => fr.vals[v.0 as usize],
            Opnd::Imm(i) => i as u64,
            Opnd::Pin(Pin::Regs) => self.regs_addr + 8 * fr.regs_off as u64,
            Opnd::Pin(Pin::Frame) => self.frame_addr + fr.frame_off as u64,
            Opnd::Pin(Pin::Vm) => self.vm_addr,
        }
    }

    fn test(&self, fr: &Frame, t: &Test) -> bool {
        match *t {
            Test::Cmp(c, _, _) | Test::CmpMem(c, _, _) => {
                let (a, b) = match *t {
                    Test::Cmp(_, a, b) => (self.opnd(fr, a), self.opnd(fr, b)),
                    Test::CmpMem(_, a, m) => (self.opnd(fr, a), self.load(self.opnd(fr, m.base).wrapping_add(m.disp as i64 as u64), 8)),
                    _ => unreachable!(),
                };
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
            Test::Bits(nz, a, b) => (self.opnd(fr, a) & self.opnd(fr, b) != 0) == nz,
            Test::FCmp(c, a, b) => {
                let (a, b) = (f64::from_bits(fr.vals[a.0 as usize]), f64::from_bits(fr.vals[b.0 as usize]));
                match c {
                    FCond::Eq => a == b,
                    FCond::Ne => a != b,
                    FCond::Lt => a < b,
                    FCond::Le => a <= b,
                    FCond::Gt => a > b,
                    FCond::Ge => a >= b,
                }
            }
        }
    }

    fn exit(&mut self, fr: &Frame, e: ExitId) -> u64 {
        let exit = &fr.f.exits[e.0 as usize];
        let stores: Vec<(usize, u64)> =
            exit.stores.iter().map(|&(s, o)| (fr.regs_off + s as usize, self.opnd(fr, o))).collect();
        for &(s, v) in &stores {
            self.slots[s] = v;
        }
        assert_eq!(exit.helper, self.h.exit_helper, "the model knows one exit helper");
        self.log.push(Event::Exit { arg: exit.arg as u64, slots: self.slots.clone(), must: stores });
        exit_ret(exit.arg as u64)
    }

    /// The homed values live across each call must be in their slots when the helper runs.
    fn must(&self, fr: &Frame, across: &[Val]) -> Vec<(usize, u64)> {
        across
            .iter()
            .filter_map(|v| fr.f.info(*v).home.map(|h| (fr.regs_off + h as usize, fr.vals[v.0 as usize])))
            .collect()
    }

    pub fn eval(&mut self, f: &Func, regs_off: usize, frame_off: usize) -> u64 {
        let live = Liveness::new(f);
        let mut across: HashMap<(u32, usize), Vec<Val>> = HashMap::new();
        for &b in &live.order {
            live.walk(f, b, &mut |i, after| {
                if f.bd(b).insts[i].op.is_call() {
                    across.insert((b.0, i), after.iter().map(Val).collect());
                }
            });
        }
        let mut fr = Frame { f, vals: vec![0; f.vals.len()], regs_off, frame_off };
        let mut b = Block(0);
        loop {
            let bd = f.bd(b);
            for (i, inst) in bd.insts.iter().enumerate() {
                self.fuel = self.fuel.checked_sub(1).expect("the evaluator ran out of fuel");
                let o = |m: &Self, x: Opnd| m.opnd(&fr, x);
                let fl = |v: Val| f64::from_bits(fr.vals[v.0 as usize]);
                let r: Option<u64> = match &inst.op {
                    Op::Mov(a) => Some(o(self, *a)),
                    Op::Fconst(bits) => Some(*bits),
                    Op::Bin(op, x, y) => {
                        let (x, y) = (o(self, *x), o(self, *y));
                        Some(match op {
                            BinOp::Add => x.wrapping_add(y),
                            BinOp::Sub => x.wrapping_sub(y),
                            BinOp::Mul => x.wrapping_mul(y),
                            BinOp::And => x & y,
                            BinOp::Or => x | y,
                            BinOp::Xor => x ^ y,
                            BinOp::Shl => x << (y & 63),
                            BinOp::Shr => x >> (y & 63),
                            BinOp::Sar => ((x as i64) >> (y & 63)) as u64,
                            BinOp::Rol => x.rotate_left((y & 63) as u32),
                            BinOp::Ror => x.rotate_right((y & 63) as u32),
                            BinOp::Div => (x as i64 / y as i64) as u64,
                            BinOp::Rem => (x as i64 % y as i64) as u64,
                        })
                    }
                    Op::BinOvf(op, x, y, e) => {
                        let (x, y) = (o(self, *x) as i64, o(self, *y) as i64);
                        let r = match op {
                            BinOp::Add => x.checked_add(y),
                            BinOp::Sub => x.checked_sub(y),
                            _ => x.checked_mul(y),
                        };
                        match r {
                            Some(r) => Some(r as u64),
                            None => return self.exit(&fr, *e),
                        }
                    }
                    Op::Un(UnOp::Neg, x) => Some((o(self, *x) as i64).wrapping_neg() as u64),
                    Op::Un(UnOp::Not, x) => Some(!o(self, *x)),
                    Op::Lea(m) => Some(o(self, m.base).wrapping_add(m.disp as i64 as u64)),
                    Op::Load(m, w) => {
                        let addr = o(self, m.base).wrapping_add(m.disp as i64 as u64);
                        if self.check_mem {
                            self.log.push(Event::Check { addr, kind: width(*w) as u64 });
                        }
                        Some(self.load(addr, width(*w)))
                    }
                    Op::Store(m, v, w) => {
                        let (addr, v) = (o(self, m.base).wrapping_add(m.disp as i64 as u64), o(self, *v));
                        if self.check_mem {
                            self.log.push(Event::Check { addr, kind: 256 + width(*w) as u64 });
                        }
                        self.store(addr, width(*w), v);
                        None
                    }
                    Op::AddMem(m, i) => {
                        let addr = o(self, m.base).wrapping_add(m.disp as i64 as u64);
                        let v = self.load(addr, 8).wrapping_add(*i as i64 as u64);
                        self.store(addr, 8, v);
                        None
                    }
                    Op::LoadSlot(s) => Some(self.slots[regs_off + *s as usize]),
                    Op::StoreSlot(s, v) => {
                        self.slots[regs_off + *s as usize] = o(self, *v);
                        None
                    }
                    Op::Set(t) => Some(self.test(&fr, t) as u64),
                    Op::Guard(t, e) => {
                        if !self.test(&fr, t) {
                            return self.exit(&fr, *e);
                        }
                        None
                    }
                    Op::FBin(op, x, y) => {
                        let (x, y) = (fl(*x), fl(*y));
                        Some(
                            match op {
                                FBinOp::Add => x + y,
                                FBinOp::Sub => x - y,
                                FBinOp::Mul => x * y,
                                FBinOp::Div => x / y,
                            }
                            .to_bits(),
                        )
                    }
                    Op::FSqrt(x) => Some(fl(*x).sqrt().to_bits()),
                    Op::IntToFloat(x) => Some((o(self, *x) as i64 as f64).to_bits()),
                    Op::FloatToInt(x) => Some(float_to_int(fl(*x)) as u64),
                    Op::BitsToFloat(x) => Some(o(self, *x)),
                    Op::FloatToBits(x) => Some(fr.vals[x.0 as usize]),
                    Op::CallRt { helper, args } => {
                        let (kind, n) = self.h.helpers[helper];
                        assert_eq!(n, args.len());
                        let args: Vec<u64> = args.iter().map(|a| o(self, *a)).collect();
                        let must = self.must(&fr, &across[&(b.0, i)]);
                        let slots = self.slots.clone();
                        let r = helper_sem(kind, &args, self);
                        self.log.push(Event::Call { kind, args, slots, must });
                        Some(r)
                    }
                    Op::CallJit { regs_adv, frame_adv, .. } | Op::CallJitMem { regs_adv, frame_adv, .. } => {
                        let target = match &inst.op {
                            Op::CallJitMem { cell, .. } => self.load(o(self, cell.base).wrapping_add(cell.disp as i64 as u64), 8),
                            Op::CallJit { target, .. } => o(self, *target),
                            _ => unreachable!(),
                        };
                        let callee = &self.h.funcs[&(target as usize)];
                        assert_eq!(regs_adv % 8, 0);
                        Some(self.eval(callee, regs_off + *regs_adv as usize / 8, frame_off + *frame_adv as usize))
                    }
                    Op::PatchPoint(_) => None,
                };
                if let (Some(d), Some(r)) = (inst.dst, r) {
                    fr.vals[d.0 as usize] = r;
                }
            }
            self.fuel = self.fuel.checked_sub(1).expect("the evaluator ran out of fuel");
            let edge = match bd.term.as_ref().unwrap() {
                Term::Jmp(e) => e,
                Term::Br(t, x, y) => {
                    if self.test(&fr, t) {
                        x
                    } else {
                        y
                    }
                }
                Term::Ret(x) => return self.opnd(&fr, *x),
                Term::Exit(e) => return self.exit(&fr, *e),
            };
            let args: Vec<u64> = edge.args.iter().map(|a| self.opnd(&fr, *a)).collect();
            for (p, a) in f.bd(edge.to).params.iter().zip(args) {
                fr.vals[p.0 as usize] = a;
            }
            b = edge.to;
        }
    }
}
