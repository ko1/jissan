//! TOSSAN: the JIT's LIR, the machine-level IR (docs/jit.md 2.3; the name: docs/design.md 2).
//!
//! A function is a list of blocks in SSA form with block parameters.  A value is a virtual
//! register of class [`Class::I64`] or [`Class::F64`].  Nothing here names a machine: the three
//! pinned registers are [`Pin`]s, the VM register frame is addressed by slot number, a runtime
//! helper is an address.
//!
//! **Homes.**  A value made with [`Func::homed`] stands for a VM register: its home is that
//! slot of the frame ([`Pin::Regs`]).  When the allocator has to keep the value in memory (it is
//! live across a call, or there are more live values than registers) it writes it to the home;
//! a value without a home goes to the native frame.  Rules the builder of TOSSAN follows (the
//! verifier checks the first two):
//!
//! * two values with the same home are never live at the same time;
//! * while a value with home `h` is live, slot `h` is not read (`load_slot`) and nothing else is
//!   stored to it;
//! * once a value with home `h` has been defined, the content of slot `h` is unspecified (the
//!   value, or what was there before) until a `store_slot h`.  A helper that reads slot `h`
//!   needs a `store_slot h, v` before its call unless `v` is live across the call.
//!
//! **Calls** clobber every allocatable register, so a value live across a call is in memory
//! (its home, if it has one) at the call and is read back after it: the rule of docs/jit.md 3.1.

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Val(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Block(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ExitId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    I64,
    F64,
}

/// The registers that hold the same thing for the whole function (docs/jit.md 2.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pin {
    /// `&regs[base]`: the frame's VM registers; slot `n` is the word at `8 * n`.
    Regs,
    /// The VM.
    Vm,
    /// The frame's record.
    Frame,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Opnd {
    Val(Val),
    Imm(i64),
    Pin(Pin),
}

impl From<Val> for Opnd {
    fn from(v: Val) -> Opnd {
        Opnd::Val(v)
    }
}
impl From<i64> for Opnd {
    fn from(v: i64) -> Opnd {
        Opnd::Imm(v)
    }
}
impl From<Pin> for Opnd {
    fn from(v: Pin) -> Opnd {
        Opnd::Pin(v)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Width {
    W8,
    W32,
    W64,
}

/// `[base + disp]`.  The base is a value or a pin.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mem {
    pub base: Opnd,
    pub disp: i32,
}

impl Mem {
    pub fn new(base: impl Into<Opnd>, disp: i32) -> Mem {
        Mem { base: base.into(), disp }
    }
}

/// Integer conditions: signed, then unsigned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cond {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Ult,
    Ule,
    Ugt,
    Uge,
}

impl Cond {
    /// The condition of the operands the other way round.
    pub fn swapped(self) -> Cond {
        match self {
            Cond::Eq | Cond::Ne => self,
            Cond::Lt => Cond::Gt,
            Cond::Le => Cond::Ge,
            Cond::Gt => Cond::Lt,
            Cond::Ge => Cond::Le,
            Cond::Ult => Cond::Ugt,
            Cond::Ule => Cond::Uge,
            Cond::Ugt => Cond::Ult,
            Cond::Uge => Cond::Ule,
        }
    }
}

/// Float conditions; all but `Ne` are false if an operand is NaN.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FCond {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// A comparison that sets the flags: the operand of a branch, a guard or a `set`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Test {
    Cmp(Cond, Opnd, Opnd),
    /// `Cmp` with the 64-bit word in memory on the right.
    CmpMem(Cond, Opnd, Mem),
    /// `(a & b) != 0` if the flag is true, `== 0` if false.
    Bits(bool, Opnd, Opnd),
    FCmp(FCond, Val, Val),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    And,
    Or,
    Xor,
    /// Shifts take the count modulo 64.
    Shl,
    Shr,
    Sar,
    /// Rotations, the count modulo 64.
    Rol,
    Ror,
    /// Signed, truncating.  The divisor is not 0, nor -1 under `i64::MIN`: the machine traps.
    Div,
    Rem,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FBinOp {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /// A copy; the class is the destination's.
    Mov(Opnd),
    /// A double, as its bits.
    Fconst(u64),
    Bin(BinOp, Opnd, Opnd),
    /// `Add`, `Sub` or `Mul`; leaves by the exit on signed overflow (the result is not defined).
    BinOvf(BinOp, Opnd, Opnd, ExitId),
    Un(UnOp, Opnd),
    /// The address `base + disp`.
    Lea(Mem),
    /// Zero-extends.  With an `F64` destination the width is `W64`.
    Load(Mem, Width),
    Store(Mem, Opnd, Width),
    /// Adds a number of 32 bits to the 64-bit word in memory (a counter).
    AddMem(Mem, i32),
    /// The VM register `slot` of this frame.
    LoadSlot(u32),
    StoreSlot(u32, Opnd),
    /// 1 if the test holds, else 0.
    Set(Test),
    /// Leaves by the exit if the test does **not** hold.
    Guard(Test, ExitId),
    FBin(FBinOp, Val, Val),
    /// The square root; NaN of a negative number.
    FSqrt(Val),
    IntToFloat(Opnd),
    /// Truncates; `i64::MIN` if out of range or NaN.
    FloatToInt(Val),
    BitsToFloat(Opnd),
    FloatToBits(Val),
    /// Calls a helper at an absolute address with the System V convention (up to 6 integer
    /// arguments, an integer result).  Clobbers every allocatable register.
    CallRt { helper: usize, args: Vec<Opnd> },
    /// Calls another body of this backend with the pinned `Regs` and `Frame` advanced by the
    /// given byte counts for the time of the call; the result is the callee's `ret` value.
    CallJit { target: Opnd, regs_adv: i32, frame_adv: i32 },
    /// `CallJit` of the body whose address is the word in memory (read with the pins advanced:
    /// its base is a value or `Pin::Vm`).
    CallJitMem { cell: Mem, regs_adv: i32, frame_adv: i32 },
    /// Five bytes that do nothing until they are patched into a jump to the exit.
    PatchPoint(ExitId),
    /// The first instruction of a loop's header.  No code: every jump to the block can be made to go
    /// to the exit instead ([`crate::jit::Code::polls`]).
    Poll(ExitId),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Inst {
    pub dst: Option<Val>,
    pub op: Op,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Edge {
    pub to: Block,
    pub args: Vec<Opnd>,
}

impl Edge {
    pub fn new(to: Block, args: &[Opnd]) -> Edge {
        Edge { to, args: args.to_vec() }
    }
}

impl From<Block> for Edge {
    fn from(to: Block) -> Edge {
        Edge { to, args: Vec::new() }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Term {
    Jmp(Edge),
    /// To the first edge if the test holds, else to the second.
    Br(Test, Edge, Edge),
    Ret(Opnd),
    Exit(ExitId),
}

/// A side exit is data (docs/jit.md 2.3, 3.5): `stores` (slot, value) is what the frame must
/// hold when it is taken (for an `F64` value: the word its helper makes of the double).  Its code calls `helper(Pin::Vm, the stub's number, the saved
/// registers)`, which does the stores (the backend says where each value is, per stub) and
/// whose result the function returns.  `arg` is for whoever built the exit.
#[derive(Clone, PartialEq, Debug)]
pub struct Exit {
    pub helper: usize,
    pub arg: i64,
    pub stores: Vec<(u32, Opnd)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ValInfo {
    pub class: Class,
    pub home: Option<u32>,
    /// An address into memory that a call may move or free: must not be live across a call.
    pub derived: bool,
}

#[derive(Clone, Default, Debug)]
pub struct BlockData {
    pub params: Vec<Val>,
    pub insts: Vec<Inst>,
    pub term: Option<Term>,
    /// Rarely run: its code, and that of the blocks only it leads to, is laid out after
    /// the others (`Func::set_cold`).  The allocation does not depend on it.
    pub cold: bool,
}

#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    /// Slots `0 .. slot_limit` of the frame may be touched (the frame's own registers and the
    /// argument slots of its callees).  The verifier rejects any other slot.
    pub slot_limit: u32,
    pub vals: Vec<ValInfo>,
    pub blocks: Vec<BlockData>,
    pub exits: Vec<Exit>,
}

impl Func {
    /// Block 0 is the entry; it has no parameters.
    pub fn new(name: &str, slot_limit: u32) -> Func {
        Func { name: name.to_string(), slot_limit, vals: Vec::new(), blocks: Vec::new(), exits: Vec::new() }
    }

    pub fn block(&mut self) -> Block {
        self.blocks.push(BlockData::default());
        Block(self.blocks.len() as u32 - 1)
    }

    fn new_val(&mut self, info: ValInfo) -> Val {
        self.vals.push(info);
        Val(self.vals.len() as u32 - 1)
    }

    /// A value without a home (a raw integer, an address, a double).
    pub fn val(&mut self, class: Class) -> Val {
        self.new_val(ValInfo { class, home: None, derived: false })
    }

    /// A value that stands for the VM register `slot`.
    pub fn homed(&mut self, slot: u32) -> Val {
        self.new_val(ValInfo { class: Class::I64, home: Some(slot), derived: false })
    }

    /// An address that must not be live across a call.
    pub fn derived(&mut self) -> Val {
        self.new_val(ValInfo { class: Class::I64, home: None, derived: true })
    }

    pub fn info(&self, v: Val) -> ValInfo {
        self.vals[v.0 as usize]
    }

    pub fn class(&self, v: Val) -> Class {
        self.vals[v.0 as usize].class
    }

    /// Makes `v` (not yet defined) a parameter of `b`.
    pub fn param(&mut self, b: Block, v: Val) -> Val {
        self.blocks[b.0 as usize].params.push(v);
        v
    }

    /// Appends `dst = op`.
    pub fn ins_to(&mut self, b: Block, dst: Val, op: Op) -> Val {
        self.blocks[b.0 as usize].insts.push(Inst { dst: Some(dst), op });
        dst
    }

    /// Appends `op` with a new value of the op's natural class (`I64` for `Load`).
    pub fn ins(&mut self, b: Block, op: Op) -> Val {
        let class = match &op {
            Op::Mov(Opnd::Val(v)) => self.class(*v),
            Op::Fconst(_) | Op::FBin(..) | Op::FSqrt(_) | Op::IntToFloat(_) | Op::BitsToFloat(_) => Class::F64,
            _ => Class::I64,
        };
        let dst = self.val(class);
        self.ins_to(b, dst, op)
    }

    /// Appends an op whose result, if any, is not used.
    pub fn effect(&mut self, b: Block, op: Op) {
        self.blocks[b.0 as usize].insts.push(Inst { dst: None, op });
    }

    pub fn term(&mut self, b: Block, t: Term) {
        let slot = &mut self.blocks[b.0 as usize].term;
        assert!(slot.is_none(), "b{} already has a terminator", b.0);
        *slot = Some(t);
    }

    pub fn exit(&mut self, e: Exit) -> ExitId {
        self.exits.push(e);
        ExitId(self.exits.len() as u32 - 1)
    }

    pub fn bd(&self, b: Block) -> &BlockData {
        &self.blocks[b.0 as usize]
    }

    pub fn set_cold(&mut self, b: Block) {
        self.blocks[b.0 as usize].cold = true;
    }

    /// The values an exit stores.
    pub fn exit_uses(&self, e: ExitId, f: &mut dyn FnMut(Val)) {
        if let Some(e) = self.exits.get(e.0 as usize) {
            for (_, o) in &e.stores {
                if let Opnd::Val(v) = o {
                    f(*v)
                }
            }
        }
    }
}

impl Test {
    pub fn uses(&self, f: &mut dyn FnMut(Opnd)) {
        match *self {
            Test::Cmp(_, a, b) | Test::Bits(_, a, b) => {
                f(a);
                f(b)
            }
            Test::CmpMem(_, a, m) => {
                f(a);
                f(m.base)
            }
            Test::FCmp(_, a, b) => {
                f(Opnd::Val(a));
                f(Opnd::Val(b))
            }
        }
    }
}

impl Op {
    /// The operands, without those of the exit.
    pub fn uses(&self, f: &mut dyn FnMut(Opnd)) {
        match self {
            Op::Mov(a) | Op::Un(_, a) | Op::IntToFloat(a) | Op::BitsToFloat(a) | Op::StoreSlot(_, a) => f(*a),
            Op::Fconst(_) | Op::LoadSlot(_) | Op::PatchPoint(_) | Op::Poll(_) => {}
            Op::Bin(_, a, b) | Op::BinOvf(_, a, b, _) => {
                f(*a);
                f(*b)
            }
            Op::Lea(m) | Op::Load(m, _) => f(m.base),
            Op::AddMem(m, _) => f(m.base),
            Op::Store(m, v, _) => {
                f(m.base);
                f(*v)
            }
            Op::Set(t) | Op::Guard(t, _) => t.uses(f),
            Op::FBin(_, a, b) => {
                f(Opnd::Val(*a));
                f(Opnd::Val(*b))
            }
            Op::FSqrt(a) | Op::FloatToInt(a) | Op::FloatToBits(a) => f(Opnd::Val(*a)),
            Op::CallRt { args, .. } => args.iter().for_each(|a| f(*a)),
            Op::CallJit { target, .. } => f(*target),
            Op::CallJitMem { cell, .. } => f(cell.base),
        }
    }

    pub fn exit(&self) -> Option<ExitId> {
        match self {
            Op::BinOvf(_, _, _, e) | Op::Guard(_, e) | Op::PatchPoint(e) | Op::Poll(e) => Some(*e),
            _ => None,
        }
    }

    pub fn is_call(&self) -> bool {
        matches!(self, Op::CallRt { .. } | Op::CallJit { .. } | Op::CallJitMem { .. })
    }
}

impl Term {
    pub fn edges(&self) -> Vec<&Edge> {
        match self {
            Term::Jmp(e) => vec![e],
            Term::Br(_, a, b) => vec![a, b],
            Term::Ret(_) | Term::Exit(_) => Vec::new(),
        }
    }

    /// The operands, with the edge arguments, without those of the exit.
    pub fn uses(&self, f: &mut dyn FnMut(Opnd)) {
        match self {
            Term::Jmp(e) => e.args.iter().for_each(|a| f(*a)),
            Term::Br(t, a, b) => {
                t.uses(f);
                a.args.iter().chain(&b.args).for_each(|a| f(*a))
            }
            Term::Ret(a) => f(*a),
            Term::Exit(_) => {}
        }
    }

    pub fn exit(&self) -> Option<ExitId> {
        match self {
            Term::Exit(e) => Some(*e),
            _ => None,
        }
    }
}

// ---- printing (`--jit-dump=tossan`) ----

impl fmt::Display for Opnd {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Opnd::Val(v) => write!(f, "v{}", v.0),
            Opnd::Imm(i) => write!(f, "{i}"),
            Opnd::Pin(p) => write!(f, "{}", format!("{p:?}").to_lowercase()),
        }
    }
}

impl fmt::Display for Mem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "[{} {} {}]", self.base, if self.disp < 0 { '-' } else { '+' }, self.disp.unsigned_abs())
    }
}

