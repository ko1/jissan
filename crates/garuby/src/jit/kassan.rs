//! KASSAN: the JIT's HIR (docs/jit.md 2.2).  A second instruction set in bassan's framework:
//! one compilation of a BASSAN function under assumptions.  Its values are the BASSAN
//! function's (same numbers, so `LowerMap::reg` names their registers) and, after them, the
//! snapshots.
//!
//! **Snapshots** (docs/jit.md 3.1).  A snapshot is an instruction: it says where the value of
//! each interpreter register is at an instruction boundary, and at which pc the interpreter
//! goes on.  A guard names a snapshot (`state`); several guards share one.  Between a snapshot
//! and a guard that names it nothing has an effect, so that leaving by it and doing the ops
//! again in the interpreter is the same program.

use crate::code::NO_REG;
use crate::insn::BinaryOp;
use bassan::{ArgList, Func, Inst, Term, Value};
use std::fmt;

/// Fixnum arithmetic: the result is a Fixnum, or the op leaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
    /// `Integer#^`, a send (`build::Known::Xor`).
    Xor,
    /// `>>`: leaves for a width that is not 0 to 62.
    Shr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Neq,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatOp {
    Arith(Arith),
    Cmp(Cmp),
}

/// A builtin of one Float whose result is a Float.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unary {
    /// `Math.sqrt`: of a number that is not negative (0.0 of -0.0, as CRuby).
    Sqrt,
    /// `Float#abs`.
    Abs,
    /// `Float#-@`.
    Neg,
    /// `Float#to_f`, and the Float of a conversion (`Integer#to_f`).
    Same,
}

/// The two classes of typed ops: a Fixnum, or a flonum (a Float that is an immediate).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Num {
    Fix,
    Flo,
}

impl Num {
    /// Is the word `bits` one?
    pub fn is(self, bits: u64) -> bool {
        match self {
            Num::Fix => bits & 1 == 1,
            Num::Flo => bits & 3 == 2,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Kassan {
    /// A value that is no heap reference, as its bits.
    Const(Value, u64),
    /// The interpreter's state before an instruction: `Kfunc::snaps[id]`; `vals` are the values
    /// its places name.
    Snapshot { dst: Value, id: u32, vals: ArgList },
    /// Leaves by `state` unless `v` is a Fixnum.
    GuardFixnum { v: Value, state: Value },
    /// Leaves by `state` unless `v` is a flonum.
    GuardFlonum { v: Value, state: Value },
    /// Leaves by `state` if `op` of Integer (`Fix`) or Float (`Flo`) is not the builtin
    /// (`Vm::redefined`).
    GuardNotRedefined { op: BinaryOp, class: Num, state: Value },
    /// On two Fixnums.  Leaves by `state` if the result is not a Fixnum (overflow, a zero divisor).
    FixnumArith { op: Arith, dst: Value, a: Value, b: Value, state: Value },
    /// On two Fixnums: true or false.
    FixnumCmp { op: Cmp, dst: Value, a: Value, b: Value },
    /// On two Floats (`Add`, `Sub`, `Mul`, `Div`): flonums, or values whose double the
    /// lowering has (a `float_*` result, a `Repr::Double`).  A result with a word is a
    /// flonum: the op leaves by `state` if it has none.
    FloatArith { op: Arith, dst: Value, a: Value, b: Value, state: Value },
    /// The double of the Fixnum `v`, which a double holds exactly: leaves by `state` unless
    /// |v| <= 2^53.  `dst` is a `Repr::Double` with no register.
    IntToFloat { dst: Value, v: Value, state: Value },
    /// The double of `v`, a flonum or a Fixnum as `IntToFloat` takes: leaves by `state` for
    /// anything else.  `dst` as `IntToFloat`'s.
    NumToFloat { dst: Value, v: Value, state: Value },
    /// Leaves by `state` unless `v` is the word `bits` (a class or a module: an immediate).
    GuardIs { v: Value, bits: u64, state: Value },
    /// A patch point for the builtin that the instructions after it stand for
    /// (`Kfunc::deps[dep]`): leaves by `state` once a method table changed for its name.
    GuardMethod { dep: u32, state: Value },
    /// Leaves by `state` unless the frame's lexical scope is `cref`, which the constants of the
    /// body were found in.  `block`: the function is a block's, whose record is made if it was
    /// not; a method's is of the scope if its caller's machine code wrote it (`Jit::scopes`).
    GuardCref { cref: u32, block: bool, state: Value },
    /// The value of the constant `key` (`Jit::const_keys`), after the patch point for it.
    LoadConst { dst: Value, key: u32 },
    /// A builtin of one Float (`a` as `FloatArith`'s operands; so is the result).  Leaves by
    /// `state` if a result with a word has no flonum; `Sqrt` also for a negative number or
    /// NaN (the builtin raises for the first).
    FloatUn { op: Unary, dst: Value, a: Value, state: Value },
    /// `Float#to_i`: the Fixnum of the Float `a` without its fraction.  Leaves by `state` if
    /// there is none (too large, NaN: the builtin gives a Bignum or raises).
    FloatToInt { dst: Value, a: Value, state: Value },
    /// On two flonums: true or false.
    FloatCmp { op: Cmp, dst: Value, a: Value, b: Value },
    /// `Interp` of a binary `opt_*` op with its case of two flonums in line: taken if both are
    /// flonums, Float's `bop` is the builtin and the result has a flonum.  It never leaves; the
    /// result is anything.
    FloatOrInterp { op: FloatOp, bop: BinaryOp, dst: Value, a: Value, b: Value, inst: u32, uses: ArgList },
    /// A send whose method is known (`Kfunc::calls[call]`, from the site's inline cache): a
    /// native call of its machine code, or, when the receiver is of another class or the
    /// stacks are at their end, `Interp` (same `inst`; `uses` are the receiver and the
    /// arguments in order).  `state`: the frame before the send, where the body leaves once
    /// the method table changed under it (a patch point, docs/jit.md 4.3).
    Call { dst: Value, call: u32, inst: u32, uses: ArgList, state: Value },
    /// A send of an `attr_reader` or `attr_writer` method (`Kfunc::attr_sites[site]`, from the
    /// site's inline cache) with the instance variable in line: if `recv` has the class and
    /// the shape, its slot is read, or gets `arg` (a reader: `arg` is `recv` again); else
    /// `Interp` (same `inst`, `uses`).  `state`: as `Call`'s, the frame before the send, where
    /// the body leaves once a method of that name changed (a patch point).
    Attr { dst: Value, recv: Value, arg: Value, site: u32, inst: u32, uses: ArgList, state: Value },
    /// Leaves by `state` unless `v` is of the class `class` (as a `Call`'s receiver: `guard`).
    GuardClass { v: Value, class: u32, guard: RecvGuard, state: Value },
    /// Leaves by `state` unless the stacks have room for `depth` more frames of at most
    /// `SMALL_FRAME` registers (docs/jit-inline.md 3): what an exit inside a clone may push.
    GuardRoom { depth: u32, state: Value },
    /// A clone that has a `Finish` is entered: counted (`Jit::clone_runs`).
    CountRun { counter: u32 },
    /// An op on the heap in a clone (docs/jit-inline.md): its usual case in line, by the
    /// operands in `uses`; leaves by `state`, before it did anything, in every other.
    Heap { op: HeapOp, dst: Option<Value>, uses: ArgList, state: Value },
    /// An instance variable op of the function compiled, which `opt::shapes` makes a `Heap` (it
    /// leaves by `state`) or an `Interp` (`inst`; it does not).  `uses`: as the `Heap`'s.
    Ivar { op: HeapOp, dst: Option<Value>, inst: u32, uses: ArgList, state: Value },
    /// After an op with an effect that its usual case has not, or a `Finish`: `state` is the
    /// frame after it.  `opt::shapes` puts the `GuardShape`s here.
    Keep { state: Value },
    /// Leaves by `state`, the frame after the op before, unless the object `v` still has the
    /// shape word `shape` (and the class).  It had them before that op, so that only the paths
    /// on which the op may have an effect test it (`Lower::again`).
    GuardShape { v: Value, shape: u32, class: Option<u32>, state: Value },
    /// In a clone, before an op that has no form in line (which follows it until the clone is
    /// spliced): the rest of the callee is the interpreter's, from `state`.
    Bail { state: Value },
    /// What a `Bail` is in the function compiled: the callee's frames are made as
    /// `Kfunc::snaps[id]` says (`vals`: its values; it says nothing of frame 0), the interpreter
    /// finishes them, and `dst` is the value of the outermost.
    /// `counter`: as the clone's `CountRun`.
    Finish { dst: Value, id: u32, vals: ArgList, counter: u32 },
    /// In the loop that stands for a builtin iterator (docs/jit-inline.md 9), none of which leaves.
    /// Is the Fixnum `i` below the length of the Array `recv`, as it is now?
    IterMore { dst: Value, recv: Value, i: Value },
    /// Element `i` of the Array `recv`, after an `IterMore` that said so and no effect since.
    IterElem { dst: Value, recv: Value, i: Value },
    /// The Fixnum after `a`, which is below another Fixnum.
    IterNext { dst: Value, a: Value },
    /// The new Array of `map`, with room for the elements of `recv`.  It may collect.
    IterNew { dst: Value, recv: Value },
    /// `arr << v` of that Array, which no program has seen: the builtin's own.
    IterPush { arr: Value, v: Value },
    /// Leaves by `state`, always: the last instruction of a block where the body of a loop
    /// (docs/jit.md 5.11) ends, and the interpreter goes on.  Not a failed assumption: the exit
    /// is not counted against the body.
    Leave { state: Value },
    /// Once a turn of a loop: leaves by `state` if an interrupt is pending (docs/interrupts.md), and
    /// the interpreter runs the handlers.  Machine code never goes on after one.  Not counted
    /// against the body.
    Poll { state: Value },
    /// The BASSAN instruction number `inst` (`LowerMap::inst`), done by the interpreter's code
    /// for its op on the frame in memory.  `uses`: the values the interpreter reads from their
    /// registers for it (in a `Try`: also what the handler's path reads).
    Interp { dst: Option<Value>, inst: u32, uses: ArgList },
}

/// What a `Kassan::Heap` does.  The operands (`uses`) in the order they are named here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HeapOp {
    /// The slot (None: the shape has none, nil) of the object, if it has the shape word;
    /// `known`: it is a heap object for sure.  `checked`, in these four: it was tested before
    /// and nothing may have changed it since (`Shapes`), so the op tests nothing and never leaves.
    GetIvar { shape: u32, slot: Option<u32>, known: bool, checked: bool },
    /// The object, the value.
    SetIvar { shape: u32, slot: u32, known: bool, checked: bool },
    /// `GetIvar` if the object has the class and the shape.
    AttrGet { class: u32, shape: u32, slot: Option<u32>, checked: bool },
    /// The object, the value (which is the result).
    AttrSet { class: u32, shape: u32, slot: u32, checked: bool },
    /// `a[i]`, `a[i] = v`, `a << x`, `a.size` (`length`), as the `opt_*` ops' usual cases.
    /// `any`: the op was seen to leave for another (an index from the end, a String): then its
    /// helper is asked, which reads only.
    Aref { any: bool },
    Aset,
    Ltlt,
    Size { length: bool, any: bool },
    ToArray,
    Element(u32),
    /// `!v` of nil, false or true.
    Not,
    /// The variable `hops << 24 | index` of the environment; the environment, the value.  The
    /// compiler laid the environments out: they never leave.
    GetLocal(u32),
    SetLocal(u32),
}

impl HeapOp {
    /// Does it store into the heap?  (It redefines nothing: not `Kassan::has_effect`.)
    pub fn writes(self) -> bool { matches!(self, HeapOp::SetIvar { .. } | HeapOp::AttrSet { .. } | HeapOp::Aset | HeapOp::Ltlt | HeapOp::SetLocal(_)) }

    /// The shape word (and the class) that the op tests its object for, or was tested for.
    pub fn shape(self) -> Option<(u32, Option<u32>)> {
        match self {
            HeapOp::GetIvar { shape, .. } | HeapOp::SetIvar { shape, .. } => Some((shape, None)),
            HeapOp::AttrGet { class, shape, .. } | HeapOp::AttrSet { class, shape, .. } => Some((shape, Some(class))),
            _ => None,
        }
    }
    pub fn checked(self) -> bool { matches!(self, HeapOp::GetIvar { checked: true, .. } | HeapOp::SetIvar { checked: true, .. } | HeapOp::AttrGet { checked: true, .. } | HeapOp::AttrSet { checked: true, .. }) }
    pub fn check_not_needed(&mut self) {
        if let HeapOp::GetIvar { checked, .. } | HeapOp::SetIvar { checked, .. } | HeapOp::AttrGet { checked, .. } | HeapOp::AttrSet { checked, .. } = self {
            *checked = true;
        }
    }
}

/// How the lowering keeps a value (docs/jit-opt.md 4.4): chosen by a pass (`opt::repr`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repr {
    /// A tagged word.
    Word,
    /// A double: a `float_*` result or a block's parameter that float ops, snapshots and
    /// edges into such parameters read (`Doubles`).  It need not have a flonum.  Its word
    /// is made where an instruction of the interpreter reads it, which is the last thing
    /// that reads the value: so one Float is made of it, there or at an exit.
    Double,
}

/// Where a snapshot finds the value of a register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// The `n`-th value of the snapshot's list, wherever the backend keeps it.
    Val(u32),
    /// These bits.
    Const(u64),
    /// The `n`-th value of the list, a `Repr::Double`: the exit makes the Float (a flonum
    /// or an object), after it stored the other registers.
    Double(u32),
}

