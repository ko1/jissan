//! The executable form of a function: BASSAN laid out as one sequence of `Op`s.
//!
//! BASSAN stays the program's representation; this is derived from it once, for the interpreter.
//! * A register is an SSA value id (plus one scratch register, `nregs - 1`).
//! * Blocks follow each other in their order; edges become jumps (none to the next block).
//! * Block arguments become `move`s before the jump.  The copy is parallel, so the moves are
//!   ordered, and a cycle goes through the scratch register.  An edge of a `branch` or to a
//!   handler that passes arguments gets a stub: its moves and a jump, after the last block.
//! * A `Try` is its instruction and an entry of `handlers`: nothing is executed for it unless
//!   the instruction raises.

use crate::compile::FuncInfo;
use crate::insn::{ASET, BLOCK_GIVEN, BinaryOp, BlockArg, CheckMatchType, DefinedType, FuncId, HashCopy, Insn, Keywords, LENGTH, NOT, SIZE, Splat, Sym};
use crate::value::Value as V;
use bassan::{ArgList, Edge, Func, Inst, Term};
use std::fmt;

/// Operands are registers unless said otherwise; the first is the destination.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Lit(u32, V),
    /// (destination, receiver, argument, the send site): its slow path is that send.
    OptPlus(u32, u32, u32, Site),
    OptMinus(u32, u32, u32, Site),
    OptMult(u32, u32, u32, Site),
    OptDiv(u32, u32, u32, Site),
    OptMod(u32, u32, u32, Site),
    OptLt(u32, u32, u32, Site),
    OptLe(u32, u32, u32, Site),
    OptGt(u32, u32, u32, Site),
    OptGe(u32, u32, u32, Site),
    OptEq(u32, u32, u32, Site),
    OptNeq(u32, u32, u32, Site),
    OptAref(u32, u32, u32, Site),
    OptLtlt(u32, u32, u32, Site),
    OptAnd(u32, u32, u32, Site),
    OptGtgt(u32, u32, u32, Site),
    OptEqq(u32, u32, u32, Site),
    OptOr(u32, u32, u32, Site),
    /// (destination, receiver, an Integer, the send site): `opt_*` with a literal argument.
    /// Its slow path sends the method with that Integer (in the scratch register).
    OptPlusImm(u32, u32, i32, Site),
    OptMinusImm(u32, u32, i32, Site),
    OptLtImm(u32, u32, i32, Site),
    OptLeImm(u32, u32, i32, Site),
    OptGtImm(u32, u32, i32, Site),
    OptGeImm(u32, u32, i32, Site),
    OptEqImm(u32, u32, i32, Site),
    OptNeqImm(u32, u32, i32, Site),
    OptAndImm(u32, u32, i32, Site),
    OptModImm(u32, u32, i32, Site),
    OptOrImm(u32, u32, i32, Site),
    /// `opt_lt` etc. (and `_imm`) followed by a `Branch` on its destination (`fuse_branches`):
    /// the fast path also takes that branch; the slow path is the op's, then the `Branch` runs.
    OptLtBranch(u32, u32, u32, Site),
    OptLeBranch(u32, u32, u32, Site),
    OptGtBranch(u32, u32, u32, Site),
    OptGeBranch(u32, u32, u32, Site),
    OptEqBranch(u32, u32, u32, Site),
    OptNeqBranch(u32, u32, u32, Site),
    OptLtImmBranch(u32, u32, i32, Site),
    OptLeImmBranch(u32, u32, i32, Site),
    OptGtImmBranch(u32, u32, i32, Site),
    OptGeImmBranch(u32, u32, i32, Site),
    OptEqImmBranch(u32, u32, i32, Site),
    OptNeqImmBranch(u32, u32, i32, Site),
    /// (receiver, index, value, the send site): no destination, the send's value goes to the
    /// scratch register.
    OptAset(u32, u32, u32, Site),
    /// (destination, receiver, index into `Program::sites`)
    OptNot(u32, u32, u32),
    /// (destination, receiver, index into `Program::sites`)
    Send(u32, u32, u32),
    /// (name, function)
    DefineMethod(Sym, FuncId),
    /// (object, name, function)
    DefineSingletonMethod(u32, Sym, FuncId),
    /// (destination, target, body)
    SingletonClass(u32, u32, FuncId),
    /// (new name, old name)
    SetMethodAlias(Sym, Sym),
    /// (the name, a Symbol)
    UndefMethod(u32),
    /// (destination, index into `Program::sites`): the name is the current method's.
    Super(u32, u32),
    /// (destination, superclass, index into `Program::class_defs`)
    DefineClass(u32, u32, u32),
    /// (destination, name, index into `Vm::const_caches`: the numbers of the ivar caches)
    GetConstant(u32, Sym, u32),
    SetConstant(Sym, u32),
    /// (destination, scope, name)
    GetConstantFrom(u32, u32, Sym),
    /// (scope, name, value)
    SetConstantIn(u32, Sym, u32),
    /// (destination, name), and `Insn::GetRegexp` and `Insn::GetSpecial` (the number of the literal or the group), and `Insn::DupArray`: one
    /// variant, as two more cost gcd +0.6 % (`OptSize`).
    GetGlobal(u32, Global),
    SetGlobal(Sym, u32),
    Raise(u32),
    /// (destination, start and length of the arguments in the function's pool, the last one is
    /// the keyword arguments' Hash; the only argument is an Array of the arguments)
    InvokeBlock(u32, u32, u32, bool, bool),
    /// (destination, target, pattern Array, how)
    CheckMatch(u32, u32, u32, CheckMatchType),
    /// (destination, receiver, index into `Program::sites`)
    OptBlockGiven(u32, u32, u32),
    /// (destination, what, the receiver, name)
    Defined(u32, DefinedType, u32, Sym),
    /// (destination, environment, hops << 24 | index)
    GetLocal(u32, u32, u32),
    /// (environment, hops << 24 | index, value)
    SetLocal(u32, u32, u32),
    /// (destination, outer environment, size)
    NewEnv(u32, u32, u32),
    OuterEnv(u32),
    BlockProc(u32),
    /// (destination, environment, function)
    NewLambda(u32, u32, FuncId),
    ArgumentMissing(u32, u32),
    /// (destination, index into `Program::strings`)
    NewString(u32, u32),
    /// (destination, start and length of the elements in the pool)
    NewArray(u32, u32, u32),
    /// (destination, value, 1 if its only use is the lone `*x` argument of a send: an Array is
    /// then passed as it is, not copied, as CRuby's `splatarray false`)
    /// 2 and more: `Insn::SplatHash`, 2 + its `HashCopy` (not a variant of its own: gcd +0.6 %, `run`'s code).
    SplatArray(u32, u32, u32),
    /// (destination, start and length of the keys and values in the pool)
    NewHash(u32, u32, u32),
    ConcatArray(u32, u32, u32),
    ToArray(u32, u32),
    /// (destination, array, index)
    ArrayElement(u32, u32, u32),
    /// (destination, array, before << 16 | after): the counts of `ArrayRest` / `ArrayPost`
    ArrayRest(u32, u32, u32),
    ArrayPost(u32, u32, u32),
    /// (destination, begin, end)
    NewRange(u32, u32, u32),
    NewRangeExclusive(u32, u32, u32),
    /// (destination, start and length of the parts in the pool)
    /// (destination, start and length of the parts in the pool, the template's literal); the
    /// length in a `Site`'s three bytes, so that the op stays 16 bytes.
    ConcatStrings(u32, u32, Site, u32),
    ToS(u32, u32),
    ToSRefined(u32, u32),
    Intern(u32, u32),
    /// (destination, and the inline cache: the shape and the slot of the last object read,
    /// `NO_SHAPE` before).  The VM writes the cache into the op (`Code::ops` are `Cell`s), so a
    /// hit indexes no table; the name is in `Code::ivar_names`.  Until `Code` is made, the slot
    /// holds the name (`lower`, `take_ivar_names`).
    GetInstanceVariable(u32, u32, u32),
    /// `GetInstanceVariable` followed by a `Branch` on its value (`fuse_branches`).
    GetInstanceVariableBranch(u32, u32, u32),
    /// (name, value, index into `Vm::ivcs`)
    /// (value, and the inline cache of a set of a slot the object has: its shape and the slot,
    /// as `GetInstanceVariable`'s).  The name, and the `Vm::ivcs` index of the cache of a set
    /// that adds the slot, are in `Code::ivar_names`.
    SetInstanceVariable(u32, u32, u32),
    GetClassVariable(u32, Sym),
    SetClassVariable(Sym, u32),
    Break(u32),
    NonlocalReturn(u32),
    Move(u32, u32),
    /// The operand is a pc.
    Jump(u32),
    /// (condition, pc if true, pc if false)
    Branch(u32, u32, u32),
    /// (value, pc if nil, pc if not)
    BranchNil(u32, u32, u32),
    Return(u32),
    Unreachable,
    /// Only in code lowered for the JIT (docs/jit.md 4.5): the first op of a function, with
    /// how often it was entered (the VM counts in the op, `Code::ops` are `Cell`s).  Once the
    /// function is compiled: `ENTER_JIT` + the number of its machine code (`Jit::entries`),
    /// which runs the frame until it returns, raises or leaves to the op at the frame's pc
    /// (docs/jit.md 3.3; printed as `enter_jit`).  Not an op of its own: a variant more
    /// changed `run`'s code (`opt_neq_imm_branch` +1 instruction).
    Enter(u32),
    /// Only in code lowered for the JIT: the first op of a loop header (a block with a back
    /// edge), with how often control came to it.
    LoopHead(u32),
    /// (destination, receiver, index into `Program::sites`, `OPT_LENGTH` for `opt_length`).  One
    /// variant, last: two, or one elsewhere, cost mandelbrot +0.1 % or gcd +0.6 % (`run`'s code).
    OptSize(u32, u32, u32),
    /// `Insn::CheckInts` (docs/interrupts.md), but where the loop has an op that sees an interrupt itself (`drop_checks`).
    CheckInts(bool),
    /// `GARUBY_CHECK_LOCALS=1` (locals.rs): variable `.0` has what is in register `.1` from here on (`u32::MAX`: no object).
    /// `.0 == u32::MAX`: the frame starts, with so many variables.
    Shadow(u32, u32),
}

/// What `Op::GetGlobal` reads.
#[derive(Clone, Copy, Debug)]
pub enum Global {
    Name(Sym),
    Regexp(u32),
    Special(u32),
    Array(u32),
}

/// `Op::OptSize`'s bit for `opt_length` in the site operand (sites are below 2^24).
pub const OPT_LENGTH: u32 = 1 << 31;

/// `Op::Enter`'s operand from here on: the function is compiled.
pub const ENTER_JIT: u32 = 1 << 31;
/// With `ENTER_JIT`: the body is entered by `Vm::enter_jit_calls` (it calls natively, or
/// assumes the class of `self`).
pub const ENTER_CALLS: u32 = 1 << 30;

/// The index of a send site in the three bytes after an `Op`'s tag, so that an `opt_*` op with
/// three registers stays 16 bytes.
#[derive(Clone, Copy, Debug)]
pub struct Site([u8; 3]);

impl Site {
    fn new(i: u32) -> Self {
        assert!(i < 1 << 24, "more than 2^24 send sites");
        let b = i.to_le_bytes();
        Site([b[0], b[1], b[2]])
    }
    pub fn get(self) -> u32 { u32::from_le_bytes([self.0[0], self.0[1], self.0[2], 0]) }
}

/// What a `send` needs besides its registers.  The arguments are a list in the function's pool;
/// an `opt_*` op's are in its registers (`args` only counts them).
#[derive(Clone, Copy, Debug)]
pub struct SendSite {
    pub mid: Sym,
    pub args: ArgList,
    pub form: SiteForm,
    /// The call may call a private method (`Insn::Send`'s `fcall`).
    pub fcall: bool,
    pub block: SiteBlock,
    pub splat: Splat,
    pub kw: KwCode,
}

/// `Keywords` in 4 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KwCode(u32);

impl KwCode {
    pub const NONE: KwCode = KwCode(0);
    pub const HASH: KwCode = KwCode(1);
    /// The number of the list, if it is `Keywords::Names`.
    #[inline]
    pub fn names(self) -> Option<u32> { self.0.checked_sub(2) }
    pub fn of(k: Keywords) -> Self {
        KwCode(match k {
            Keywords::None => 0,
            Keywords::Hash => 1,
            Keywords::Names(n) => n + 2,
        })
    }
    #[inline]
    pub fn get(self) -> Keywords {
        match self.0 {
            0 => Keywords::None,
            1 => Keywords::Hash,
            n => Keywords::Names(n - 2),
        }
    }
    #[inline]
    pub fn any(self) -> bool { self.0 != 0 }
}

/// What a call site is besides a plain call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SiteForm {
    Call,
    /// A bare name (`Insn::Send`'s `vcall`).
    Vcall,
    /// `Insn::Send`'s `refined` (docs/refinements.md): `Vm::send_miss` never fills its cache.
    Refined,
    RefinedVcall,
    /// The send of an `opt_*` op: its arguments are in the op, `SendSite::args` only counts them.
    Opt,
}