impl fmt::Display for Test {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Test::Cmp(c, a, b) => write!(f, "{} {a}, {b}", format!("{c:?}").to_lowercase()),
            Test::CmpMem(c, a, m) => write!(f, "{} {a}, [{}{:+}]", format!("{c:?}").to_lowercase(), m.base, m.disp),
            Test::Bits(nz, a, b) => write!(f, "{} {a}, {b}", if *nz { "bits" } else { "nobits" }),
            Test::FCmp(c, a, b) => write!(f, "f{} v{}, v{}", format!("{c:?}").to_lowercase(), a.0, b.0),
        }
    }
}

impl fmt::Display for Edge {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "b{}", self.to.0)?;
        if !self.args.is_empty() {
            let a: Vec<String> = self.args.iter().map(|a| a.to_string()).collect();
            write!(f, "({})", a.join(", "))?;
        }
        Ok(())
    }
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let low = |s: String| s.to_lowercase();
        match self {
            Op::Mov(a) => write!(f, "mov {a}"),
            Op::Fconst(b) => write!(f, "fconst {:?}", f64::from_bits(*b)),
            Op::Bin(o, a, b) => write!(f, "{} {a}, {b}", low(format!("{o:?}"))),
            Op::BinOvf(o, a, b, e) => write!(f, "{}_ovf {a}, {b} exit{}", low(format!("{o:?}")), e.0),
            Op::Un(o, a) => write!(f, "{} {a}", low(format!("{o:?}"))),
            Op::Lea(m) => write!(f, "lea {m}"),
            Op::Load(m, w) => write!(f, "load {m} {}", low(format!("{w:?}"))),
            Op::AddMem(m, n) => write!(f, "add_mem {m}, {n}"),
            Op::Store(m, v, w) => write!(f, "store {m}, {v} {}", low(format!("{w:?}"))),
            Op::LoadSlot(s) => write!(f, "load_slot {s}"),
            Op::StoreSlot(s, v) => write!(f, "store_slot {s}, {v}"),
            Op::Set(t) => write!(f, "set {t}"),
            Op::Guard(t, e) => write!(f, "guard {t} exit{}", e.0),
            Op::FBin(o, a, b) => write!(f, "f{} v{}, v{}", low(format!("{o:?}")), a.0, b.0),
            Op::FSqrt(a) => write!(f, "fsqrt v{}", a.0),
            Op::IntToFloat(a) => write!(f, "int_to_float {a}"),
            Op::FloatToInt(a) => write!(f, "float_to_int v{}", a.0),
            Op::BitsToFloat(a) => write!(f, "bits_to_float {a}"),
            Op::FloatToBits(a) => write!(f, "float_to_bits v{}", a.0),
            Op::CallRt { helper, args } => {
                let a: Vec<String> = args.iter().map(|a| a.to_string()).collect();
                write!(f, "call_rt {helper:#x}({})", a.join(", "))
            }
            Op::CallJit { target, regs_adv, frame_adv } => {
                write!(f, "call_jit {target} regs+{regs_adv} frame+{frame_adv}")
            }
            Op::CallJitMem { cell, regs_adv, frame_adv } => {
                write!(f, "call_jit [{}{:+}] regs+{regs_adv} frame+{frame_adv}", cell.base, cell.disp)
            }
            Op::PatchPoint(e) => write!(f, "patch_point exit{}", e.0),
            Op::Poll(e) => write!(f, "poll exit{}", e.0),
        }
    }
}