/// Register `slot` of frame `frame` (0: the function's own; inlined callees count up) is at `place`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub frame: u16,
    pub slot: u32,
    pub place: Place,
}

/// What a frame that an exit pushes is, besides a method's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FrameKind {
    Method,
    /// A method given a block literal (`Literal`): the frame under it made the block, whose
    /// environment is in its register `env` (from the start of frame 0).
    Given { func: u32, env: u32 },
    /// The block of the frame under it: `self` and all else but the parameters are from
    /// `Ctx::blocks`, the environment goes to the frame's register `env`.
    Block { env: u32 },
    /// The builtin `iter` given a block literal as `Given`: its registers are the receiver, the
    /// turn it is at and the Array `map` makes.  The last turn's value and the turns after it are
    /// `Vm::jit_iterate`'s.
    Iter { iter: Iter, func: u32, env: u32 },
}

/// The builtins done as a loop around their block.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Iter {
    /// `Integer#times` of a Fixnum.
    Times,
    /// `Array#each`, `Array#map`.
    Each,
    Map,
}

/// The registers of a `FrameKind::Iter`.
pub const ITER_FRAME: u32 = 3;

/// The frame of an inlined callee: what its record is made of when an exit pushes it.
/// Registers are from the start of frame 0.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SnapFrame {
    pub func: u32,
    /// Its first register, and how many it has.
    pub base: u32,
    pub size: u32,
    pub owner: u32,
    pub mid: u32,
    pub cref: u32,
    /// Where the frame under it goes on once it returned, and the register that gets its value.
    pub ret_pc: u32,
    pub dst: u32,
    pub kind: FrameKind,
}

#[derive(Clone, Debug, Default)]
pub struct Snap {
    /// The pc of the op the interpreter does next, in the innermost frame.
    pub pc: u32,
    /// The frames above frame 0, outermost first: frame `n` is `frames[n - 1]`.
    pub frames: Vec<SnapFrame>,
    pub entries: Vec<Entry>,
}

impl Snap {
    /// The register of an entry, from the start of frame 0.
    pub fn slot(&self, e: &Entry) -> u32 { e.slot + if e.frame == 0 { 0 } else { self.frames[e.frame as usize - 1].base } }
}

/// What the caller's frame holds while a `Call` runs, as a snapshot's entries (without the
/// register that gets the result).
#[derive(Clone, Debug, Default)]
pub struct After {
    pub entries: Vec<Entry>,
    pub vals: Vec<Value>,
    /// (in a clone) What a variable has until that register gets the result (`x = f`).
    pub under: Option<Value>,
}

/// How a native call knows that its receiver is of the class the method was found for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecvGuard {
    /// The receiver is `self`, whose class the body is compiled for (`Kfunc::self_class`).
    SelfClass,
    /// A Fixnum (the class is Integer): its tag.
    Fixnum,
    /// A class that only heap objects have: the header's class number (docs/jit.md 5.15).
    Heap,
    /// Anything else: a helper gives the class.
    Class,
}

/// What a `Call` calls: the method `mid` that the receiver's class `class` has in `owner`,
/// the function `func` with the lexical scope `cref` and a frame of `frame` registers; its
/// machine code is read from `Jit::cells[cell]` at each call.
#[derive(Clone, Copy, Debug)]
pub struct Callee {
    pub func: u32,
    pub owner: u32,
    pub mid: u32,
    /// The name the site sends: not `mid` for an alias, and the one whose redefinition
    /// makes the call invalid (`Jit::deps`).
    pub name: u32,
    pub cref: u32,
    pub frame: u32,
    pub class: u32,
    pub cell: u32,
    /// The send: its site, the pc of its op, the register of its result.
    pub site: u32,
    pub pc: u32,
    pub dst: u32,
    /// The call site's descriptor (`Jit::descs`): what the callee's frame record is made of.
    pub desc: u32,
    /// The callee's frames are known to need their record: the call writes all of it.
    pub full: bool,
    pub guard: RecvGuard,
    /// `Class#new` (docs/jit.md 5.15): the send makes the object, and the callee is its
    /// `initialize`.
    pub alloc: Option<Alloc>,
    /// The call is only there to be inlined (docs/jit-inline.md 8): there is no native call
    /// of its kind, and one that is left is an `Interp` again (`inline::drop_block_calls`).
    pub block: BlockUse,
}

/// What a `Call` has to do with a block literal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockUse {
    None,
    /// A send given one: the environment is the last of the `Call`'s `uses`, after the arguments.
    Given(Literal),
    /// A `yield` in a clone, to the block the clone is made for; `uses` are the arguments.
    Yield(Literal),
    /// A send of a builtin iterator given one, as `Given`.  `Callee::func` is the block's.
    Iter(Literal, Iter),
}

/// A block literal that `Vm::enter_block_fast` takes with `lo ..= lo + span` arguments: its
/// function, and the registers of the environment in the frame that makes it and in its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Literal {
    pub func: u32,
    pub frame: u32,
    pub lo: u32,
    pub span: u32,
    pub env: u32,
    pub own_env: u32,
}