impl SiteForm {
    fn of(vcall: bool, refined: bool) -> Self {
        match (vcall, refined) {
            (false, false) => SiteForm::Call,
            (true, false) => SiteForm::Vcall,
            (false, true) => SiteForm::Refined,
            (true, true) => SiteForm::RefinedVcall,
        }
    }
    pub fn vcall(self) -> bool { matches!(self, SiteForm::Vcall | SiteForm::RefinedVcall) }
    pub fn refined(self) -> bool { matches!(self, SiteForm::Refined | SiteForm::RefinedVcall) }
}

/// `class name` / `module name`: its body, and the register of `under` in `class under::name`.
#[derive(Clone, Copy, Debug)]
pub struct ClassDef {
    pub name: Sym,
    pub body: FuncId,
    pub module: bool,
    pub under: Option<u32>,
}

/// The block of a call site: registers are of the calling frame.
#[derive(Clone, Copy, Debug)]
pub enum SiteBlock {
    None,
    /// A block literal: its function and the register of the environment it sees.
    Literal(FuncId, u32),
    /// `f(&x)`: the register of `x`.
    Pass(u32),
    /// `f(...)`: as `Pass` (`BlockArg::Forward`).
    Forward(u32),
}

impl SiteBlock {
    fn of(b: BlockArg) -> Self {
        match b {
            BlockArg::None => SiteBlock::None,
            BlockArg::Literal(f, env) => SiteBlock::Literal(f, env.0),
            BlockArg::Pass(v) => SiteBlock::Pass(v.0),
            BlockArg::Forward(v) => SiteBlock::Forward(v.0),
        }
    }
}

/// If the op at `pc` raises, the exception goes to register `exc` and control to `target`.
#[derive(Clone, Copy, Debug)]
pub struct Handler {
    pub pc: u32,
    pub target: u32,
    pub exc: u32,
}

#[derive(Debug)]
pub struct Code {
    pub name: String,
    /// In `Cell`s: the VM writes the inline caches of `GetInstanceVariable` into them.
    pub ops: Vec<std::cell::Cell<Op>>,
    /// The names of the `Get/SetInstanceVariable(Branch)` ops by pc (sorted), and the index of
    /// a set's cache in `Vm::ivcs` (0 for a get).
    pub ivar_names: Vec<(u32, Sym, u32)>,
    /// The source line of each op.
    pub lines: Vec<u32>,
    /// Sorted by `pc`.
    pub handlers: Vec<Handler>,
    pub nregs: u32,
    /// The size of the environment, after the registers in the frame (0 if there is none).
    /// In a block it is 1: the slot holds the environment the block was made in (`outer_env`).
    pub nenv: u32,
    /// `nregs + nenv`: the frame size (`run` reloads it on every call and return).
    pub frame: u32,
    /// Without `self`.
    pub nparams: u32,
    /// The required parameters (the fewest arguments): those before the first optional one,
    /// and the `npost` ones after the optional ones or `*rest`.
    pub nrequired: u32,
    pub npost: u32,
    /// A parameter is `*rest` (counted in `nparams`): after the optional ones.
    pub rest: bool,
    /// `rest || npost > 0`: the arguments are not simply copied to the parameters in order.
    pub rest_or_post: bool,
    /// It takes keywords, or takes none by `**nil` (`FuncInfo` has more of them).
    pub kw: bool,
    /// The parameters of the keywords, the last ones but `&b` (counted in `nparams`): one for each
    /// name, UNDEF if it is not given, then `**rest`.
    pub nkw: u16,
    /// The parameters are only required, optional and named ones, one register each, in the frame:
    /// a call site can say which argument goes where (`Vm::bind_site`).
    pub direct: bool,
    /// A block's last parameter is `&b` (counted in `nparams`).
    pub block_param: bool,
    /// A block whose arguments `Vm::block_args` lays out (not only required, optional, `*rest`).
    pub block_args_slow: bool,
    /// Only required parameters (no optional, `*rest`, post, keyword or `&b`), and the frame
    /// holds them: a call with that many plain arguments copies them and pushes the frame
    /// (`Vm::send_op`).
    pub simple: bool,
    /// How many blocks deep the function is (`FuncInfo::block_level`).
    pub block_level: u16,
    /// The source file (`Vm::files`).
    pub file: u32,
    /// `FuncInfo::pack` / `values`: one yield's values come packed in the parameter (`Vm::enter_block`).
    pub pack: bool,
    pub values: bool,
    /// `Vm::enter_block_fast` takes a call of `fast_lo..=fast_lo + fast_span` arguments (it
    /// copies `fast_lo`) if `fast_block`: not `*rest`, not laid out by `block_args`, a small frame.
    pub fast_block: bool,
    pub fast_lo: u32,
    pub fast_span: u32,
    /// The argument lists of the ops (the BASSAN function's pool).
    pub pool: Vec<bassan::Value>,
}

/// How the VM's table of functions (`Vm::codes`) refers to a function's code, and how a unit
/// holds it: the only place that says so (docs/require.md 8.1, user 2026-11-27).  Leaked with
/// the unit; `Rc<Code>` (`UnitCode = Rc<Code>`, `code_ref` = `Rc::clone`) was measured too
/// (require.md 10.1), for a GC that would drop the code of a unit nothing reaches (8.2).
pub type CodeRef<'p> = &'p Code;
pub type UnitCode = Code;
pub fn unit_code(c: Code) -> UnitCode { c }
pub fn code_ref(c: &UnitCode) -> CodeRef<'_> { c }
/// Another `CodeRef` to the same code.
#[inline(always)]
pub fn share<'p>(r: &CodeRef<'p>) -> CodeRef<'p> { r }

impl Op {
    /// The operator of an `opt_*` op of two operands.
    pub fn binary_op(self) -> Option<BinaryOp> {
        Some(match self {
            Op::OptPlus(..) => BinaryOp::Plus,
            Op::OptMinus(..) => BinaryOp::Minus,
            Op::OptMult(..) => BinaryOp::Mult,
            Op::OptDiv(..) => BinaryOp::Div,
            Op::OptMod(..) => BinaryOp::Mod,
            Op::OptLt(..) => BinaryOp::Lt,
            Op::OptLe(..) => BinaryOp::Le,
            Op::OptGt(..) => BinaryOp::Gt,
            Op::OptGe(..) => BinaryOp::Ge,
            Op::OptEq(..) => BinaryOp::Eq,
            Op::OptNeq(..) => BinaryOp::Neq,
            Op::OptAref(..) => BinaryOp::Aref,
            Op::OptLtlt(..) => BinaryOp::Ltlt,
            Op::OptAnd(..) => BinaryOp::And,
            Op::OptGtgt(..) => BinaryOp::Gtgt,
            Op::OptEqq(..) => BinaryOp::Eqq,
            Op::OptOr(..) => BinaryOp::Or,
            Op::OptPlusImm(..) => BinaryOp::Plus,
            Op::OptMinusImm(..) => BinaryOp::Minus,
            Op::OptLtImm(..) => BinaryOp::Lt,
            Op::OptLeImm(..) => BinaryOp::Le,
            Op::OptGtImm(..) => BinaryOp::Gt,
            Op::OptGeImm(..) => BinaryOp::Ge,
            Op::OptEqImm(..) => BinaryOp::Eq,
            Op::OptNeqImm(..) => BinaryOp::Neq,
            Op::OptAndImm(..) => BinaryOp::And,
            Op::OptModImm(..) => BinaryOp::Mod,
            Op::OptOrImm(..) => BinaryOp::Or,
            Op::OptLtBranch(..) | Op::OptLtImmBranch(..) => BinaryOp::Lt,
            Op::OptLeBranch(..) | Op::OptLeImmBranch(..) => BinaryOp::Le,
            Op::OptGtBranch(..) | Op::OptGtImmBranch(..) => BinaryOp::Gt,
            Op::OptGeBranch(..) | Op::OptGeImmBranch(..) => BinaryOp::Ge,
            Op::OptEqBranch(..) | Op::OptEqImmBranch(..) => BinaryOp::Eq,
            Op::OptNeqBranch(..) | Op::OptNeqImmBranch(..) => BinaryOp::Neq,
            _ => return None,
        })
    }

    /// The op without its branch: what a fused op's slow path does.
    pub fn unfused(self) -> Op {
        match self {
            Op::OptLtBranch(d, a, b, s) => Op::OptLt(d, a, b, s),
            Op::OptLeBranch(d, a, b, s) => Op::OptLe(d, a, b, s),
            Op::OptGtBranch(d, a, b, s) => Op::OptGt(d, a, b, s),
            Op::OptGeBranch(d, a, b, s) => Op::OptGe(d, a, b, s),
            Op::OptEqBranch(d, a, b, s) => Op::OptEq(d, a, b, s),
            Op::OptNeqBranch(d, a, b, s) => Op::OptNeq(d, a, b, s),
            Op::OptLtImmBranch(d, a, i, s) => Op::OptLtImm(d, a, i, s),
            Op::OptLeImmBranch(d, a, i, s) => Op::OptLeImm(d, a, i, s),
            Op::OptGtImmBranch(d, a, i, s) => Op::OptGtImm(d, a, i, s),
            Op::OptGeImmBranch(d, a, i, s) => Op::OptGeImm(d, a, i, s),
            Op::OptEqImmBranch(d, a, i, s) => Op::OptEqImm(d, a, i, s),
            Op::OptNeqImmBranch(d, a, i, s) => Op::OptNeqImm(d, a, i, s),
            Op::GetInstanceVariableBranch(d, s, i) => Op::GetInstanceVariable(d, s, i),
            op => op,
        }
    }

    /// Is it a binary `opt_*` op whose argument is its literal (no register is read for it)?
    pub fn has_imm(self) -> bool {
        matches!(
            self.unfused(),
            Op::OptPlusImm(..) | Op::OptMinusImm(..) | Op::OptLtImm(..) | Op::OptLeImm(..) | Op::OptGtImm(..) | Op::OptGeImm(..) | Op::OptEqImm(..) | Op::OptNeqImm(..) | Op::OptAndImm(..) | Op::OptModImm(..) | Op::OptOrImm(..)
        )
    }

    /// The send site of an `opt_*` op of two operands whose fallback is the plain send
    /// (`Vm::opt_send`).
    pub fn binary_site(self) -> Option<u32> {
        match self.unfused() {
            Op::OptPlus(_, _, _, s) | Op::OptMinus(_, _, _, s) | Op::OptMult(_, _, _, s) | Op::OptDiv(_, _, _, s) | Op::OptMod(_, _, _, s) => Some(s.get()),
            Op::OptLt(_, _, _, s) | Op::OptLe(_, _, _, s) | Op::OptGt(_, _, _, s) | Op::OptGe(_, _, _, s) | Op::OptEq(_, _, _, s) | Op::OptNeq(_, _, _, s) => Some(s.get()),
            Op::OptAnd(_, _, _, s) | Op::OptOr(_, _, _, s) | Op::OptGtgt(_, _, _, s) | Op::OptEqq(_, _, _, s) => Some(s.get()),
            Op::OptPlusImm(_, _, _, s) | Op::OptMinusImm(_, _, _, s) | Op::OptLtImm(_, _, _, s) | Op::OptLeImm(_, _, _, s) | Op::OptGtImm(_, _, _, s) | Op::OptGeImm(_, _, _, s) => Some(s.get()),
            Op::OptEqImm(_, _, _, s) | Op::OptNeqImm(_, _, _, s) | Op::OptAndImm(_, _, _, s) | Op::OptOrImm(_, _, _, s) | Op::OptModImm(_, _, _, s) => Some(s.get()),
            _ => None,
        }
    }

    /// The fused op of a comparison followed by a branch on its value.
    fn fused(self) -> Option<Op> {
        Some(match self {
            Op::OptLt(d, a, b, s) => Op::OptLtBranch(d, a, b, s),
            Op::OptLe(d, a, b, s) => Op::OptLeBranch(d, a, b, s),
            Op::OptGt(d, a, b, s) => Op::OptGtBranch(d, a, b, s),
            Op::OptGe(d, a, b, s) => Op::OptGeBranch(d, a, b, s),
            Op::OptEq(d, a, b, s) => Op::OptEqBranch(d, a, b, s),
            Op::OptNeq(d, a, b, s) => Op::OptNeqBranch(d, a, b, s),
            Op::OptLtImm(d, a, i, s) => Op::OptLtImmBranch(d, a, i, s),
            Op::OptLeImm(d, a, i, s) => Op::OptLeImmBranch(d, a, i, s),
            Op::OptGtImm(d, a, i, s) => Op::OptGtImmBranch(d, a, i, s),
            Op::OptGeImm(d, a, i, s) => Op::OptGeImmBranch(d, a, i, s),
            Op::OptEqImm(d, a, i, s) => Op::OptEqImmBranch(d, a, i, s),
            Op::OptNeqImm(d, a, i, s) => Op::OptNeqImmBranch(d, a, i, s),
            Op::GetInstanceVariable(d, s, i) => Op::GetInstanceVariableBranch(d, s, i),
            _ => return None,
        })
    }
}