impl fmt::Display for Func {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let val = |v: Val| {
            let i = self.info(v);
            let mut s = format!("v{}", v.0);
            if i.class == Class::F64 {
                s.push_str(":f64");
            }
            if let Some(h) = i.home {
                s.push_str(&format!("@{h}"));
            }
            if i.derived {
                s.push_str(":derived");
            }
            s
        };
        writeln!(f, "func {} (slots {})", self.name, self.slot_limit)?;
        for (i, b) in self.blocks.iter().enumerate() {
            let p: Vec<String> = b.params.iter().map(|v| val(*v)).collect();
            writeln!(f, "b{i}({}):", p.join(", "))?;
            for inst in &b.insts {
                match inst.dst {
                    Some(d) => writeln!(f, "  {} = {}", val(d), inst.op)?,
                    None => writeln!(f, "  {}", inst.op)?,
                }
            }
            match &b.term {
                Some(Term::Jmp(e)) => writeln!(f, "  jmp {e}")?,
                Some(Term::Br(t, a, b)) => writeln!(f, "  br {t} ? {a} : {b}")?,
                Some(Term::Ret(a)) => writeln!(f, "  ret {a}")?,
                Some(Term::Exit(e)) => writeln!(f, "  side_exit exit{}", e.0)?,
                None => writeln!(f, "  (no terminator)")?,
            }
        }
        for (i, e) in self.exits.iter().enumerate() {
            let s: Vec<String> = e.stores.iter().map(|(s, o)| format!("slot{s} <- {o}")).collect();
            writeln!(f, "exit{i}: helper {:#x} arg {} [{}]", e.helper, e.arg, s.join(", "))?;
        }
        Ok(())
    }
}