/// What a `Call` that is `Class#new` assumes: the receiver is the class `class`, whose
/// instances are plain objects of `cap` slots (`Class::slots_hint` when the body was made).
/// `init`: `initialize` is a method to call (the callee); else it is BasicObject's, which
/// does nothing.
#[derive(Clone, Copy, Debug)]
pub struct Alloc {
    pub class: u32,
    pub cap: u32,
    pub init: bool,
}

/// The block that a `yield` of the body calls natively if the frame's block is of this
/// function (as the block of the frame the body was made in was): a plain block whose frame
/// is `frame` registers, the environment in register `nregs`, which takes `lo ..= lo + span`
/// arguments (`Code::fast_lo`, `fast_span`); its machine code is read from `Jit::cells[cell]`.
#[derive(Clone, Copy, Debug)]
pub struct YieldTo {
    pub func: u32,
    pub frame: u32,
    pub nregs: u32,
    pub lo: u32,
    pub span: u32,
    pub cell: u32,
}

/// A builtin that a send calls by a helper of its own (`lower::fast_op`), which does the usual
/// case and nothing that collects, raises or calls Ruby code: every other is the send's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leaf {
    /// `Array#rotate!(n)`.
    Rotate,
    /// `Array#[]=(start, length, array)`.
    AsetPart,
}

/// What an `Attr` assumes: the receiver's class `class` has the attr method `name`, and an
/// object of the shape word `shape` has the variable in slot `slot` in line (None: it has
/// none, a reader gives nil).
#[derive(Clone, Copy, Debug)]
pub struct AttrSite {
    pub class: u32,
    pub name: u32,
    pub shape: u32,
    pub slot: Option<u32>,
    pub writer: bool,
}

/// In `Kfunc::deps`, in place of a class: the dependency is a constant.
pub const CONST_DEP: u32 = u32::MAX;

pub struct Kfunc {
    pub f: Func<Kassan>,
    pub snaps: Vec<Snap>,
    /// The register of each value, or `NO_REG`.
    pub reg: Vec<u32>,
    /// By value.
    pub repr: Vec<Repr>,
    /// The registers of the frame.
    pub nregs: u32,
    /// The frame's size (registers and environment): a callee's registers start there.
    pub frame: u32,
    /// The registers from the start of the frame that values have for a home: more than the
    /// frame's if callees were inlined, whose frames are after it.
    pub window: u32,
    /// The most frames that an exit pushes.
    pub depth: u32,
    pub calls: Vec<Callee>,
    /// By call (`calls`).
    pub after: Vec<After>,
    /// (a block's clone) What `outer_env` defines: the environment, its last parameter here.
    pub outer: Vec<Value>,
    /// The clones, for the dump and the statistics: (depth, function, instructions, `Bail`s).
    pub clones: Vec<(u32, u32, u32, u32)>,
    pub attr_sites: Vec<AttrSite>,
    /// The class of `self` that the body assumes (a `Call` with `RecvGuard::SelfClass`).
    pub self_class: Option<u32>,
    /// `self` is a heap object in every frame of the body (`Sites::self_heap`; the body
    /// assumes `self_class`): its instance variables are read without the test.
    pub self_heap: bool,
    /// By send site: the cache held an `attr_reader` (false) or an `attr_writer` (true, and
    /// the register of its argument) when the body was made; the send first asks the cache.
    pub attrs: std::collections::HashMap<u32, (bool, u32)>,
    /// The send sites whose cache held a builtin called plainly (no block, splat or keywords;
    /// not `send`): `Vm::send_builtin` calls it by the cache.
    pub builtins: std::collections::HashSet<u32>,
    /// Of `builtins`: those with a helper, and where the arguments are in the pool.
    pub leaves: std::collections::HashMap<u32, (Leaf, u32)>,
    /// What the `GuardMethod`s stand for: (the receiver's class, the method's name).  As
    /// `Jit::deps` has the native calls.  Or a constant: (`CONST_DEP`, its key).
    pub deps: Vec<(u32, u32)>,
    /// The block its `yield`s expect, and by the pc of a `yield` that it takes: the site's
    /// descriptor (`Jit::descs`).
    pub yield_to: Option<YieldTo>,
    pub yields: std::collections::HashMap<u32, u32>,
    /// By send site: the cache held the builtin `send` / `__send__` called without a block or
    /// keywords when the body was made (docs/jit.md 5.16): the site is a splat, and its
    /// arguments in the pool (start, length).
    pub sym_sends: std::collections::HashMap<u32, (bool, u32, u32)>,
    /// By instruction (`Interp::inst`): its op runs no Ruby code and changes no object's shape.
    pub plain: Vec<bool>,
}

use Kassan::*;

impl Kassan {
    pub fn state(&self) -> Option<Value> {
        match *self {
            GuardFixnum { state, .. } | GuardFlonum { state, .. } | GuardNotRedefined { state, .. } | FixnumArith { state, .. } | FloatArith { state, .. } | IntToFloat { state, .. } | Call { state, .. } | Attr { state, .. } | Leave { state } | Poll { state } => Some(state),
            NumToFloat { state, .. } | GuardIs { state, .. } | GuardMethod { state, .. } | GuardCref { state, .. } | FloatUn { state, .. } | FloatToInt { state, .. } => Some(state),
            GuardClass { state, .. } | GuardRoom { state, .. } | Heap { state, .. } | Bail { state } | Ivar { state, .. } | Keep { state } | GuardShape { state, .. } => Some(state),
            _ => None,
        }
    }
    /// Does it change anything the interpreter could see?
    pub fn has_effect(&self) -> bool { matches!(self, Interp { .. } | FloatOrInterp { .. } | Call { .. } | Attr { .. } | Finish { .. } | IterNew { .. } | Ivar { .. }) }
    /// Does it change what the interpreter would do again after an exit by an earlier snapshot?
    pub fn ends_snapshots(&self) -> bool { self.has_effect() || matches!(self, Heap { op, .. } if op.writes()) || matches!(self, IterPush { .. }) }
}

