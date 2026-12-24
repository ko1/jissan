//! TOSSAN + allocation -> x86-64 bytes.
//!
//! A **body** is entered with `rbx` = the frame's registers, `r12` = the VM, `r13` = the frame's
//! record and `rsp` 8 off a multiple of 16 (a `call` did it); it returns in `rax`.  Rust enters
//! through the [`trampoline`], bodies call each other directly (`call_jit`).
//!
//! `r10`, `r11` and `xmm15` belong to the emitter (operands that are in memory, parallel
//! moves); the allocator has `rax rcx rdx rsi rdi r8 r9` and `xmm0`–`xmm14`.

use super::asm::*;
use crate::tossan::*;
use crate::regalloc::{Alloc, MemLoc, Target, allocate};

pub const INT_REGS: [Gpr; 7] = [RAX, RCX, RDX, RSI, RDI, R8, R9];
pub const ARG_REGS: [Gpr; 6] = [RDI, RSI, RDX, RCX, R8, R9];
pub const TARGET: Target = Target { int_regs: 7, float_regs: 15, ret_reg: 0, div_regs: [0, 2] };
const FSCRATCH: Xmm = Xmm(15);

pub fn pin(p: Pin) -> Gpr {
    match p {
        Pin::Regs => RBX,
        Pin::Vm => R12,
        Pin::Frame => R13,
    }
}

/// Where an exit finds a value it stores, when it is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Word `n` of the saved registers: the allocatable integer register `n`.
    Reg(u8),
    /// Word `SAVED_WORDS + n` of the saved registers: slot `n` of the native frame.
    Stack(u32),
    /// Slot `n` of the frame (read before any store of the exit).
    Slot(u32),
    Imm(i64),
    Pin(Pin),
    /// Word `XMM_WORD + n` of the saved registers: the double in the float register `n`.
    Xmm(u8),
    /// As `Stack`, of a double.
    StackF64(u32),
}

/// A stub: what one or more guards jump to.  Its code is its number and a jump to the code
/// that saves the registers and calls the exit's helper with (`Pin::Vm`, the number, the
/// address of the saved words, `Pin::Frame`); the stores are data, for the helper to do: all the places are
/// read before any slot is written (docs/jit-survey.md C4).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StubData {
    pub exit: ExitId,
    /// (slot, where its value is).  A value that is in its slot already is not listed.
    pub moves: Vec<(u32, Place)>,
}

/// The words saved below the native frame at an exit: the allocatable integer registers, one
/// of padding, `xmm0`-`xmm15` (written only if a stub of the function has a double's place).
pub const SAVED_WORDS: usize = 24;
/// The first word of the float registers among the saved words.
pub const XMM_WORD: usize = 8;

#[derive(Clone, Copy, Default, Debug)]
pub struct Options {
    /// The number of the function's first stub: stub `n` of `Assembled::stubs` passes
    /// `stub_base + n` to its helper.
    pub stub_base: u64,
    /// Checked emit (docs/jit.md 4.6): before each `load` and `store`, call this helper with
    /// (`Pin::Vm`, the address, the width in bytes + 256 for a store).  It returns if the access
    /// is allowed.
    pub check_mem: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PatchOffset {
    pub exit: ExitId,
    /// Offset of the 5 bytes to patch.
    pub at: usize,
    /// Offset of the exit's stub.
    pub stub: usize,
}

/// A jump to the header of a loop with a `poll`: its rel32 field, the header, the exit's stub.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PollJump {
    pub at: usize,
    pub home: usize,
    pub stub: usize,
}

pub struct Assembled {
    /// Position-independent; the entry is offset 0.
    pub bytes: Vec<u8>,
    pub patch_points: Vec<PatchOffset>,
    pub polls: Vec<PollJump>,
    /// Offset of each emitted block, in layout order.
    pub blocks: Vec<(Block, usize)>,
    pub stubs: Vec<StubData>,
    /// The words of the native frame.
    pub stack_slots: u32,
}