/// The names that `op_of` left in the slot of the `Get/SetInstanceVariable(Branch)` ops, which
/// get an empty cache (`NO_SHAPE`, slot 0); a set gets its `Vm::ivcs` entry.
fn take_ivar_names(ops: &mut [Op], tables: &mut Tables) -> Vec<(u32, Sym, u32)> {
    let mut names = Vec::new();
    for (pc, op) in ops.iter_mut().enumerate() {
        match op {
            Op::GetInstanceVariable(_, _, i) | Op::GetInstanceVariableBranch(_, _, i) => {
                names.push((pc as u32, Sym(*i), 0));
                *i = 0;
            }
            Op::SetInstanceVariable(_, _, i) => {
                names.push((pc as u32, Sym(*i), tables.ivc()));
                *i = 0;
            }
            _ => {}
        }
    }
    names
}

impl Code {
    /// The name of the `Get/SetInstanceVariable(Branch)` at `pc`, and a set's `Vm::ivcs` index.
    pub fn ivar_name(&self, pc: usize) -> (Sym, u32) {
        let i = self.ivar_names.binary_search_by_key(&(pc as u32), |&(p, ..)| p).expect("not an instance variable op");
        (self.ivar_names[i].1, self.ivar_names[i].2)
    }
}

/// A comparison or an instance variable read whose next op branches on its value becomes the fused op (the `Branch` stays,
/// for the slow path and for jumps to it).
fn fuse_branches(ops: &mut [Op]) {
    for i in 0..ops.len().saturating_sub(1) {
        let d = match ops[i] {
            Op::OptLt(d, ..) | Op::OptLe(d, ..) | Op::OptGt(d, ..) | Op::OptGe(d, ..) | Op::OptEq(d, ..) | Op::OptNeq(d, ..) => d,
            Op::OptLtImm(d, ..) | Op::OptLeImm(d, ..) | Op::OptGtImm(d, ..) | Op::OptGeImm(d, ..) | Op::OptEqImm(d, ..) | Op::OptNeqImm(d, ..) => d,
            Op::GetInstanceVariable(d, ..) => d,
            _ => continue,
        };
        if let Op::Branch(c, ..) = ops[i + 1] && c == d && let Some(f) = ops[i].fused() {
            ops[i] = f;
        }
    }
}

impl SendSite {
    /// The site of an `opt_*` op: `argc` arguments in its registers, no block.
    fn opt(mid: Sym, argc: u32, fcall: bool) -> Self { SendSite { mid, args: ArgList { start: 0, len: argc }, form: SiteForm::Opt, fcall, block: SiteBlock::None, splat: Splat::No, kw: KwCode::NONE } }
}

/// `Code::frame` of a function that is not compiled yet: no frame's size, so that a call of it goes the slow way
/// (`Vm::enter_func`).
const DEFERRED: u32 = u32::MAX;

impl Code {
    /// Its body is compiled when it is called (docs/lazy-compile.md); only its name, place and parameters are there.
    #[inline]
    pub fn is_deferred(&self) -> bool { self.frame == DEFERRED }

    /// The code of `f`, a function whose body is not compiled yet.
    pub fn deferred(f: &Func<Insn>, info: &FuncInfo) -> Code { Code { frame: DEFERRED, simple: false, direct: false, fast_block: false, ..Code::without_body(f, info, 0) } }

    /// What does not come from the body of `f`, whose frame has `nregs` registers.
    fn without_body(f: &Func<Insn>, info: &FuncInfo, nregs: u32) -> Code {
        let nparams = f.blocks[0].params.len() as u32 - 1;
        // A pack block is taken only with one argument.
        let (fast_lo, fast_span) = if info.pack { (1, 0) } else { (nparams, u32::MAX) };
        let fast_block = !info.rest && !(info.npost > 0 || info.kw || info.block_param) && nregs + info.nenv <= crate::vm::SMALL_FRAME as u32;
        Code { name: f.name.clone(), ops: Vec::new(), ivar_names: Vec::new(), lines: Vec::new(), block_level: u16::try_from(info.block_level).expect("blocks nested too deep"), handlers: Vec::new(), nregs, nenv: info.nenv, frame: nregs + info.nenv, nparams: nparams, nrequired: info.nrequired, npost: info.npost, rest: info.rest, rest_or_post: info.rest || info.npost > 0, block_param: info.block_param, block_args_slow: info.npost > 0 || info.kw || info.block_param, kw: info.kw, nkw: u16::try_from(info.nkw).expect("too many keywords"), direct: !info.rest && info.npost == 0 && !info.kwrest && !info.block_param && !info.block && nregs + info.nenv > nparams, simple: !info.rest && info.npost == 0 && !info.kw && !info.block_param && info.nrequired == nparams && nregs + info.nenv >= f.blocks[0].params.len() as u32, file: info.file, pack: info.pack, values: info.values, fast_block, fast_lo, fast_span, pool: Vec::new() }
    }

    pub fn handler(&self, pc: usize) -> Option<&Handler> {
        self.handlers.binary_search_by_key(&(pc as u32), |h| h.pc).ok().map(|i| &self.handlers[i])
    }
}

/// `LowerMap::reg` of a value without a register, `LowerMap::inst_pc` of an instruction without an op.
pub const NO_REG: u32 = u32::MAX;
pub const NO_PC: u32 = u32::MAX;
/// `Lower::origin` of an op that is no instruction's (a move, a jump, a terminator, `enter`),
/// and the bit of a `loop_head`'s (the rest is its block).
const NO_ORIGIN: u32 = u32::MAX;
const BLOCK_ORIGIN: u32 = 1 << 31;

/// What `lower` decided about a function, for the JIT (docs/jit.md 2.1): JIT code runs on the
/// interpreter's frame, so it must agree with `Code` on the registers and the pcs.  Made only
/// in JIT mode.
#[derive(Debug, Default)]
pub struct LowerMap {
    /// The register of each value.  `NO_REG`: it has none (a `lit` read only as the literal of
    /// `opt_*_imm` ops, a value nothing defines).
    pub reg: Vec<u32>,
    /// The number of each block's first instruction: the instructions are numbered in block
    /// order, a `Try`'s instruction after those of its block.
    pub inst_base: Vec<u32>,
    /// The pc of the op of each instruction (its inline cache, the pc to resume at).  A tail
    /// that `copy_tails` copied is the original's.  `NO_PC`: no op does it (a `lit` folded
    /// into `opt_*_imm` ops; a `lit nil` whose register nothing else writes, nil from the
    /// frame's start; an instruction nothing reaches).
    pub inst_pc: Vec<u32>,
    /// By value: a variable of the program has it (`held::named_values`).  May be shorter than `reg`: the others none.
    pub named: Vec<bool>,
    /// The loop headers that have a `loop_head` op: (block, pc), by pc.
    pub loop_heads: Vec<(u32, u32)>,
}

impl LowerMap {
    /// The number of instruction `i` of block `b` (`i == insts.len()`: its `Try`'s).
    pub fn inst(&self, b: usize, i: usize) -> usize { self.inst_base[b] as usize + i }
    /// The bytes it holds.
    pub fn bytes(&self) -> usize { 4 * (self.reg.capacity() + self.inst_base.capacity() + self.inst_pc.capacity() + 2 * self.loop_heads.capacity()) }
}

/// A place that holds a pc to fill in once the layout is known.
enum Slot {
    Jump(usize),
    BranchTrue(usize),
    BranchFalse(usize),
    Handler(usize),
}

/// Where an edge leads once empty blocks are looked through (`Lower::follow`).
enum Dest {
    /// The block, after the parallel copy (destination, source) into its live parameters.
    Block(usize, Vec<(u32, u32)>),
    Return(u32),
    /// An empty block's `branch` (or `branchnil` if true) on a register, with both arms.
    Branch(bool, u32, Box<Dest>, Box<Dest>),
}

/// What is known on an edge: (register, the test was `branchnil`, it went to `to[0]`).
type Known = Option<(u32, bool, bool)>;

struct Lower<'a> {
    f: &'a Func<Insn>,
    ops: Vec<Op>,
    lines: Vec<u32>,
    /// The line of the ops being emitted.
    line: u32,
    handlers: Vec<Handler>,
    /// (slot, the block whose pc goes there)
    fixes: Vec<(Slot, usize)>,
    /// Stubs to emit after the blocks: (slot that jumps to the stub, where it leads, line).
    stubs: Vec<(Slot, Dest, u32)>,
    /// `live[v]`: the value is read (block parameters that are only copied on are not).
    live: Vec<bool>,
    handler: Vec<bool>,
    /// `local[b]`: block `b`'s parameters are read only by its terminator, so that an edge may
    /// go past it without setting them.
    local: Vec<bool>,
    /// The register of each value (`Alloc::reg`).
    reg: Vec<u32>,
    /// The scratch register (`nregs - 1`).
    scratch: u32,
    /// JIT mode: `loop_head[b]`, block `b` is a loop header (empty otherwise).
    loop_head: Vec<bool>,
    /// JIT mode: what each op is of (an instruction's number, `BLOCK_ORIGIN | block`,
    /// `NO_ORIGIN`), as `lines` (empty otherwise).
    origin: Vec<u32>,
    /// The origin of the ops being emitted.
    at: u32,
    /// JIT mode, debug builds: the kind of the op made for each instruction (`check_map`).
    made: Vec<(u32, std::mem::Discriminant<Op>)>,
}

/// The tables of a unit that its ops index (numbered from the `first_*`, docs/require.md 1.3).
pub struct Tables {
    /// `sites[i]` is filled for the send whose `cache` is `first_site + i`.
    pub first_site: u32,
    pub sites: Vec<Option<SendSite>>,
    /// (name, body, is a module) of each `define_class`.
    pub first_class_def: u32,
    pub class_defs: Vec<ClassDef>,
    /// The inline caches of `get/set_instance_variable` are `first_ivc ..`, `nivcs` of them.
    pub first_ivc: u32,
    pub nivcs: u32,
}

impl Tables {
    fn site(&mut self, cache: u32, s: SendSite) { self.sites[(cache - self.first_site) as usize] = Some(s); }
    fn ivc(&mut self) -> u32 {
        self.nivcs += 1;
        self.first_ivc + self.nivcs - 1
    }
}