impl Inst for Kassan {
    fn def(&self) -> Option<Value> {
        match *self {
            Const(d, _) | Snapshot { dst: d, .. } | FixnumArith { dst: d, .. } | FixnumCmp { dst: d, .. } | FloatArith { dst: d, .. } | FloatCmp { dst: d, .. } | IntToFloat { dst: d, .. } | FloatOrInterp { dst: d, .. } | Call { dst: d, .. } | Attr { dst: d, .. } => Some(d),
            NumToFloat { dst: d, .. } | FloatUn { dst: d, .. } | FloatToInt { dst: d, .. } | LoadConst { dst: d, .. } => Some(d),
            Interp { dst, .. } | Heap { dst, .. } | Ivar { dst, .. } => dst,
            Finish { dst, .. } | IterMore { dst, .. } | IterElem { dst, .. } | IterNext { dst, .. } | IterNew { dst, .. } => Some(dst),
            GuardFixnum { .. } | GuardFlonum { .. } | GuardNotRedefined { .. } | GuardIs { .. } | GuardMethod { .. } | GuardCref { .. } | Leave { .. } | GuardClass { .. } | GuardRoom { .. } | CountRun { .. } | Bail { .. } | IterPush { .. } | Keep { .. } | GuardShape { .. } | Poll { .. } => None,
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            Const(d, _) | Snapshot { dst: d, .. } | FixnumArith { dst: d, .. } | FixnumCmp { dst: d, .. } | FloatArith { dst: d, .. } | FloatCmp { dst: d, .. } | IntToFloat { dst: d, .. } | FloatOrInterp { dst: d, .. } | Call { dst: d, .. } | Attr { dst: d, .. } => Some(d),
            NumToFloat { dst: d, .. } | FloatUn { dst: d, .. } | FloatToInt { dst: d, .. } | LoadConst { dst: d, .. } => Some(d),
            Interp { dst, .. } | Heap { dst, .. } | Ivar { dst, .. } => dst.as_mut(),
            Finish { dst, .. } | IterMore { dst, .. } | IterElem { dst, .. } | IterNext { dst, .. } | IterNew { dst, .. } => Some(dst),
            GuardFixnum { .. } | GuardFlonum { .. } | GuardNotRedefined { .. } | GuardIs { .. } | GuardMethod { .. } | GuardCref { .. } | Leave { .. } | GuardClass { .. } | GuardRoom { .. } | CountRun { .. } | Bail { .. } | IterPush { .. } | Keep { .. } | GuardShape { .. } | Poll { .. } => None,
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        let mut copy = self.clone();
        copy.operands_mut(&mut |v| f(*v));
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            Const(..) | LoadConst { .. } | Snapshot { .. } | Interp { .. } | Finish { .. } | CountRun { .. } => {}
            GuardClass { v, state, .. } | GuardShape { v, state, .. } => {
                f(v);
                f(state);
            }
            GuardRoom { state, .. } | Heap { state, .. } | Bail { state } | Ivar { state, .. } | Keep { state } => f(state),
            GuardFixnum { v, state } | GuardFlonum { v, state } | IntToFloat { v, state, .. } | NumToFloat { v, state, .. } | GuardIs { v, state, .. } | FloatUn { a: v, state, .. } | FloatToInt { a: v, state, .. } => {
                f(v);
                f(state);
            }
            GuardNotRedefined { state, .. } | GuardMethod { state, .. } | GuardCref { state, .. } | Call { state, .. } | Leave { state } | Poll { state } => f(state),
            FixnumArith { a, b, state, .. } | FloatArith { a, b, state, .. } => {
                f(a);
                f(b);
                f(state);
            }
            IterNext { a, .. } | IterNew { recv: a, .. } => f(a),
            FixnumCmp { a, b, .. } | FloatCmp { a, b, .. } | FloatOrInterp { a, b, .. } | IterMore { recv: a, i: b, .. } | IterElem { recv: a, i: b, .. } | IterPush { arr: a, v: b } => {
                f(a);
                f(b);
            }
            Attr { recv, arg, state, .. } => {
                f(recv);
                f(arg);
                f(state);
            }
        }
    }
    fn arg_list(&self) -> Option<ArgList> {
        match self {
            Snapshot { vals: l, .. } | Interp { uses: l, .. } | FloatOrInterp { uses: l, .. } | Call { uses: l, .. } | Attr { uses: l, .. } | Heap { uses: l, .. } | Ivar { uses: l, .. } | Finish { vals: l, .. } => Some(*l),
            _ => None,
        }
    }
    fn arg_list_mut(&mut self) -> Option<&mut ArgList> {
        match self {
            Snapshot { vals: l, .. } | Interp { uses: l, .. } | FloatOrInterp { uses: l, .. } | Call { uses: l, .. } | Attr { uses: l, .. } | Heap { uses: l, .. } | Ivar { uses: l, .. } | Finish { vals: l, .. } => Some(l),
            _ => None,
        }
    }
    fn can_raise(&self) -> bool { self.has_effect() }
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |l: &ArgList| l.get(pool).iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ");
        let low = |s: String| s.to_lowercase();
        match self {
            Const(d, bits) => write!(f, "{d} = const {bits:#x}"),
            Snapshot { dst, id, vals } => write!(f, "{dst} = snapshot s{id} [{}]", list(vals)),
            GuardFixnum { v, state } => write!(f, "guard_fixnum {v} @{state}"),
            GuardFlonum { v, state } => write!(f, "guard_flonum {v} @{state}"),
            GuardNotRedefined { op, class: Num::Fix, state } => write!(f, "guard_not_redefined {op:?} @{state}"),
            GuardNotRedefined { op, class: Num::Flo, state } => write!(f, "guard_not_redefined Float {op:?} @{state}"),
            FixnumArith { op, dst, a, b, state } => write!(f, "{dst} = fixnum_{} {a}, {b} @{state}", low(format!("{op:?}"))),
            FixnumCmp { op, dst, a, b } => write!(f, "{dst} = fixnum_{} {a}, {b}", low(format!("{op:?}"))),
            FloatArith { op, dst, a, b, state } => write!(f, "{dst} = float_{} {a}, {b} @{state}", low(format!("{op:?}"))),
            FloatCmp { op, dst, a, b } => write!(f, "{dst} = float_{} {a}, {b}", low(format!("{op:?}"))),
            IntToFloat { dst, v, state } => write!(f, "{dst} = int_to_float {v} @{state}"),
            NumToFloat { dst, v, state } => write!(f, "{dst} = num_to_float {v} @{state}"),
            GuardIs { v, bits, state } => write!(f, "guard_is {v}, {bits:#x} @{state}"),
            GuardMethod { dep, state } => write!(f, "guard_method d{dep} @{state}"),
            GuardCref { cref, state, .. } => write!(f, "guard_cref {cref} @{state}"),
            LoadConst { dst, key } => write!(f, "{dst} = load_const k{key}"),
            FloatUn { op, dst, a, state } => write!(f, "{dst} = float_{} {a} @{state}", low(format!("{op:?}"))),
            FloatToInt { dst, a, state } => write!(f, "{dst} = float_to_int {a} @{state}"),
            FloatOrInterp { op, dst, a, b, inst, uses, .. } => {
                let op = match op {
                    FloatOp::Arith(op) => low(format!("{op:?}")),
                    FloatOp::Cmp(op) => low(format!("{op:?}")),
                };
                write!(f, "{dst} = float_{op} {a}, {b} or interp #{inst} [{}]", list(uses))
            }
            Leave { state } => write!(f, "leave @{state}"),
            Poll { state } => write!(f, "poll @{state}"),
            GuardClass { v, class, guard, state } => write!(f, "guard_class {v}, {class} ({guard:?}) @{state}"),
            GuardRoom { depth, state } => write!(f, "guard_room {depth} @{state}"),
            CountRun { counter } => write!(f, "count_run n{counter}"),
            Heap { op, dst, uses, state } => {
                if let Some(d) = dst {
                    write!(f, "{d} = ")?;
                }
                write!(f, "heap {op:?} [{}] @{state}", list(uses))
            }
            Ivar { op, dst, inst, uses, state } => {
                if let Some(d) = dst {
                    write!(f, "{d} = ")?;
                }
                write!(f, "ivar {op:?} [{}] or interp #{inst} @{state}", list(uses))
            }
            Keep { state } => write!(f, "keep @{state}"),
            GuardShape { v, shape, class, state } => write!(f, "guard_shape {v}, {shape:#x}{} @{state}", class.map_or(String::new(), |c| format!(", class {c}"))),
            Bail { state } => write!(f, "bail @{state}"),
            IterMore { dst, recv, i } => write!(f, "{dst} = iter_more {recv}, {i}"),
            IterElem { dst, recv, i } => write!(f, "{dst} = iter_elem {recv}, {i}"),
            IterNext { dst, a } => write!(f, "{dst} = iter_next {a}"),
            IterNew { dst, recv } => write!(f, "{dst} = iter_new {recv}"),
            IterPush { arr, v } => write!(f, "iter_push {arr}, {v}"),
            Finish { dst, id, vals, .. } => write!(f, "{dst} = finish s{id} [{}]", list(vals)),
            Attr { dst, recv, arg, site, inst, uses, state } => write!(f, "{dst} = attr a{site} {recv}, {arg} or interp #{inst} [{}] @{state}", list(uses)),
            Call { dst, call, inst, uses, state } => write!(f, "{dst} = call c{call} [{}] or interp #{inst} @{state}", list(uses)),
            Interp { dst, inst, uses } => {
                if let Some(d) = dst {
                    write!(f, "{d} = ")?;
                }
                write!(f, "interp #{inst} [{}]", list(uses))
            }
        }
    }
}

impl fmt::Display for Kfunc {
    /// `--jit-dump=kassan`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.f)?;
        for (i, s) in self.snaps.iter().enumerate() {
            let e: Vec<String> = s
                .entries
                .iter()
                .map(|e| {
                    let at = if e.frame == 0 { format!("r{}", e.slot) } else { format!("f{}.r{}", e.frame, e.slot) };
                    match e.place {
                        Place::Val(n) => format!("{at} <- #{n}"),
                        Place::Const(b) => format!("{at} <- {b:#x}"),
                        Place::Double(n) => format!("{at} <- double #{n}"),
                    }
                })
                .collect();
            write!(f, "s{i}: pc {} [{}]", s.pc, e.join(", "))?;
            for (n, c) in s.frames.iter().enumerate() {
                match c.kind {
                    FrameKind::Method => write!(f, " f{}: func{} at r{}, then pc {} with r{}", n + 1, c.func, c.base, c.ret_pc, c.dst)?,
                    FrameKind::Given { func, env } => write!(f, " f{}: func{} given func{func} of r{env} at r{}, then pc {} with r{}", n + 1, c.func, c.base, c.ret_pc, c.dst)?,
                    FrameKind::Iter { iter, func, env } => write!(f, " f{}: {iter:?} given func{func} of r{env} at r{}, then pc {} with r{}", n + 1, c.base, c.ret_pc, c.dst)?,
                    FrameKind::Block { .. } => write!(f, " f{}: block func{} at r{}, then pc {} with r{}", n + 1, c.func, c.base, c.ret_pc, c.dst)?,
                }
            }
            writeln!(f)?;
        }
        for (i, a) in self.attr_sites.iter().enumerate() {
            writeln!(f, "a{i}: class {}, shape {:#x}, slot {:?}{}", a.class, a.shape, a.slot, if a.writer { ", a writer" } else { "" })?;
        }
        for (i, c) in self.calls.iter().enumerate() {
            match c.alloc {
                Some(a) if !a.init => writeln!(f, "c{i}: new of class {}, {} slots", a.class, a.cap)?,
                Some(a) => writeln!(f, "c{i}: new of class {}, {} slots, then func{}, {} registers, cell {}", a.class, a.cap, c.func, c.frame, c.cell)?,
                None => writeln!(f, "c{i}: func{} ({:?}, class {}), {} registers, cell {}", c.func, c.guard, c.class, c.frame, c.cell)?,
            }
        }
        for (depth, func, insts, bails) in &self.clones {
            writeln!(f, "inlined: {}func{func}, {insts} instructions, {bails} bails", "  ".repeat(*depth as usize))?;
        }
        for (i, (class, name)) in self.deps.iter().enumerate() {
            match *class {
                CONST_DEP => writeln!(f, "d{i}: constant k{name}")?,
                _ => writeln!(f, "d{i}: class {class}, :{}", crate::insn::Sym(*name).name())?,
            }
        }
        Ok(())
    }
}