/// Rust -> body: `extern "sysv64" fn(vm, regs, frame, body) -> u64`.
pub fn trampoline() -> Vec<u8> {
    let mut a = Asm::new();
    a.push(RBX);
    a.push(R12);
    a.push(R13);
    a.mov_rr(R12, RDI);
    a.mov_rr(RBX, RSI);
    a.mov_rr(R13, RDX);
    a.call_r(RCX);
    a.pop(R13);
    a.pop(R12);
    a.pop(RBX);
    a.ret();
    a.finish().expect("no labels")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Loc {
    Reg(Gpr),
    Xmm(Xmm),
    Slot(u32),
    Stack(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Src {
    Loc(Loc),
    Imm(i64),
}

#[derive(Clone, Copy)]
enum Flags {
    Cc(CC),
    /// After `ucomisd`: equal and ordered / not equal or unordered.
    FEq,
    FNe,
}

fn cc(c: Cond) -> CC {
    match c {
        Cond::Eq => CC::E,
        Cond::Ne => CC::NE,
        Cond::Lt => CC::L,
        Cond::Le => CC::LE,
        Cond::Gt => CC::G,
        Cond::Ge => CC::GE,
        Cond::Ult => CC::B,
        Cond::Ule => CC::BE,
        Cond::Ugt => CC::A,
        Cond::Uge => CC::AE,
    }
}

fn mem(l: Loc) -> Addr {
    match l {
        Loc::Slot(s) => Addr::Base(RBX, 8 * s as i32),
        Loc::Stack(k) => Addr::Base(RSP, 8 * k as i32),
        _ => panic!("not in memory: {l:?}"),
    }
}

fn bytes(w: Width) -> i64 {
    match w {
        Width::W8 => 1,
        Width::W32 => 4,
        Width::W64 => 8,
    }
}

fn imm32(i: i64) -> Option<i32> {
    i32::try_from(i).ok()
}

struct Stub {
    label: Label,
    exit: ExitId,
    /// (the slot, where its value is, the value is a double)
    moves: Vec<(Loc, Src, bool)>,
}

struct Emit<'a> {
    f: &'a Func,
    al: Alloc,
    a: Asm,
    opts: Options,
    labels: Vec<Label>,
    stubs: Vec<Stub>,
    /// The stubs of each exit (indices of `stubs`).
    stubs_of: std::collections::HashMap<u32, Vec<usize>>,
    pool: Vec<(usize, Label)>,
    patches: Vec<(ExitId, usize, Label)>,
    /// (the header, the stub)
    polls: Vec<(Label, Label)>,
    frame: i32,
}

/// The order the blocks' code is in: as allocated (reverse postorder), but the cold blocks
/// (`BlockData::cold`, and the blocks reached only from them) after the others, so that the
/// usual path falls through.  The entry stays first.
fn layout(f: &Func, order: &[Block]) -> Vec<Block> {
    let nb = f.blocks.len();
    let mut pos = vec![usize::MAX; nb];
    order.iter().enumerate().for_each(|(i, b)| pos[b.0 as usize] = i);
    // by block: (edges from earlier blocks, those from cold ones)
    let mut from = vec![(0u32, 0u32); nb];
    let mut cold = vec![false; nb];
    let (mut hot, mut rest) = (Vec::new(), Vec::new());
    for (i, &b) in order.iter().enumerate() {
        let n = b.0 as usize;
        cold[n] = i > 0 && (f.bd(b).cold || from[n].0 > 0 && from[n].0 == from[n].1);
        if cold[n] { rest.push(b) } else { hot.push(b) }
        for e in f.bd(b).term.as_ref().map(|t| t.edges()).unwrap_or_default() {
            let to = e.to.0 as usize;
            if to < nb && pos[to] != usize::MAX && pos[to] > i {
                from[to].0 += 1;
                from[to].1 += cold[n] as u32;
            }
        }
    }
    hot.extend(rest);
    hot
}

pub fn assemble(f: &Func, opts: &Options) -> Assembled {
    let al = allocate(f, &TARGET);
    let mut a = Asm::new();
    let labels = (0..f.blocks.len()).map(|_| a.label()).collect();
    // an odd number of words: with the return address the stack is aligned for calls
    let frame = 8 * (al.stack_slots | 1) as i32;
    let mut e = Emit { f, al, a, opts: *opts, labels, stubs: Vec::new(), stubs_of: Default::default(), pool: Vec::new(), patches: Vec::new(), polls: Vec::new(), frame };
    e.a.alu_ri(Alu::Sub, RSP, frame);
    let order = layout(f, &e.al.live.order);
    let mut blocks = Vec::new();
    for (n, &b) in order.iter().enumerate() {
        blocks.push((b, e.a.here()));
        e.block(b, order.get(n + 1).copied());
    }
    // A stub is its number; the registers are saved and the helper called by code that the
    // stubs of one helper share (docs/jit-survey.md C4).
    let mut tails: Vec<(usize, Label, bool)> = Vec::new();
    let mut stubs = Vec::new();
    for (n, s) in std::mem::take(&mut e.stubs).into_iter().enumerate() {
        let exit = &f.exits[s.exit.0 as usize];
        e.a.bind(s.label);
        e.a.mov_ri(R10, (opts.stub_base + n as u64) as i64);
        let tail = match tails.iter().position(|(h, ..)| *h == exit.helper) {
            Some(i) => i,
            None => {
                tails.push((exit.helper, e.a.label(), false));
                tails.len() - 1
            }
        };
        e.a.jmp(tails[tail].1);
        tails[tail].2 |= s.moves.iter().any(|m| matches!(m.1, Src::Loc(Loc::Xmm(_))));
        let place = |src: Src, double: bool| match src {
            Src::Imm(i) => Place::Imm(i),
            Src::Loc(Loc::Slot(s)) => Place::Slot(s),
            Src::Loc(Loc::Stack(k)) if double => Place::StackF64(k),
            Src::Loc(Loc::Stack(k)) => Place::Stack(k),
            Src::Loc(Loc::Reg(r)) => match INT_REGS.iter().position(|x| *x == r) {
                Some(i) => Place::Reg(i as u8),
                None => Place::Pin([Pin::Regs, Pin::Vm, Pin::Frame].into_iter().find(|p| pin(*p) == r).expect("an exit's value in a scratch register")),
            },
            Src::Loc(Loc::Xmm(x)) => Place::Xmm(x.0),
        };
        stubs.push(StubData { exit: s.exit, moves: s.moves.iter().map(|&(d, src, double)| (if let Loc::Slot(s) = d { s } else { unreachable!() }, place(src, double))).collect() });
    }
    for (helper, tail, floats) in tails {
        e.a.bind(tail);
        // The float registers' words and the padding (the stack stays aligned), then the
        // integer registers in their order.  (`lea`: one instruction, as the `push` of the
        // padding was.)
        e.a.lea(RSP, Addr::Base(RSP, -8 * (SAVED_WORDS - INT_REGS.len()) as i32));
        if floats {
            for i in 0..16 {
                e.a.movsd_mr(Addr::Base(RSP, 8 * (XMM_WORD - INT_REGS.len() + i) as i32), Xmm(i as u8));
            }
        }
        for r in INT_REGS.iter().rev() {
            e.a.push(*r);
        }
        e.a.mov_rr(RDI, R12);
        e.a.mov_rr(RSI, R10);
        e.a.mov_rr(RDX, RSP);
        e.a.mov_rr(RCX, R13);
        let l = e.pool(helper);
        e.a.call_m(Addr::Rip(l));
        e.a.alu_ri(Alu::Add, RSP, 8 * SAVED_WORDS as i32);
        e.leave();
    }
    e.a.align(8);
    for (addr, l) in std::mem::take(&mut e.pool) {
        e.a.bind(l);
        e.a.dq(addr as u64);
    }
    let off = |l: Label| e.a.offset(l).expect("bound");
    let patch_points = e.patches.iter().map(|&(exit, at, l)| PatchOffset { exit, at, stub: off(l) }).collect();
    let polls = e.polls.iter().flat_map(|&(head, l)| e.a.jumps_to(head).map(move |at| (at, head, l))).map(|(at, head, l)| PollJump { at, home: off(head), stub: off(l) }).collect();
    let stack_slots = e.al.stack_slots;
    Assembled { bytes: e.a.finish().expect("labels"), patch_points, polls, blocks, stubs, stack_slots }
}

impl Emit<'_> {
    // ---- locations ----

    fn reg_at(&self, v: Val, at: u32) -> Option<Loc> {
        let r = self.al.reg_at(v, at)?;
        Some(match self.f.class(v) {
            Class::I64 => Loc::Reg(INT_REGS[r as usize]),
            Class::F64 => Loc::Xmm(Xmm(r)),
        })
    }

    fn mem_of(&self, v: Val) -> Option<Loc> {
        self.al.mem[v.0 as usize].map(|m| match m {
            MemLoc::Slot(s) => Loc::Slot(s),
            MemLoc::Stack(k) => Loc::Stack(k),
        })
    }

    fn loc(&self, v: Val, at: u32) -> Loc {
        self.reg_at(v, at).or_else(|| self.mem_of(v)).unwrap_or_else(|| panic!("v{} is nowhere at {at}", v.0))
    }

    fn src(&self, o: Opnd, at: u32) -> Src {
        match o {
            Opnd::Val(v) => Src::Loc(self.loc(v, at)),
            Opnd::Imm(i) => Src::Imm(i),
            Opnd::Pin(p) => Src::Loc(Loc::Reg(pin(p))),
        }
    }

    // ---- moves ----

    fn mov(&mut self, dst: Loc, src: Src) {
        let a = &mut self.a;
        match (dst, src) {
            (d, Src::Loc(s)) if d == s => {}
            (Loc::Reg(d), Src::Loc(Loc::Reg(s))) => a.mov_rr(d, s),
            (Loc::Reg(d), Src::Loc(Loc::Xmm(s))) => a.movq_rx(d, s),
            (Loc::Reg(d), Src::Loc(s)) => a.mov_rm(d, mem(s)),
            (Loc::Reg(d), Src::Imm(i)) => a.mov_ri(d, i),
            (Loc::Xmm(d), Src::Loc(Loc::Xmm(s))) => a.movaps_rr(d, s),
            (Loc::Xmm(d), Src::Loc(Loc::Reg(s))) => a.movq_xr(d, s),
            (Loc::Xmm(d), Src::Loc(s)) => a.movsd_rm(d, mem(s)),
            (Loc::Xmm(d), Src::Imm(i)) => {
                a.mov_ri(R10, i);
                a.movq_xr(d, R10)
            }
            (d, Src::Loc(Loc::Reg(s))) => a.mov_mr(mem(d), s),
            (d, Src::Loc(Loc::Xmm(s))) => a.movsd_mr(mem(d), s),
            (d, Src::Imm(i)) => match imm32(i) {
                Some(i) => a.mov_mi(mem(d), i),
                None => {
                    a.mov_ri(R10, i);
                    a.mov_mr(mem(d), R10)
                }
            },
            (d, Src::Loc(s)) => {
                a.mov_rm(R10, mem(s));
                a.mov_mr(mem(d), R10)
            }
        }
    }

    /// All the moves at once: no source is read after it has been overwritten.  Uses `r10` for
    /// memory to memory, `r11` / `xmm15` to break a cycle.  Changes no flags.
    fn parallel(&mut self, mut moves: Vec<(Loc, Src)>) {
        moves.retain(|&(d, s)| Src::Loc(d) != s);
        while !moves.is_empty() {
            let ready = (0..moves.len()).find(|&i| {
                let d = Src::Loc(moves[i].0);
                moves.iter().enumerate().all(|(j, &(_, s))| j == i || s != d)
            });
            match ready {
                Some(i) => {
                    let (d, s) = moves.swap_remove(i);
                    self.mov(d, s);
                }
                None => {
                    // every destination is still to be read: save one and read the copy
                    let d = moves[0].0;
                    let save = if let Loc::Xmm(_) = d { Loc::Xmm(FSCRATCH) } else { Loc::Reg(R11) };
                    self.mov(save, Src::Loc(d));
                    for m in &mut moves {
                        if m.1 == Src::Loc(d) {
                            m.1 = Src::Loc(save);
                        }
                    }
                }
            }
        }
    }

    /// The operand in a register (`scratch` if it is not in one).
    fn gpr(&mut self, s: Src, scratch: Gpr) -> Gpr {
        match s {
            Src::Loc(Loc::Reg(r)) => r,
            s => {
                self.mov(Loc::Reg(scratch), s);
                scratch
            }
        }
    }

    fn xmm(&mut self, s: Loc) -> Xmm {
        match s {
            Loc::Xmm(r) => r,
            s => {
                self.mov(Loc::Xmm(FSCRATCH), Src::Loc(s));
                FSCRATCH
            }
        }
    }

    // ---- definitions ----

    /// The register to compute the integer `d` in.
    fn def(&self, d: Val, at: u32) -> Gpr {
        match self.reg_at(d, at + 1) {
            Some(Loc::Reg(r)) => r,
            _ => R11,
        }
    }

    fn fdef(&self, d: Val, at: u32) -> Xmm {
        match self.reg_at(d, at + 1) {
            Some(Loc::Xmm(r)) => r,
            _ => FSCRATCH,
        }
    }

    /// `d` has been computed in `t`: move it to its register and, if it is ever in memory, store
    /// it.
    fn done(&mut self, d: Val, at: u32, t: Loc) {
        if let Some(r) = self.reg_at(d, at + 1) {
            self.mov(r, Src::Loc(t));
        }
        if let (Some(m), false) = (self.mem_of(d), self.al.in_sync[d.0 as usize]) {
            self.mov(m, Src::Loc(t));
        }
    }

    // ---- helpers ----

    fn pool(&mut self, addr: usize) -> Label {
        if let Some(&(_, l)) = self.pool.iter().find(|(a, _)| *a == addr) {
            return l;
        }
        let l = self.a.label();
        self.pool.push((addr, l));
        l
    }

    fn leave(&mut self) {
        self.a.alu_ri(Alu::Add, RSP, self.frame);
        self.a.ret();
    }

    fn stub(&mut self, e: ExitId, at: u32) -> Label {
        self.stub_from(e, at, false)
    }

    /// `edge`: the stub is entered instead of the block at whose start `at` is, before the
    /// block stored its parameters: what is in a register is taken from there.
    fn stub_from(&mut self, e: ExitId, at: u32, edge: bool) -> Label {
        let label = self.a.label();
        let mut moves = Vec::new();
        for &(slot, o) in &self.f.exits[e.0 as usize].stores {
            let dst = Loc::Slot(slot);
            // a value kept in memory at this very slot is there already
            if let Opnd::Val(v) = o {
                if self.mem_of(v) == Some(dst) && !(edge && self.reg_at(v, at).is_some()) {
                    continue;
                }
            }
            let double = matches!(o, Opnd::Val(v) if self.f.class(v) == Class::F64);
            moves.push((dst, self.src(o, at), double));
        }
        // guards of one op share their exit and, mostly, where the values are
        let of = self.stubs_of.entry(e.0).or_default();
        if let Some(&same) = of.iter().find(|&&i| self.stubs[i].moves == moves) {
            return self.stubs[same].label;
        }
        of.push(self.stubs.len());
        self.stubs.push(Stub { label, exit: e, moves });
        label
    }

    fn check_mem(&mut self, m: &Mem, at: u32, kind: i64) {
        let Some(helper) = self.opts.check_mem else { return };
        const SAVED: [Gpr; 8] = [RAX, RCX, RDX, RSI, RDI, R8, R9, R10];
        let base = self.gpr(self.src(m.base, at), R11);
        self.a.lea(R11, Addr::Base(base, m.disp));
        for r in SAVED {
            self.a.push(r);
        }
        self.a.alu_ri(Alu::Sub, RSP, 128);
        for i in 0..16 {
            self.a.movsd_mr(Addr::Base(RSP, 8 * i), Xmm(i as u8));
        }
        self.a.mov_rr(RDI, R12);
        self.a.mov_rr(RSI, R11);
        self.a.mov_ri(RDX, kind);
        let l = self.pool(helper);
        self.a.call_m(Addr::Rip(l));
        for i in 0..16 {
            self.a.movsd_rm(Xmm(i as u8), Addr::Base(RSP, 8 * i));
        }
        self.a.alu_ri(Alu::Add, RSP, 128);
        for r in SAVED.iter().rev() {
            self.a.pop(*r);
        }
    }

    // ---- tests ----

    fn test(&mut self, t: &Test, at: u32) -> Flags {
        match *t {
            Test::Cmp(c, x, y) => {
                let (l, r) = self.cmp_operands(x, y, at);
                match (l, r) {
                    (Loc::Reg(l), Src::Loc(Loc::Reg(r))) => self.a.alu_rr(Alu::Cmp, l, r),
                    (Loc::Reg(l), Src::Loc(r)) => self.a.alu_rm(Alu::Cmp, l, mem(r)),
                    (Loc::Reg(l), Src::Imm(i)) => self.a.alu_ri(Alu::Cmp, l, i as i32),
                    (l, Src::Loc(Loc::Reg(r))) => self.a.alu_mr(Alu::Cmp, mem(l), r),
                    (l, Src::Imm(i)) => self.a.alu_mi(Alu::Cmp, mem(l), i as i32),
                    (_, Src::Loc(_)) => unreachable!("cmp of two memory operands"),
                }
                Flags::Cc(cc(c))
            }
            Test::CmpMem(c, x, m) => {
                let base = self.gpr(self.src(m.base, at), R11);
                // an immediate: `cmp [m], imm`, the condition turned round
                if let Opnd::Imm(i) = x && i32::try_from(i).is_ok() {
                    self.a.alu_mi(Alu::Cmp, Addr::Base(base, m.disp), i as i32);
                    return Flags::Cc(cc(c.swapped()));
                }
                let l = self.gpr(self.src(x, at), R10);
                self.a.alu_rm(Alu::Cmp, l, Addr::Base(base, m.disp));
                Flags::Cc(cc(c))
            }
            Test::Bits(nz, x, y) => {
                let (l, r) = self.cmp_operands(x, y, at);
                match (l, r) {
                    (Loc::Reg(l), Src::Loc(Loc::Reg(r))) => self.a.test_rr(l, r),
                    (Loc::Reg(l), Src::Loc(r)) => self.a.test_mr(mem(r), l),
                    (Loc::Reg(l), Src::Imm(i)) => self.a.test_ri(l, i as i32),
                    (l, Src::Loc(Loc::Reg(r))) => self.a.test_mr(mem(l), r),
                    (l, Src::Imm(i)) => self.a.test_mi(mem(l), i as i32),
                    (_, Src::Loc(_)) => unreachable!("test of two memory operands"),
                }
                Flags::Cc(if nz { CC::NE } else { CC::E })
            }
            Test::FCmp(c, x, y) => {
                let (x, y, flags) = match c {
                    FCond::Gt => (x, y, Flags::Cc(CC::A)),
                    FCond::Ge => (x, y, Flags::Cc(CC::AE)),
                    FCond::Lt => (y, x, Flags::Cc(CC::A)),
                    FCond::Le => (y, x, Flags::Cc(CC::AE)),
                    FCond::Eq => (x, y, Flags::FEq),
                    FCond::Ne => (x, y, Flags::FNe),
                };
                let xr = self.xmm(self.loc(x, at));
                match self.loc(y, at) {
                    Loc::Xmm(r) => self.a.ucomisd_rr(xr, r),
                    m => self.a.ucomisd_rm(xr, mem(m)),
                }
                flags
            }
        }
    }

    /// Left: a register or memory.  Right: a register, memory or an imm32.  Not both memory.
    fn cmp_operands(&mut self, x: Opnd, y: Opnd, at: u32) -> (Loc, Src) {
        let mut l = match self.src(x, at) {
            Src::Loc(l) => l,
            s => Loc::Reg(self.gpr(s, R11)),
        };
        let r = match self.src(y, at) {
            Src::Imm(i) if imm32(i).is_none() => Src::Loc(Loc::Reg(self.gpr(Src::Imm(i), R10))),
            r => r,
        };
        if !matches!(l, Loc::Reg(_)) && matches!(r, Src::Loc(Loc::Slot(_) | Loc::Stack(_))) {
            l = Loc::Reg(self.gpr(Src::Loc(l), R11));
        }
        (l, r)
    }

    /// Jumps to `l` if the test came out as `sense`.
    fn jump(&mut self, flags: Flags, sense: bool, l: Label) {
        match (flags, sense) {
            (Flags::Cc(cc), true) => self.a.jcc(cc, l),
            (Flags::Cc(cc), false) => self.a.jcc(cc.not(), l),
            (Flags::FEq, true) | (Flags::FNe, false) => {
                let skip = self.a.label();
                self.a.jcc(CC::P, skip);
                self.a.jcc(CC::E, l);
                self.a.bind(skip);
            }
            (Flags::FEq, false) | (Flags::FNe, true) => {
                self.a.jcc(CC::P, l);
                self.a.jcc(CC::NE, l);
            }
        }
    }

    // ---- instructions ----

    fn bin(&mut self, op: BinOp, d: Val, x: Opnd, y: Opnd, at: u32, ovf: Option<Label>) {
        let dr = self.reg_at(d, at + 1);
        let (mut sx, mut sy) = (self.src(x, at), self.src(y, at));
        let is_d = |s: Src| dr.is_some_and(|r| s == Src::Loc(r));
        if let BinOp::Shl | BinOp::Shr | BinOp::Sar | BinOp::Rol | BinOp::Ror = op {
            let sh = match op {
                BinOp::Shl => Shift::Shl,
                BinOp::Shr => Shift::Shr,
                BinOp::Rol => Shift::Rol,
                BinOp::Ror => Shift::Ror,
                _ => Shift::Sar,
            };
            if let Src::Imm(n) = sy {
                let t = self.def(d, at);
                self.mov(Loc::Reg(t), sx);
                if n != 0 {
                    self.a.shift_ri(sh, t, n as u8);
                }
                return self.done(d, at, Loc::Reg(t));
            }
            // the count has to be in cl
            self.mov(Loc::Reg(R11), sx);
            if sy == Src::Loc(Loc::Reg(RCX)) {
                self.a.shift_cl(sh, R11);
            } else {
                self.a.mov_rr(R10, RCX);
                self.mov(Loc::Reg(RCX), sy);
                self.a.shift_cl(sh, R11);
                self.a.mov_rr(RCX, R10);
            }
            return self.done(d, at, Loc::Reg(R11));
        }
        if let BinOp::Div | BinOp::Rem = op {
            // nothing live across is in rax or rdx (the allocator's `div_regs`)
            let by = match sy {
                Src::Imm(_) | Src::Loc(Loc::Reg(RAX | RDX)) => {
                    self.mov(Loc::Reg(R11), sy);
                    Src::Loc(Loc::Reg(R11))
                }
                s => s,
            };
            self.mov(Loc::Reg(RAX), sx);
            self.a.cqo();
            match by {
                Src::Loc(Loc::Reg(r)) => self.a.idiv_r(r),
                Src::Loc(m) => self.a.idiv_m(mem(m)),
                Src::Imm(_) => unreachable!(),
            }
            return self.done(d, at, Loc::Reg(if op == BinOp::Div { RAX } else { RDX }));
        }
        if is_d(sy) && !is_d(sx) && matches!(op, BinOp::Add | BinOp::Mul | BinOp::And | BinOp::Or | BinOp::Xor) {
            std::mem::swap(&mut sx, &mut sy);
        }
        // writing the destination first would lose the right operand
        let t = match dr {
            Some(Loc::Reg(r)) if !(is_d(sy) && !is_d(sx)) => r,
            _ => R11,
        };
        let alu = match op {
            BinOp::Add => Some(Alu::Add),
            BinOp::Sub => Some(Alu::Sub),
            BinOp::And => Some(Alu::And),
            BinOp::Or => Some(Alu::Or),
            BinOp::Xor => Some(Alu::Xor),
            _ => None,
        };
        match (alu, sy) {
            // into another register, the flags not needed: one instruction
            (Some(Alu::Add | Alu::Sub), Src::Imm(i)) if ovf.is_none() && matches!(sx, Src::Loc(Loc::Reg(r)) if r != t) && imm32(i).and_then(i32::checked_neg).is_some() => {
                let Src::Loc(Loc::Reg(r)) = sx else { unreachable!() };
                self.a.lea(t, Addr::Base(r, if op == BinOp::Add { i as i32 } else { -(i as i32) }));
            }
            (None, Src::Imm(i)) if imm32(i).is_some() => match sx {
                Src::Loc(Loc::Reg(r)) => self.a.imul_rri(t, r, i as i32),
                Src::Imm(_) => {
                    self.mov(Loc::Reg(t), sx);
                    self.a.imul_rri(t, t, i as i32)
                }
                Src::Loc(m) => self.a.imul_rmi(t, mem(m), i as i32),
            },
            _ => {
                self.mov(Loc::Reg(t), sx);
                let sy = match sy {
                    Src::Imm(i) if imm32(i).is_none() => Src::Loc(Loc::Reg(self.gpr(sy, R10))),
                    s => s,
                };
                match (alu, sy) {
                    (Some(op), Src::Imm(i)) => self.a.alu_ri(op, t, i as i32),
                    (Some(op), Src::Loc(Loc::Reg(r))) => self.a.alu_rr(op, t, r),
                    (Some(op), Src::Loc(m)) => self.a.alu_rm(op, t, mem(m)),
                    (None, Src::Loc(Loc::Reg(r))) => self.a.imul_rr(t, r),
                    (None, Src::Loc(m)) => self.a.imul_rm(t, mem(m)),
                    (None, Src::Imm(_)) => unreachable!(),
                }
            }
        }
        if let Some(l) = ovf {
            self.a.jcc(CC::O, l);
        }
        self.done(d, at, Loc::Reg(t));
    }

    fn after_call(&mut self, dst: Option<Val>, at: u32) {
        if let Some(d) = dst {
            self.done(d, at, Loc::Reg(RAX));
        }
        if let Some(vs) = self.al.reloads.get(&(at / 2)).cloned() {
            for v in vs {
                let (r, m) = (self.loc(v, at + 1), self.mem_of(v).expect("reload without memory"));
                self.mov(r, Src::Loc(m));
            }
        }
    }

    fn inst(&mut self, inst: &Inst, at: u32) {
        let dst = || inst.dst.expect("verified");
        match &inst.op {
            Op::Mov(x) => {
                let s = self.src(*x, at);
                let t = match self.f.class(dst()) {
                    Class::I64 => Loc::Reg(self.def(dst(), at)),
                    Class::F64 => Loc::Xmm(self.fdef(dst(), at)),
                };
                self.mov(t, s);
                self.done(dst(), at, t);
            }
            Op::Fconst(bits) => {
                let t = Loc::Xmm(self.fdef(dst(), at));
                self.mov(t, Src::Imm(*bits as i64));
                self.done(dst(), at, t);
            }
            Op::Bin(op, x, y) => self.bin(*op, dst(), *x, *y, at, None),
            Op::BinOvf(op, x, y, e) => {
                let l = self.stub(*e, at + 1);
                self.bin(*op, dst(), *x, *y, at, Some(l));
            }
            Op::Un(op, x) => {
                let t = self.def(dst(), at);
                let s = self.src(*x, at);
                self.mov(Loc::Reg(t), s);
                match op {
                    UnOp::Neg => self.a.neg(t),
                    UnOp::Not => self.a.not(t),
                }
                self.done(dst(), at, Loc::Reg(t));
            }
            Op::Lea(m) => {
                let base = self.gpr(self.src(m.base, at), R11);
                let t = self.def(dst(), at);
                self.a.lea(t, Addr::Base(base, m.disp));
                self.done(dst(), at, Loc::Reg(t));
            }
            Op::Load(m, w) => {
                self.check_mem(m, at, bytes(*w));
                let base = self.gpr(self.src(m.base, at), R11);
                let from = Addr::Base(base, m.disp);
                if self.f.class(dst()) == Class::F64 {
                    let t = self.fdef(dst(), at);
                    self.a.movsd_rm(t, from);
                    return self.done(dst(), at, Loc::Xmm(t));
                }
                let t = self.def(dst(), at);
                match w {
                    Width::W8 => self.a.movzx8_rm(t, from),
                    Width::W32 => self.a.mov32_rm(t, from),
                    Width::W64 => self.a.mov_rm(t, from),
                }
                self.done(dst(), at, Loc::Reg(t));
            }
            Op::AddMem(m, n) => {
                self.check_mem(m, at, 256 + bytes(Width::W64));
                let base = self.gpr(self.src(m.base, at), R11);
                self.a.alu_mi(Alu::Add, Addr::Base(base, m.disp), *n);
            }
            Op::Store(m, v, w) => {
                self.check_mem(m, at, 256 + bytes(*w));
                let base = self.gpr(self.src(m.base, at), R11);
                let to = Addr::Base(base, m.disp);
                match (self.src(*v, at), w) {
                    (Src::Loc(Loc::Xmm(x)), _) => self.a.movsd_mr(to, x),
                    (Src::Imm(i), Width::W8) => self.a.mov8_mi(to, i as u8),
                    (Src::Imm(i), Width::W32) => self.a.mov32_mi(to, i as i32),
                    (Src::Imm(i), Width::W64) if imm32(i).is_some() => self.a.mov_mi(to, i as i32),
                    (s, w) => {
                        let r = self.gpr(s, R10);
                        match w {
                            Width::W8 => self.a.mov8_mr(to, r),
                            Width::W32 => self.a.mov32_mr(to, r),
                            Width::W64 => self.a.mov_mr(to, r),
                        }
                    }
                }
            }
            Op::LoadSlot(s) => {
                let d = dst();
                if self.al.in_sync[d.0 as usize] && self.reg_at(d, at + 1).is_none() {
                    return; // it stays where it is
                }
                let t = self.def(d, at);
                self.a.mov_rm(t, Addr::Base(RBX, 8 * *s as i32));
                self.done(d, at, Loc::Reg(t));
            }
            Op::StoreSlot(s, v) => {
                if let Opnd::Val(v) = v {
                    if self.mem_of(*v) == Some(Loc::Slot(*s)) {
                        return; // stored where it was defined
                    }
                }
                let s = (Loc::Slot(*s), self.src(*v, at));
                self.mov(s.0, s.1);
            }
            Op::Set(t) => {
                let flags = self.test(t, at);
                let r = self.def(dst(), at);
                match flags {
                    Flags::Cc(cc) => {
                        self.a.setcc(cc, R11);
                        self.a.movzx8_rr(r, R11);
                    }
                    _ => {
                        let skip = self.a.label();
                        self.a.mov_r32_i32(r, 0);
                        self.jump(flags, false, skip);
                        self.a.mov_r32_i32(r, 1);
                        self.a.bind(skip);
                    }
                }
                self.done(dst(), at, Loc::Reg(r));
            }
            Op::Guard(t, e) => {
                let flags = self.test(t, at);
                let l = self.stub(*e, at + 1);
                self.jump(flags, false, l);
            }
            Op::FBin(op, x, y) => {
                let dr = self.reg_at(dst(), at + 1);
                let (mut lx, mut ly) = (self.loc(*x, at), self.loc(*y, at));
                if Some(ly) == dr && lx != ly && matches!(op, FBinOp::Add | FBinOp::Mul) {
                    std::mem::swap(&mut lx, &mut ly);
                }
                let t = match dr {
                    Some(Loc::Xmm(r)) if !(Some(ly) == dr && lx != ly) => r,
                    _ => FSCRATCH,
                };
                self.mov(Loc::Xmm(t), Src::Loc(lx));
                let op = match op {
                    FBinOp::Add => Sse::Add,
                    FBinOp::Sub => Sse::Sub,
                    FBinOp::Mul => Sse::Mul,
                    FBinOp::Div => Sse::Div,
                };
                match ly {
                    Loc::Xmm(r) => self.a.sse_rr(op, t, r),
                    m => self.a.sse_rm(op, t, mem(m)),
                }
                self.done(dst(), at, Loc::Xmm(t));
            }
            Op::FSqrt(x) => {
                let t = self.fdef(dst(), at);
                match self.loc(*x, at) {
                    Loc::Xmm(r) => self.a.sse_rr(Sse::Sqrt, t, r),
                    m => self.a.sse_rm(Sse::Sqrt, t, mem(m)),
                }
                self.done(dst(), at, Loc::Xmm(t));
            }
            Op::IntToFloat(x) => {
                let t = self.fdef(dst(), at);
                match self.src(*x, at) {
                    Src::Loc(m @ (Loc::Slot(_) | Loc::Stack(_))) => self.a.cvtsi2sd_rm(t, mem(m)),
                    s => {
                        let r = self.gpr(s, R11);
                        self.a.cvtsi2sd_rr(t, r)
                    }
                }
                self.done(dst(), at, Loc::Xmm(t));
            }
            Op::FloatToInt(x) => {
                let t = self.def(dst(), at);
                match self.loc(*x, at) {
                    Loc::Xmm(r) => self.a.cvttsd2si_rr(t, r),
                    m => self.a.cvttsd2si_rm(t, mem(m)),
                }
                self.done(dst(), at, Loc::Reg(t));
            }
            Op::BitsToFloat(x) => {
                let t = Loc::Xmm(self.fdef(dst(), at));
                let s = self.src(*x, at);
                self.mov(t, s);
                self.done(dst(), at, t);
            }
            Op::FloatToBits(x) => {
                let t = Loc::Reg(self.def(dst(), at));
                let s = Src::Loc(self.loc(*x, at));
                self.mov(t, s);
                self.done(dst(), at, t);
            }
            Op::CallRt { helper, args } => {
                let moves = args.iter().zip(ARG_REGS).map(|(a, r)| (Loc::Reg(r), self.src(*a, at))).collect();
                self.parallel(moves);
                let l = self.pool(*helper);
                self.a.call_m(Addr::Rip(l));
                self.after_call(inst.dst, at);
            }
            Op::CallJit { regs_adv, frame_adv, .. } | Op::CallJitMem { regs_adv, frame_adv, .. } => {
                let t = match &inst.op {
                    Op::CallJitMem { cell, .. } => Err(Addr::Base(self.gpr(self.src(cell.base, at), R11), cell.disp)),
                    Op::CallJit { target, .. } => Ok(self.gpr(self.src(*target, at), R11)),
                    _ => unreachable!(),
                };
                for (op, sign) in [(Alu::Add, 1), (Alu::Sub, -1)] {
                    if sign < 0 {
                        match t {
                            Ok(r) => self.a.call_r(r),
                            Err(m) => self.a.call_m(m),
                        }
                    }
                    if *regs_adv != 0 {
                        self.a.alu_ri(op, RBX, *regs_adv);
                    }
                    if *frame_adv != 0 {
                        self.a.alu_ri(op, R13, *frame_adv);
                    }
                }
                self.after_call(inst.dst, at);
            }
            Op::Poll(_) => unreachable!("a poll that does not start its block"),
            Op::PatchPoint(e) => {
                let l = self.stub(*e, at + 1);
                self.patches.push((*e, self.a.here(), l));
                self.a.nop5();
            }
        }
    }

    // ---- blocks ----

    /// The moves of the edge `e` taken from a terminator at `at`: the arguments to the
    /// parameters, and the live values to where the target expects them.
    fn edge(&self, e: &Edge, at: u32) -> Vec<(Loc, Src)> {
        let head = 2 * self.al.block_pos[e.to.0 as usize] + 1;
        let mut moves = Vec::new();
        for (p, a) in self.f.bd(e.to).params.iter().zip(&e.args) {
            moves.push((self.loc(*p, head), self.src(*a, at)));
        }
        for w in self.al.live.live_in[e.to.0 as usize].iter() {
            // in memory at the target: the copy made at the definition is good
            if let Some(r) = self.reg_at(Val(w), head) {
                moves.push((r, Src::Loc(self.loc(Val(w), at))));
            }
        }
        moves.retain(|&(d, s)| Src::Loc(d) != s);
        moves
    }

    fn block(&mut self, b: Block, next: Option<Block>) {
        let f = self.f;
        let bd = f.bd(b);
        let head = self.al.block_pos[b.0 as usize];
        self.a.bind(self.labels[b.0 as usize]);
        let polls = matches!(bd.insts.first(), Some(Inst { op: Op::Poll(_), .. }));
        if polls && let Op::Poll(e) = bd.insts[0].op {
            self.a.far(self.labels[b.0 as usize]);
            let l = self.stub_from(e, 2 * head + 1, true);
            self.polls.push((self.labels[b.0 as usize], l));
        }
        for p in &bd.params {
            if let (Some(r), Some(m)) = (self.reg_at(*p, 2 * head + 1), self.mem_of(*p)) {
                self.mov(m, Src::Loc(r));
            }
        }
        for (i, inst) in bd.insts.iter().enumerate().skip(polls as usize) {
            self.inst(inst, 2 * (head + 1 + i as u32));
        }
        let at = 2 * (head + 1 + bd.insts.len() as u32);
        let label = |s: &Self, e: &Edge| s.labels[e.to.0 as usize];
        match bd.term.as_ref().expect("verified") {
            Term::Jmp(e) => {
                let m = self.edge(e, at);
                self.parallel(m);
                if next != Some(e.to) {
                    self.a.jmp(label(self, e));
                }
            }
            Term::Br(t, x, y) => {
                let flags = self.test(t, at);
                let (mx, my) = (self.edge(x, at), self.edge(y, at));
                if mx.is_empty() && my.is_empty() && next == Some(x.to) {
                    return self.jump(flags, false, label(self, y));
                }
                if mx.is_empty() {
                    self.jump(flags, true, label(self, x));
                } else {
                    let other = self.a.label();
                    self.jump(flags, false, other);
                    self.parallel(mx);
                    self.a.jmp(label(self, x));
                    self.a.bind(other);
                }
                self.parallel(my);
                if next != Some(y.to) {
                    self.a.jmp(label(self, y));
                }
            }
            Term::Ret(x) => {
                let s = self.src(*x, at);
                self.mov(Loc::Reg(RAX), s);
                self.leave();
            }
            Term::Exit(e) => {
                let l = self.stub(*e, at);
                self.a.jmp(l);
            }
        }
    }
}