/// The code of `f`, and the register of each of its values (`Alloc::reg`).  With `jit`: the
/// code counts (`Op::Enter`, `Op::LoopHead`), and the map is made.
pub fn lower(f: &Func<Insn>, info: &FuncInfo, sites: &mut Tables, jit: bool) -> (Code, Vec<u32>, Option<LowerMap>) {
    let live = live_values(f);
    let (imm, lit_read) = immediates(f);
    let a = allocate(f, &live, &imm, &lit_read);
    let lone = lone_splats(f);
    let loop_head = if jit { loop_headers(f) } else { Vec::new() };
    let mut l = Lower { f, ops: Vec::new(), lines: Vec::new(), line: 0, handlers: Vec::new(), fixes: Vec::new(), stubs: Vec::new(), live, handler: f.handler_blocks(), local: local_params(f), reg: a.reg, scratch: a.n, loop_head, origin: Vec::new(), at: NO_ORIGIN, made: Vec::new() };
    let mut block_pc = Vec::with_capacity(f.blocks.len());
    let mut inst_base = Vec::new();
    let mut ninsts = 0u32;
    if jit {
        // Before the entry block's pc: an edge to that block is not an entry.
        l.line = f.blocks[0].lines.first().copied().unwrap_or(0);
        l.push(Op::Enter(0));
    }
    let shadow = if jit { None } else { crate::locals::plan(f, &l.live) };
    if let Some(s) = &shadow {
        l.line = f.blocks[0].lines.first().copied().unwrap_or(0);
        l.push(Op::Shadow(u32::MAX, s.vars));
        l.push(Op::Shadow(crate::locals::FIRST, s.first));
        // (a block that does nothing else is not passed by)
        s.at.keys().for_each(|&(b, _)| l.local[b] = false);
    }
    let note = |l: &mut Lower, bi: usize, i: usize| {
        for &(var, v) in shadow.as_ref().and_then(|s| s.at.get(&(bi, i))).into_iter().flatten() {
            l.at = NO_ORIGIN;
            let r = v.map_or(u32::MAX, |v| l.reg[v.index()]);
            l.push(Op::Shadow(var, r));
        }
    };
    for (bi, b) in f.blocks.iter().enumerate() {
        block_pc.push(l.ops.len() as u32);
        if jit {
            inst_base.push(ninsts);
            if l.loop_head[bi] {
                l.line = b.lines.first().copied().unwrap_or(0);
                l.at = BLOCK_ORIGIN | bi as u32;
                l.push(Op::LoopHead(0));
            }
        }
        for (i, inst) in b.insts.iter().enumerate() {
            note(&mut l, bi, i);
            l.at = if jit { ninsts + i as u32 } else { NO_ORIGIN };
            // A `lit nil` alone in its register: it is nil already, a frame starts with the
            // registers past its arguments nil (`Vm::enter_func`, `Vm::enter_block`, the main
            // frame).  (`def m = nil` and each method's leading nil.)
            // Nor one never read (an argument only of edges to parameters not read: `live`).
            if let Insn::Lit(d, v) = inst && (*v == crate::value::Value::NIL && a.nil_only[l.reg[d.index()] as usize] || !lit_read[d.0 as usize] || !l.live[d.index()]) {
                continue;
            }
            l.line = b.lines.get(i).copied().unwrap_or(0);
            let op = match op_of(&l.rename(inst), sites, imm_arg(inst, &imm)) {
                Op::SplatArray(d, v, _) if let Insn::SplatArray(x, ..) = inst && lone[x.index()] => Op::SplatArray(d, v, 1),
                op => op,
            };
            l.push(op);
        }
        note(&mut l, bi, b.insts.len());
        ninsts += b.insts.len() as u32;
        l.at = NO_ORIGIN;
        l.line = b.lines.last().copied().unwrap_or(0);
        match &b.term {
            Term::Return(v) => l.push(Op::Return(l.reg[v.index()])),
            Term::Unreachable => l.push(Op::Unreachable),
            Term::Jump(e) => {
                let d = l.resolve(e, 0, None);
                l.emit(d, bi);
            }
            Term::Branch { cond, to } | Term::BranchNil { cond, to } => {
                let nil = matches!(b.term, Term::BranchNil { .. });
                let t = l.resolve(&to[0], 0, Some((cond.0, nil, true)));
                let e = l.resolve(&to[1], 0, Some((cond.0, nil, false)));
                l.emit(Dest::Branch(nil, cond.0, Box::new(t), Box::new(e)), bi);
            }
            Term::Try { inst, to } => {
                let pc = l.ops.len() as u32;
                let op = op_of(&l.rename(inst), sites, imm_arg(inst, &imm));
                l.at = if jit { ninsts } else { NO_ORIGIN };
                ninsts += 1;
                l.push(op);
                l.at = NO_ORIGIN;
                let exc = l.reg[f.blocks[to[1].block.index()].params[0].index()];
                l.handlers.push(Handler { pc, target: 0, exc });
                let h = l.resolve(&to[1], 1, None);
                l.arm(Slot::Handler(l.handlers.len() - 1), h);
                assert!(to[0].args.len == 0, "the normal edge of a try passes arguments");
                let d = l.resolve(&to[0], 0, None);
                l.emit(d, bi);
            }
        }
    }
    while !l.stubs.is_empty() {
        for (slot, d, line) in std::mem::take(&mut l.stubs) {
            l.line = line;
            let pc = l.ops.len() as u32;
            l.set(slot, pc);
            l.emit(d, usize::MAX);
        }
    }
    for (slot, block) in std::mem::take(&mut l.fixes) {
        l.set(slot, block_pc[block]);
    }
    thread_jumps(&mut l.ops);
    compact(&mut l.ops, &mut l.lines, &mut l.handlers, &mut l.origin);
    copy_tails(&mut l.ops, &mut l.lines, &mut l.handlers, &mut l.origin);
    fuse_branches(&mut l.ops);
    // (machine code leaves a loop at its `check_ints`: it stays)
    if !jit {
        drop_checks(&mut l.ops, &mut l.lines, &mut l.handlers, &mut l.origin);
    }
    let map = jit.then(|| {
        let mut m = LowerMap { reg: l.reg.clone(), inst_base, inst_pc: vec![NO_PC; ninsts as usize], named: crate::held::named_values(f), loop_heads: Vec::new() };
        if !a.has.is_empty() {
            m.reg.iter_mut().zip(&a.has).filter(|(_, h)| !**h).for_each(|(r, _)| *r = NO_REG);
        }
        // With one register per value (`Alloc::one_per_value`) a folded `lit` has one by its number.
        for inst in f.blocks.iter().flat_map(|b| &b.insts) {
            if let Insn::Lit(d, _) = inst && !lit_read[d.index()] {
                m.reg[d.index()] = NO_REG;
            }
        }
        for (pc, &o) in l.origin.iter().enumerate() {
            if o == NO_ORIGIN {
            } else if o & BLOCK_ORIGIN != 0 {
                m.loop_heads.push((o & !BLOCK_ORIGIN, pc as u32));
            } else if m.inst_pc[o as usize] == NO_PC {
                m.inst_pc[o as usize] = pc as u32;
            }
        }
        check_map(&m, &l);
        m
    });
    let nregs = a.n + 1;
    let pool = f.pool.iter().map(|v| bassan::Value(l.reg[v.index()])).collect();
    let ivar_names = take_ivar_names(&mut l.ops, sites);
    let code = Code { ops: l.ops.into_iter().map(std::cell::Cell::new).collect(), ivar_names, lines: l.lines, handlers: l.handlers, pool, ..Code::without_body(f, info, nregs) };
    (code, l.reg, map)
}

/// Debug builds: the map leads to the ops that `lower` made for the instructions, after the
/// passes that moved them.
fn check_map(m: &LowerMap, l: &Lower) {
    if !cfg!(debug_assertions) {
        return;
    }
    assert!(matches!(l.ops[0], Op::Enter(_)), "{}: no enter at 0", l.f.name);
    assert!(l.ops.iter().skip(1).all(|op| !matches!(op, Op::Enter(_))), "{}: a second enter", l.f.name);
    for &(i, kind) in &l.made {
        let pc = m.inst_pc[i as usize];
        assert!(pc == NO_PC || std::mem::discriminant(&l.ops[pc as usize].unfused()) == kind, "{}: instruction {i} is not the op at {pc}", l.f.name);
    }
    for &(b, pc) in &m.loop_heads {
        assert!(matches!(l.ops[pc as usize], Op::LoopHead(_)) && l.loop_head[b as usize], "{}: no loop_head of block {b} at {pc}", l.f.name);
    }
    assert!(l.ops.iter().filter(|op| matches!(op, Op::LoopHead(_))).count() == m.loop_heads.len(), "{}: a loop_head not in the map", l.f.name);
}

/// Drops each `CheckInts` that every way back to it passes a comparison with its branch (`fuse_branches`): that
/// op sees an interrupt itself (`interrupt::OPS`), at no cost.
fn drop_checks(ops: &mut Vec<Op>, lines: &mut Vec<u32>, handlers: &mut Vec<Handler>, origin: &mut Vec<u32>) {
    let sees = |op: &Op| {
        matches!(op, Op::OptLtBranch(..) | Op::OptLeBranch(..) | Op::OptGtBranch(..) | Op::OptGeBranch(..) | Op::OptEqBranch(..) | Op::OptNeqBranch(..))
            || matches!(op, Op::OptLtImmBranch(..) | Op::OptLeImmBranch(..) | Op::OptGtImmBranch(..) | Op::OptGeImmBranch(..) | Op::OptEqImmBranch(..) | Op::OptNeqImmBranch(..))
    };
    let seen_by_others = |ops: &[Op], handlers: &[Handler], c: usize| {
        let mut seen = vec![false; ops.len()];
        let mut work = vec![c + 1];
        while let Some(i) = work.pop() {
            if i == c {
                return false;
            }
            if std::mem::replace(&mut seen[i], true) || sees(&ops[i]) {
                continue;
            }
            // (a way through a handler is one too: `retry`)
            work.extend(handlers.iter().filter(|h| h.pc as usize == i).map(|h| h.target as usize));
            match ops[i] {
                Op::Jump(t) => work.push(t as usize),
                Op::Branch(_, t, f) | Op::BranchNil(_, t, f) => work.extend([t as usize, f as usize]),
                Op::Return(_) | Op::Unreachable | Op::Raise(_) | Op::Break(_) | Op::NonlocalReturn(_) => {}
                _ => work.push(i + 1),
            }
        }
        true
    };
    let drop: Vec<usize> = (0..ops.len()).filter(|&i| matches!(ops[i], Op::CheckInts(true)) && seen_by_others(ops, handlers, i)).collect();
    if drop.is_empty() {
        return;
    }
    drop.into_iter().for_each(|i| ops[i] = Op::Jump(i as u32 + 1));
    thread_jumps(ops);
    compact(ops, lines, handlers, origin);
}

/// The blocks that an edge leads back to (from a block that they reach): the loop headers.
fn loop_headers(f: &Func<Insn>) -> Vec<bool> {
    // Depth first from the entry: an edge to a block still on the path is a back edge.
    let n = f.blocks.len();
    let (mut state, mut head) = (vec![0u8; n], vec![false; n]);
    let mut path: Vec<(usize, usize)> = vec![(0, 0)];
    state[0] = 1;
    while let Some(&mut (b, ref mut k)) = path.last_mut() {
        let edges = f.blocks[b].term.edges();
        if let Some(e) = edges.get(*k) {
            *k += 1;
            let t = e.block.index();
            match state[t] {
                0 => {
                    state[t] = 1;
                    path.push((t, 0));
                }
                1 => head[t] = true,
                _ => {}
            }
        } else {
            state[b] = 2;
            path.pop();
        }
    }
    head
}

/// The literal argument of an instruction that becomes an `opt_*_imm` op (`op_of`).
fn imm_arg(inst: &Insn, imm: &[Option<i32>]) -> Option<i32> {
    match *inst {
        Insn::Binary { arg, .. } => imm[arg.index()],
        _ => None,
    }
}

impl<'a> Lower<'a> {
    /// `inst` with registers for its values.
    fn rename(&self, inst: &Insn) -> Insn {
        let mut i = inst.clone();
        let r = |v: &mut bassan::Value| *v = bassan::Value(self.reg[v.index()]);
        i.def_mut().map(r);
        i.operands_mut(&mut |v| r(v));
        i
    }

    fn push(&mut self, op: Op) {
        self.ops.push(op);
        self.lines.push(self.line);
        // JIT mode (its first op is `enter`).
        if !self.origin.is_empty() || matches!(op, Op::Enter(_)) {
            self.origin.push(self.at);
            if cfg!(debug_assertions) && self.at < BLOCK_ORIGIN {
                self.made.push((self.at, std::mem::discriminant(&op.unfused())));
            }
        }
    }

    fn set(&mut self, slot: Slot, pc: u32) {
        match slot {
            Slot::Jump(i) => self.ops[i] = Op::Jump(pc),
            Slot::BranchTrue(i) => match &mut self.ops[i] {
                Op::Branch(_, t, _) | Op::BranchNil(_, t, _) => *t = pc,
                _ => unreachable!(),
            },
            Slot::BranchFalse(i) => match &mut self.ops[i] {
                Op::Branch(_, _, f) | Op::BranchNil(_, _, f) => *f = pc,
                _ => unreachable!(),
            },
            Slot::Handler(i) => self.handlers[i].target = pc,
        }
    }

    /// A jump to `block`, unless it is the block after `from`.
    fn jump(&mut self, block: usize, from: usize) {
        if block != from.wrapping_add(1) {
            self.fixes.push((Slot::Jump(self.ops.len()), block));
            self.push(Op::Jump(0));
        }
    }

    /// Where `e` leads: its target's parameters (after the first `fixed`) get its arguments.
    fn resolve(&self, e: &Edge, fixed: usize, known: Known) -> Dest {
        let params = &self.f.blocks[e.block.index()].params[fixed..];
        let sub = params.iter().zip(e.args.get(&self.f.pool)).map(|(p, a)| (p.0, a.0)).collect();
        self.follow(e.block.index(), sub, known, 0)
    }

    /// Looks through an empty block (no instructions): its `return`, its `jump`, or its
    /// `branch`, decided if the edge into it tested the same register the same way.  `sub`
    /// maps the block's parameters to the registers that hold them.
    fn follow(&self, b: usize, sub: Vec<(u32, u32)>, known: Known, depth: u32) -> Dest {
        let bd = &self.f.blocks[b];
        let s = |v: bassan::Value| sub.iter().find(|&&(p, _)| p == v.0).map_or(v.0, |&(_, a)| a);
        // Not through a loop header that counts (JIT mode): every turn passes its `loop_head`.
        if depth < 4 && b != 0 && bd.insts.is_empty() && !self.handler[b] && self.local[b] && !self.loop_head.get(b).is_some_and(|&h| h) {
            let next = |e: &Edge| -> Vec<(u32, u32)> { e.args.get(&self.f.pool).iter().zip(&self.f.blocks[e.block.index()].params).map(|(a, p)| (p.0, s(*a))).collect() };
            match &bd.term {
                Term::Return(v) => return Dest::Return(s(*v)),
                Term::Jump(e) => return self.follow(e.block.index(), next(e), known, depth + 1),
                Term::Branch { cond, to } | Term::BranchNil { cond, to } => {
                    let (c, nil) = (s(*cond), matches!(bd.term, Term::BranchNil { .. }));
                    if let Some((k, knil, taken)) = known
                        && k == c
                        && knil == nil
                    {
                        let e = &to[if taken { 0 } else { 1 }];
                        return self.follow(e.block.index(), next(e), known, depth + 1);
                    }
                    // A copy of the branch, so that each arm knows which way it went.
                    if depth < 2 {
                        let t = self.follow(to[0].block.index(), next(&to[0]), Some((c, nil, true)), depth + 1);
                        let f = self.follow(to[1].block.index(), next(&to[1]), Some((c, nil, false)), depth + 1);
                        return Dest::Branch(nil, c, Box::new(t), Box::new(f));
                    }
                }
                _ => {}
            }
        }
        let r = |v: u32| self.reg[v as usize];
        Dest::Block(b, sub.into_iter().filter(|&(p, _)| self.live[p as usize]).map(|(p, a)| (r(p), r(a))).filter(|&(p, a)| p != a).collect())
    }