/// The frames of a snapshot: each after the one under it, `self` in register 0 of each, and
/// nothing said of the register that gets the value of the frame above.
fn chain(k: &Kfunc, s: &Snap, bad: &mut dyn FnMut(&str)) {
    let mut end = k.frame;
    for (n, f) in s.frames.iter().enumerate() {
        if f.base != end || f.size > crate::vm::SMALL_FRAME as u32 {
            bad("has a frame that is not after the one under it");
        }
        end = f.base + f.size;
        // (a block's `self` is its `BlockRef`'s)
        if !matches!(f.kind, FrameKind::Block { .. }) && !s.entries.iter().any(|e| e.frame as usize == n + 1 && e.slot == 0) {
            bad("has a frame without self");
        }
        let env = if let FrameKind::Given { env, .. } | FrameKind::Iter { env, .. } = f.kind { env } else { u32::MAX };
        // (`Vm::jit_push_chain` reads it before the exit makes a double's Float.  It is none:
        // the guard of the receiver's class reads its word)
        if env != u32::MAX && s.entries.iter().any(|e| e.frame as usize == n && e.slot == 0 && matches!(e.place, Place::Double(_))) {
            bad("has a frame whose block sees a double for self");
        }
        if env != u32::MAX && !s.entries.iter().any(|e| e.frame as usize == n && s.slot(e) == env) {
            bad("has a frame given a block without its environment");
        }
        if matches!(f.kind, FrameKind::Block { .. }) && !(n > 0 && matches!(s.frames[n - 1].kind, FrameKind::Given { .. } | FrameKind::Iter { .. })) {
            bad("has a block's frame over one that was given none");
        }
        // (only the function compiled has the cursor of an iterator)
        if matches!(f.kind, FrameKind::Iter { .. }) && (n != 0 || !s.entries.iter().any(|e| e.frame == 1 && e.slot == 1)) {
            bad("has an iterator's frame without its turn");
        }
        // (the register of the result may be the environment's, which is read before; the
        // value of an iterator's block goes to no register)
        let in_iter = n > 0 && matches!(s.frames[n - 1].kind, FrameKind::Iter { .. });
        if f.dst != env && !in_iter && s.entries.iter().any(|e| e.frame as usize <= n && s.slot(e) == f.dst) {
            bad("says what is in the register of a result");
        }
    }
    if s.frames.len() > k.depth as usize || !s.frames.is_empty() && end > k.window {
        bad("has more frames than there is room for");
    }
}

/// Where an error is: made into text only when there is one.
struct At(usize, usize);

impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "b{}: inst {}", self.0, self.1) }
}

/// bassan's verifier, and the rules of snapshots and homes.
pub fn verify(k: &Kfunc) -> Result<(), Vec<String>> {
    bassan::verify(&k.f)?;
    let f = &k.f;
    let mut errs = Vec::new();
    let nv = f.num_values as usize;
    if k.reg.len() != nv || k.repr.len() != nv {
        return Err(vec![format!("{} registers and {} representations for {nv} values", k.reg.len(), k.repr.len())]);
    }
    let double = |v: Value| k.repr[v.index()] == Repr::Double;
    let any_double = k.repr.contains(&Repr::Double);
    // 0: a block parameter or an interpreter's result (may be a heap reference), 1: a constant,
    // 2: a Fixnum, a flonum, true or false, 3: a snapshot, 4: not defined
    let mut kind = vec![4u8; nv];
    // the result of an `IntToFloat` or a `NumToFloat`
    let mut conv = vec![false; nv];
    let mut float = vec![false; nv];
    for b in &f.blocks {
        b.params.iter().for_each(|p| kind[p.index()] = 0);
        let try_inst = match &b.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        };
        for inst in b.insts.iter().chain(try_inst) {
            if let Some(d) = inst.def() {
                kind[d.index()] = match inst {
                    Const(..) => 1,
                    FixnumArith { .. } | FixnumCmp { .. } | FloatArith { .. } | FloatCmp { .. } | IntToFloat { .. } | NumToFloat { .. } | FloatUn { .. } | FloatToInt { .. } | IterMore { .. } | IterNext { .. } => 2,
                    Snapshot { .. } => 3,
                    _ => 0,
                };
                conv[d.index()] = matches!(inst, IntToFloat { .. } | NumToFloat { .. });
                float[d.index()] = matches!(inst, FloatArith { .. } | IntToFloat { .. } | NumToFloat { .. } | FloatUn { .. });
            }
        }
    }
    // The frames that a `guard_room` saw to: an exit that pushes more would write past the
    // frame stack.  (One that is removed is behind another of as many, `opt::redef`.)
    let room = f.blocks.iter().flat_map(|b| &b.insts).filter_map(|i| if let GuardRoom { depth, .. } = i { Some(*depth as usize) } else { None }).max().unwrap_or(0);
    let mut seen = vec![false; k.snaps.len()];
    let (mut open, mut era) = (vec![0u32; nv], 0u32);
    for (bi, b) in f.blocks.iter().enumerate() {
        // open[v] == era: v is a snapshot of this block with no effect since
        era += 1;
        for (i, inst) in b.insts.iter().enumerate() {
            let at = At(bi, i);
            match inst {
                Snapshot { dst, id, vals } => {
                    match k.snaps.get(*id as usize) {
                        None => errs.push(format!("{at}: no snapshot s{id}")),
                        Some(_) if std::mem::replace(&mut seen[*id as usize], true) => errs.push(format!("{at}: s{id} belongs to two instructions")),
                        Some(s) => {
                            let n = vals.len as usize;
                            let mut named = vec![false; n];
                            for (j, e) in s.entries.iter().enumerate() {
                                let size = if e.frame == 0 { k.nregs } else { s.frames.get(e.frame as usize - 1).map_or(0, |f| f.size) };
                                if e.slot >= size {
                                    errs.push(format!("{at}: s{id} names r{} of {size} registers", e.slot));
                                }
                                if s.entries[..j].iter().any(|o| (o.frame, o.slot) == (e.frame, e.slot)) {
                                    errs.push(format!("{at}: s{id} names r{} twice", e.slot));
                                }
                                match e.place {
                                    Place::Val(v) | Place::Double(v) if v as usize >= n => errs.push(format!("{at}: s{id} names value #{v} of {n}")),
                                    Place::Double(v) => {
                                        let x = vals.get(&f.pool)[v as usize];
                                        if !double(x) && !float[x.index()] {
                                            errs.push(format!("{at}: s{id} takes the double of #{v}, which is none"));
                                        }
                                        named[v as usize] = true;
                                    }
                                    Place::Val(v) => {
                                        named[v as usize] = true;
                                        if double(vals.get(&f.pool)[v as usize]) {
                                            errs.push(format!("{at}: s{id} takes the word of #{v}, which has none"));
                                        }
                                    }
                                    Place::Const(_) => {}
                                }
                            }
                            chain(k, s, &mut |why| errs.push(format!("{at}: s{id} {why}")));
                            if named.contains(&false) {
                                errs.push(format!("{at}: s{id} has a value without a place"));
                            }
                        }
                    }
                    open[dst.index()] = era;
                }
                _ => {
                    if let Some(s) = inst.state() && open[s.index()] != era {
                        errs.push(format!("{at}: {s} is not a snapshot of this block with no effect since"));
                    }
                    if inst.ends_snapshots() {
                        era += 1;
                    }
                    if let Finish { id, vals, .. } = inst {
                        match k.snaps.get(*id as usize) {
                            Some(s) if !s.frames.is_empty() && s.entries.iter().all(|e| (e.frame != 0 || matches!(s.frames[0].kind, FrameKind::Given { env, .. } | FrameKind::Iter { env, .. } if env == e.slot)) && !matches!(e.place, Place::Double(_)) && !matches!(e.place, Place::Val(v) if v >= vals.len)) => chain(k, s, &mut |why| errs.push(format!("{at}: s{id} {why}"))),
                            _ => errs.push(format!("{at}: a finish without the callee's frame")),
                        }
                        if std::mem::replace(&mut seen[*id as usize], true) {
                            errs.push(format!("{at}: s{id} belongs to two instructions"));
                        }
                    }
                    if let Bail { .. } = inst {
                        errs.push(format!("{at}: a bail that was not made a finish"));
                    }
                    if let Heap { op, dst, uses, .. } | Ivar { op, dst, uses, .. } = inst {
                        let (n, value) = match op {
                            HeapOp::GetIvar { .. } | HeapOp::AttrGet { .. } | HeapOp::Size { .. } | HeapOp::ToArray | HeapOp::Element(_) | HeapOp::Not | HeapOp::GetLocal(_) => (1, true),
                            HeapOp::SetIvar { .. } | HeapOp::SetLocal(_) => (2, false),
                            HeapOp::AttrSet { .. } | HeapOp::Aref { .. } | HeapOp::Ltlt => (2, true),
                            HeapOp::Aset => (3, false),
                        };
                        if uses.len != n || dst.is_some() != value {
                            errs.push(format!("{at}: a heap op with {} operands", uses.len));
                        }
                    }
                    if let Call { call, uses, .. } = inst {
                        match k.calls.get(*call as usize) {
                            None => errs.push(format!("{at}: no callee c{call}")),
                            Some(c) if c.block != BlockUse::None => errs.push(format!("{at}: c{call} is there to be inlined only")),
                            Some(c) if c.guard == RecvGuard::SelfClass && (k.self_class.is_none() || uses.get(&f.pool).first().is_none_or(|r| k.reg[r.index()] != 0)) => errs.push(format!("{at}: c{call} takes its receiver for self")),
                            Some(c) if uses.len as usize > c.frame as usize => errs.push(format!("{at}: more arguments than c{call} has registers")),
                            Some(_) if uses.len == 0 => errs.push(format!("{at}: a call without a receiver")),
                            Some(_) => {}
                        }
                    }
                    if let GuardMethod { dep, .. } = inst && *dep as usize >= k.deps.len() {
                        errs.push(format!("{at}: no dependency d{dep}"));
                    }
                    if let Attr { site, .. } = inst && k.attr_sites.get(*site as usize).is_none() {
                        errs.push(format!("{at}: no attr site a{site}"));
                    }
                    if let FloatArith { op: Arith::Mod | Arith::And | Arith::Or | Arith::Xor | Arith::Shr, .. } | FloatOrInterp { op: FloatOp::Arith(Arith::Mod | Arith::And | Arith::Or | Arith::Xor | Arith::Shr), .. } = inst {
                        errs.push(format!("{at}: no such Float op"));
                    }
                }
            }
            // A snapshot is read only as a state.
            let mut value = |v: Value| {
                if kind[v.index()] == 3 {
                    errs.push(format!("{at}: the snapshot {v} is read as a value"));
                }
            };
            match *inst {
                GuardFixnum { v, .. } | GuardFlonum { v, .. } | IntToFloat { v, .. } | NumToFloat { v, .. } | GuardIs { v, .. } | FloatUn { a: v, .. } | FloatToInt { a: v, .. } => value(v),
                IterNext { a, .. } | IterNew { recv: a, .. } => value(a),
                FixnumArith { a, b, .. } | FixnumCmp { a, b, .. } | FloatArith { a, b, .. } | FloatCmp { a, b, .. } | IterMore { recv: a, i: b, .. } | IterElem { recv: a, i: b, .. } | IterPush { arr: a, v: b } => {
                    value(a);
                    value(b);
                }
                FloatOrInterp { a, b, uses: l, .. } | Attr { recv: a, arg: b, uses: l, .. } => [a, b].iter().chain(l.get(&f.pool)).for_each(|v| value(*v)),
                Snapshot { vals: l, .. } | Interp { uses: l, .. } | Call { uses: l, .. } | Heap { uses: l, .. } | Ivar { uses: l, .. } | Finish { vals: l, .. } => l.get(&f.pool).iter().for_each(|v| value(*v)),
                GuardClass { v, .. } | GuardShape { v, .. } => value(v),
                Const(..) | LoadConst { .. } | GuardNotRedefined { .. } | GuardMethod { .. } | GuardCref { .. } | Leave { .. } | GuardRoom { .. } | CountRun { .. } | Bail { .. } | Keep { .. } | Poll { .. } => {}
            }
            if matches!(inst, Leave { .. }) && (i + 1 != b.insts.len() || !matches!(b.term, Term::Unreachable)) {
                errs.push(format!("{at}: a leave that does not end its block"));
            }
        }
        match &b.term {
            Term::Try { inst, .. } if !matches!(inst, Interp { .. }) => errs.push(format!("b{bi}: a try of what is not an interp")),
            _ => {}
        }
        f.term_uses(&b.term, &mut |v| {
            if kind[v.index()] == 3 {
                errs.push(format!("b{bi}: the terminator reads the snapshot {v}"));
            }
        });
    }
    for (id, s) in k.snaps.iter().enumerate().filter(|(id, _)| seen[*id]) {
        if s.frames.len() > room {
            errs.push(format!("s{id} makes {} frames and there is room for {room}", s.frames.len()));
        }
    }
    // Homes: what may be a heap reference and is read has a register (the GC's roots are the
    // registers, docs/jit.md 3.1), and so has what the interpreter reads.
    // (a parameter that a call does not give is no argument of the interpreter's send: UNDEF)
    let undef = crate::value::Value::UNDEF.raw();
    let not_given: Vec<Value> = f.blocks.iter().flat_map(|b| &b.insts).filter_map(|i| if let Const(d, bits) = i { (*bits == undef).then_some(*d) } else { None }).collect();
    let mut read = vec![false; nv];
    for b in &f.blocks {
        for inst in &b.insts {
            f.inst_uses(inst, &mut |v| read[v.index()] = true);
        }
        f.term_uses(&b.term, &mut |v| read[v.index()] = true);
        let try_inst = match &b.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        };
        for inst in b.insts.iter().chain(try_inst) {
            if let Interp { uses, .. } | FloatOrInterp { uses, .. } | Call { uses, .. } | Attr { uses, .. } | Snapshot { vals: uses, .. } | Finish { vals: uses, .. } = inst {
                for v in uses.get(&f.pool) {
                    if k.reg[v.index()] == NO_REG && !(matches!(inst, Call { .. }) && not_given.contains(v)) {
                        errs.push(format!("{v} has no register and the interpreter reads it"));
                    }
                }
            }
        }
    }
    if any_double {
        let d: Vec<bool> = k.repr.iter().map(|r| *r == Repr::Double).collect();
        errs.extend(Doubles::new(k).faults(k, &d).into_iter().map(|(v, why)| format!("v{v} is a double and {why}")));
    }
    for b in &f.blocks {
        let mut word = |v: Value| {
            if conv[v.index()] {
                errs.push(format!("{v} is a conversion's result and its word is read"));
            }
        };
        b.insts.iter().filter(|i| !matches!(i, FloatArith { .. } | FloatCmp { .. } | FloatUn { .. } | FloatToInt { .. })).for_each(|i| f.inst_uses(i, &mut word));
        f.term_uses(&b.term, &mut word);
    }
    for v in 0..nv {
        if kind[v] == 0 && read[v] && k.reg[v] == NO_REG {
            errs.push(format!("v{v} may be a heap reference and has no register"));
        }
    }
    Shapes::faults(k, &mut errs);
    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

/// What is known of the shapes of objects (docs/jit-opt.md 12): a bit each for the shapes (and
/// classes) that the function tests values for, set where the test holds.  `opt::shapes`
/// plans with it, and the verifier asks it of what that made.
pub struct Shapes {
    facts: Vec<(Value, u32, Option<u32>)>,
    /// By value that has any: its facts.
    of: std::collections::HashMap<Value, u64>,
}

/// The facts at a point.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Known {
    pub now: u64,
    /// Those that held before the op just done, which may have ended them.
    pub before: u64,
}

impl Shapes {
    /// (Of more facts than there are bits the rest are never known.  Those that something
    /// relies on come first: there are no more of them than `opt::shapes` had bits.)
    pub fn new(k: &Kfunc) -> Shapes {
        let mut s = Shapes { facts: Vec::new(), of: Default::default() };
        let all = || k.f.blocks.iter().flat_map(|b| &b.insts);
        for inst in all().filter(|i| Self::relies(i)).chain(all()) {
            if let Some((v, shape, class)) = Self::tested(k, inst) && s.facts.len() < 64 && !s.facts.contains(&(v, shape, class)) {
                *s.of.entry(v).or_default() |= 1 << s.facts.len();
                s.facts.push((v, shape, class));
            }
        }
        s
    }

    /// The object whose shape `inst` tests, or was spared to test, and what for.
    pub fn tested(k: &Kfunc, inst: &Kassan) -> Option<(Value, u32, Option<u32>)> {
        match inst {
            Heap { op, uses, .. } | Ivar { op, uses, .. } => op.shape().map(|(s, c)| (uses.get(&k.f.pool)[0], s, c)),
            GuardShape { v, shape, class, .. } => Some((*v, *shape, *class)),
            _ => None,
        }
    }

    /// Does it take for granted that the shape was tested?
    fn relies(i: &Kassan) -> bool { matches!(i, GuardShape { .. }) || matches!(i, Heap { op, .. } | Ivar { op, .. } if op.checked()) }

    pub fn is_empty(&self) -> bool { self.facts.is_empty() }

    pub fn fact(&self, bit: u32) -> (Value, u32, Option<u32>) { self.facts[bit as usize] }

    /// The bit of the fact (0: it has none).
    pub fn bit(&self, t: (Value, u32, Option<u32>)) -> u64 { self.facts.iter().position(|f| *f == t).map_or(0, |i| 1 << i) }

    /// What a test that passed says: also the shape without the class.
    pub fn says(&self, (v, shape, class): (Value, u32, Option<u32>)) -> u64 { self.bit((v, shape, class)) | self.bit((v, shape, None)) }

    /// `v` is defined: nothing is known of it.
    pub fn defined(&self, a: &mut Known, v: Value) {
        if let Some(of) = self.of.get(&v) {
            a.now &= !of;
            a.before &= !of;
        }
    }

    /// The facts after `inst`.  `leave`: an `Ivar` is taken for the `Heap` it may become, and a
    /// `Keep` for the guards it may (`opt::shapes`' plan).
    pub fn step(&self, k: &Kfunc, a: &mut Known, inst: &Kassan, leave: bool) {
        match inst {
            Snapshot { .. } => {}
            Keep { .. } => a.now |= if leave { a.before } else { 0 },
            GuardShape { v, shape, class, .. } => a.now |= self.says((*v, *shape, *class)),
            Heap { .. } | Ivar { .. } if leave || matches!(inst, Heap { .. }) => {
                a.before = 0;
                if let Some(t) = Self::tested(k, inst) {
                    a.now |= self.says(t);
                }
            }
            // (no Ruby code runs in it, no object changes)
            Interp { inst, .. } if k.plain.get(*inst as usize).is_some_and(|p| *p) => a.before = 0,
            IterNew { .. } => a.before = 0,
            _ if inst.has_effect() => *a = Known { now: 0, before: a.now },
            _ => a.before = 0,
        }
        if let Some(d) = inst.def() {
            self.defined(a, d);
        }
    }