    /// The ops that go to `d` from here, the end of block `from` (`usize::MAX` for a stub).
    fn emit(&mut self, d: Dest, from: usize) {
        match d {
            Dest::Block(b, moves) => {
                self.moves(moves);
                self.jump(b, from);
            }
            Dest::Return(v) => self.push(Op::Return(self.reg[v as usize])),
            Dest::Branch(nil, c, t, f) => {
                let (at, c) = (self.ops.len(), self.reg[c as usize]);
                self.push(if nil { Op::BranchNil(c, 0, 0) } else { Op::Branch(c, 0, 0) });
                self.arm(Slot::BranchTrue(at), *t);
                self.arm(Slot::BranchFalse(at), *f);
            }
        }
    }

    /// Makes `slot` lead to `d`: straight to a block if nothing is copied, else through a stub.
    fn arm(&mut self, slot: Slot, d: Dest) {
        match d {
            Dest::Block(b, moves) if moves.is_empty() => self.fixes.push((slot, b)),
            d => self.stubs.push((slot, d, self.line)),
        }
    }

    /// The parallel copy of (destination, source) pairs.
    fn moves(&mut self, mut pending: Vec<(u32, u32)>) {
        let scratch = self.scratch;
        while !pending.is_empty() {
            // A move whose destination no other pending move reads can go first.
            if let Some(i) = (0..pending.len()).find(|&i| pending.iter().all(|&(_, s)| s != pending[i].0)) {
                let (d, s) = pending.remove(i);
                self.push(Op::Move(d, s));
            } else {
                // Only cycles are left: save one destination and read the copy instead.
                let d = pending[0].0;
                self.push(Op::Move(scratch, d));
                for m in &mut pending {
                    if m.1 == d {
                        m.1 = scratch;
                    }
                }
            }
        }
    }
}

/// The registers of a function's values (docs/design.md 6.6): liveness on the SSA, interference,
/// block arguments coalesced with their parameters, then greedy colors.
struct Alloc {
    /// The register of each value (0 for one that is neither defined nor read).
    reg: Vec<u32>,
    /// The registers but the scratch one.
    n: u32,
    /// The registers that only `lit nil`s write: those are not emitted.
    nil_only: Vec<bool>,
    /// `has[v]`: the value has a register (it is defined).  Empty: every value has.
    has: Vec<bool>,
}

/// Past this many interfering pairs a function keeps one register per value.
const MAX_PAIRS: usize = 4 << 20;

impl Alloc {
    /// The register of a value is its id (as before the allocator; the entry's parameters are
    /// `0..n`, the builder numbers them first).
    fn one_per_value(f: &Func<Insn>) -> Alloc {
        Alloc { reg: (0..f.num_values).collect(), n: f.num_values, nil_only: nil_lits(f), has: Vec::new() }
    }
}

/// `nil_lits(f)[v]`: the value `v` is a `lit nil`.
fn nil_lits(f: &Func<Insn>) -> Vec<bool> {
    let mut nil = vec![false; f.num_values as usize];
    for b in &f.blocks {
        for inst in &b.insts {
            if let Insn::Lit(d, v) = inst && *v == crate::value::Value::NIL {
                nil[d.index()] = true;
            }
        }
    }
    nil
}

/// The values `inst` reads: an `opt_*_imm` op's literal argument is not one.
fn reads(f: &Func<Insn>, inst: &Insn, imm: &[Option<i32>], g: &mut dyn FnMut(bassan::Value)) {
    match *inst {
        Insn::Binary { op, recv, arg, .. } if imm[arg.index()].is_some() && imm_op(op, 0, 0, 0, Site::new(0)).is_some() => g(recv),
        _ => f.inst_uses(inst, g),
    }
}

/// The value an instruction writes when emitted (a `lit` read only as an `opt_*_imm` argument
/// is not emitted).
fn writes(inst: &Insn, lit_read: &[bool]) -> Option<bassan::Value> {
    match inst {
        Insn::Lit(d, _) if !lit_read[d.index()] => None,
        _ => inst.def(),
    }
}

/// The (parameter, argument) pairs of each edge of `b` whose parameter is read (a handler's
/// exception is not passed).
fn edge_pairs<'f>(f: &'f Func<Insn>, b: &'f bassan::BlockData<Insn>, live: &'f [bool]) -> impl Iterator<Item = (usize, usize)> + 'f {
    let is_try = matches!(b.term, Term::Try { .. });
    b.term.edges().iter().enumerate().flat_map(move |(k, e)| {
        let fixed = (is_try && k == 1) as usize;
        f.blocks[e.block.index()].params[fixed..].iter().zip(e.args.get(&f.pool)).map(|(p, a)| (p.index(), a.index()))
    }).filter(move |&(p, _)| live[p])
}

fn find(parent: &mut [u32], mut v: usize) -> usize {
    while parent[v] as usize != v {
        parent[v] = parent[parent[v] as usize];
        v = parent[v] as usize;
    }
    v
}

/// The pairs of `allocate` by value: those it is apart from.
struct Neighbors {
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Neighbors {
    fn new(n: usize, pairs: &[(u32, u32)]) -> Self {
        let mut start = vec![0u32; n + 1];
        for &(a, b) in pairs {
            start[a as usize] += 1;
            start[b as usize] += 1;
        }
        let mut sum = 0;
        for s in &mut start {
            sum += *s;
            *s = sum;
        }
        // (filled from the end: each `start` moves down to its first)
        let mut list = vec![0u32; sum as usize];
        for &(a, b) in pairs {
            for (x, y) in [(a, b), (b, a)] {
                start[x as usize] -= 1;
                list[start[x as usize] as usize] = y;
            }
        }
        Neighbors { start, list }
    }
    fn of(&self, v: usize) -> &[u32] { &self.list[self.start[v] as usize..self.start[v + 1] as usize] }
}

/// The values live at a point: listed, as a long body (thousands of calls in a class) has few of its many.
struct Live {
    list: Vec<u32>,
    /// By value: its place in `list`, if it is there.
    at: Vec<u32>,
}

impl Live {
    fn new(n: usize) -> Self { Live { list: Vec::new(), at: vec![0; n] } }
    fn contains(&self, v: usize) -> bool { self.list.get(self.at[v] as usize) == Some(&(v as u32)) }
    fn insert(&mut self, v: usize) {
        if !self.contains(v) {
            self.at[v] = self.list.len() as u32;
            self.list.push(v as u32);
        }
    }
    fn remove(&mut self, v: usize) {
        if self.contains(v) {
            let i = self.at[v] as usize;
            self.list.swap_remove(i);
            if let Some(&w) = self.list.get(i) {
                self.at[w as usize] = i as u32;
            }
        }
    }
    fn set(&mut self, s: &bassan::BitSet) {
        self.list.clear();
        s.iter().for_each(|v| self.insert(v));
    }
    fn iter(&self) -> impl Iterator<Item = usize> + '_ { self.list.iter().map(|&v| v as usize) }
}

/// The values of each class of `allocate` (named by its root): rings.
struct Classes {
    next: Vec<u32>,
    size: Vec<u32>,
}

impl Classes {
    fn join(&mut self, big: usize, small: usize) {
        self.next.swap(big, small);
        self.size[big] += self.size[small];
    }
    fn members(&self, root: usize) -> impl Iterator<Item = usize> + '_ {
        let mut at = Some(root);
        std::iter::from_fn(move || {
            let v = at?;
            at = Some(self.next[v] as usize).filter(|&n| n != root);
            Some(v)
        })
    }
}