    /// By block, the facts at its start: those of every way in, the most that hold together
    /// (None: nothing reaches it).
    pub fn solve(&self, k: &Kfunc, cfg: &bassan::Cfg, leave: bool) -> Vec<Option<u64>> {
        let nb = k.f.blocks.len();
        let (mut ins, mut outs): (Vec<Option<u64>>, Vec<Option<u64>>) = (vec![None; nb], vec![None; nb]);
        let mut changed = true;
        while std::mem::take(&mut changed) {
            for &blk in &cfg.rpo {
                let bi = blk.index();
                let at = if bi == 0 { Some(0) } else { cfg.preds[bi].iter().filter_map(|p| outs[p.index()]).reduce(|a, b| a & b) };
                let Some(at) = at else { continue };
                let mut a = Known { now: at, before: 0 };
                let b = &k.f.blocks[bi];
                b.params.iter().for_each(|p| self.defined(&mut a, *p));
                ins[bi] = Some(a.now);
                b.insts.iter().for_each(|i| self.step(k, &mut a, i, leave));
                if let Term::Try { inst, .. } = &b.term {
                    self.step(k, &mut a, inst, leave);
                }
                if outs[bi] != Some(a.now) {
                    outs[bi] = Some(a.now);
                    changed = true;
                }
            }
        }
        ins
    }

    /// The ops that rely on a test which not every way to them has made, or after which the
    /// object may have changed.
    fn faults(k: &Kfunc, errs: &mut Vec<String>) {
        if !k.f.blocks.iter().any(|b| b.insts.iter().any(Self::relies)) {
            return;
        }
        let s = Shapes::new(k);
        let ins = s.solve(k, &bassan::Cfg::new(&k.f), false);
        for (bi, b) in k.f.blocks.iter().enumerate() {
            let Some(now) = ins[bi] else { continue };
            let mut a = Known { now, before: 0 };
            for (i, inst) in b.insts.iter().enumerate() {
                if Self::relies(inst) {
                    let bit = Shapes::tested(k, inst).map_or(0, |t| s.bit(t));
                    let has = if let GuardShape { .. } = inst { a.before } else { a.now };
                    if bit == 0 || has & bit == 0 {
                        errs.push(format!("{}: the shape was not tested before", At(bi, i)));
                    }
                }
                s.step(k, &mut a, inst, false);
            }
        }
    }
}

/// What makes a set of values the `Repr::Double`s of a function (docs/jit-opt.md 9): the
/// pass that chooses them (`opt::repr`) and the verifier ask the same questions.
pub struct Doubles {
    cfg: bassan::Cfg,
    lv: bassan::Liveness,
    /// By value: a `float_*` or conversion's result (1), a parameter that every edge into
    /// its block has an argument for (2), else 0.
    kind: Vec<u8>,
    /// By value: the constant is a flonum.
    flonum: Vec<bool>,
    /// By value: the blocks with a `guard_flonum` of it.
    guards: Vec<Vec<bassan::Block>>,
}

impl Doubles {
    pub fn new(k: &Kfunc) -> Doubles {
        let f = &k.f;
        let nv = f.num_values as usize;
        let cfg = bassan::Cfg::new(f);
        let lv = bassan::Liveness::new(f, &cfg);
        let (mut kind, mut flonum, mut guards) = (vec![0u8; nv], vec![false; nv], vec![Vec::new(); nv]);
        for (bi, b) in f.blocks.iter().enumerate() {
            if bi != 0 {
                b.params.iter().for_each(|p| kind[p.index()] = 2);
            }
            for inst in &b.insts {
                match *inst {
                    FloatArith { dst, .. } | IntToFloat { dst, .. } | NumToFloat { dst, .. } | FloatUn { dst, .. } => kind[dst.index()] = 1,
                    Const(d, bits) => flonum[d.index()] = Num::Flo.is(bits),
                    GuardFlonum { v, .. } => guards[v.index()].push(bassan::Block(bi as u32)),
                    _ => {}
                }
            }
        }
        for b in &f.blocks {
            for e in b.term.edges() {
                let params = &f.blocks[e.block.index()].params;
                // (the first parameter of a handler has no argument)
                let fixed = params.len().saturating_sub(e.args.len as usize);
                params[..fixed].iter().for_each(|p| kind[p.index()] = 0);
            }
        }
        Doubles { cfg, lv, kind, flonum, guards }
    }

    /// Is `v` the result of an op (not a parameter)?
    pub fn result(&self, v: usize) -> bool { self.kind[v] == 1 }

    /// The values that can be doubles at all.
    pub fn candidates(&self) -> Vec<bool> { self.kind.iter().map(|k| *k != 0).collect() }

    /// The values of `d` that cannot be doubles while the others are, each with the reason.
    /// A double is read by float ops, by snapshots and as the argument of an edge into a
    /// parameter that is one; an instruction of the interpreter (`Interp`, `Call`,
    /// `Attr`, `FloatOrInterp`, a `Try`'s, `return`) reads its word if nothing reads the value after
    /// it.  A parameter is a double if each of its arguments is a flonum constant, a value
    /// with a `guard_flonum` before the edge, or a double that nothing reads after the edge
    /// and that the edge passes once (a Float object is one value's at a time: no two are
    /// made of it; so a `float_same` of a double takes it over, or has a word).
    pub fn faults(&self, k: &Kfunc, d: &[bool]) -> Vec<(usize, &'static str)> {
        let f = &k.f;
        let mut bad: Vec<(usize, &'static str)> = Vec::new();
        for (v, on) in d.iter().enumerate() {
            if *on && self.kind[v] == 0 {
                bad.push((v, "neither a float_* result nor a parameter with an argument on every edge"));
            }
        }
        for (bi, b) in f.blocks.iter().enumerate() {
            let blk = bassan::Block(bi as u32);
            let out = &self.lv.live_out[bi];
            // Is `v` read after instruction `i` of the block?
            let later = |i: usize, v: Value| {
                let mut hit = out.contains(v.index());
                for inst in &b.insts[i + 1..] {
                    f.inst_uses(inst, &mut |u| hit |= u == v);
                }
                f.term_uses(&b.term, &mut |u| hit |= u == v);
                hit
            };
            for (i, inst) in b.insts.iter().enumerate() {
                match inst {
                    // (in several registers, of a callee's frame and its caller's: the exit
                    // makes one Float and copies it, `Vm::jit_exit_box`)
                    Snapshot { .. } => {}
                    // (`Float#to_f` gives its receiver: the two are one object)
                    FloatUn { op: Unary::Same, dst, a, .. } if d[dst.index()] && d[a.index()] && later(i, *a) => bad.push((dst.index(), "a float_same of a double that is read after it")),
                    FloatArith { .. } | FloatCmp { .. } | FloatUn { .. } | FloatToInt { .. } => {}
                    Interp { .. } | Call { .. } | Attr { .. } | FloatOrInterp { .. } => f.inst_uses(inst, &mut |v| {
                        if d[v.index()] && later(i, v) {
                            bad.push((v.index(), "its word is read before its last use"));
                        }
                    }),
                    _ => f.inst_uses(inst, &mut |v| {
                        if d[v.index()] {
                            bad.push((v.index(), "its word is read by an instruction that may leave"));
                        }
                    }),
                }
            }
            match &b.term {
                Term::Branch { cond, .. } | Term::BranchNil { cond, .. } if d[cond.index()] => bad.push((cond.index(), "a branch reads its word")),
                Term::Try { inst, .. } => f.inst_uses(inst, &mut |v| {
                    if d[v.index()] && out.contains(v.index()) {
                        bad.push((v.index(), "its word is read before its last use"));
                    }
                }),
                _ => {}
            }
            for e in b.term.edges() {
                let (ti, args) = (e.block.index(), e.args.get(&f.pool));
                let params = &f.blocks[ti].params;
                let fixed = params.len().saturating_sub(args.len());
                for (&p, &a) in params[fixed..].iter().zip(args) {
                    match (d[p.index()], d[a.index()]) {
                        (false, false) => {}
                        (false, true) => bad.push((a.index(), "the argument of an edge into a parameter with a word")),
                        (true, false) => {
                            if !self.flonum[a.index()] && !self.guards[a.index()].iter().any(|g| *g == blk || self.cfg.dominates(*g, blk)) {
                                bad.push((p.index(), "an argument is not known to be a Float"));
                            }
                        }
                        (true, true) => {
                            if self.lv.live_in[ti].contains(a.index()) || args.iter().filter(|x| **x == a).count() > 1 || matches!(&b.term, Term::Try { .. }) {
                                bad.push((p.index(), "an argument is read after the edge, or passed twice"));
                            }
                        }
                    }
                }
            }
        }
        bad
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bassan::BlockData;

    /// `b0(v0): insts; return v0` with the registers `reg` and one snapshot of v0 in r0.
    fn func(insts: Vec<Kassan>, pool: Vec<Value>, reg: Vec<u32>) -> Kfunc {
        let b = BlockData { params: vec![Value(0)], insts, term: Term::Return(Value(0)), lines: Vec::new() };
        let f = Func { name: "t".to_string(), blocks: vec![b], pool, num_values: reg.len() as u32, assigns: Vec::new(), clears: Vec::new() };
        let repr = vec![Repr::Word; reg.len()];
        Kfunc { f, snaps: vec![Snap { pc: 1, frames: Vec::new(), entries: vec![Entry { frame: 0, slot: 0, place: Place::Val(0) }] }], reg, repr, nregs: 2, frame: 2, window: 3, depth: 0, after: Vec::new(), outer: Vec::new(), clones: Vec::new(), calls: Vec::new(), attr_sites: Vec::new(), self_class: None, self_heap: false, attrs: Default::default(), builtins: Default::default(), leaves: Default::default(), deps: Vec::new(), yield_to: None, yields: Default::default(), sym_sends: Default::default(), plain: Vec::new() }
    }
    const VALS: ArgList = ArgList { start: 0, len: 1 };
    const NONE: ArgList = ArgList { start: 0, len: 0 };
    fn snap() -> Kassan { Snapshot { dst: Value(1), id: 0, vals: VALS } }
    fn errs(k: &Kfunc) -> String { verify(k).err().map(|e| e.join("; ")).unwrap_or_default() }

    #[test]
    fn a_guard_under_its_snapshot() {
        let k = func(vec![snap(), GuardFixnum { v: Value(0), state: Value(1) }, GuardNotRedefined { op: BinaryOp::Plus, class: Num::Fix, state: Value(1) }], vec![Value(0)], vec![0, NO_REG]);
        assert_eq!(errs(&k), "");
        assert!(k.to_string().contains("guard_fixnum v0 @v1") && k.to_string().contains("s0: pc 1 [r0 <- #0]"), "{k}");
    }

    #[test]
    fn float_ops() {
        // v0 + v0 on flonums under s0; then the op that does not leave, which has an effect
        let guards = vec![snap(), GuardNotRedefined { op: BinaryOp::Plus, class: Num::Flo, state: Value(1) }, GuardFlonum { v: Value(0), state: Value(1) }];
        let add = FloatArith { op: Arith::Add, dst: Value(2), a: Value(0), b: Value(0), state: Value(1) };
        let soft = FloatOrInterp { op: FloatOp::Cmp(Cmp::Lt), bop: BinaryOp::Lt, dst: Value(3), a: Value(0), b: Value(2), inst: 0, uses: VALS };
        let k = func([guards.clone(), vec![add.clone(), soft.clone()]].concat(), vec![Value(0)], vec![0, NO_REG, 1, 1]);
        assert_eq!(errs(&k), "");
        let s = k.to_string();
        assert!(s.contains("guard_not_redefined Float Plus @v1") && s.contains("guard_flonum v0 @v1") && s.contains("v2 = float_add v0, v0 @v1") && s.contains("v3 = float_lt v0, v2 or interp #0 [v0]"), "{s}");
        let soft = FloatOrInterp { op: FloatOp::Cmp(Cmp::Lt), bop: BinaryOp::Lt, dst: Value(3), a: Value(0), b: Value(0), inst: 0, uses: VALS };
        let k = func([guards.clone(), vec![soft, add]].concat(), vec![Value(0)], vec![0, NO_REG, 1, 1]);
        assert!(errs(&k).contains("v1 is not a snapshot of this block with no effect since"), "{}", errs(&k));
        let rem = FloatArith { op: Arith::Mod, dst: Value(2), a: Value(0), b: Value(0), state: Value(1) };
        let k = func([guards, vec![rem]].concat(), vec![Value(0)], vec![0, NO_REG, 1]);
        assert!(errs(&k).contains("no such Float op"), "{}", errs(&k));
    }

    #[test]
    fn known_sends() {
        // v0 is Math and the argument at once: the forms only
        let insts = |dep| vec![snap(), GuardMethod { dep, state: Value(1) }, GuardIs { v: Value(0), bits: 0x2c, state: Value(1) }, NumToFloat { dst: Value(2), v: Value(0), state: Value(1) }, FloatUn { op: Unary::Sqrt, dst: Value(3), a: Value(2), state: Value(1) }, FloatToInt { dst: Value(4), a: Value(3), state: Value(1) }];
        let mut k = func(insts(0), vec![Value(0)], vec![0, NO_REG, NO_REG, 1, 1]);
        k.deps = vec![(7, 0)];
        assert_eq!(errs(&k), "");
        let s = k.to_string();
        assert!(s.contains("guard_method d0 @v1") && s.contains("guard_is v0, 0x2c @v1") && s.contains("v2 = num_to_float v0 @v1") && s.contains("v3 = float_sqrt v2 @v1") && s.contains("v4 = float_to_int v3 @v1") && s.contains("d0: class 7, :"), "{s}");
        k.deps.clear();
        assert!(errs(&k).contains("no dependency d0"), "{}", errs(&k));
        // a conversion's result has no word
        let mut k = func([insts(0), vec![GuardFlonum { v: Value(2), state: Value(1) }]].concat(), vec![Value(0)], vec![0, NO_REG, NO_REG, 1, 1]);
        k.deps = vec![(7, 0)];
        assert!(errs(&k).contains("v2 is a conversion's result and its word is read"), "{}", errs(&k));
    }

    #[test]
    fn no_effect_between_a_snapshot_and_its_guard() {
        let interp = Interp { dst: None, inst: 0, uses: NONE };
        let k = func(vec![snap(), interp, GuardFixnum { v: Value(0), state: Value(1) }], vec![Value(0)], vec![0, NO_REG]);
        assert!(errs(&k).contains("v1 is not a snapshot of this block with no effect since"), "{}", errs(&k));
    }

    #[test]
    fn a_snapshot_is_not_a_value() {
        let k = func(vec![snap(), GuardFixnum { v: Value(1), state: Value(1) }], vec![Value(0)], vec![0, NO_REG]);
        assert!(errs(&k).contains("the snapshot v1 is read as a value"), "{}", errs(&k));
        let k = func(vec![GuardFixnum { v: Value(0), state: Value(0) }], vec![Value(0)], vec![0]);
        assert!(errs(&k).contains("v0 is not a snapshot"), "{}", errs(&k));
    }

    #[test]
    fn the_places_of_a_snapshot() {
        let mut k = func(vec![snap()], vec![Value(0)], vec![0, NO_REG]);
        k.snaps[0].entries.push(Entry { frame: 0, slot: 0, place: Place::Const(4) });
        assert!(errs(&k).contains("s0 names r0 twice"), "{}", errs(&k));
        k.snaps[0].entries = vec![Entry { frame: 0, slot: 2, place: Place::Val(1) }];
        let e = errs(&k);
        assert!(e.contains("names r2 of 2 registers") && e.contains("names value #1 of 1") && e.contains("a value without a place"), "{e}");
    }

    #[test]
    fn doubles() {
        // v2 = v0 * v0 under s0, which says nothing of it; then a snapshot that takes its double
        let guards = vec![snap(), GuardFlonum { v: Value(0), state: Value(1) }];
        let mul = FloatArith { op: Arith::Mul, dst: Value(2), a: Value(0), b: Value(0), state: Value(1) };
        let build = |place: Place, repr: Repr, more: Vec<Kassan>| {
            let s = Snapshot { dst: Value(3), id: 1, vals: ArgList { start: 1, len: 2 } };
            let mut k = func([guards.clone(), vec![mul.clone(), s, GuardFixnum { v: Value(0), state: Value(3) }], more].concat(), vec![Value(0), Value(0), Value(2)], vec![0, NO_REG, 1, NO_REG, 1]);
            k.snaps.push(Snap { pc: 2, frames: Vec::new(), entries: vec![Entry { frame: 0, slot: 0, place: Place::Val(0) }, Entry { frame: 0, slot: 1, place }] });
            k.repr[2] = repr;
            k
        };
        let cmp = FloatCmp { op: Cmp::Lt, dst: Value(4), a: Value(2), b: Value(0) };
        let k = build(Place::Double(1), Repr::Double, vec![cmp.clone()]);
        assert_eq!(errs(&k), "");
        assert!(k.to_string().contains("s1: pc 2 [r0 <- #0, r1 <- double #1]"), "{k}");
        // a value with a word may be taken as its double too
        assert_eq!(errs(&build(Place::Double(1), Repr::Word, vec![cmp.clone()])), "");
        let e = errs(&build(Place::Val(1), Repr::Double, vec![]));
        assert!(e.contains("s1 takes the word of #1, which has none"), "{e}");
        let e = errs(&build(Place::Double(0), Repr::Word, vec![]));
        assert!(e.contains("s1 takes the double of #0, which is none") && e.contains("a value without a place"), "{e}");
        // the interpreter reads its word: the last thing that reads it, or not
        let interp = Interp { dst: None, inst: 0, uses: ArgList { start: 2, len: 1 } };
        assert_eq!(errs(&build(Place::Double(1), Repr::Double, vec![interp.clone()])), "");
        let e = errs(&build(Place::Double(1), Repr::Double, vec![interp, cmp.clone()]));
        assert!(e.contains("v2 is a double and its word is read before its last use"), "{e}");
        let e = errs(&build(Place::Double(1), Repr::Double, vec![GuardFixnum { v: Value(2), state: Value(3) }]));
        assert!(e.contains("v2 is a double and its word is read by an instruction that may leave"), "{e}");
        let mut k = build(Place::Double(1), Repr::Word, vec![]);
        k.repr[0] = Repr::Double;
        let e = errs(&k);
        assert!(e.contains("v0 is a double and neither a float_* result nor a parameter") && e.contains("v0 is a double and its word is read by an instruction that may leave"), "{e}");
    }

    #[test]
    fn what_may_be_a_heap_reference_has_a_register() {
        // v0 is a parameter: read by the snapshot and the return, without a register
        let k = func(vec![snap()], vec![Value(0)], vec![NO_REG, NO_REG]);
        let e = errs(&k);
        assert!(e.contains("v0 has no register and the interpreter reads it") && e.contains("v0 may be a heap reference and has no register"), "{e}");
    }
}