fn allocate(f: &Func<Insn>, live: &[bool], imm: &[Option<i32>], lit_read: &[bool]) -> Alloc {
    use bassan::BitSet;
    let nv = f.num_values as usize;
    let nb = f.blocks.len();
    let term_reads = |b: &bassan::BlockData<Insn>, g: &mut dyn FnMut(bassan::Value)| {
        match &b.term {
            Term::Branch { cond: v, .. } | Term::BranchNil { cond: v, .. } | Term::Return(v) => g(*v),
            Term::Try { inst, .. } => reads(f, inst, imm, g),
            Term::Jump(_) | Term::Unreachable => {}
        }
        edge_pairs(f, b, live).for_each(|(_, a)| g(bassan::Value(a as u32)));
    };
    // (what a variable is assigned later is read there)
    let late = crate::held::reads(f);
    let late = |bi: usize, k: usize| late.get(&(bi, k)).into_iter().flatten();
    // Liveness: a `Try`'s value is defined on entry to its `to[0]`, like a parameter.
    let mut kills = vec![BitSet::new(nv); nb];
    for b in &f.blocks {
        if let Term::Try { inst, to } = &b.term && let Some(d) = inst.def() {
            kills[to[0].block.index()].insert(d.index());
        }
    }
    let mut live_in = Vec::with_capacity(nb);
    for (bi, b) in f.blocks.iter().enumerate() {
        let mut g = BitSet::new(nv);
        term_reads(b, &mut |v| g.insert(v.index()));
        late(bi, b.insts.len()).for_each(|v| g.insert(v.index()));
        for (k, inst) in b.insts.iter().enumerate().rev() {
            if let Some(d) = writes(inst, lit_read) {
                g.remove(d.index());
                kills[bi].insert(d.index());
            }
            reads(f, inst, imm, &mut |v| g.insert(v.index()));
            late(bi, k).for_each(|v| g.insert(v.index()));
        }
        b.params.iter().for_each(|p| kills[bi].insert(p.index()));
        g.subtract(&kills[bi]);
        live_in.push(g);
    }
    let mut live_out = vec![BitSet::new(nv); nb];
    let mut now = BitSet::new(nv);
    let mut changed = true;
    while changed {
        changed = false;
        for bi in (0..nb).rev() {
            now.clear();
            for e in f.blocks[bi].term.edges() {
                now.union_with(&live_in[e.block.index()]);
            }
            live_out[bi].copy_from(&now);
            now.subtract(&kills[bi]);
            changed |= live_in[bi].union_with(&now);
        }
    }
    // Interference.  A definition is apart from what is live after it, not from its own
    // operands (an op reads them before it writes its result).
    // A function with very many values live at once (a 17,720-pair Hash literal: 20 s, 6 GB)
    // keeps one register per value.
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    let mut add = |a: usize, b: usize| {
        if a != b {
            pairs.push((a as u32, b as u32));
        }
        pairs.len() > MAX_PAIRS
    };
    // What is defined where a variable may still have a value is apart from it.
    let mut instead: Vec<(usize, usize)> = Vec::new();
    let mut full = false;
    if let Some(h) = crate::held::Held::new(f, live) {
        use crate::held::At;
        h.walk_all(&|i| writes(i, lit_read), &mut |at, gone, after| {
            let (At::Def(d) | At::TryDef(d)) = at else { return };
            if full {
                return;
            }
            full = h.values(after).any(|v| add(d, v));
            // (a `Try` that raises leaves what the variable had)
            if let At::Def(d) = at {
                instead.extend(gone.iter().map(|&v| (d, v)));
            }
        });
    }
    if full {
        return Alloc::one_per_value(f);
    }
    let mut now = Live::new(nv);
    for (bi, b) in f.blocks.iter().enumerate() {
        now.set(&live_out[bi]);
        term_reads(b, &mut |v| now.insert(v.index()));
        if let Term::Try { inst, to } = &b.term {
            // The exception path, conservatively: the value, and the exception the VM writes
            // when unwinding, are apart from everything live at the `Try`.
            let exc = f.blocks[to[1].block.index()].params[0].index();
            let d = inst.def().map(|d| d.index());
            for x in now.iter() {
                if d.is_some_and(|d| add(d, x)) || add(exc, x) {
                    return Alloc::one_per_value(f);
                }
            }
            d.inspect(|&d| _ = add(d, exc));
        }
        late(bi, b.insts.len()).for_each(|v| now.insert(v.index()));
        for (k, inst) in b.insts.iter().enumerate().rev() {
            if let Some(d) = writes(inst, lit_read) {
                now.remove(d.index());
                if now.iter().any(|x| add(d.index(), x)) {
                    return Alloc::one_per_value(f);
                }
            }
            reads(f, inst, imm, &mut |v| now.insert(v.index()));
            late(bi, k).for_each(|v| now.insert(v.index()));
        }
        let defined: Vec<usize> = b.params.iter().map(|p| p.index()).filter(|&p| live[p]).collect();
        for &p in &defined {
            if now.iter().chain(defined.iter().copied()).any(|x| add(p, x)) {
                return Alloc::one_per_value(f);
            }
        }
    }
    let adj = Neighbors::new(nv, &pairs);
    // Pins: the entry's parameters are where the VM puts them; `self` (register 0, which the
    // VM reads for instance variables, blocks, `binding`) and the environment `binding` reads
    // (`ScopeInfo::env_reg`) keep their registers to themselves while the frame lives.
    let entry = &f.blocks[0].params;
    let mut pin: Vec<Option<u32>> = vec![None; nv];
    for (i, p) in entry.iter().enumerate() {
        pin[p.index()] = Some(i as u32);
    }
    let env = f.blocks[0].insts.iter().find_map(|i| match i {
        Insn::NewEnv(d, ..) => Some(d.index()),
        _ => None,
    });
    let env_reg = entry.len() as u32;
    if let Some(e) = env {
        pin[e] = Some(env_reg);
    }
    let solo = |v: usize| v == entry[0].index() || Some(v) == env;
    // Coalescing.  A `lit nil` stays apart: it gets the register of the `nil`s below, and the
    // edge copies it (a `move` for the `lit`, or nothing when the edge reaches a `return`).
    let is_nil = nil_lits(f);
    let mut parent: Vec<u32> = (0..nv as u32).collect();
    let mut classes = Classes { next: parent.clone(), size: vec![1; nv] };
    // (Then what is assigned to a variable gets the register of what it had, which goes with that.)
    let edges = f.blocks.iter().flat_map(|b| edge_pairs(f, b, live)).filter(|&(_, a)| !is_nil[a]);
    let in_place = instead.iter().copied().filter(|&(d, _)| !is_nil[d] || f.clears.contains(&bassan::Value(d as u32)));
    for (p, a) in edges.chain(in_place) {
        if solo(p) || solo(a) {
            continue;
        }
        let (x, y) = (find(&mut parent, p), find(&mut parent, a));
        if x == y || pin[x].is_some() && pin[y].is_some() {
            continue;
        }
        let (small, big) = if classes.size[x] < classes.size[y] { (x, y) } else { (y, x) };
        if classes.members(small).any(|m| adj.of(m).iter().any(|&n| find(&mut parent, n as usize) == big)) {
            continue;
        }
        parent[small] = big as u32;
        classes.join(big, small);
        pin[big] = pin[big].or(pin[small]);
    }
    // Colors: the pinned classes', then the others' in the order they are first defined.
    let mut order = Vec::new();
    let mut defined = vec![false; nv];
    let mut visit = |v: bassan::Value, parent: &mut [u32]| {
        if !defined[v.index()] {
            defined[v.index()] = true;
            order.push(find(parent, v.index()));
        }
    };
    for b in &f.blocks {
        b.params.iter().for_each(|&p| visit(p, &mut parent));
        for inst in &b.insts {
            writes(inst, lit_read).inspect(|&d| visit(d, &mut parent));
        }
        Func::<Insn>::term_def(&b.term).inspect(|&d| visit(d, &mut parent));
    }
    let mut color: Vec<u32> = vec![u32::MAX; nv];
    for &r in &order {
        if let Some(c) = pin[r] {
            color[r] = c;
        }
    }
    // A value still copied on an edge avoids the registers of that edge's parameters if it
    // can, so that the copy has no cycle (gcd's `a, b = b, a % b`: 2 moves, not 3 through
    // the scratch register).
    let mut copied_to: Vec<Vec<u32>> = vec![Vec::new(); nv];
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for b in &f.blocks {
        pairs.clear();
        pairs.extend(edge_pairs(f, b, live));
        for &(p, a) in &pairs {
            if find(&mut parent, p) != find(&mut parent, a) {
                copied_to[a].extend(pairs.iter().map(|&(q, _)| q as u32));
            }
        }
    }
    // The `lit nil`s share one register that nothing else writes, so that none
    // of them is emitted (`wait_one_clock`'s `nil` return).
    let shared_nil = |r: usize| classes.size[r] == 1 && is_nil[r] && pin[r].is_none();
    let (mut used, mut avoid) = (Vec::new(), Vec::new());
    for &r in &order {
        if color[r] != u32::MAX || shared_nil(r) {
            continue;
        }
        let mut colors = |ns: &[u32], to: &mut Vec<u32>| to.extend(ns.iter().map(|&n| color[find(&mut parent, n as usize)]).filter(|&c| c != u32::MAX));
        used.clear();
        classes.members(r).for_each(|m| colors(adj.of(m), &mut used));
        used.sort_unstable();
        avoid.clear();
        classes.members(r).for_each(|m| colors(&copied_to[m], &mut avoid));
        avoid.sort_unstable();
        let free = |c: u32, avoid: &[u32]| used.binary_search(&c).is_err() && avoid.binary_search(&c).is_err() && !(env.is_some() && c == env_reg);
        let limit = used.len() as u32 + avoid.len() as u32 + env_reg + 2;
        color[r] = (1..limit).find(|&c| free(c, &avoid)).unwrap_or_else(|| (1..).find(|&c| free(c, &[])).unwrap());
    }
    if order.iter().any(|&r| shared_nil(r)) {
        let mut taken: Vec<u32> = order.iter().map(|&r| color[r]).filter(|&c| c != u32::MAX).collect();
        taken.sort_unstable();
        let nil_reg = (1..).find(|&c| taken.binary_search(&c).is_err() && !(env.is_some() && c == env_reg)).unwrap();
        order.iter().filter(|&&r| shared_nil(r)).for_each(|&r| color[r] = nil_reg);
    }
    let mut reg = vec![0u32; nv];
    let mut n = env_reg + env.is_some() as u32;
    for v in 0..nv {
        if defined[v] {
            reg[v] = color[find(&mut parent, v)];
            n = n.max(reg[v] + 1);
        }
    }
    let mut nil_only = vec![true; n as usize];
    (0..nv).filter(|&v| defined[v] && !is_nil[v]).for_each(|v| nil_only[reg[v] as usize] = false);
    Alloc { reg, n, nil_only, has: defined }
}

/// Which values are read: by an instruction or terminator, or copied into a parameter that is.
/// The entry block's parameters and a handler's exception are the VM's to read.
/// The values of `splat_array` whose only use is the lone argument of a send with `*x`
/// (`send(*DISPATCH[op])`): the send only reads the elements, so the Array need not be copied.
fn lone_splats(f: &Func<Insn>) -> Vec<bool> {
    let mut uses = vec![0u32; f.num_values as usize];
    let mut lone = vec![false; f.num_values as usize];
    let mut count = |v: bassan::Value| uses[v.0 as usize] += 1;
    for b in &f.blocks {
        let insts = b.insts.iter().chain(match &b.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        });
        for inst in insts {
            f.inst_uses(inst, &mut count);
            // Not with `&b`: its `to_proc` runs before the call and may change the Array.
            if let Insn::Send { args, splat: Splat::Whole, kw: Keywords::None, block, .. } = inst
                && !matches!(block, BlockArg::Pass(_) | BlockArg::Forward(_))
                && let [a] = args.get(&f.pool)
            {
                lone[a.0 as usize] = true;
            }
        }
        match &b.term {
            Term::Branch { cond: v, .. } | Term::BranchNil { cond: v, .. } | Term::Return(v) => count(*v),
            Term::Try { .. } | Term::Jump(_) | Term::Unreachable => {}
        }
        for e in b.term.edges() {
            e.args.get(&f.pool).iter().for_each(|&v| count(v));
        }
    }
    for b in &f.blocks {
        for inst in &b.insts {
            if let Insn::SplatArray(d, ..) = inst {
                lone[d.0 as usize] &= uses[d.0 as usize] == 1;
            }
        }
    }
    // Only `splat_array` values: the others stay false.
    let mut out = vec![false; f.num_values as usize];
    for b in &f.blocks {
        for inst in &b.insts {
            if let Insn::SplatArray(d, ..) = inst {
                out[d.0 as usize] = lone[d.0 as usize];
            }
        }
    }
    out
}

pub(crate) fn live_values(f: &Func<Insn>) -> Vec<bool> {
    let mut live = vec![false; f.num_values as usize];
    let mut mark = |v: bassan::Value| live[v.0 as usize] = true;
    f.clears.iter().for_each(|&v| mark(v));
    for (bi, b) in f.blocks.iter().enumerate() {
        if bi == 0 {
            b.params.iter().for_each(|&p| mark(p));
        }
        for inst in &b.insts {
            f.inst_uses(inst, &mut mark);
        }
        match &b.term {
            Term::Branch { cond: v, .. } | Term::BranchNil { cond: v, .. } | Term::Return(v) => mark(*v),
            Term::Try { inst, to } => {
                f.inst_uses(inst, &mut mark);
                mark(f.blocks[to[1].block.index()].params[0]);
            }
            Term::Jump(_) | Term::Unreachable => {}
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for b in &f.blocks {
            for e in b.term.edges() {
                for (p, a) in f.blocks[e.block.index()].params.iter().zip(e.args.get(&f.pool)) {
                    if live[p.0 as usize] && !live[a.0 as usize] {
                        live[a.0 as usize] = true;
                        changed = true;
                    }
                }
            }
        }
    }
    live
}

/// Which blocks' parameters are read only by the block's own terminator, and need no register.
fn local_params(f: &Func<Insn>) -> Vec<bool> {
    let mut owner = vec![usize::MAX; f.num_values as usize];
    for (bi, b) in f.blocks.iter().enumerate() {
        b.params.iter().for_each(|p| owner[p.0 as usize] = bi);
    }
    let mut local = vec![true; f.blocks.len()];
    // (nor those that are written for what a variable has: an edge past the block would not write them)
    f.clears.iter().filter_map(|v| owner.get(v.index())).filter(|&&o| o != usize::MAX).for_each(|&o| local[o] = false);
    for (bi, b) in f.blocks.iter().enumerate() {
        let mut out = |v: bassan::Value| {
            if let Some(&o) = owner.get(v.0 as usize) && o != usize::MAX {
                local[o] = false;
            }
        };
        for inst in &b.insts {
            f.inst_uses(inst, &mut out);
        }
        f.term_uses(&b.term, &mut |v| {
            let o = owner[v.0 as usize];
            if o != usize::MAX && o != bi {
                local[o] = false;
            }
        });
    }
    local
}

/// A jump to a `jump` goes to its target; a jump to a `return` is that `return`.
fn thread_jumps(ops: &mut [Op]) {
    let target = |ops: &[Op], mut t: u32| {
        for _ in 0..8 {
            match ops[t as usize] {
                Op::Jump(u) if u != t => t = u,
                _ => break,
            }
        }
        t
    };
    for i in 0..ops.len() {
        match ops[i] {
            Op::Jump(t) => {
                let t = target(ops, t);
                // A jump to a branch is that branch: one dispatch fewer (Optcarrot 12M a run).
                ops[i] = match ops[t as usize] {
                    Op::Return(v) => Op::Return(v),
                    Op::Branch(c, x, y) => Op::Branch(c, target(ops, x), target(ops, y)),
                    Op::BranchNil(c, x, y) => Op::BranchNil(c, target(ops, x), target(ops, y)),
                    _ => Op::Jump(t),
                };
            }
            Op::Branch(c, t, f) => ops[i] = Op::Branch(c, target(ops, t), target(ops, f)),
            Op::BranchNil(c, t, f) => ops[i] = Op::BranchNil(c, target(ops, t), target(ops, f)),
            _ => {}
        }
    }
}

/// A jump to a short tail (up to two `lit` / `move` / `get_instance_variable`, then a branch,
/// `return` or jump) becomes a copy of that tail: one dispatch fewer.  (Optcarrot's
/// `render_pixel`, `@sp_active && ...` after the `?:`: 10.7M jumps a run.)  None of these ops
/// raises, so no handler covers a copy.
fn copy_tails(ops: &mut Vec<Op>, lines: &mut Vec<u32>, handlers: &mut [Handler], origin: &mut Vec<u32>) {
    let tail = |t: usize| -> Option<usize> {
        for k in 0..3 {
            match ops.get(t + k)? {
                Op::Branch(..) | Op::BranchNil(..) | Op::Return(_) | Op::Jump(_) => return Some(k + 1),
                Op::Lit(..) | Op::Move(..) | Op::GetInstanceVariable(..) => {}
                _ => return None,
            }
        }
        None
    };
    let copies: Vec<Option<(usize, usize)>> = ops
        .iter()
        .enumerate()
        .map(|(i, op)| match *op {
            Op::Jump(t) if t as usize != i => tail(t as usize).map(|len| (t as usize, len)),
            _ => None,
        })
        .collect();
    if copies.iter().all(Option::is_none) {
        return;
    }
    let n = ops.len();
    let mut new_pc = vec![0u32; n + 1];
    let mut k = 0;
    for i in 0..n {
        new_pc[i] = k;
        k += copies[i].map_or(1, |(_, len)| len) as u32;
    }
    new_pc[n] = k;
    let map = |t: u32| new_pc[t as usize];
    let fix = |op: Op| match op {
        Op::Jump(t) => Op::Jump(map(t)),
        Op::Branch(c, t, f) => Op::Branch(c, map(t), map(f)),
        Op::BranchNil(c, t, f) => Op::BranchNil(c, map(t), map(f)),
        op => op,
    };
    let (mut o, mut l) = (Vec::with_capacity(k as usize), Vec::with_capacity(k as usize));
    for (i, c) in copies.iter().enumerate() {
        let (from, len) = c.unwrap_or((i, 1));
        for j in from..from + len {
            o.push(fix(ops[j]));
            l.push(lines[j]);
        }
    }
    for h in handlers.iter_mut() {
        (h.pc, h.target) = (map(h.pc), map(h.target));
    }
    if !origin.is_empty() {
        // A copy is no instruction's op: the original is (`LowerMap::inst_pc`).
        *origin = copies.iter().enumerate().flat_map(|(i, c)| match c {
            Some((_, len)) => vec![NO_ORIGIN; *len],
            None => vec![origin[i]],
        }).collect();
    }
    (*ops, *lines) = (o, l);
}

/// Drops the ops that nothing reaches and the jumps to the op after them, then renumbers the pcs.
fn compact(ops: &mut Vec<Op>, lines: &mut Vec<u32>, handlers: &mut Vec<Handler>, origin: &mut Vec<u32>) {
    let n = ops.len();
    let mut keep = vec![false; n];
    let mut work = vec![0u32];
    while let Some(pc) = work.pop() {
        let pc = pc as usize;
        if pc >= n || keep[pc] {
            continue;
        }
        keep[pc] = true;
        match ops[pc] {
            Op::Jump(t) => work.push(t),
            Op::Branch(_, t, f) | Op::BranchNil(_, t, f) => work.extend([t, f]),
            Op::Return(_) | Op::Unreachable => {}
            _ => {
                if let Some(h) = handlers.iter().find(|h| h.pc as usize == pc) {
                    work.push(h.target);
                }
                work.push(pc as u32 + 1);
            }
        }
    }
    // A jump to the next kept op falls through instead.
    for i in (0..n).rev() {
        if keep[i] && let Op::Jump(t) = ops[i] && (i + 1..t as usize).all(|j| !keep[j]) && t as usize > i {
            keep[i] = false;
        }
    }
    let mut new_pc = vec![0u32; n + 1];
    let mut k = 0;
    for i in 0..n {
        new_pc[i] = k;
        k += keep[i] as u32;
    }
    new_pc[n] = k;
    let map = |t: u32| new_pc[t as usize];
    let (mut o, mut l) = (Vec::with_capacity(k as usize), Vec::with_capacity(k as usize));
    for i in (0..n).filter(|&i| keep[i]) {
        o.push(match ops[i] {
            Op::Jump(t) => Op::Jump(map(t)),
            Op::Branch(c, t, f) => Op::Branch(c, map(t), map(f)),
            Op::BranchNil(c, t, f) => Op::BranchNil(c, map(t), map(f)),
            op => op,
        });
        l.push(lines[i]);
    }
    handlers.retain(|h| keep[h.pc as usize]);
    for h in handlers.iter_mut() {
        (h.pc, h.target) = (map(h.pc), map(h.target));
    }
    if !origin.is_empty() {
        *origin = (0..n).filter(|&i| keep[i]).map(|i| origin[i]).collect();
    }
    (*ops, *lines) = (o, l);
}

/// The `opt_*_imm` op of `op` with the literal argument `i`, if there is one.
fn imm_op(op: BinaryOp, d: u32, a: u32, i: i32, s: Site) -> Option<Op> {
    Some(match op {
        BinaryOp::Plus => Op::OptPlusImm(d, a, i, s),
        BinaryOp::Minus => Op::OptMinusImm(d, a, i, s),
        BinaryOp::Lt => Op::OptLtImm(d, a, i, s),
        BinaryOp::Le => Op::OptLeImm(d, a, i, s),
        BinaryOp::Gt => Op::OptGtImm(d, a, i, s),
        BinaryOp::Ge => Op::OptGeImm(d, a, i, s),
        BinaryOp::Eq => Op::OptEqImm(d, a, i, s),
        BinaryOp::Neq => Op::OptNeqImm(d, a, i, s),
        BinaryOp::And => Op::OptAndImm(d, a, i, s),
        BinaryOp::Mod => Op::OptModImm(d, a, i, s),
        BinaryOp::Or => Op::OptOrImm(d, a, i, s),
        _ => return None,
    })
}

/// The Integer literal (that fits in an `i32`) each value is, and whether each value is read
/// other than as the argument of an `opt_*_imm` op (else its `lit` is not emitted).
fn immediates(f: &Func<Insn>) -> (Vec<Option<i32>>, Vec<bool>) {
    let mut imm = vec![None; f.num_values as usize];
    for b in &f.blocks {
        for inst in &b.insts {
            if let Insn::Lit(d, v) = inst && v.is_fixnum() && let Ok(i) = i32::try_from(v.as_fixnum()) {
                imm[d.0 as usize] = Some(i);
            }
        }
    }
    let mut read = vec![false; f.num_values as usize];
    f.clears.iter().for_each(|v| read[v.index()] = true);
    let uses = |inst: &Insn, read: &mut Vec<bool>| match *inst {
        Insn::Binary { op, recv, arg, .. } if imm[arg.0 as usize].is_some() && imm_op(op, 0, 0, 0, Site::new(0)).is_some() => read[recv.0 as usize] = true,
        _ => f.inst_uses(inst, &mut |v| read[v.0 as usize] = true),
    };
    for b in &f.blocks {
        for inst in &b.insts {
            uses(inst, &mut read);
        }
        match &b.term {
            Term::Try { inst, to } => {
                uses(inst, &mut read);
                for e in to {
                    e.args.get(&f.pool).iter().for_each(|v| read[v.0 as usize] = true);
                }
            }
            t => f.term_uses(t, &mut |v| read[v.0 as usize] = true),
        }
    }
    (imm, read)
}

/// The op of `inst`, whose values are registers (`Lower::rename`); `imm` is its literal argument.
fn op_of(inst: &Insn, tables: &mut Tables, imm: Option<i32>) -> Op {
    match *inst {
        Insn::Lit(d, v) => Op::Lit(d.0, v),
        Insn::Binary { op, dst, recv, arg, cache, fcall } => {
            tables.site(cache, SendSite::opt(op.sym(), 1, fcall));
            let (d, a, b, s) = (dst.0, recv.0, arg.0, Site::new(cache));
            if let Some(i) = imm && let Some(op) = imm_op(op, d, a, i, s) {
                return op;
            }
            match op {
                BinaryOp::Plus => Op::OptPlus(d, a, b, s),
                BinaryOp::Minus => Op::OptMinus(d, a, b, s),
                BinaryOp::Mult => Op::OptMult(d, a, b, s),
                BinaryOp::Div => Op::OptDiv(d, a, b, s),
                BinaryOp::Mod => Op::OptMod(d, a, b, s),
                BinaryOp::Lt => Op::OptLt(d, a, b, s),
                BinaryOp::Le => Op::OptLe(d, a, b, s),
                BinaryOp::Gt => Op::OptGt(d, a, b, s),
                BinaryOp::Ge => Op::OptGe(d, a, b, s),
                BinaryOp::Eq => Op::OptEq(d, a, b, s),
                BinaryOp::Neq => Op::OptNeq(d, a, b, s),
                BinaryOp::Aref => Op::OptAref(d, a, b, s),
                BinaryOp::Ltlt => Op::OptLtlt(d, a, b, s),
                BinaryOp::And => Op::OptAnd(d, a, b, s),
                BinaryOp::Or => Op::OptOr(d, a, b, s),
                BinaryOp::Gtgt => Op::OptGtgt(d, a, b, s),
                BinaryOp::Eqq => Op::OptEqq(d, a, b, s),
            }
        }
        Insn::Aset { recv, idx, val, cache, fcall } => {
            tables.site(cache, SendSite::opt(ASET, 2, fcall));
            Op::OptAset(recv.0, idx.0, val.0, Site::new(cache))
        }
        Insn::Not { dst, recv, cache, fcall } => {
            tables.site(cache, SendSite::opt(NOT, 0, fcall));
            Op::OptNot(dst.0, recv.0, cache)
        }
        Insn::Send { dst, recv, mid, args, cache, vcall, fcall, block, splat, kw, refined } => {
            tables.site(cache, SendSite { mid, args, form: SiteForm::of(vcall, refined), fcall, block: SiteBlock::of(block), splat, kw: KwCode::of(kw) });
            Op::Send(dst.0, recv.0, cache)
        }
        Insn::DefineMethod { mid, func } => Op::DefineMethod(mid, func),
        Insn::DefineSingletonMethod { obj, mid, func } => Op::DefineSingletonMethod(obj.0, mid, func),
        Insn::Super { dst, args, cache, block, splat, kw } => {
            tables.site(cache, SendSite { mid: Sym(0), args, form: SiteForm::Call, fcall: true, block: SiteBlock::of(block), splat, kw: KwCode::of(kw) });
            Op::Super(dst.0, cache)
        }
        Insn::DefineClass { dst, name, superclass, body, module, under } => {
            tables.class_defs.push(ClassDef { name, body, module, under: under.map(|u| u.0) });
            Op::DefineClass(dst.0, superclass.0, tables.first_class_def + tables.class_defs.len() as u32 - 1)
        }
        Insn::GetConstant(d, name) => Op::GetConstant(d.0, name, tables.ivc()),
        Insn::SetConstant(name, v) => Op::SetConstant(name, v.0),
        Insn::GetConstantFrom(d, scope, name) => Op::GetConstantFrom(d.0, scope.0, name),
        Insn::SingletonClass { dst, target, body } => Op::SingletonClass(dst.0, target.0, body),
        Insn::SetMethodAlias(new, old) => Op::SetMethodAlias(new, old),
        Insn::UndefMethod(v) => Op::UndefMethod(v.0),
        Insn::SetConstantIn(scope, name, v) => Op::SetConstantIn(scope.0, name, v.0),
        Insn::GetGlobal(d, name) => Op::GetGlobal(d.0, Global::Name(name)),
        Insn::GetRegexp(d, i) => Op::GetGlobal(d.0, Global::Regexp(i)),
        Insn::DupArray(d, i) => Op::GetGlobal(d.0, Global::Array(i)),
        Insn::GetSpecial(d, k) => Op::GetGlobal(d.0, Global::Special(k)),
        Insn::SetGlobal(name, v) => Op::SetGlobal(name, v.0),
        Insn::InvokeBlock(d, args, kw, splat) => Op::InvokeBlock(d.0, args.start, args.len, kw, splat),
        Insn::CheckMatch { dst, target, pattern, kind } => Op::CheckMatch(dst.0, target.0, pattern.0, kind),
        Insn::BlockGiven { dst, recv, cache } => {
            tables.site(cache, SendSite::opt(BLOCK_GIVEN, 0, true));
            Op::OptBlockGiven(dst.0, recv.0, cache)
        }
        Insn::Size { dst, recv, cache, length } => {
            tables.site(cache, SendSite::opt(if length { LENGTH } else { SIZE }, 0, false));
            Op::OptSize(dst.0, recv.0, if length { cache | OPT_LENGTH } else { cache })
        }
        Insn::Defined { dst, what, name, recv } => Op::Defined(dst.0, what, recv.0, name),
        Insn::GetLocal(d, env, hops, index) => Op::GetLocal(d.0, env.0, pack(hops, index)),
        Insn::SetLocal(env, hops, index, v) => Op::SetLocal(env.0, pack(hops, index), v.0),
        Insn::NewEnv(d, outer, size) => Op::NewEnv(d.0, outer.0, size),
        Insn::OuterEnv(d) => Op::OuterEnv(d.0),
        Insn::BlockProc(d) => Op::BlockProc(d.0),
        Insn::NewLambda(d, func, env) => Op::NewLambda(d.0, env.0, func),
        Insn::ArgumentMissing(d, v) => Op::ArgumentMissing(d.0, v.0),
        Insn::NewString(d, i) => Op::NewString(d.0, i),
        Insn::NewArray(d, args) => Op::NewArray(d.0, args.start, args.len),
        Insn::SplatArray(d, v, shared) => Op::SplatArray(d.0, v.0, shared as u32),
        Insn::SplatHash(d, v, copy) => Op::SplatArray(d.0, v.0, 2 + copy as u32),
        Insn::NewHash(d, args) => Op::NewHash(d.0, args.start, args.len),
        Insn::ConcatArray(d, a, b) => Op::ConcatArray(d.0, a.0, b.0),
        Insn::ToArray(d, v) => Op::ToArray(d.0, v.0),
        Insn::ArrayElement(d, v, i) => Op::ArrayElement(d.0, v.0, i),
        Insn::ArrayRest(d, v, i, n) => Op::ArrayRest(d.0, v.0, pack16(i, n)),
        Insn::ArrayPost(d, v, i, n) => Op::ArrayPost(d.0, v.0, pack16(i, n)),
        Insn::NewRange { dst, begin, end, exclusive: false } => Op::NewRange(dst.0, begin.0, end.0),
        Insn::NewRange { dst, begin, end, exclusive: true } => Op::NewRangeExclusive(dst.0, begin.0, end.0),
        Insn::ConcatStrings(d, args, t) => Op::ConcatStrings(d.0, args.start, Site::new(args.len), t),
        Insn::ToS(d, v) => Op::ToS(d.0, v.0),
        Insn::ToSRefined(d, v) => Op::ToSRefined(d.0, v.0),
        Insn::Intern(d, v) => Op::Intern(d.0, v.0),
        // The name in the slot until `take_ivar_names`.
        Insn::GetInstanceVariable(d, name) => Op::GetInstanceVariable(d.0, crate::shape::NO_SHAPE, name.0),
        Insn::SetInstanceVariable(name, v) => Op::SetInstanceVariable(v.0, crate::shape::NO_SHAPE, name.0),
        Insn::GetClassVariable(d, name) => Op::GetClassVariable(d.0, name),
        Insn::SetClassVariable(name, v) => Op::SetClassVariable(name, v.0),
        Insn::Break(v) => Op::Break(v.0),
        Insn::CheckInts(l) => Op::CheckInts(l),
        Insn::NonlocalReturn(v) => Op::NonlocalReturn(v.0),
        Insn::Raise(v) => Op::Raise(v.0),
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "code {} ({} registers, environment {})", self.name, self.nregs, self.nenv)?;
        for (pc, op) in self.ops.iter().enumerate() {
            let op = op.get();
            write!(f, "{pc:5}: ")?;
            match op {
                Op::Lit(d, v) => write!(f, "v{d} = lit {}", v.literal_inspect())?,
                Op::OptPlus(d, a, b, s) | Op::OptMinus(d, a, b, s) | Op::OptMult(d, a, b, s) | Op::OptDiv(d, a, b, s) | Op::OptMod(d, a, b, s) | Op::OptLt(d, a, b, s) | Op::OptLe(d, a, b, s) | Op::OptGt(d, a, b, s) | Op::OptGe(d, a, b, s) | Op::OptEq(d, a, b, s) | Op::OptNeq(d, a, b, s) => {
                    write!(f, "v{d} = {} v{a}, v{b}, site{}", op.binary_op().unwrap().name(), s.get())?
                }
                Op::OptAref(d, a, b, s) | Op::OptLtlt(d, a, b, s) | Op::OptAnd(d, a, b, s) | Op::OptOr(d, a, b, s) | Op::OptGtgt(d, a, b, s) | Op::OptEqq(d, a, b, s) => write!(f, "v{d} = {} v{a}, v{b}, site{}", op.binary_op().unwrap().name(), s.get())?,
                Op::OptPlusImm(d, a, i, s) | Op::OptMinusImm(d, a, i, s) | Op::OptLtImm(d, a, i, s) | Op::OptLeImm(d, a, i, s) | Op::OptGtImm(d, a, i, s) | Op::OptGeImm(d, a, i, s) | Op::OptEqImm(d, a, i, s) | Op::OptNeqImm(d, a, i, s) | Op::OptAndImm(d, a, i, s) | Op::OptOrImm(d, a, i, s) | Op::OptModImm(d, a, i, s) => {
                    write!(f, "v{d} = {}_imm v{a}, {i}, site{}", op.binary_op().unwrap().name(), s.get())?
                }
                Op::OptLtBranch(d, a, b, s) | Op::OptLeBranch(d, a, b, s) | Op::OptGtBranch(d, a, b, s) | Op::OptGeBranch(d, a, b, s) | Op::OptEqBranch(d, a, b, s) | Op::OptNeqBranch(d, a, b, s) => {
                    write!(f, "v{d} = {}_branch v{a}, v{b}, site{}", op.binary_op().unwrap().name(), s.get())?
                }
                Op::OptLtImmBranch(d, a, i, s) | Op::OptLeImmBranch(d, a, i, s) | Op::OptGtImmBranch(d, a, i, s) | Op::OptGeImmBranch(d, a, i, s) | Op::OptEqImmBranch(d, a, i, s) | Op::OptNeqImmBranch(d, a, i, s) => {
                    write!(f, "v{d} = {}_imm_branch v{a}, {i}, site{}", op.binary_op().unwrap().name(), s.get())?
                }
                Op::OptAset(r, i, v, s) => write!(f, "opt_aset v{r}, v{i}, v{v}, site{}", s.get())?,
                Op::OptNot(d, a, site) => write!(f, "v{d} = opt_not v{a}, site{site}")?,
                Op::Send(d, r, site) => write!(f, "v{d} = send v{r}, site{site}")?,
                Op::DefineMethod(mid, func) => write!(f, "define_method :{}, func{}", mid.name(), func.0)?,
                Op::DefineSingletonMethod(class, mid, func) => write!(f, "define_singleton_method v{class}, :{}, func{}", mid.name(), func.0)?,
                Op::Super(d, site) => write!(f, "v{d} = super site{site}")?,
                Op::DefineClass(d, sup, def) => write!(f, "v{d} = define_class v{sup}, class_def{def}")?,
                Op::GetConstant(d, name, _) => write!(f, "v{d} = get_constant :{}", name.name())?,
                Op::SetConstant(name, v) => write!(f, "set_constant :{}, v{v}", name.name())?,
                Op::GetConstantFrom(d, scope, name) => write!(f, "v{d} = get_constant_from v{scope}, :{}", name.name())?,
                Op::SingletonClass(d, target, body) => write!(f, "v{d} = singleton_class v{target}, func{}", body.0)?,
                Op::UndefMethod(v) => write!(f, "undef_method v{v}")?,
                Op::SetMethodAlias(new, old) => write!(f, "set_method_alias :{}, :{}", new.name(), old.name())?,
                Op::SetConstantIn(scope, name, v) => write!(f, "set_constant_in v{scope}, :{}, v{v}", name.name())?,
                Op::GetGlobal(d, Global::Name(name)) => write!(f, "v{d} = get_global :{}", name.name())?,
                Op::GetGlobal(d, Global::Regexp(i)) => write!(f, "v{d} = get_regexp regexp{i}")?,
                Op::GetGlobal(d, Global::Array(i)) => write!(f, "v{d} = dup_array array{i}")?,
                Op::GetGlobal(d, Global::Special(k)) => write!(f, "v{d} = get_special {k}")?,
                Op::SetGlobal(name, v) => write!(f, "set_global :{}, v{v}", name.name())?,
                Op::InvokeBlock(d, start, len, kw, splat) => write!(f, "v{d} = invoke_block {}pool[{start}..{}]{}", if splat { "*" } else { "" }, start + len, if kw { " keywords" } else { "" })?,
                Op::CheckMatch(d, t, p, kind) => write!(f, "v{d} = checkmatch v{t}, v{p}, {}, array", kind.name())?,
                Op::OptBlockGiven(d, r, site) => write!(f, "v{d} = opt_block_given v{r}, site{site}")?,
                Op::OptSize(d, r, site) if site & OPT_LENGTH != 0 => write!(f, "v{d} = opt_length v{r}, site{}", site & !OPT_LENGTH)?,
                Op::OptSize(d, r, site) => write!(f, "v{d} = opt_size v{r}, site{site}")?,
                Op::Defined(d, what, recv, name) => write!(f, "v{d} = defined {}, v{recv}, :{}", what.name(), name.name())?,
                Op::GetLocal(d, env, p) => write!(f, "v{d} = get_local v{env}, {}, {}", p >> 24, p & 0xff_ffff)?,
                Op::SetLocal(env, p, v) => write!(f, "set_local v{env}, {}, {}, v{v}", p >> 24, p & 0xff_ffff)?,
                Op::NewEnv(d, outer, size) => write!(f, "v{d} = new_env v{outer}, {size}")?,
                Op::OuterEnv(d) => write!(f, "v{d} = outer_env")?,
                Op::BlockProc(d) => write!(f, "v{d} = block_proc")?,
                Op::NewLambda(d, env, func) => write!(f, "v{d} = new_lambda func{}, v{env}", func.0)?,
                Op::ArgumentMissing(d, v) => write!(f, "v{d} = argument_missing v{v}")?,
                Op::NewString(d, i) => write!(f, "v{d} = new_string string{}{}", i & !crate::insn::FROZEN_STRING, if i & crate::insn::FROZEN_STRING != 0 { " frozen" } else { "" })?,
                Op::NewArray(d, start, len) => write!(f, "v{d} = new_array pool[{start}..{}]", start + len)?,
                Op::SplatArray(d, v, m @ 2..) => write!(f, "v{d} = splat_hash v{v}{}", [HashCopy::No, HashCopy::Pairs, HashCopy::Super][m as usize - 2].mark())?,
                Op::SplatArray(d, v, 0) => write!(f, "v{d} = splat_array v{v}")?,
                Op::SplatArray(d, v, _) => write!(f, "v{d} = splat_array v{v} (not copied)")?,
                Op::NewHash(d, start, len) => write!(f, "v{d} = new_hash pool[{start}..{}]", start + len)?,
                Op::ConcatArray(d, a, b) => write!(f, "v{d} = concat_array v{a}, v{b}")?,
                Op::ToArray(d, v) => write!(f, "v{d} = to_array v{v}")?,
                Op::ArrayElement(d, v, i) => write!(f, "v{d} = array_element v{v}, {i}")?,
                Op::ArrayRest(d, v, p) => write!(f, "v{d} = array_rest v{v}, {}, {}", p >> 16, p & 0xffff)?,
                Op::ArrayPost(d, v, p) => write!(f, "v{d} = array_post v{v}, {}, {}", p >> 16, p & 0xffff)?,
                Op::NewRange(d, b, e) => write!(f, "v{d} = new_range v{b}, v{e}")?,
                Op::NewRangeExclusive(d, b, e) => write!(f, "v{d} = new_range v{b}, v{e}, exclusive")?,
                Op::ConcatStrings(d, start, len, t) => write!(f, "v{d} = concat_strings string{t}, pool[{start}..{}]", start + len.get())?,
                Op::ToS(d, v) => write!(f, "v{d} = to_s v{v}")?,
                Op::ToSRefined(d, v) => write!(f, "v{d} = to_s v{v} refined")?,
                Op::Intern(d, v) => write!(f, "v{d} = intern v{v}")?,
                Op::GetInstanceVariable(d, ..) => write!(f, "v{d} = get_instance_variable :{}", self.ivar_name(pc).0.name())?,
                Op::GetInstanceVariableBranch(d, ..) => write!(f, "v{d} = {}_branch :{}", "get_instance_variable", self.ivar_name(pc).0.name())?,
                Op::SetInstanceVariable(v, ..) => write!(f, "set_instance_variable :{}, v{v}", self.ivar_name(pc).0.name())?,
                Op::GetClassVariable(d, name) => write!(f, "v{d} = get_class_variable :{}", name.name())?,
                Op::SetClassVariable(name, v) => write!(f, "set_class_variable :{}, v{v}", name.name())?,
                Op::Break(v) => write!(f, "break v{v}")?,
                Op::CheckInts(_) => f.write_str("check_ints")?,
                Op::Shadow(v, r) => write!(f, "shadow {v}, {r}")?,
                Op::NonlocalReturn(v) => write!(f, "nonlocal_return v{v}")?,
                Op::Raise(v) => write!(f, "raise v{v}")?,
                Op::Move(d, s) => write!(f, "v{d} = move v{s}")?,
                Op::Jump(t) => write!(f, "jump {t}")?,
                Op::Branch(c, t, e) => write!(f, "branch v{c}, {t}, {e}")?,
                Op::BranchNil(c, t, e) => write!(f, "branch_nil v{c}, {t}, {e}")?,
                Op::Return(v) => write!(f, "return v{v}")?,
                Op::Unreachable => f.write_str("unreachable")?,
                Op::Enter(n) => f.write_str(if n < ENTER_JIT { "enter" } else { "enter_jit" })?,
                Op::LoopHead(n) => f.write_str(if n < ENTER_JIT { "loop_head" } else { "loop_head_jit" })?,
            }
            if let Some(h) = self.handler(pc) {
                write!(f, "    ; rescue {} (v{})", h.target, h.exc)?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

/// `before << 16 | after` of `array_rest` / `array_post`.
fn pack16(before: u32, after: u32) -> u32 {
    assert!(before < 1 << 16 && after < 1 << 16, "too many targets in a multiple assignment");
    before << 16 | after
}

/// `hops << 24 | index` of `get_local` / `set_local`.
fn pack(hops: u32, index: u32) -> u32 {
    assert!(hops < 256 && index < 1 << 24, "an environment too deep or too large");
    hops << 24 | index
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_is_two_words() {
        assert_eq!(std::mem::size_of::<Op>(), 16);
    }

    /// `Program::sites` is indexed on every send.
    #[test]
    fn send_site_is_32_bytes() {
        assert_eq!(std::mem::size_of::<SendSite>(), 32);
    }

    /// No longer a limit of the call path: `Vm::codes` holds references (8 bytes), not `Code`s
    /// (docs/require.md 1.3).  Kept to see a change of the size (+24 for `ivar_names`, opt-7; +8 for `pack` and `fast_*`, enum-2; +8 for `nkw` and `direct`, call-1).
    #[test]
    fn code_is_200_bytes() {
        assert_eq!(std::mem::size_of::<Code>(), 200);
    }
}
