//! The interpreter.  It runs the linear code of code.rs.  A frame is `nregs` slots of the
//! register stack, the slot of an SSA value being its id, then the environment; a callee's
//! frame starts where the caller's ends.  The frames are also on the control frame stack
//! (`Vm::frames`, docs/frames.md): a call from Ruby to Ruby (a method, a block) pushes a frame
//! and `run` goes on in it, and its return pops it; Rust calling Ruby (a builtin) nests a `run`,
//! whose first frame is marked `ENTRY`.
//!
//! An exception is the `Err` of a `Result`.  `unwind` takes it through the frames: to the
//! handler (`Code::handlers`) of the op that raised, or of the call op in a caller, which gets
//! the exception in the handler's register; past an `ENTRY` frame it leaves `run`.
//!
//! A block given to a call is a `BlockRef` on `Vm::blocks` while the call runs (blocks do not
//! outlive the call yet: no Proc).  Its environment is in the frame that made it, which is below
//! on the register stack.  `break` and `return` out of a block are exceptions with a `Jump`:
//! the call the block was given to, or the method the block is in, turns it into its value.
//!
//! The registers, the frames, the blocks and the roots are those of the execution context
//! running (`Vm::ec`, a `Ctx`; "`Vm::frames`" and the like below are its fields).  A fiber has a
//! context of its own, which a switch puts in `Vm::ec` (fiber.rs, docs/frames.md 8).
//!
//! Garbage collection (heap/, docs/gc.md): an allocation (`Vm::alloc`) collects when a
//! collection is due, as in ASTro and ASTrust; every allocation and every call is a GC point.
//! The roots are the registers below `Vm::sp` (the frames, and a builtin's arguments), the
//! blocks, constants, globals, the instance variables of classes, `Vm::roots`, and the object
//! being allocated.  Rust code reads a heap value again from its register or root after a GC
//! point.

use crate::code::{ClassDef, Code, CodeRef, Global, KwCode, Op, SendSite, SiteBlock, code_ref};
use crate::compile::{CompileState, FuncInfo, Unit};
use crate::enc::{CR_ASCII, CR_UNKNOWN, CR_VALID, Enc, Str, Tag};
use crate::shape::{ShapeId, Shapes};
use crate::heap::{ArrayBuf, BindingData, ClassRefs, Config as HeapConfig, ExceptionData, External, Heap, Jump, JumpKind, Kind as HeapKind, MethodData, Pending, Place, ProcData, StrBuf};
use crate::insn::{BLOCK_GIVEN, Keywords, METHOD_ADDED, METHOD_UNDEFINED, BinaryOp, CheckMatchType, DefinedType, FuncId, NOT, Splat, Sym, intern};
use crate::value::{BUILTIN_CLASSES, BUILTIN_MODULES, ClassId, Kind, Value};
use std::collections::HashMap;

#[path = "sclass_gc.rs"]
mod sclass_gc;
#[path = "refine.rs"]
pub(crate) mod refine;
#[path = "autoload.rs"]
mod autoload;
// The JIT's runtime: it is the interpreter's code for one op, so it lives in this module.
#[path = "jit/rt.rs"]
mod jit_rt;
#[path = "jit/alloc.rs"]
mod jit_alloc;
#[path = "jit/consts.rs"]
mod jit_consts;
#[path = "jit/clone.rs"]
pub(crate) mod jit_clone;
#[path = "signals.rs"]
pub(crate) mod signals;
#[path = "thread.rs"]
pub(crate) mod thread;
#[path = "weak.rs"]
pub(crate) mod weak;
#[path = "lazydefs.rs"]
pub mod lazydefs;

/// Bumped whenever a lexical constant reference may find another value: a constant set or
/// removed or deprecated, a module included or prepended, a superclass set; and by a collection
/// after a cache was filled with a heap object (`Vm::const_cache_objects`: the caches hold
/// values the collector does not update).  Global, not per `Vm`: `ConstTable`
/// has no `Vm` (several `Vm`s in one process only invalidate each other's caches).
static CONST_SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// A class's name is of a constant (not `""`, nor that of one in a class without a name).
fn stays(name: &str) -> bool { !name.is_empty() && !name.starts_with("#<") }

fn const_changed() { CONST_SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }

/// A class's constants: a map, and the names in definition order (`Module#constants`).
#[derive(Debug, Default)]
pub struct ConstTable {
    map: crate::insn::FxMap<Sym, Value>,
    order: Vec<Sym>,
    /// `private_constant`: the names `A::B` may not name.
    private: Vec<Sym>,
    /// `deprecate_constant`: reading them warns (a redefinition or `remove_const` clears it).
    deprecated: Vec<Sym>,
}

impl ConstTable {
    pub fn get(&self, name: &Sym) -> Option<&Value> { self.map.get(name) }
    pub fn contains_key(&self, name: &Sym) -> bool { self.map.contains_key(name) }
    pub fn insert(&mut self, name: Sym, v: Value) -> Option<Value> {
        const_changed();
        let old = self.map.insert(name, v);
        if old.is_none() {
            self.order.push(name);
        }
        old
    }
    pub fn remove(&mut self, name: &Sym) -> Option<Value> {
        const_changed();
        let v = self.map.remove(name)?;
        self.forget(*name);
        Some(v)
    }
    pub(crate) fn forget(&mut self, name: Sym) {
        self.order.retain(|n| *n != name);
        self.deprecated.retain(|n| *n != name);
        self.private.retain(|n| *n != name);
    }
    /// The entry `name` of `autoload`, which is in `order` already, is loaded: its value, and the
    /// visibility it has from now on.
    fn settle(&mut self, name: Sym, v: Value, private: bool, deprecated: bool) {
        self.map.insert(name, v);
        self.set_private(name, private);
        self.deprecated.retain(|n| *n != name);
        if deprecated {
            self.deprecated.push(name);
        }
    }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Value> {
        const_changed();
        self.map.values_mut()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&Sym, &Value)> { self.map.iter() }
    pub fn is_private(&self, name: Sym) -> bool { self.private.contains(&name) }
    pub fn set_private(&mut self, name: Sym, private: bool) {
        const_changed();
        self.private.retain(|&n| n != name);
        if private {
            self.private.push(name);
        }
    }
    pub fn private_names(&self) -> &[Sym] { &self.private }
    pub fn is_deprecated(&self, name: Sym) -> bool { self.deprecated.contains(&name) }
    pub fn set_deprecated(&mut self, name: Sym) {
        const_changed();
        if !self.deprecated.contains(&name) {
            self.deprecated.push(name);
        }
    }
    /// The names in the order they were first defined.
    pub fn names(&self) -> &[Sym] { &self.order }
}

impl std::ops::Index<&Sym> for ConstTable {
    type Output = Value;
    fn index(&self, name: &Sym) -> &Value { &self.map[name] }
}

/// An exception in flight.
#[derive(Debug)]
pub struct RubyError {
    pub class: ClassId,
    pub msg: String,
    /// The exception object, once it has been a Ruby value.
    obj: Option<Value>,
    /// NameError#name and #receiver, set on the object when it is made (no GC point in between).
    extra: Option<(Sym, Value)>,
    /// `$!` where it was raised (nil if none), the `cause` of the object when it is made: by
    /// then `$!` may have been set back.
    cause: Value,
    pub(crate) jump: Option<Jump>,
    /// The frames it has been through, innermost first.
    backtrace: Vec<Place>,
}

impl RubyError {
    /// Forgets where it was raised: the next frames it leaves are its backtrace.
    pub(crate) fn clear_backtrace(&mut self) { self.backtrace.clear(); }
    /// The exception object, if it has been a Ruby value.
    pub(crate) fn exception_obj(&self) -> Option<Value> { self.obj }
    /// Uncaught, it ends the process by that signal and is not reported (CRuby's `signo` of an EPIPE of STDOUT).
    pub(crate) fn by_signal(mut self: Box<Self>, signo: i64) -> Box<Self> {
        self.extra = Some((intern("signo"), Value::fixnum(signo).expect("a small number")));
        self
    }
    pub(crate) fn ends_by(&self) -> Option<i32> { self.extra.filter(|x| x.1.is_fixnum() && x.0 == intern("signo")).map(|x| x.1.as_fixnum() as i32) }
}

pub(crate) const EPIPE: &str = "Errno::EPIPE";

pub type Result<T = Value> = std::result::Result<T, Box<RubyError>>;

pub fn err<T>(class: ClassId, msg: impl Into<String>) -> Result<T> { Err(Box::new(RubyError { class, msg: msg.into(), obj: None, extra: None, cause: Value::NIL, jump: None, backtrace: Vec::new() })) }

/// A NameError / NoMethodError with its `name` and `receiver`.
pub fn err_named<T>(class: ClassId, msg: impl Into<String>, name: Sym, recv: Value) -> Result<T> {
    Err(Box::new(RubyError { class, msg: msg.into(), obj: None, extra: Some((name, recv)), cause: Value::NIL, jump: None, backtrace: Vec::new() }))
}

/// What ends the fiber with this number (`Fiber#kill`); 0: the Thread.
pub(crate) fn kill_fiber(serial: usize) -> Box<RubyError> { jump::<()>(JumpKind::Kill, serial, Value::NIL).unwrap_err() }

fn jump<T>(kind: JumpKind, tag: usize, value: Value) -> Result<T> {
    let msg = match kind {
        JumpKind::Break => "break from proc-closure",
        JumpKind::Return => "unexpected return",
        JumpKind::Throw => "throw",
        JumpKind::Kill => "kill",
    };
    Err(Box::new(RubyError { class: ClassId::JUMP, msg: msg.into(), obj: None, extra: None, cause: Value::NIL, jump: Some(Jump { kind, tag, value }), backtrace: Vec::new() }))
}

/// The handle of a block on `Vm::blocks`.
pub type Blk = u32;
pub const NO_BLOCK: Blk = u32::MAX;
/// The block of the frame of a `|__mv|` block given several values (or none): its `yield(__mv)`
/// spreads them to the block of the frame's own block (`Vm::enter_block`, docs/enumerator.md).
pub const VALUES_BLOCK: Blk = u32::MAX - 2;
/// `push_passed_block`: the value passed is no Proc, so its `to_proc` is called.
const TO_PROC: Blk = u32::MAX - 1;

/// A block given to a call that is running (a block literal, or a Proc passed with `&`).
#[derive(Clone, Copy)]
struct BlockRef {
    func: FuncId,
    self_v: Value,
    /// The environment it was made in (nil if none).
    env: Value,
    /// The block of the method it was made in: what `yield` in the block calls.
    outer: Blk,
    /// The serial of that method's frame, which `return` in the block leaves.
    home: u64,
    /// That method (for `super` in the block), as `Frame::method`.
    method: (ClassId, Sym),
    cref: Cref,
    /// A lambda: arguments are checked, `return` and `break` leave the lambda.
    lambda: bool,
    /// `&:name`.
    sym: Option<crate::insn::SymKey>,
    /// The block literal whose call `break` in it ends: itself, or the one a Proc was made of
    /// while that call runs; `NO_BLOCK` for a Proc whose call has ended (LocalJumpError).
    brk: Blk,
    /// `ProcData::place`; `ASK_HOME` in a block literal, whose method runs.
    place: u32,
    /// The class of the self of the method it was made in, once the block was given another self
    /// (`yield_under`); else `NO_CLASS`.
    self_class: ClassId,
}

/// `BlockRef::place`: that of the frame `home`.
pub(crate) const ASK_HOME: u32 = u32::MAX;

/// Where a module is in the ancestors of a class: the class whose lists have it, and whether it is
/// prepended there (a class is there once).  `Holder(0)`: a class's own place, or not known, the first.
/// It stays the same whatever is mixed in before it or after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Holder(pub(crate) u32);

impl Holder {
    pub(crate) const NONE: Holder = Holder(0);
    fn new(c: ClassId, prepend: bool) -> Self {
        // (as many bits as `Frame::flags` has for it)
        let h = (c.0 << 1 | prepend as u32) + 1;
        if c.0 < 1 << 22 { Holder(h) } else { Holder::NONE }
    }
    /// Its bits in `Frame::flags`.
    fn flags(self) -> u32 { self.0 << HOLDER_SHIFT }
}

/// The bit of a place (`ProcData::place`) that is a `Holder`; else it is a time of `Vm::mixin_time`:
/// the first of those there already then.
const HELD: u32 = 1 << 30;

/// The class of a place that is a `Holder`.
fn holder_of(place: u32) -> ClassId { if place != ASK_HOME && place & HELD != 0 && place != HELD { ClassId((place & !HELD) - 1 >> 1) } else { NO_CLASS } }

// (machine code indexes `Ctx::blocks`)
const _: () = assert!(size_of::<BlockRef>() == 64);

impl BlockRef {
    fn of_proc(p: &ProcData) -> Self {
        BlockRef { func: p.func, self_v: p.self_v, env: p.env, outer: NO_BLOCK, home: p.home, method: p.method.unwrap_or((NO_CLASS, Sym(0))), cref: p.cref, lambda: p.lambda, sym: p.sym, brk: p.brk, place: p.place, self_class: p.self_class }
    }
}

/// A frame of the control frame stack (`Vm::frames`, docs/frames.md): a function running or
/// waiting for the one it called.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    func: FuncId,
    /// The register of `self`; the arguments follow it.
    base: u32,
    /// While it waits for a call: the pc of the op after the call.
    pc: u32,
    /// The register (of `regs`) that gets its value when it returns to a caller in the same `run`.
    dst: u32,
    /// The block of the method (for `yield`).
    blk: Blk,
    /// In a block: its own handle (`break` leaves the call it was given to).
    own: Blk,
    /// The lexical scope (for constants).
    cref: Cref,
    /// `ENTRY`, `IS_HOME`, `PUSHED`, `BUILTIN`, `BMETHOD`, `NATIVE`.
    flags: u32,
    /// The method running (its owner and name, for `super`); the owner is `NO_CLASS` in a class
    /// body or the top level.  Not an `Option`, so that a frame is 48 bytes.
    method: (ClassId, Sym),
    /// The serial of the frame that `return` leaves: the method's, or a lambda's own.
    home: u64,
}

impl Frame {
    fn method(&self) -> Option<(ClassId, Sym)> { (self.method.0 != NO_CLASS).then_some(self.method) }

    /// Machine code's call of `jit_op` in this frame: the pc is set (as `send_op` sets it);
    /// its function and base.
    /// Sets the pc of a record that machine code may have written, if it is made (the result).
    #[inline(always)]
    pub(crate) fn jit_pc(&mut self, pc: u32) -> bool {
        if self.flags == COMPACT {
            return false;
        }
        self.pc = pc;
        true
    }

    #[inline(always)]
    pub(crate) fn jit_at(&mut self, pc: u32) -> (FuncId, usize) {
        self.pc = pc;
        (self.func, self.base as usize)
    }
}

/// The frame was entered from Rust: when it returns, `run` returns.
const ENTRY: u32 = 1;
/// The frame is a method's or a lambda's: `return` in its blocks leaves it.
const IS_HOME: u32 = 2;
/// Its caller pushed its block (`blk`) on `Vm::blocks`: returning drops it, and `break` in the
/// block leaves this frame.
const PUSHED: u32 = 4;
/// A builtin's frame (`method` is the builtin, `func` is `NO_FUNC`), for backtraces and for
/// what it asks about its caller.
const BUILTIN: u32 = 8;
/// The frame of a method `define_method` made of a block (`Method::Proc`): its `method` is the
/// method's, for `super`; its backtrace label is that of the block (`Vm::blocks[own]`).
const BMETHOD: u32 = 16;
/// The frame's machine code was entered by a native call from machine code (docs/jit.md 3.3):
/// no `run` waits to go on with it, so whoever leaves the machine code for it (a side exit, an
/// exception) finishes it in a nested `run` (`Vm::jit_leave`).  With `ENTRY`.
const NATIVE: u32 = 32;
/// Not a set of flags: the record is what machine code wrote for a native call, the call
/// site's descriptor in `cref` and nothing else (docs/jit.md 5.7).  `Vm::jit_fill` makes the
/// record before anything but machine code looks at it.
const COMPACT: u32 = u32::MAX;
/// `Frame::home` of a builtin's frame that a backtrace does not show.
const HIDDEN: u64 = u64::MAX;
/// The bits above: the `Holder` of the place in the ancestors that a method frame runs as, once a
/// `super` or `mix_in` knows it (`Vm::super_place`; 0: the first of its owner).
const HOLDER_SHIFT: u32 = 8;
// A flag at or above the shift would collide with the skip count.
const _: () = assert!((ENTRY | IS_HOME | PUSHED | BUILTIN | BMETHOD | NATIVE) < 1 << HOLDER_SHIFT);
/// The globals `set_global_checked` and `check_special_global` treat by name (and `$!`).
const SPECIAL_GLOBALS: &[&str] = &[
    "$stdout", "$stderr", "$_",
    "$&", "$`", "$'", "$+", "$1", "$2", "$3", "$4", "$5", "$6", "$7", "$8", "$9", "$@", "$$", "$?", "$FILENAME", "$LOAD_PATH", "$:", "$-I", "$LOADED_FEATURES", "$\"", "$/", "$-0", "$,",
    "$\\", "$;", "$-F", "$0", "$PROGRAM_NAME", "$~", "$*", "$-a", "$-l", "$-p", "$<", "$-W", "$-i", "$VERBOSE", "$.",
];
const NO_FUNC: FuncId = FuncId(u32::MAX);
/// In the tag of a `break` from `Op::Break`: `unwind` has not found where it goes yet
/// (`Vm::resolve_break`).
const UNRESOLVED_BREAK: usize = 1 << 63;
/// `Vm::visibility_scope` of an `eval` scope: this bit and the scope (no frame serial has it).
const EVAL_SCOPE: u64 = 1 << 63;

/// A scope of a String `module_eval` / `instance_eval` (`Vm::string_scopes`).
#[derive(Clone, Copy)]
struct StringScope {
    /// What `Module.nesting` shows (`instance_eval`: the receiver's class, not its singleton class).
    nest: ClassId,
    /// `def` raises TypeError (the receiver can have no singleton class).
    no_def: bool,
}

/// A builtin's receiver and arguments: in registers `at` and `at + 1 ..`.  They are roots, so a
/// builtin reads them with `Vm::recv` / `Vm::arg` (again after anything that may collect).
#[derive(Clone, Copy)]
pub struct Args {
    pub at: usize,
    pub argc: usize,
    pub blk: Blk,
    /// The last argument is the Hash of keyword arguments of the call (`f(a, k: 1)`).
    pub kw: bool,
    /// That Hash was made for this call: a method may keep it as its `**opts`.
    pub own: bool,
}

impl Args {
    /// The first register free for the frames of what the builtin calls.
    pub fn top(&self) -> usize { self.at + 1 + self.argc }
}

pub type Builtin = fn(&mut Vm, Args) -> Result;

#[derive(Clone, Copy)]
pub enum Method {
    /// (function, the class or module it is defined in, its name, the lexical scope of the
    /// definition)
    Func(FuncId, ClassId, Sym, Cref),
    /// (function, arity (-1 takes any number), the class or module it is defined in, its name)
    Builtin(Builtin, i32, ClassId, Sym),
    /// `define_method(:name) { }` (CRuby's bmethod): (the Proc's index in `Vm::bmethods`, the
    /// class or module it is defined in, its name).  It runs as a lambda with the receiver as self.
    Proc(u32, ClassId, Sym),
    /// `attr_reader`: (the instance variable)
    AttrReader(Sym),
    /// `attr_writer`: (the instance variable)
    AttrWriter(Sym),
    /// `undef`: the lookup stops here, as if there were no method.
    Undef,
    /// `private :m` (and the others) in a class that inherits `m`: only the visibility is this
    /// entry's, the method is found further on (CRuby's ZSUPER method entry).
    ZSuper,
    /// What a call that found no method calls: `method_missing` (the name called, why).  Only
    /// `send_miss` and `find_super` give it.
    Missing(Sym, Missing),
    /// A method of a core file that is not loaded yet (the index in `lazydefs::DEFS`): only a
    /// lookup gives it (`Vm::entry_at`), no table and no inline cache has it.
    Lazy(u16),
}

/// The visibility of a method.  Not in `Method` (nor in the inline caches): a call site caches
/// only what it may call (`Vm::send_miss`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Visibility {
    Public,
    Private,
    Protected,
}

/// Why a call found no method it may call, so that it calls `method_missing` (CRuby's
/// `enum method_missing_reason`); the default `method_missing` words its error by it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Missing {
    #[default]
    NoEntry,
    /// A bare name (`foo`): a NameError.
    Vcall,
    Private,
    Protected,
    Super,
}

/// What `def` without a receiver gives a method: `private` and the others without arguments set
/// it for the rest of the class body (or the top level).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum DefaultVisibility {
    Of(Visibility),
    /// `module_function`: private, and a public copy in the singleton class.
    ModuleFunction,
}

/// The cache of a `set_instance_variable` that adds the slot (docs/ivar.md): for an object of
/// `shape`, the shape after the set (`next == shape`: a set of a slot it has, which the op caches
/// itself).
#[derive(Clone, Copy)]
struct IvarCache {
    shape: ShapeId,
    next: ShapeId,
    /// The slot of the name in `next`.
    index: u32,
}

/// An entry of `Vm::send_cache`.
#[derive(Clone, Copy)]
struct SendCache {
    serial: u64,
    class: ClassId,
    name: Sym,
    method: Option<Method>,
    vis: Visibility,
}
/// An inline cache's slot of an instance variable no object of the shape has (`Vm::ivar_slot`).
const NO_SLOT: u32 = u32::MAX;
/// The bit of a cached slot that is not a plain object's in-line one.
const SLOW_SLOT: u32 = 1 << 31;

/// `Cache::nargs` of a method whose arguments are laid out by a list (`Vm::bind_site`, `args` is its number; `fast` is 0).
const BOUND: u16 = u16::MAX;
/// In such a list: the parameter is not given.
const NOT_GIVEN: u32 = u32::MAX;

/// The entries of `Vm::send_cache` (a power of two).
const SEND_CACHE: usize = 256;

/// An entry of `Vm::super_cache`: what `super` in the method `method` (its owner and name) finds for a self of `class`.
#[derive(Clone, Copy)]
struct SuperCache {
    serial: u64,
    class: ClassId,
    method: (ClassId, Sym),
    found: Method,
    holder: Holder,
}

/// The entries of `Vm::super_cache` (a power of two).
const SUPER_CACHE: usize = 256;

/// The inline cache of a `get_constant`: its value in `cref` while `CONST_SERIAL` is `serial`.
#[derive(Clone, Copy)]
struct ConstCache {
    serial: u64,
    cref: Cref,
    value: Value,
}

#[derive(Clone, Copy)]
struct Cache {
    /// `Vm::serial` when it was filled; 0 is empty.
    serial: u64,
    class: ClassId,
    method: Method,
    /// Not 0: `send_op` pushes the frame itself (a `Code::simple` method, called with as many
    /// plain arguments), and this is the callee's frame size (registers and environment).
    fast: u16,
    /// The site's arguments in the pool (`SendSite::args`), so that the fast call does not
    /// read the site (`Cache` 40 -> 48 bytes; a call -10 instructions).  For `Method::AttrReader`:
    /// `args` is a shape and `nargs` the slot of the instance variable in it (u16::MAX: not
    /// set, nil), which `send_op` reads itself; `NO_SHAPE` until `send_slow` fills them.
    nargs: u16,
    args: u32,
}

const _: () = assert!(size_of::<Cache>() == 48);
/// `Cache::fast` of a call of the builtin `send` / `__send__` without a block or keywords.
const SEND_SYMBOL: u16 = 2;

pub struct Class {
    pub name: String,
    /// For a module: `None`.
    pub superclass: Option<ClassId>,
    /// The singleton class (every class and module has one; singleton classes have none).
    pub meta: Option<ClassId>,
    pub is_module: bool,
    pub is_singleton: bool,
    /// Included modules, the last included first in the method lookup.
    pub includes: Vec<ClassId>,
    /// Prepended modules, before the class itself in the method lookup, the last prepended first.
    pub prepends: Vec<ClassId>,
    /// For a singleton class: the class or module it belongs to.
    pub attached: Option<ClassId>,
    /// The instance variables of the class object itself.
    pub ivars: Vec<(Sym, Value)>,
    pub constants: ConstTable,
    /// Its class variables.
    pub cvars: Vec<(Sym, Value)>,
    /// `freeze`d: no methods, constants, ivars or class variables may be set.
    pub frozen: bool,
    /// The most slots (instance variables) an instance was seen with: what a new instance
    /// should have room for (docs/heap2.md 4.1; `Vm::note_slots`).  Recorded only, so far.
    pub slots_hint: u32,
    /// `builtins::alloc_kind` of it once computed (`Some(None)`: no instances); `None` until then
    /// and after an `@__alloc_like` is set or removed (`Vm::reset_alloc`).  A superclass is set
    /// only before the class can have instances.
    pub alloc: Option<Option<HeapKind>>,
}

impl Class {
    /// What a released singleton class leaves in its slot (docs/gc.md "Singleton classes"),
    /// waiting on `Vm::free_classes` for the next one.
    fn released() -> Self {
        Class { name: String::new(), superclass: None, meta: None, is_module: false, is_singleton: true, includes: Vec::new(), prepends: Vec::new(), attached: None, ivars: Vec::new(), constants: ConstTable::default(), cvars: Vec::new(), frozen: false, slots_hint: 0, alloc: None }
    }

    /// Released: a singleton class with no superclass (a singleton class's is set when it is
    /// made) attached to nothing.
    pub fn is_free(&self) -> bool { self.is_singleton && self.superclass.is_none() && self.attached.is_none() }
}

/// A lexical scope: an index into `Vm::crefs`; 0 is the top level (Object).
pub type Cref = u32;

/// The classes whose basic operators `Vm::redefined` follows, by bit (YARV's
/// `*_REDEFINED_OP_FLAG`; String, Hash and Symbol for the `opt_*` ops to come).
const BOP_CLASSES: [ClassId; 9] = [ClassId::INTEGER, ClassId::FLOAT, ClassId::STRING, ClassId::ARRAY, ClassId::HASH, ClassId::SYMBOL, ClassId::NIL_CLASS, ClassId::TRUE_CLASS, ClassId::FALSE_CLASS];
const INTEGER_FLAG: u16 = 1;
const FLOAT_FLAG: u16 = 1 << 1;
/// Not a class's bit: set on the operators of `FLONUM_OPS` while the JIT learns (`jit_learn`),
/// so that `run` leaves two flonums to `opt_float`, which records the profile (`run` tests one
/// mask either way).
const FLOAT_PROFILE_FLAG: u16 = 1 << 15;
/// The operators with a Float case (`flo_op`).
const FLONUM_OPS: [BinaryOp; 8] = [BinaryOp::Plus, BinaryOp::Minus, BinaryOp::Mult, BinaryOp::Div, BinaryOp::Lt, BinaryOp::Le, BinaryOp::Gt, BinaryOp::Ge];
const STRING_FLAG: u16 = 1 << 2;

/// The bits that `run` tests, of an entry of `Vm::redefined`, in a byte (`interrupt::OPS`): Integer's, and
/// Float's, which is on too while the JIT learns.  A byte: `test byte [mem], imm` is one instruction.
pub(crate) const fn ops_word(redefined: u16) -> u8 { (redefined & (INTEGER_FLAG | FLOAT_FLAG)) as u8 | if redefined & FLOAT_PROFILE_FLAG != 0 { FLOAT_FLAG as u8 } else { 0 } }

/// The classes `cmp_builtin` asks about.
pub(crate) const INT_CMP: u16 = INTEGER_FLAG;
pub(crate) const STR_CMP: u16 = STRING_FLAG;
const ARRAY_FLAG: u16 = 1 << 3;
const HASH_FLAG: u16 = 1 << 4;
const SYMBOL_FLAG: u16 = 1 << 5;
const NIL_FLAG: u16 = 1 << 6;
const TRUE_FLAG: u16 = 1 << 7;
const FALSE_FLAG: u16 = 1 << 8;
/// The operators of `Vm::redefined`, by the number of their name (insn.rs): those of `BinaryOp`
/// (by `as usize`), then `!`, `[]=`, `size`, `length`, `to_s` and `<=>`.
const BOP_NOT: usize = BinaryOp::ALL.len();
const BOP_ASET: usize = BOP_NOT + 1;
const BOP_SIZE: usize = BOP_ASET + 1;
const BOP_LENGTH: usize = BOP_SIZE + 1;
const BOP_TO_S: usize = BOP_LENGTH + 1;
pub(crate) const BOP_CMP: usize = BOP_TO_S + 1;
pub(crate) const NBOPS: usize = BOP_CMP + 1;

/// The Float case of a binary `opt_*` op, as the builtin does it (`run`, `opt_float`,
/// `jit_step`).  None: the result has no flonum, or the op has no such case.
#[inline(always)]
fn flo_op(op: BinaryOp, x: f64, y: f64) -> Option<Value> {
    match op {
        BinaryOp::Plus => Value::flonum(x + y),
        BinaryOp::Minus => Value::flonum(x - y),
        BinaryOp::Mult => Value::flonum(x * y),
        BinaryOp::Div => Value::flonum(x / y),
        BinaryOp::Lt => Some(Value::bool(x < y)),
        BinaryOp::Le => Some(Value::bool(x <= y)),
        BinaryOp::Gt => Some(Value::bool(x > y)),
        BinaryOp::Ge => Some(Value::bool(x >= y)),
        _ => None,
    }
}

/// The class of the word `bits` if it is nil, true, false or a Symbol and `===` is not
/// redefined for it (`redefined`: the bits of `===`).
pub(crate) fn word_class(bits: u64, redefined: u16) -> Option<ClassId> {
    let c = match Value::from_raw(bits).kind() {
        Kind::Nil => ClassId::NIL_CLASS,
        Kind::True => ClassId::TRUE_CLASS,
        Kind::False => ClassId::FALSE_CLASS,
        Kind::Symbol(_) => ClassId::SYMBOL,
        _ => return None,
    };
    (redefined & bop_flag(c) == 0).then_some(c)
}

/// The bit of `c` in `Vm::redefined` (0 for a class it does not follow).
fn bop_flag(c: ClassId) -> u16 { BOP_CLASSES.iter().position(|&k| k == c).map_or(0, |i| 1 << i) }

/// The builtin hooks (`Class#inherited`, `Module#included`, ...): they do nothing, and `Vm::hook`
/// does not call them.
pub(crate) fn nop_hook(_: &mut Vm, _: Args) -> Result { Ok(Value::NIL) }
pub(crate) const INHERITED: &str = "inherited";

/// The most frames on the control frame stack (builtins' too): more is a SystemStackError.
const MAX_FRAMES: usize = 10_000;
/// `send_op` nil-fills a frame up to this size with fixed stores.
pub(crate) const SMALL_FRAME: usize = 16;
/// The registers of a context (docs/frames.md 6): a frame or a builtin's arguments that would
/// end past this many is a SystemStackError (`Vm::reserve`).  Not by the frames (`MAX_FRAMES`
/// of 1,677 registers fit) but by the arguments of one call: `f(*a)` puts the elements of `a` in
/// registers (3,000,000 in rubyharness's cruby_test_ruby_fixes_1017).  128 MiB of address space.
const REG_LIMIT: usize = 16 << 20;
/// The same of a fiber's context: 16 MiB, as its native stack.
const FIBER_REG_LIMIT: usize = REG_LIMIT / 8;
/// The capacity past the limit: a frame of at most `SMALL_FRAME` registers needs no check of
/// its own (JIT code pushes it without one, docs/jit.md 3.2), and there are at most
/// `MAX_FRAMES` of them above the last frame that was checked.
const REG_MARGIN: usize = MAX_FRAMES * SMALL_FRAME;

/// `Ctx::native_limit`: the native stack is not checked.
const NO_NATIVE_LIMIT: usize = usize::MAX;

/// Where the CPU's stack is now (the address of a local).
#[inline(always)]
pub(crate) fn native_sp() -> usize {
    let probe = 0u8;
    std::hint::black_box(&probe) as *const u8 as usize
}

/// The global variables that CRuby defines (`defined?` says so before they are assigned).
const PREDEFINED_GLOBALS: [&str; 31] = [
    "$stdout", "$stderr", "$stdin", "$0", "$PROGRAM_NAME", "$~", "$!", "$@", "$_", "$;", "$,", "$/", "$\\", "$<", "$>", "$.", "$*", "$$", "$?", "$:",
    "$\"", "$LOAD_PATH", "$LOADED_FEATURES", "$DEBUG", "$VERBOSE", "$FILENAME", "$-0", "$-F", "$-v", "$-w", "$-W",
];

/// The owner of a function that is not a method (a class body).
pub(crate) const NO_CLASS: ClassId = ClassId(u32::MAX);

/// An exception that nothing rescued: its class, message and backtrace ("file:line:in 'label'").
#[derive(Default)]
pub struct Uncaught {
    pub class: String,
    pub msg: String,
    pub backtrace: Vec<String>,
    /// Its cause, the cause's cause, ...
    pub causes: Vec<Uncaught>,
    /// The status of an uncaught SystemExit, or what an `at_exit` block made of it (None: 1).
    pub exit_status: Option<i32>,
    /// The signal of an uncaught SignalException: the process ends by it.
    pub signal: Option<i32>,
    /// It is printed.
    pub reported: bool,
}

impl Uncaught {
    /// It and its causes, as CRuby prints them; `file`: for one without a backtrace.
    pub fn text(&self, file: &str) -> String { std::iter::once(self.one(file)).chain(self.causes.iter().map(|c| "\n".to_string() + &c.one(file))).collect() }

    /// As CRuby prints it: the innermost frame with the message, then the callers, the middle of a
    /// SystemStackError's long backtrace left out.
    fn one(&self, file: &str) -> String {
        let e = self;
        let first = e.backtrace.first().map_or(file, |s| s.as_str());
        let mut out = if e.msg.is_empty() {
            format!("{first}: {}", if e.class == "RuntimeError" { "unhandled exception" } else { &e.class })
        } else {
            // CRuby puts "(Class)" after the first line of a multi-line message.
            let (line1, more) = e.msg.split_once('\n').unwrap_or((&e.msg, ""));
            let more = more.strip_suffix('\n').unwrap_or(more);
            if more.is_empty() { format!("{first}: {line1} ({})", e.class) } else { format!("{first}: {line1} ({})\n{more}", e.class) }
        };
        let rest = e.backtrace.get(1..).unwrap_or(&[]);
        let (head, tail) = if rest.len() > 12 && e.class == "SystemStackError" { (&rest[..8], &rest[rest.len() - 4..]) } else { (rest, &rest[..0]) };
        for b in head {
            out += &format!("\n\tfrom {b}");
        }
        if !tail.is_empty() {
            out += &format!("\n\t ... {} levels...", rest.len() - 12);
            for b in tail {
                out += &format!("\n\tfrom {b}");
            }
        }
        out
    }
}

/// An execution context (CRuby's `rb_execution_context_t`): what a fiber has of its own, besides
/// its native stack (docs/frames.md 8.1).  `Vm::ec` is the one running.
#[derive(Default)]
pub(crate) struct Ctx {
    /// The registers.  Allocated once with their whole capacity (`with_stacks`) and never
    /// moved: JIT code holds addresses into them across calls (docs/jit.md 3.2).  The length
    /// grows within the capacity (`Vm::grow`); capacity not yet used is not resident.
    pub(crate) regs: Vec<Value>,
    /// The registers below this are roots: the frame running, and the arguments of a builtin.
    sp: usize,
    blocks: Vec<BlockRef>,
    /// The control frame stack, innermost last.  As `regs`: `MAX_FRAMES + 1` records allocated
    /// once, never moved.
    frames: Vec<Frame>,
    /// `Vm::reserve` raises SystemStackError past this many registers (0 in a context that
    /// never runs: `Ctx::default`).
    reg_limit: usize,
    /// Where `regs` and `frames` are, for ever (mirrors: a `Vec`'s layout is not fixed).  What
    /// JIT code will load its `rbx` and `r13` from; until then, what debug builds check.
    regs_base: *const Value,
    frames_base: *const Frame,
    /// Where `blocks` is now (`push_block` keeps it): machine code reads a frame's block there
    /// for `yield` (docs/jit.md 5.10).
    blocks_base: *const BlockRef,
    /// While another context runs: its `interrupt::Words::jit_limit`.  Machine code calls natively from a
    /// frame whose record is below that address: the callee's record is within `MAX_FRAMES`, and its registers
    /// (at most `SMALL_FRAME`) are below `regs.len()` (`Vm::enter_jit_calls` sets it, docs/jit.md 3.3).
    pub(crate) jit_limit: usize,
    /// While another context runs: a signal's handler was running in this one (`interrupt::hold`).
    held: bool,
    /// Values a builtin keeps across a call that may collect (push, read with `root`, pop).
    pub(crate) roots: Vec<Value>,
    /// The top of the native stack it runs on (where `run_main` started), and how far below it
    /// a nested `run` may start (0: no limit).
    native_base: usize,
    native_limit: usize,
    /// Why the last call that called `method_missing` did (CRuby keeps it in the execution
    /// context too): what the default one, reached by `super`, raises.
    pub(crate) missing_reason: Missing,
    /// `$!`: the exception of the innermost `rescue` clause running, or nil (not in
    /// `Vm::globals`; CRuby keeps it in the execution context too).
    errinfo: Value,
    /// The `catch`es running, innermost last: (the tag, a number of its own).  Per fiber: a
    /// `throw` does not reach another fiber's.
    catches: Vec<(Value, usize)>,
    /// In a fiber: the home of its block, and the key of `Vm::matches` it has instead.
    pub(crate) root_home: u64,
    pub(crate) root_match: u64,
    /// `GARUBY_CHECK_LOCALS` (locals.rs): by frame.
    pub(crate) shadows: Vec<crate::locals::Shadow>,
    /// The objects that `inspect`, `==`, `hash`, ... are walking (builtins.rs `rec_enter`), in
    /// the order of the Rust frames that do: those are on this context's native stack.
    pub(crate) walking: std::cell::RefCell<Vec<(crate::builtins::Rec, u64, u64)>>,
    /// A `hash` walk met a recursion (for its outermost call).
    pub(crate) hash_recursed: std::cell::Cell<bool>,
    /// The calls of C extensions running (docs/cext.md).
    pub(crate) cext: crate::cext::CtxExt,
    /// `missing_error_named` is calling a `name` / `inspect` (one that fails the same way would recurse).
    naming: bool,
}

impl Ctx {
    /// Where the registers and the frames are.
    #[cfg(any(debug_assertions, feature = "gc_check"))]
    pub(crate) fn stacks(&self) -> (*const Value, *const Frame) { (self.regs_base, self.frames_base) }

    /// The only way a block gets on `blocks`: the buffer may move.
    #[inline(always)]
    fn push_block(&mut self, b: BlockRef) {
        self.blocks.push(b);
        self.blocks_base = self.blocks.as_ptr();
    }

    /// The context of a fiber whose native stack ends at `base`: a nested `run` may start down
    /// to `limit` bytes below it.  Signals wait in it if they do where it is made (as CRuby's `interrupt_mask`).
    pub(crate) fn on_stack(base: usize, limit: usize) -> Self { Ctx { native_base: base, native_limit: limit, held: crate::interrupt::held(), ..Ctx::with_stacks(FIBER_REG_LIMIT) } }

    /// The context of the main thread's native stack.
    fn main() -> Self { Ctx::with_stacks(REG_LIMIT) }

    /// A context with its stacks: `reg_limit + REG_MARGIN` registers and `MAX_FRAMES + 1` frame
    /// records of capacity (nothing is written: the pages are not resident until used).
    fn with_stacks(reg_limit: usize) -> Self {
        let (regs, frames) = (Vec::with_capacity(reg_limit + REG_MARGIN), Vec::with_capacity(MAX_FRAMES + 1));
        Ctx { regs_base: regs.as_ptr(), frames_base: frames.as_ptr(), reg_limit, regs, frames, native_limit: NO_NATIVE_LIMIT, ..Ctx::default() }
    }

    /// Forwards the roots of a context that does not run (not its native stack: docs/gc.md).
    pub(crate) fn forward_roots(&mut self, c: &mut crate::heap::Collector) {
        for v in self.regs[..self.sp].iter_mut().chain(self.roots.iter_mut()) {
            c.forward(v);
        }
        c.forward(&mut self.errinfo);
        self.catches.iter_mut().for_each(|t| c.forward(&mut t.0));
        for b in &mut self.blocks {
            c.forward(&mut b.self_v);
            c.forward(&mut b.env);
        }
    }
}

pub struct Vm<'p> {
    /// Of each function compiled at its first call: the function of a later unit that has its body.
    pub(crate) homes: crate::insn::FxMap<u32, FuncId>,
    /// The units added (`add_unit`): the prelude, the script, the files `require` read, and what was deferred of them.
    units: Vec<&'p Unit>,
    /// The tables of all units, which the ops index (docs/require.md 1.3).
    pub(crate) codes: Vec<CodeRef<'p>>,
    pub(crate) infos: Vec<FuncInfo>,
    pub(crate) sites: Vec<SendSite>,
    pub(crate) class_defs: Vec<ClassDef>,
    strings: Vec<(&'p [u8], Tag)>,
    /// None: not asked for yet (`default_external`), or nil.
    pub(crate) default_external: Option<Enc>,
    pub(crate) default_internal: Option<Enc>,
    pub(crate) sigs: HashMap<u32, (String, u32)>,
    /// `ruby2_keywords` (docs/ruby2_keywords.md): the functions marked, and whether there may be a Hash that is.
    r2k_funcs: std::collections::HashSet<u32>,
    marked_hashes: bool,
    /// Where `attr_reader` / `attr_writer` / `attr_accessor` defined a method: (file, line), for `source_location`.
    pub(crate) attr_locs: HashMap<(ClassId, Sym), (u32, u32)>,
    /// The source files, by `Code::file`.
    pub(crate) files: Vec<String>,
    /// What the compilation of the next unit goes on from (require.rs).
    pub(crate) compile: CompileState,
    /// The JIT: its switches and counts (jit/mod.rs).  `opts.on` is `compile.jit`.
    pub jit: crate::jit::Jit,
    /// The exception (or `break` / `return`) on its way out of machine code that returned
    /// `EXC` (docs/jit.md 3.4).
    pub(crate) jit_err: Option<Box<RubyError>>,
    /// The features being loaded (their paths), innermost last, and the fiber that loads each: its `require` of one is
    /// circular, that of another Thread waits.
    pub(crate) loading: Vec<(String, usize)>,
    /// The context running.
    pub(crate) ec: Ctx,
    /// The fibers: the contexts that do not run (fiber.rs).
    pub(crate) fibers: crate::fiber::Fibers<'p>,
    /// The Threads (thread.rs); until the program makes one, the main one.
    pub(crate) threads: thread::Threads,
    /// Finalizers and weak maps, once there is one.
    weak: Option<Box<weak::Weak>>,
    pub(crate) heap: Heap,
    pub(crate) classes: Vec<Class>,
    /// The lexical scopes: (the class or module, the scope around it).  0 is Object's.
    crefs: Vec<(ClassId, Cref)>,
    cref_index: HashMap<(ClassId, Cref), Cref>,
    /// The `eval` scopes, where a block runs by `class_exec` (`Class.new { }`; CRuby's
    /// `CREF_PUSHED_BY_EVAL`): `def` defines in the class here, but constants and class
    /// variables are those of the scope the block was made in, of which the entry of `crefs` is a copy.
    eval_scopes: HashMap<Cref, ClassId>,
    eval_index: HashMap<(ClassId, Cref), Cref>,
    /// The scopes of String `module_eval` / `instance_eval` (docs/eval.md 4.2): lexical, as a
    /// class body's, but with a default visibility of their own.
    string_scopes: HashMap<Cref, StringScope>,
    string_index: HashMap<(ClassId, Cref, bool), Cref>,
    /// The refinements in force by scope; None: the program has no `refine` or `using`
    /// (docs/refinements.md).
    refine: Option<Box<refine::Refine>>,
    /// How many times the program mixed a module in (`mix_in`), and at which of them the module
    /// (the second) got to its place.
    mixin_time: u32,
    mixin_times: crate::insn::FxMap<(ClassId, ClassId, bool), u32>,
    /// A block of a method was given another self (`BlockRef::self_class`).
    any_rebound: bool,
    /// The functions given to `define_method` in another class (`method.rs`): the owner that their
    /// labels name.
    pub(crate) label_owners: crate::insn::FxMap<(u32, ClassId), ClassId>,
    /// The class Refinement, once made.
    refinement: Option<ClassId>,
    /// The code of each `eval` compiled (docs/eval.md 3.5): no heap values in it, so it runs again.
    pub(crate) eval_cache: HashMap<crate::binding::EvalKey, (&'static Unit, u32)>,
    globals: HashMap<Sym, Value>,
    /// `$~` of the methods that matched, by the serial of their frame (`match_home`); not
    /// there: nil.  A return does not take its entry out, a collection does (`trace_dead_matches`).
    matches: crate::insn::FxMap<u64, Value>,
    /// Where each constant set by a program was set: (file, line).
    const_places: HashMap<(ClassId, Sym), (u32, u32)>,
    /// `alias $new $old`: the name of the entry each alias reads and writes (the entry of a
    /// name that is made an alias itself moves to a hidden name: CRuby binds to the entry).
    global_aliases: HashMap<Sym, Sym>,
    /// The top-level `self`.
    pub(crate) main: Value,
    /// YARV's `ruby_vm_redefined_flag`: for each operator an `opt_*` op may do itself (`BOP_*`),
    /// the bits (`*_FLAG`) of the classes whose instances do not find the builtin method.
    redefined: [u16; NBOPS],
    /// What an interrupt changes for machine code (docs/interrupts.md).
    pub(crate) ints: crate::interrupt::Words,
    /// `GARUBY_INT_STRESS=N`: every N-th event is an interrupt (0: none); the events so far.
    pub(crate) int_stress: u32,
    int_events: u32,
    /// By number: the program set what the signal does.
    trapped: [bool; crate::interrupt::NSIG],
    /// `STDIN`, `STDOUT`, `STDERR` as the program started with them (roots).
    pub(crate) std_streams: [Value; 3],
    /// `plain_io` said yes of this class (while `serial` is this).
    pub(crate) plain_io: (u64, ClassId),
    pub(crate) stdout_sym: Sym,
    /// What the program waits for (blop.rs), once it does.
    pub(crate) blop: Option<Box<crate::blop::Blop>>,
    /// The files that garuby carries (`require "stringio"`).
    pub(crate) embedded: Vec<u32>,
    /// `$_`, by the frame's home (as `matches`; what ended is dropped now and then).
    last_lines: crate::insn::FxMap<u64, Value>,
    /// The names that the program removed from the module Kernel itself (`kernel_function`).
    pub(crate) kernel_gone: Vec<Sym>,
    /// The checks that found a signal, and the side exits for one.
    int_served: u64,
    int_exits: u64,
    pub(crate) methods: crate::insn::FxMap<(ClassId, Sym), Method>,
    /// The Procs of the `Method::Proc` methods (roots; never dropped, as the method entries
    /// that a Method object or an inline cache may hold refer to them by index).
    pub(crate) bmethods: Vec<Value>,
    /// The class each entry of `bmethods` was defined in (`NO_CLASS`: a released entry, on
    /// `bmethod_free`).  Those of a singleton class are traced only while it lives.
    bmethod_owners: Vec<ClassId>,
    bmethod_free: Vec<u32>,
    /// The slots of released singleton classes (docs/gc.md "Singleton classes").
    free_classes: Vec<ClassId>,
    /// Singleton classes of objects made since the last collection that swept them, and how
    /// many it left: the next sweep waits until as many more were made.
    sclass_made: usize,
    sclass_live: usize,
    /// The visibility of the methods of `methods` that are not public.
    pub(crate) visibility: crate::insn::FxMap<(ClassId, Sym), Visibility>,
    /// The default visibility of the frames (by their home serial) that changed it, and the
    /// fiber that did, innermost last; a class body drops the entries made while it ran.  Not
    /// in `Ctx`: a block run in another fiber sees its frame's (as CRuby's, which is the cref's).
    default_visibility: Vec<(u64, DefaultVisibility, usize)>,
    /// Incremented by every method definition: invalidates all inline caches.
    pub(crate) serial: u64,
    caches: Vec<Cache>,
    /// By the index of a `set_instance_variable` in `Code::ivar_names`.
    ivcs: Vec<IvarCache>,
    /// By the third operand of `get_constant` (numbered with `ivcs`).
    const_caches: Vec<ConstCache>,
    pub(crate) shapes: Shapes,
    /// The serial of the last frame of a method or lambda (`Frame::home`).
    frame_serial: u64,
    raise_sym: Sym,
    missing_sym: Sym,
    pub(crate) hash_sym: Sym,
    pub(crate) eql_sym: Sym,
    /// `Kernel#send`, `BasicObject#__send__` (`call_site` calls what they name itself).
    send_syms: [Sym; 2],
    /// `lookup` for `send(:name)` (`through_send_slow`), direct-mapped by (class, name), valid
    /// while `serial` is the entry's.
    send_cache: Vec<SendCache>,
    super_cache: Vec<SuperCache>,
    /// Which of `insn::HOOKS` a program has defined a method of, by bit: until then a definition, an
    /// `include`, a constant calls no hook.
    hooks: u32,
    autoloads: autoload::Autoloads,
    /// Has a method `to_ary` been defined?  Until then Array#flatten looks for none.
    pub(crate) to_ary_defined: bool,
    /// Has the program defined a method `default` (of a Hash, maybe)?
    pub(crate) default_defined: bool,
    pub(crate) default_sym: Sym,
    to_ary_sym: Sym,
    errinfo_sym: Sym,
    backtrace_gvar: Sym,
    /// The globals `set_global_checked` has to look at by name; any other is a plain store.
    special_globals: Vec<Sym>,
    scratch: Vec<Value>,
    /// The module `Warning`, and whether each of its categories is on (`Warning[]`).
    pub(crate) warning: ClassId,
    /// `Binding` (binding.rs).
    pub(crate) binding_class: ClassId,
    pub(crate) warn_cats: [bool; 4],
    /// Has `private_constant` been called?  Until then `A::B` checks nothing.
    pub(crate) any_private_consts: bool,
    /// Time, Dir and Random are made (at the first reference, `lazy_names`).
    lazy_made: bool,
    /// Encoding, once it is made (`make_lazy_classes`).
    pub(crate) encoding: Option<ClassId>,
    /// The lists of keyword names (`Keywords::Names`, `Code::kw_names`).
    kw_lists: Vec<&'p [Sym]>,
    /// `bind_site`: of a parameter each, the register of the caller's frame it is copied from, or `NOT_GIVEN`; and the
    /// number of the list of a site and a function (nothing of it changes).
    bound: Vec<Box<[u32]>>,
    bound_of: crate::insn::FxMap<(u32, u32), u32>,
    /// The core files loaded at their first use (docs/lazy-core.md).
    lazy: lazydefs::LazyDefs,
    /// The Regexp literals of the program: source, encoding, options; the object, nil until it is first evaluated.
    regexps: Vec<(&'p [u8], Tag, u8, Value)>,
    /// `Unit::arrays` (immediates: nothing for the collector).
    arrays: Vec<&'p [Value]>,
    /// Methods the program defined (after the prelude): an `<internal:...>` source loaded later must not replace them.
    user_defs: crate::insn::FxMap<(ClassId, Sym), ()>,
    /// Nesting depth of `<internal:...>` loads (require.rs `load_source`).
    pub(crate) internal_load: u32,
    track_defs: bool,
    pub(crate) rng: crate::random::Rng,
    file_const_loaded: bool,
    pub(crate) any_deprecated_consts: bool,
    /// A `get_constant` cache was filled with a heap object since the last collection.
    const_cache_objects: bool,
    pub(crate) math: crate::math::MathState,
    pub(crate) cext: crate::cext::CextVm,
}

impl<'p> Vm<'p> {
    /// A VM without code: `add_unit` adds the prelude's and the script's.
    pub fn new(compile: CompileState, heap: HeapConfig) -> Self {
        let mut vm = Vm {
            homes: Default::default(),
            units: Vec::new(),
            codes: Vec::new(),
            infos: Vec::new(),
            sites: Vec::new(),
            class_defs: Vec::new(),
            strings: Vec::new(),
            default_external: None,
            default_internal: None,
            sigs: HashMap::new(),
            r2k_funcs: Default::default(),
            marked_hashes: false,
            attr_locs: HashMap::new(),
            files: Vec::new(),
            jit: crate::jit::Jit::new(compile.jit),
            jit_err: None,
            compile,
            loading: Vec::new(),
            ec: Ctx::main(),
            fibers: crate::fiber::Fibers::new(),
            threads: thread::Threads::new(),
            weak: None,
            heap: Heap::new(heap),
            classes: Vec::new(),
            crefs: vec![(ClassId::OBJECT, 0)],
            cref_index: HashMap::new(),
            eval_scopes: HashMap::new(),
            eval_index: HashMap::new(),
            refine: None,
            mixin_time: 0,
            mixin_times: Default::default(),
            any_rebound: false,
            label_owners: Default::default(),
            refinement: None,
            string_scopes: HashMap::new(),
            string_index: HashMap::new(),
            eval_cache: HashMap::new(),
            globals: HashMap::new(),
            matches: Default::default(),
            const_places: HashMap::new(),
            global_aliases: HashMap::new(),
            main: Value::NIL,
            redefined: [0; NBOPS],
            ints: Default::default(),
            int_stress: 0,
            int_events: 0,
            trapped: [false; crate::interrupt::NSIG],
            std_streams: [Value::NIL; 3],
            plain_io: (0, NO_CLASS),
            stdout_sym: intern("$stdout"),
            blop: None,
            embedded: Vec::new(),
            last_lines: Default::default(),
            kernel_gone: Vec::new(),
            int_served: 0,
            int_exits: 0,
            methods: Default::default(),
            bmethods: Vec::new(),
            bmethod_owners: Vec::new(),
            bmethod_free: Vec::new(),
            free_classes: Vec::new(),
            sclass_made: 0,
            sclass_live: 0,
            visibility: Default::default(),
            default_visibility: Vec::new(),
            serial: 1,
            caches: Vec::new(),
            ivcs: Vec::new(),
            const_caches: Vec::new(),
            shapes: Shapes::new(),
            frame_serial: 0,
            raise_sym: intern("raise"),
            missing_sym: intern("method_missing"),
            hash_sym: intern("hash"),
            eql_sym: intern("eql?"),
            send_syms: [intern("send"), intern("__send__")],
            send_cache: vec![SendCache { serial: 0, class: NO_CLASS, name: Sym(0), method: None, vis: Visibility::Public }; SEND_CACHE],
            super_cache: vec![SuperCache { serial: 0, class: NO_CLASS, method: (NO_CLASS, Sym(0)), found: Method::Undef, holder: Holder::NONE }; SUPER_CACHE],
            hooks: 0,
            autoloads: Default::default(),
            to_ary_defined: false,
            default_defined: false,
            default_sym: intern("default"),
            to_ary_sym: intern("to_ary"),
            errinfo_sym: crate::compile::errinfo_sym(),
            backtrace_gvar: intern("$@"),
            special_globals: SPECIAL_GLOBALS.iter().map(|n| intern(n)).chain([crate::compile::errinfo_sym()]).collect(),
            scratch: Vec::new(),
            warning: ClassId::OBJECT,
            binding_class: ClassId::OBJECT,
            warn_cats: [false; 4],
            any_private_consts: false,
            lazy_made: false,
            encoding: None,
            kw_lists: Vec::new(),
            bound: Vec::new(),
            bound_of: Default::default(),
            lazy: lazydefs::LazyDefs::new(),
            regexps: Vec::new(),
            arrays: Vec::new(),
            user_defs: Default::default(),
            internal_load: 0,
            track_defs: false,
            rng: Default::default(),
            file_const_loaded: false,
            any_deprecated_consts: false,
            const_cache_objects: false,
            math: crate::math::MathState::new(),
            cext: Default::default(),
        };
        for (i, &(name, superclass)) in BUILTIN_CLASSES.iter().enumerate() {
            let is_module = BUILTIN_MODULES.contains(&ClassId(i as u32));
            vm.classes.push(Class { name: name.to_string(), superclass, meta: None, is_module, is_singleton: false, includes: Vec::new(), prepends: Vec::new(), attached: None, ivars: Vec::new(), constants: ConstTable::default(), cvars: Vec::new(), frozen: false, slots_hint: 0, alloc: None });
        }
        for (i, &(name, _)) in BUILTIN_CLASSES.iter().enumerate() {
            if !name.starts_with('<') {
                vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern(name), Value::class(ClassId(i as u32)));
            }
        }
        // The singleton classes: the superclass of a class's is its superclass's (some come later
        // in the table, so all are made first).
        for i in 0..BUILTIN_CLASSES.len() {
            vm.add_meta(ClassId(i as u32));
        }
        for i in 0..BUILTIN_CLASSES.len() {
            vm.link_meta(ClassId(i as u32));
        }
        vm.classes[ClassId::OBJECT.0 as usize].includes.push(ClassId::KERNEL);
        const_changed();
        for g in ["$VERBOSE", "$DEBUG"] {
            vm.globals.insert(intern(g), Value::FALSE);
        }
        vm.global_aliases.insert(intern("$-0"), intern("$/"));
        vm.global_aliases.insert(intern("$-F"), intern("$;"));
        vm.global_aliases.insert(intern("$-d"), intern("$DEBUG"));
        vm.global_aliases.insert(intern("$-v"), intern("$VERBOSE"));
        vm.global_aliases.insert(intern("$-w"), intern("$VERBOSE"));
        vm.global_aliases.insert(intern("$PROGRAM_NAME"), intern("$0"));
        vm.global_aliases.insert(intern("$>"), intern("$stdout"));
        vm.main = vm.new_object(ClassId::OBJECT);
        crate::builtins::define(&mut vm);
        crate::require::define(&mut vm);
        vm.update_redefined(None);
        vm
    }

    pub fn gc_stats(&self) -> crate::heap::GcStats { self.heap.stats() }
    pub fn heap_len(&self) -> usize { self.heap.len() }
    /// `GARUBY_GC_STATS=1`'s line.
    pub fn gc_stats_line(&self) -> String { crate::heap::stats_line(&self.heap, self.class_count(), self.class_slots()) }
    /// The classes and modules, singleton classes included, and the slots of `classes` (released ones too).
    pub fn class_count(&self) -> usize { self.classes.iter().filter(|k| !k.is_free()).count() }
    pub fn class_slots(&self) -> usize { self.classes.len() }

    pub fn def(&mut self, class: ClassId, name: &str, arity: i32, f: Builtin) {
        let mid = intern(name);
        self.methods.insert((class, mid), Method::Builtin(f, arity, class, mid));
        // (a builtin made after the program started: what a cache remembers of the name is stale)
        self.serial += 1;
    }

    /// `def` of a private builtin (Kernel#puts, ...).
    pub fn def_private(&mut self, class: ClassId, name: &str, arity: i32, f: Builtin) {
        self.def(class, name, arity, f);
        self.visibility.insert((class, intern(name)), Visibility::Private);
    }

    /// `def_private` of what is defined after the program started (`ext_natives`): not in place of the program's own.
    pub(crate) fn def_private_late(&mut self, class: ClassId, name: &str, arity: i32, f: Builtin) {
        if !self.user_defs.contains_key(&(class, intern(name))) {
            self.def_private(class, name, arity, f);
        }
    }

    /// Appends the tables of `u` (numbered after those there: one `CompileState` compiled all) to
    /// the VM's.
    pub fn add_unit(&mut self, u: &'p Unit) {
        assert!(u.first_func as usize == self.codes.len() && u.first_site as usize == self.sites.len() && u.file as usize <= self.files.len(), "a unit out of order");
        self.units.push(u);
        self.codes.extend(u.codes.iter().map(code_ref));
        self.infos.extend_from_slice(&u.infos);
        self.sites.extend_from_slice(&u.sites);
        self.class_defs.extend_from_slice(&u.class_defs);
        self.strings.extend(u.strings.iter().map(|(s, t)| (&s[..], *t)));
        self.regexps.extend(u.regexps.iter().map(|(s, t, f)| (&s[..], *t, *f, Value::NIL)));
        self.arrays.extend(u.arrays.iter().map(|a| &a[..]));
        self.sigs.extend(u.sigs.iter().map(|(&k, v)| (k, v.clone())));
        // (one of a deferred `def` is of a file that is there)
        if u.file as usize == self.files.len() {
            self.files.push(u.path.clone());
        }
        self.kw_lists.extend(u.kw_lists.iter().map(|l| &l[..]));
        let empty = Cache { serial: 0, class: ClassId::OBJECT, method: Method::AttrReader(Sym(0)), fast: 0, nargs: 0, args: 0 };
        self.caches.resize(self.sites.len(), empty);
        assert!(u.first_ivc as usize == self.ivcs.len(), "a unit out of order");
        self.ivcs.resize(self.ivcs.len() + u.nivcs as usize, IvarCache { shape: crate::shape::NO_SHAPE, next: crate::shape::NO_SHAPE, index: 0 });
        self.const_caches.resize(self.ivcs.len(), ConstCache { serial: 0, cref: 0, value: Value::NIL });
        if !u.refined.is_empty() {
            self.add_refined_funcs(&u.refined);
        }
    }

    /// Compiles the body of `id`, whose `Code` is `Code::is_deferred` (docs/lazy-compile.md 5).  No Ruby code runs and
    /// nothing is allocated in the heap.
    #[cold]
    #[inline(never)]
    pub(crate) fn compile_deferred(&mut self, id: FuncId) -> Result<()> {
        let u = self.unit_of(id).expect("a function has its unit");
        self.compile.native_floor = self.native_floor();
        let unit = match crate::compile::compile_deferred(&mut self.compile, u, id) {
            Ok(u) => u,
            Err(e) if e.too_deep => return err(ClassId::SYSTEM_STACK_ERROR, e.msg),
            Err(e) => return err(if e.syntax { ClassId::SYNTAX_ERROR } else { ClassId::NOT_IMPLEMENTED_ERROR }, format!("{}:{}: {}", u.path, e.line, e.msg)),
        };
        let unit: &'static _ = Box::leak(Box::new(unit));
        self.add_unit(unit);
        self.homes.insert(id.0, unit.main);
        self.codes[id.0 as usize] = code_ref(&unit.codes[0]);
        Ok(())
    }

    /// The function that has the body of `f`: `f`, but for one compiled at its first call.
    pub(crate) fn home(&self, f: FuncId) -> FuncId { self.homes.get(&f.0).copied().unwrap_or(f) }

    /// The warnings of the unit's Regexp literals.
    pub(crate) fn unit_warnings(&mut self, u: &Unit, top: usize) -> Result<()> {
        for (line, msg, verbose) in &u.warnings {
            let v = self.global(intern("$VERBOSE"));
            if v == Value::TRUE || !verbose && v != Value::NIL {
                self.warning_warn(format!("{}:{line}: warning: {msg}\n", u.path), top)?;
            }
        }
        Ok(())
    }

    /// Runs the top level `main` of a unit with its frame at register `base`: `self` is main,
    /// a `def` is private, `return` leaves it (docs/require.md 4).
    pub(crate) fn run_toplevel(&mut self, main: FuncId, base: usize) -> Result {
        let code = &self.codes[main.0 as usize];
        let size = code.frame as usize;
        self.reserve(base + size)?;
        self.ec.regs[base + 1..base + size].fill(Value::NIL);
        self.ec.regs[base] = self.main;
        let since = self.frame_serial;
        let home = self.next_frame();
        let cref = if self.refine.is_some() { self.toplevel_scope(main) } else { 0 };
        self.push_frame(Frame { func: main, base: base as u32, pc: 0, dst: 0, blk: NO_BLOCK, own: NO_BLOCK, cref, flags: ENTRY | IS_HOME, method: (NO_CLASS, Sym(0)), home })?;
        self.default_visibility.push((home, DefaultVisibility::Of(Visibility::Private), self.fibers.current()));
        let r = self.run();
        self.end_default_visibility(since);
        r
    }

    /// Runs the top levels of the units added (the prelude's, then the script `file`'s).
    pub fn run_main(&mut self, file: &str) -> std::result::Result<Value, Uncaught> {
        self.ec.native_base = native_sp();
        let name = self.new_string(file.as_bytes().to_vec());
        self.globals.insert(intern("$0"), name);
        self.globals.insert(intern("$$"), Value::fixnum(std::process::id() as i64).unwrap());
        let mut r = Ok(Value::NIL);
        for i in 0..self.units.len() {
            // After the prelude (unit 0), before the script.
            if i == 1 {
                crate::builtins::file_stub(self);
                self.lazy_defs_start();
                // (until here they wait: no handler and no exception could run in half a prelude)
                self.signals_start();
                self.threads_start();
                self.track_defs = true;
                r = self.run_requires();
                if r.is_err() {
                    break;
                }
            }
            r = self.run_toplevel(self.units[i].main, 0);
            if r.is_err() {
                break;
            }
        }
        let mut end = self.finish(r);
        self.threads_end();
        self.finalizers_at_end();
        // As CRuby: the exception is told of, and then the IOs write what they have.
        if let Err(e) = &mut end
            && std::mem::take(&mut e.reported)
        {
            eprintln!("{}", e.text(&self.script_name()));
        }
        self.flush_all();
        crate::signal_os::disconnect();
        // No code suspended in a fiber outlives this borrow of the Vm (docs/unsafe.md 2.1).
        self.fibers.reset();
        end
    }

    /// `trap("EXIT")` and the `at_exit` blocks, after the program ended with `r` (CRuby's rb_ec_cleanup).  What one
    /// of them raises is the process's status, and reported at once (the trap's: at the end); the others run all the same.
    /// What the program raised is reported at the end.
    fn finish(&mut self, r: Result) -> std::result::Result<Value, Uncaught> {
        let mut end = match r {
            Ok(_) => None,
            Err(e) => {
                let u = self.uncaught(&e, Value::NIL);
                self.ec.errinfo = self.exception_value(*e);
                Some(u)
            }
        };
        // `$!` for each block: what was raised last.
        let last = self.push_root(self.ec.errinfo);
        let (mut trap, mut late) = (true, None);
        loop {
            // (CRuby names what the program raised as the cause of what `trap("EXIT")` raises, not of an `at_exit` block's)
            let named = std::mem::take(&mut trap);
            let r = if named {
                self.run_trap_exit()
            } else {
                let list = self.global(intern("$__at_exit"));
                let Some(p) = (list != Value::NIL).then(|| self.heap.array_pop(list)).flatten() else { break };
                self.call_proc(p, &[], 0).map(|_| ())
            };
            self.ec.errinfo = self.root(last);
            let Err(e) = r else { continue };
            let u = self.uncaught(&e, if named { Value::NIL } else { self.root(last) });
            if u.reported {
                let text = u.text(&self.script_name());
                if named {
                    late = Some(text);
                } else {
                    eprintln!("{text}");
                }
            }
            if !named {
                self.ec.errinfo = self.exception_value(*e);
                self.ec.roots[last] = self.ec.errinfo;
            }
            let end = end.get_or_insert_with(|| Uncaught { reported: false, ..Uncaught::default() });
            if end.signal.is_none() {
                end.signal = u.signal;
            }
            if u.signal.is_none() {
                end.exit_status = Some(u.exit_status.unwrap_or(1));
            }
        }
        self.pop_root();
        if let Some(t) = late {
            eprintln!("{t}");
        }
        end.map_or(Ok(Value::NIL), Err)
    }

    /// `but`: the exception that is not told of as a cause (nil: none).
    fn uncaught(&self, e: &RubyError, but: Value) -> Uncaught {
        let class = if e.jump.is_some() { "LocalJumpError".to_string() } else { self.classes[e.class.0 as usize].name.clone() };
        let backtrace = e.backtrace.iter().map(|p| self.place_string(p)).collect();
        let (exit_status, signal) = (self.system_exit_status(e), self.exit_signal(e));
        let reported = exit_status.is_none() && signal.is_none_or(|s| s.1);
        Uncaught { class, msg: e.msg.clone(), backtrace, causes: self.uncaught_causes(e, but), exit_status, signal: signal.map(|s| s.0), reported }
    }

    /// `$0` as the program was started.
    fn script_name(&self) -> String { self.files.get(crate::compile::SCRIPT as usize).cloned().unwrap_or_default() }

    /// The causes of an uncaught exception, each the cause of the one before, up to `but`.
    fn uncaught_causes(&self, e: &RubyError, but: Value) -> Vec<Uncaught> {
        let cause = |v| self.get_ivar(v, crate::builtins::cause_sym());
        let mut seen: Vec<Value> = e.obj.into_iter().collect();
        let mut c = e.obj.map_or(e.cause, cause);
        let mut out = Vec::new();
        while let Some(d) = self.heap.external::<ExceptionData>(c) {
            if seen.contains(&c) || c == but {
                break;
            }
            let class = self.class_name(self.real_class(self.heap.class(c))).to_string();
            out.push(Uncaught { class, msg: d.msg.clone(), backtrace: d.backtrace.iter().map(|p| self.place_string(p)).collect(), reported: true, ..Uncaught::default() });
            seen.push(c);
            c = cause(c);
        }
        out
    }

    /// The status of an uncaught SystemExit.
    fn system_exit_status(&self, e: &RubyError) -> Option<i32> {
        if e.jump.is_some() || self.classes[e.class.0 as usize].name != "SystemExit" {
            return None;
        }
        Some(self.get_ivar(e.obj?, intern("@status")).as_fixnum() as i32)
    }

    /// A line of a backtrace: "file:line:in 'label'".
    pub(crate) fn place_string(&self, p: &Place) -> String {
        let (file, line) = p.at;
        // Line 0: no Ruby code (the `require` of `-r`), CRuby leaves the line out.
        let line = if line == 0 { String::new() } else { format!("{line}:") };
        format!("{}:{line}in '{}'", self.files[file as usize], self.frame_label(p))
    }

    /// A frame of a backtrace as (file, line, label), for `Thread::Backtrace::Location`.
    pub(crate) fn place_parts(&self, p: &Place) -> (String, u32, String) {
        (self.files[p.at.0 as usize].clone(), p.at.1, self.frame_label(p))
    }

    /// Makes the registers below `top` usable, or raises SystemStackError (`Ctx::reg_limit`).
    #[inline]
    pub(crate) fn reserve(&mut self, top: usize) -> Result<()> {
        if self.ec.regs.len() < top {
            return self.grow(top);
        }
        Ok(())
    }

    /// The frame running.
    #[inline]
    fn cur(&self) -> &Frame { self.ec.frames.last().expect("no frame") }

    /// The function of the frame running.
    pub(crate) fn cur_func(&self) -> FuncId { self.cur().func }

    /// The units added, in the order of their function ids.
    pub(crate) fn all_units(&self) -> &[&'p Unit] { &self.units }

    /// The unit of the function `f` (its file, not always its body: `home`).
    pub(crate) fn unit_of(&self, f: FuncId) -> Option<&'p Unit> {
        // `units` are in the order of their functions (a binary search: eval adds many).
        let i = self.units.partition_point(|u| u.first_func <= f.0).checked_sub(1)?;
        Some(self.units[i])
    }

    /// The code of the function `id`, to hold across what borrows the Vm.
    #[inline]
    fn code(&self, id: FuncId) -> CodeRef<'p> { crate::code::share(&self.codes[id.0 as usize]) }

    #[cold]
    #[inline(never)]
    fn grow(&mut self, top: usize) -> Result<()> {
        let ec = &mut self.ec;
        if top > ec.reg_limit {
            return Self::stack_too_deep();
        }
        // Within the capacity: the registers do not move (docs/jit.md 3.2).
        ec.regs.resize(top.next_power_of_two().max(1024).min(ec.regs.capacity()), Value::NIL);
        debug_assert!(ec.regs.as_ptr() == ec.regs_base, "the registers moved");
        Ok(())
    }

    // --- builtins' access to their arguments and roots

    pub fn recv(&self, a: &Args) -> Value { self.ec.regs[a.at] }

    /// The receiver of a builtin that changes it: a FrozenError if it is frozen (rb_check_frozen).
    #[inline]
    pub(crate) fn recv_mut(&mut self, a: &Args) -> Result {
        let r = self.ec.regs[a.at];
        self.check_frozen(r)?;
        Ok(self.ec.regs[a.at])
    }
    pub fn arg(&self, a: &Args, i: usize) -> Value {
        // A checking build: an argument that was not given is no register of the call (what an
        // earlier call left there, maybe a stale reference).
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        assert!(i < a.argc, "argument {i} of {} read by {}", a.argc, self.ec.frames.last().map_or(String::new(), |f| self.method_label(f.method.0, f.method.1)));
        self.ec.regs[a.at + 1 + i]
    }
    /// Puts `v` in the place of argument `i`: what converts it reads it there after a GC point.
    pub(crate) fn set_arg(&mut self, a: &Args, i: usize, v: Value) { self.ec.regs[a.at + 1 + i] = v; }
    /// Runs `f` with `x` as the argument of a call of one argument whose registers are after
    /// `a`'s: for what converts an argument, on a value from elsewhere.  A root, as any.
    pub(crate) fn with_item<R>(&mut self, a: &Args, x: Value, f: impl FnOnce(&mut Vm, &Args) -> Result<R>) -> Result<R> {
        let item = Args { at: a.top(), argc: 1, blk: NO_BLOCK, kw: false, own: false };
        self.reserve(item.top())?;
        self.ec.regs[item.at] = Value::NIL;
        self.ec.regs[item.at + 1] = x;
        let outer = std::mem::replace(&mut self.ec.sp, item.top());
        let r = f(self, &item);
        self.ec.sp = outer;
        r
    }
    pub fn push_root(&mut self, v: Value) -> usize {
        self.ec.roots.push(v);
        self.ec.roots.len() - 1
    }
    pub fn root(&self, i: usize) -> Value { self.ec.roots[i] }
    pub fn pop_root(&mut self) -> Value { self.ec.roots.pop().expect("roots underflow") }

    // --- garbage collection

    /// Collects, with the registers below `sp` as roots, and the values of `pending`: what the
    /// allocation that found the collection due was handed, for an object of `class`.
    #[cold]
    #[inline(never)]
    pub(crate) fn collect(&mut self, class: ClassId, pending: &mut dyn Pending) {
        // The caches hold values the collector does not move: they go if one is a heap object.
        // (Forwarding the valid caches instead cost GC stress +0.64 % on cov_enum114_1130:
        // every collection walked all of them.)
        if self.const_cache_objects {
            const_changed();
            self.const_cache_objects = false;
        }
        self.collect_heap(class, pending);
        // The classes whose objects the collection put back in line (docs/heap2.md 6.4.2).
        let hints = self.heap.take_slot_hints();
        if !hints.is_empty() && !self.jit.made_out_of_line.is_empty() {
            self.jit_slots_in_line();
        }
        for (c, s) in hints {
            let n = self.shapes.len(s);
            self.note_slots(c, n);
        }
    }

    /// `GC.start`: with a C extension it collects at once (a `dfree` is to be seen after it), else
    /// in the next allocation.
    pub(crate) fn start_collection(&mut self) {
        if self.cext.used() || self.weak.is_some() {
            self.collect(ClassId::OBJECT, &mut ());
        } else {
            self.heap.request_collection();
        }
    }

    /// `GARUBY_GC_STRESS_CALLS` (the macro `gc_point!`, a checking build): a collection where a
    /// function may reach one on a path it is not taking (a call whose callee allocates
    /// nothing, a conversion of what needs none), so that what its callers keep in Rust
    /// variables across it is stale every time.  `vals`: the function's own references, which
    /// it goes on with.
    #[cfg(any(debug_assertions, feature = "gc_check"))]
    #[inline]
    pub(crate) fn gc_point<const N: usize>(&mut self, mut vals: [Value; N]) -> [Value; N] {
        if self.heap.stress_calls() {
            self.collect(ClassId::OBJECT, &mut vals);
        }
        vals
    }

    /// `gc_point` before a call whose receiver and arguments are in `regs[at..end]` (they may
    /// be past `sp`).
    #[cfg(any(debug_assertions, feature = "gc_check"))]
    pub(crate) fn gc_point_regs(&mut self, at: usize, end: usize) {
        if self.heap.stress_calls() {
            let mut vals = self.ec.regs[at..end].to_vec();
            self.collect(ClassId::OBJECT, &mut vals);
            self.ec.regs[at..end].copy_from_slice(&vals);
        }
    }

    /// `gc_point` by a helper of machine code that pushed frame `at`: `sp` is the frame's
    /// (machine code keeps none, jit/rt.rs `jit_sp`).
    #[cfg(any(debug_assertions, feature = "gc_check"))]
    pub(crate) fn gc_point_frame(&mut self, at: usize) {
        if self.heap.stress_calls() {
            let f = &self.ec.frames[at];
            self.ec.sp = f.base as usize + self.codes[f.func.0 as usize].frame as usize;
            self.collect(ClassId::OBJECT, &mut ());
        }
    }

    // --- for locals.rs

    /// The frame that runs: its place, function, and first register.
    pub(crate) fn frame_now(&self) -> (usize, u32, u32) {
        let f = self.ec.frames.last().expect("no frame");
        (self.ec.frames.len() - 1, f.func.0, f.base)
    }
    pub(crate) fn frames_len(&self) -> usize { self.ec.frames.len() }
    /// Frame `i` of a context: its function, first register, and how many it has.  None: it is a builtin's, or gone.
    pub(crate) fn frame_of(&self, ec: &Ctx, i: usize) -> Option<(u32, u32, usize)> { ec.frames.get(i).filter(|f| f.flags & BUILTIN == 0).map(|f| (f.func.0, f.base, self.codes[f.func.0 as usize].frame as usize)) }
    pub(crate) fn func_name(&self, func: u32) -> String { self.codes[func as usize].name.clone() }

    /// A checking build, before a collection: names the frame and the register (or the root)
    /// that holds a stale reference, which the collector would only call "a stale root".
    #[cold]
    #[inline(never)]
    fn check_roots(&self) {
        let label = |f: &Frame| if (f.method.0.0 as usize) < self.classes.len() { self.method_label(f.method.0, f.method.1) } else { "no method".to_string() };
        let top = self.ec.frames.last().map_or(String::new(), label);
        for (i, v) in self.ec.regs[..self.ec.sp].iter().enumerate() {
            if !self.heap.is_current(*v) {
                let f = self.ec.frames.iter().rev().find(|f| f.base as usize <= i);
                let of = f.map_or(String::new(), |f| format!("{} (register {})", label(f), i - f.base as usize));
                panic!("a stale root {:#x} in a register of {of}; the collection is {top}'s", v.raw());
            }
        }
        for (i, v) in self.ec.roots.iter().enumerate() {
            assert!(self.heap.is_current(*v), "a stale root {:#x} in `roots[{i}]` (of {}); the collection is {top}'s", v.raw(), self.ec.roots.len());
        }
    }

    /// `collect` but for the constant caches.  Apart: with the test in the same function the
    /// copying loop kept one variable fewer in a register (GC stress +0.49 % on array.rb).
    #[inline(never)]
    fn collect_heap(&mut self, class: ClassId, pending: &mut dyn Pending) {
        // The singleton classes of objects are weak only in a collection that sweeps them
        // (docs/gc.md "Singleton classes"); in the others they are roots as every class.
        let sweep = self.sclass_made > 0 && self.sclass_made >= self.sclass_live.max(if self.heap.stressed() { 1 } else { sclass_gc::SWEEP_MIN });
        let family = if sweep { self.sclass_families() } else { Vec::new() };
        let weak = |k: usize| family.get(k).is_some_and(|&r| r != sclass_gc::NONE);
        if crate::heap::CHECK {
            self.check_roots();
        }
        let locals = if crate::locals::on() { self.check_locals() } else { Vec::new() };
        let mut c = self.heap.start();
        if sweep {
            c.class_marks = vec![false; self.classes.len()];
        }
        for v in &mut self.ec.regs[..self.ec.sp] {
            c.forward(v);
        }
        pending.trace(&mut |v| c.forward(v));
        for b in &mut self.ec.blocks {
            c.forward(&mut b.self_v);
            c.forward(&mut b.env);
        }
        for (i, k) in self.classes.iter_mut().enumerate() {
            if !weak(i) {
                for v in k.constants.values_mut() {
                    c.forward(v);
                }
            }
        }
        let consts = self.jit.const_keys.len();
        for v in self.globals.values_mut().chain(self.std_streams.iter_mut()).chain(self.last_lines.values_mut()).chain(self.regexps.iter_mut().map(|r| &mut r.3)).chain(self.ec.roots.iter_mut()).chain(self.jit.const_vals.0[..consts].iter_mut()) {
            c.forward(v);
        }
        for (v, &o) in self.bmethods.iter_mut().zip(&self.bmethod_owners) {
            if !weak(o.0 as usize) {
                c.forward(v);
            }
        }
        c.forward(&mut self.ec.errinfo);
        self.ec.catches.iter_mut().for_each(|t| c.forward(&mut t.0));
        for (i, class) in self.classes.iter_mut().enumerate() {
            if !weak(i) {
                for (_, v) in class.ivars.iter_mut().chain(class.cvars.iter_mut()) {
                    c.forward(v);
                }
            }
        }
        c.forward(&mut self.main);
        self.autoloads.values_mut().for_each(|v| c.forward(v));
        self.threads.trace(&mut c);
        if let Some(w) = &mut self.weak {
            w.trace_roots(&mut c);
        }
        if self.cext.used() {
            self.cext.trace(&mut c);
            self.ec.cext.trace(&mut c, None);
        }
        let mut dead_matches = if self.matches.is_empty() { Vec::new() } else { self.trace_matches(&mut c, sweep) };
        // Last: a fiber that does not run is traced once its Fiber object is reached.
        let freed = if sweep {
            self.trace_weak(&mut c, class, pending, &family)
        } else {
            let mut traced = self.fibers.trace_roots(&mut c);
            let mut scanned = None;
            loop {
                c.drain();
                let more = self.weak.as_mut().is_some_and(|w| w.trace_reached(&mut c));
                if !more && !self.fibers.trace_reached(&mut c, &mut traced) && (dead_matches.is_empty() || !self.trace_dead_matches(&mut c, &mut dead_matches, &mut scanned)) {
                    break;
                }
            }
            self.fibers.release(&traced)
        };
        for home in dead_matches {
            self.matches.remove(&home);
        }
        if let Some(w) = &mut self.weak {
            w.finish(&mut c);
        }
        self.heap.finish(c);
        if crate::locals::on() {
            self.settle_locals(locals);
        }
        if freed {
            self.default_visibility.retain(|e| self.fibers.is_live(e.2));
            self.end_autoloads();
        }
    }

    // --- classes

    pub(crate) fn class_of(&self, v: Value) -> ClassId {
        match v.kind() {
            Kind::Fixnum => ClassId::INTEGER,
            Kind::Flonum => ClassId::FLOAT,
            Kind::Nil => ClassId::NIL_CLASS,
            Kind::True => ClassId::TRUE_CLASS,
            Kind::False => ClassId::FALSE_CLASS,
            Kind::Class(c) => self.classes[c.0 as usize].meta.unwrap_or(ClassId::CLASS),
            Kind::Object => self.heap.class(v),
            Kind::Symbol(_) => ClassId::SYMBOL,
            Kind::Undef => unreachable!("an unset optional argument escaped"),
        }
    }

    pub(crate) fn class_name(&self, c: ClassId) -> &str { &self.classes[c.0 as usize].name }

    /// `Owner#name`, `Owner.name` for a singleton method of a class, `name` for one of another object.
    fn method_label(&self, owner: ClassId, mid: Sym) -> String {
        let mid = mid.plain();
        let k = &self.classes[owner.0 as usize];
        match k.attached {
            Some(a) => format!("{}.{}", self.class_name(a), mid.name()),
            None if k.is_singleton || k.name.is_empty() && self.refined_class(owner).is_some() => mid.name(),
            None => format!("{}#{}", k.name, mid.name()),
        }
    }

    /// The singleton class of `v`, made on first use (for an object other than a class).
    pub(crate) fn singleton_class(&mut self, v: Value) -> Result<ClassId> {
        match v.kind() {
            Kind::Class(c) => match self.classes[c.0 as usize].meta {
                Some(m) => Ok(m),
                None => Ok(self.meta_of_singleton(c)),
            },
            Kind::Nil => Ok(ClassId::NIL_CLASS),
            Kind::True => Ok(ClassId::TRUE_CLASS),
            Kind::False => Ok(ClassId::FALSE_CLASS),
            Kind::Object if matches!(self.heap.kind(v), HeapKind::Float | HeapKind::Bignum) => err(ClassId::TYPE_ERROR, "can't define singleton"),
            Kind::Object => {
                let k = self.heap.class(v);
                if self.classes[k.0 as usize].is_singleton {
                    return Ok(k);
                }
                let name = format!("#<Class:{}>", self.any_to_s(v));
                let s = self.class_slot(Class { name, superclass: Some(k), meta: None, is_module: false, is_singleton: true, includes: Vec::new(), prepends: Vec::new(), attached: None, ivars: Vec::new(), constants: ConstTable::default(), cvars: Vec::new(), frozen: false, slots_hint: 0, alloc: None });
                self.sclass_made += 1;
                // As an object's: so that making many is a reason to collect (and release them).
                self.heap.charge(std::mem::size_of::<Class>() + self.classes[s.0 as usize].name.len());
                self.heap.set_class(v, s);
                self.classes[s.0 as usize].frozen = self.is_frozen(v);
                if self.jit.has_bodies() {
                    self.jit_class_changed(v, k);
                }
                Ok(s)
            }
            _ => err(ClassId::TYPE_ERROR, "can't define singleton"),
        }
    }

    /// The label of a frame in a backtrace: `Object#foo`, `block in Object#foo`, `<main>`, ...
    fn frame_label(&self, p: &Place) -> String {
        let Some(func) = p.func else {
            let (owner, mid) = p.method.expect("a builtin frame without its method");
            return self.method_label(owner, mid);
        };
        self.func_label(func, p.method)
    }

    /// The label of the function `func` running as `method` (a block: as a block of it).
    pub(crate) fn func_label(&self, func: FuncId, method: Option<(ClassId, Sym)>) -> String {
        let code = &self.codes[func.0 as usize];
        let home = match method {
            Some((owner, mid)) => self.method_label(self.label_owners.get(&(func.0, owner)).copied().unwrap_or(owner), mid),
            None => code.name.clone(),
        };
        match code.block_level {
            0 => home,
            1 => format!("block in {home}"),
            n => format!("block ({n} levels) in {home}"),
        }
    }

    /// The class `c` is, past singleton classes (what `obj.class` returns).
    pub(crate) fn real_class(&self, mut c: ClassId) -> ClassId {
        while self.classes[c.0 as usize].is_singleton {
            c = self.classes[c.0 as usize].superclass.unwrap();
        }
        c
    }

    /// Puts a singleton class in a released slot, or a new one.
    fn class_slot(&mut self, k: Class) -> ClassId {
        match self.free_classes.pop() {
            Some(c) => {
                self.classes[c.0 as usize] = k;
                c
            }
            None => {
                self.classes.push(k);
                ClassId(self.classes.len() as u32 - 1)
            }
        }
    }

    fn add_meta(&mut self, c: ClassId) {
        let name = format!("#<Class:{}>", self.class_name(c));
        // Only a singleton class's may take a released slot (the ids of the others are in
        // creation order: `Class#subclasses`).  Two literals: one moved through `class_slot`
        // cost +6K instructions at startup (a copy of each `Class`).
        let m = if self.classes[c.0 as usize].is_singleton {
            self.class_slot(Class { name, superclass: None, meta: None, is_module: false, is_singleton: true, includes: Vec::new(), prepends: Vec::new(), attached: Some(c), ivars: Vec::new(), constants: ConstTable::default(), cvars: Vec::new(), frozen: false, slots_hint: 0, alloc: None })
        } else {
            self.classes.push(Class { name, superclass: None, meta: None, is_module: false, is_singleton: true, includes: Vec::new(), prepends: Vec::new(), attached: Some(c), ivars: Vec::new(), constants: ConstTable::default(), cvars: Vec::new(), frozen: false, slots_hint: 0, alloc: None });
            ClassId(self.classes.len() as u32 - 1)
        };
        self.classes[c.0 as usize].meta = Some(m);
    }

    /// The singleton class of the singleton class `c`, made on first use: its superclass is the
    /// singleton class of `c`'s superclass (as CRuby's make_metaclass).
    #[cold]
    #[inline(never)]
    fn meta_of_singleton(&mut self, c: ClassId) -> ClassId {
        if let Some(m) = self.classes[c.0 as usize].meta {
            return m;
        }
        let sup = match self.classes[c.0 as usize].superclass {
            Some(s) => self.meta_of_singleton(s),
            None => ClassId::CLASS,
        };
        self.add_meta(c);
        let m = self.classes[c.0 as usize].meta.unwrap();
        self.classes[m.0 as usize].superclass = Some(sup);
        const_changed();
        // (`class_of` the class was Class until now)
        if self.jit.has_bodies() {
            self.jit_class_changed(Value::class(c), ClassId::CLASS);
        }
        m
    }

    /// Sets the superclass of `c`'s singleton class.
    fn link_meta(&mut self, c: ClassId) {
        let k = &self.classes[c.0 as usize];
        let sup = match (k.is_module, k.superclass) {
            (true, _) => ClassId::MODULE,
            (false, Some(s)) => self.classes[s.0 as usize].meta.unwrap(),
            (false, None) => ClassId::CLASS,
        };
        let m = k.meta.unwrap();
        self.classes[m.0 as usize].superclass = Some(sup);
        const_changed();
    }

    /// A class with no name yet (`name_class`).
    pub(crate) fn new_anon_class(&mut self, superclass: ClassId) -> ClassId { self.new_anon(Some(superclass), false) }

    /// `Module.new`: as `new_anon_class`.
    pub(crate) fn new_anon_module(&mut self) -> ClassId { self.new_anon(None, true) }

    /// A module with no name of the class `k`, Module or a subclass of it.
    pub(crate) fn new_module_of(&mut self, k: ClassId) -> ClassId {
        let c = self.new_anon(None, true);
        if k != ClassId::MODULE {
            let meta = self.classes[c.0 as usize].meta.expect("a module's singleton class");
            self.classes[meta.0 as usize].superclass = Some(k);
            const_changed();
        }
        c
    }

    fn new_anon(&mut self, superclass: Option<ClassId>, is_module: bool) -> ClassId {
        let c = ClassId(self.classes.len() as u32);
        self.classes.push(Class { name: String::new(), superclass, meta: None, is_module, is_singleton: false, includes: Vec::new(), prepends: Vec::new(), attached: None, ivars: Vec::new(), constants: ConstTable::default(), cvars: Vec::new(), frozen: false, slots_hint: 0, alloc: None });
        self.add_meta(c);
        self.link_meta(c);
        c
    }

    /// The constant `name` of `under` is the class `k`: that is its name if it has none that stays (CRuby
    /// names it at the assignment, and what is in it with it).  One in a class without a name gets a name that
    /// begins with the class's `#<Module:0x...>`, until that has one.
    #[inline]
    fn name_class(&mut self, under: ClassId, name: Sym, k: ClassId) {
        let k0 = &self.classes[k.0 as usize];
        if !k0.is_singleton && !stays(&k0.name) {
            self.name_class_now(under, name, k);
        }
    }

    #[cold]
    #[inline(never)]
    fn name_class_now(&mut self, under: ClassId, name: Sym, k: ClassId) {
        let path = self.path_in(under, name);
        if stays(&path) {
            self.set_class_path(k, path);
        } else if self.classes[k.0 as usize].name.is_empty() {
            self.set_class_name(k, path);
        }
    }

    /// The name of the constant `name` of `under`.
    fn path_in(&self, under: ClassId, name: Sym) -> String {
        if under == ClassId::OBJECT {
            return name.name();
        }
        let k = &self.classes[under.0 as usize];
        if !k.is_singleton && !k.name.is_empty() {
            return [&k.name, "::", &name.name()].concat();
        }
        if k.is_singleton { format!("#<Class:0x{:016x}>::{}", 0x1000 + 8 * under.0 as u64, name.name()) } else { format!("{}::{}", self.class_display(under), name.name()) }
    }

    fn set_class_name(&mut self, k: ClassId, path: String) {
        if let Some(m) = self.classes[k.0 as usize].meta {
            self.classes[m.0 as usize].name = ["#<Class:", &path, ">"].concat();
        }
        self.classes[k.0 as usize].name = path;
    }

    /// set_namespace_path: `k` and the classes in it that have no name that stays.
    fn set_class_path(&mut self, k: ClassId, path: String) {
        let t = &self.classes[k.0 as usize].constants;
        // (`X = Class.new`: most have none)
        if t.names().is_empty() {
            return self.set_class_name(k, path);
        }
        let inner: Vec<(Sym, ClassId)> = t.names().iter().filter_map(|&n| match t.get(&n)?.kind() { Kind::Class(c) => Some((n, c)), _ => None }).collect();
        self.set_class_name(k, path);
        for (n, c) in inner {
            let kc = &self.classes[c.0 as usize];
            if !kc.is_singleton && !stays(&kc.name) {
                let path = format!("{}::{}", self.class_name(k), n.name());
                self.set_class_path(c, path);
            }
        }
    }

    /// `#<Class:0x...>`, `#<Module:0x...>` (of the class it is: a subclass of Module may have made it).
    pub(crate) fn anon_label(&self, c: ClassId) -> String { format!("#<{}:0x{:016x}>", if self.classes[c.0 as usize].is_module { self.class_display(self.real_class(self.class_of(Value::class(c)))) } else { "Class".into() }, 0x1000 + 8 * c.0 as u64) }

    /// `Module#to_s`; one with an address in it is a text of C's (`new_formatted`).
    pub(crate) fn class_text(&mut self, c: ClassId) -> Value {
        let s = self.class_display(c);
        if !self.classes[c.0 as usize].is_singleton && s.contains(":0x") { self.new_formatted(s) } else { self.new_text(s) }
    }

    /// `c` as an error message names it: its name, or `#<Class:0x...>` while it has none.
    pub(crate) fn class_display(&self, c: ClassId) -> String {
        let k = &self.classes[c.0 as usize];
        if let (true, Some(a)) = (k.is_singleton, k.attached) {
            return format!("#<Class:{}>", self.class_display(a));
        }
        match self.class_name(c) {
            "" if self.refined_class(c).is_some() => self.refinement_inspect(c).unwrap_or_default(),
            "" => self.anon_label(c),
            n => n.to_string(),
        }
    }

    /// A new class or module, the constant `name` of `under`.
    pub(crate) fn new_class(&mut self, under: ClassId, name: Sym, superclass: Option<ClassId>, is_module: bool) -> ClassId {
        let c = ClassId(self.classes.len() as u32);
        let full = self.path_in(under, name);
        self.classes.push(Class { name: full, superclass, meta: None, is_module, is_singleton: false, includes: Vec::new(), prepends: Vec::new(), attached: None, ivars: Vec::new(), constants: ConstTable::default(), cvars: Vec::new(), frozen: false, slots_hint: 0, alloc: None });
        self.add_meta(c);
        self.link_meta(c);
        if self.set_over_pending(under, name, Value::class(c)) {
            return c;
        }
        self.classes[under.0 as usize].constants.insert(name, Value::class(c));
        self.consts_changed(Some(name), false);
        self.note_const_place(under, name);
        c
    }

    /// `name = v` in `c`: a constant set again warns, as CRuby's rb_const_set (unless `$VERBOSE`
    /// is nil).
    #[cold]
    #[inline(never)]
    pub(crate) fn set_constant(&mut self, c: ClassId, name: Sym, v: Value, top: usize) -> Result<()> {
        self.check_class_frozen(c)?;
        if let Kind::Class(k) = v.kind() {
            self.name_class(c, name, k);
        }
        let mut warned = None;
        // `Time = x` replaces CRuby's Time (with the warning): make ours first.
        if c == ClassId::OBJECT && !self.lazy_made {
            self.lazy_names(name);
        }
        if self.set_over_pending(c, name, v) {
            return self.const_added(c, name, top);
        }
        let old = self.classes[c.0 as usize].constants.insert(name, v);
        self.consts_changed(Some(name), false);
        if old.is_some() && self.global(intern("$VERBOSE")) != Value::NIL {
            let full = if c == ClassId::OBJECT { name.name() } else { format!("{}::{}", self.class_display(c), name.name()) };
            let mut msg = String::new();
            if let Some((file, line)) = self.here() {
                msg += &format!("{}:{line}: ", self.files[file as usize]);
            }
            msg += &format!("warning: already initialized constant {full}\n");
            if let Some(&(file, line)) = self.const_places.get(&(c, name)) {
                msg += &format!("{}:{line}: warning: previous definition of {} was here\n", self.files[file as usize], name.name());
            }
            warned = Some(msg);
        }
        self.note_const_place(c, name);
        if let Some(msg) = warned {
            self.warning_warn(msg, top)?;
        }
        self.const_added(c, name, top)
    }

    /// `Warning.warn(msg)`, so a user-defined `Warning.warn` sees it.
    pub(crate) fn warning_warn(&mut self, msg: String, top: usize) -> Result<()> {
        let msg = self.new_string(msg.into_bytes());
        if let Some(w) = self.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Warning")).copied() {
            self.send(w, intern("warn"), &[msg], top)?;
        }
        Ok(())
    }

    /// `Warning.warn("file:line: warning: msg\n")` unless `$VERBOSE` is nil.
    pub(crate) fn warn_here(&mut self, msg: &str, top: usize) -> Result<()> {
        if self.global(intern("$VERBOSE")) == Value::NIL {
            return Ok(());
        }
        let place = self.here().map_or(String::new(), |(file, line)| format!("{}:{line}: ", self.files[file as usize]));
        self.warning_warn(format!("{place}warning: {msg}\n"), top)
    }

    /// `Warning.warn("file:line: warning: msg\n", category: :deprecated)` when that category is on.
    pub(crate) fn warn_deprecated(&mut self, msg: String, top: usize) -> Result<()> {
        let place = self.here().map_or(String::new(), |(file, line)| format!("{}:{line}: ", self.files[file as usize]));
        crate::builtins::warning_cat_warn(self, format!("{place}warning: {msg}\n").into_bytes(), Some(crate::builtins::DEPRECATED), top)
    }

    /// `Class#dup`: the copy's constants are defined where the source's were.
    pub(crate) fn copy_const_places(&mut self, from: ClassId, to: ClassId) {
        let places: Vec<(Sym, (u32, u32))> = self.const_places.iter().filter(|((c, _), _)| *c == from).map(|(&(_, n), &p)| (n, p)).collect();
        self.const_places.extend(places.into_iter().map(|(n, p)| ((to, n), p)));
    }

    pub(crate) fn forget_const_place(&mut self, c: ClassId, name: Sym) { self.const_places.remove(&(c, name)); }

    /// Where the constant `name` of `c` is set (for the warning above); not in the prelude, whose
    /// constants are CRuby's builtin ones.
    fn note_const_place(&mut self, c: ClassId, name: Sym) {
        match self.here() {
            Some((file, line)) if !self.files[file as usize].starts_with("<internal:") => {
                self.const_places.insert((c, name), (file, line));
            }
            _ => {
                self.const_places.remove(&(c, name));
            }
        }
    }

    /// "file:line" of the `level`th Ruby frame from the top, not counting the prelude's (`warn uplevel:`).
    pub(crate) fn user_place(&self, level: usize) -> Option<String> {
        let f = self.ec.frames.iter().rev().filter(|f| f.flags & BUILTIN == 0 && !self.files[self.codes[f.func.0 as usize].file as usize].starts_with("<internal:")).nth(level)?;
        let code = &self.codes[f.func.0 as usize];
        Some(format!("{}:{}", self.files[code.file as usize], code.lines[(f.pc as usize).saturating_sub(1)]))
    }

    /// The file and line of the Ruby frame nearest the top.
    fn here(&self) -> Option<(u32, u32)> {
        let f = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0)?;
        let code = &self.codes[f.func.0 as usize];
        Some((code.file, code.lines[(f.pc as usize).saturating_sub(1)]))
    }

    /// The scope `(c, outer)`.
    fn cref_in(&mut self, c: ClassId, outer: Cref) -> Cref {
        if let Some(&r) = self.cref_index.get(&(c, outer)) {
            return r;
        }
        self.crefs.push((c, outer));
        let r = self.crefs.len() as Cref - 1;
        self.cref_index.insert((c, outer), r);
        r
    }

    /// The `eval` scope of `c` (`NO_CLASS`: `def` raises) in `lexical` (`Vm::eval_scopes`).
    fn eval_scope(&mut self, c: ClassId, lexical: Cref) -> Cref {
        if let Some(&r) = self.eval_index.get(&(c, lexical)) {
            return r;
        }
        self.crefs.push(self.crefs[lexical as usize]);
        let r = self.crefs.len() as Cref - 1;
        self.eval_index.insert((c, lexical), r);
        self.eval_scopes.insert(r, c);
        r
    }

    /// The scope of a String `module_eval` (`instance` false: `c` is the module) or
    /// `instance_eval` (`c` the receiver's singleton class, or its class if it has none:
    /// `def` raises) in `lexical` (docs/eval.md 4.2).  `nest` is what `Module.nesting` shows.
    pub(crate) fn string_eval_scope(&mut self, c: ClassId, lexical: Cref, instance: bool, nest: ClassId, no_def: bool) -> Cref {
        let lexical = if self.refine.is_some() { self.snapshot(lexical) } else { lexical };
        if let Some(&r) = self.string_index.get(&(c, lexical, instance)) {
            return r;
        }
        self.crefs.push((c, lexical));
        let r = self.crefs.len() as Cref - 1;
        self.string_index.insert((c, lexical, instance), r);
        self.string_scopes.insert(r, StringScope { nest, no_def });
        if self.refine.is_some() {
            self.string_scope_refined(r, lexical);
        }
        r
    }

    /// Forgets the default visibility set in the String eval scope `cref` (the next call starts public).
    pub(crate) fn end_string_eval(&mut self, cref: Cref) {
        let scope = EVAL_SCOPE | cref as u64;
        self.default_visibility.retain(|e| e.0 != scope);
    }

    /// The class `def`, `alias` and `undef` in the scope `cref` act on.
    #[inline(never)]
    fn definee(&self, cref: Cref) -> Result<ClassId> {
        // An Integer's `instance_eval` (CRuby: no singleton class for it).
        let c = self.eval_scopes.get(&cref).copied().unwrap_or(self.crefs[cref as usize].0);
        if c == NO_CLASS || self.string_no_def(cref) {
            return err(ClassId::TYPE_ERROR, "can't define singleton");
        }
        Ok(c)
    }

    /// `cref` is the scope of a String `instance_eval` of an object without a singleton class.
    #[inline]
    fn string_no_def(&self, cref: Cref) -> bool { !self.string_scopes.is_empty() && self.string_scopes.get(&cref).is_some_and(|s| s.no_def) }

    /// The constant `name` of `c` or its ancestors (Object's, and what is mixed into it, too if `c` is a module).
    fn const_in_ancestors(&self, c: ClassId, name: Sym) -> Option<Value> {
        let o = self.const_owner_from(c, name, false)?;
        self.own_const(o, name)
    }

    /// `c::name`: the constant of `c` or its ancestors, but not Object's own (CRuby's `exclude`:
    /// no top-level constant through `A::B`; what is mixed into Object is found).
    fn const_from(&self, c: ClassId, name: Sym) -> Option<Value> {
        let o = self.const_owner_from(c, name, true)?;
        self.own_const(o, name)
    }

    /// The class whose constant `name` a lexical reference in `cref` finds.
    #[cold]
    #[inline(never)]
    fn lexical_const_owner(&self, cref: Cref, name: Sym) -> Option<ClassId> {
        let mut r = cref;
        while r != 0 {
            let (c, outer) = self.crefs[r as usize];
            if self.own_const(c, name).is_some() {
                return Some(c);
            }
            if self.has_const_entry(c, name) {
                break;
            }
            r = outer;
        }
        self.const_owner_from(self.crefs[cref as usize].0, name, false)
    }

    /// The class whose constant `name` is found from `c`: the first of its ancestors that has it
    /// (`strict`, as `c::name`: none if that is Object, unless `c` is Object); for a module (not
    /// `strict`) then Object and its ancestors (CRuby's rb_const_search).
    #[cold]
    #[inline(never)]
    pub(crate) fn const_owner_from(&self, c: ClassId, name: Sym, strict: bool) -> Option<ClassId> {
        if self.may_autoload(name) {
            return self.const_first(c, strict, |vm, a| vm.own_const(a, name).is_some());
        }
        self.const_first(c, strict, |vm, a| vm.classes[a.0 as usize].constants.contains_key(&name))
    }

    /// The first class of that order that `has` it.
    fn const_first(&self, c: ClassId, strict: bool, has: impl Fn(&Self, ClassId) -> bool) -> Option<ClassId> {
        let has = |a: &ClassId| has(self, *a);
        if let Some(a) = self.const_ancestors(c).into_iter().find(has) {
            return if strict && a == ClassId::OBJECT && c != ClassId::OBJECT { None } else { Some(a) };
        }
        if !strict && self.classes[c.0 as usize].is_module {
            return self.const_ancestors(ClassId::OBJECT).into_iter().find(has);
        }
        None
    }

    /// CRuby's rb_const_warn_if_deprecated: "constant A::B is deprecated" (category :deprecated); `site`: a syntactic reference.
    #[cold]
    #[inline(never)]
    pub(crate) fn warn_deprecated_const(&mut self, owner: Option<ClassId>, name: Sym, site: bool, top: usize) -> Result<()> {
        let Some(o) = owner else { return Ok(()) };
        if !self.classes[o.0 as usize].constants.is_deprecated(name) || !self.warn_cats[crate::builtins::DEPRECATED] {
            return Ok(());
        }
        // CRuby warns once per call site (its inline constant cache, invalidated per name), which garuby has no cache to follow.
        if site {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("warning of a deprecated constant ({}) at a constant reference with Warning[:deprecated] on", name.name()));
        }
        let owner = match self.class_name(o) {
            "" => self.anon_label(o),
            n => n.to_string(),
        };
        let text = if o == ClassId::OBJECT { format!("::{}", name.name()) } else { format!("{owner}::{}", name.name()) };
        self.warn_deprecated(format!("constant {text} is deprecated"), top)
    }

    /// The class holding `name` as a private constant, if `c::name` finds one.
    #[cold]
    #[inline(never)]
    fn private_const_owner(&self, c: ClassId, name: Sym) -> Option<ClassId> {
        let owner = self.const_entry_from(c, name, true)?;
        self.classes[owner.0 as usize].constants.is_private(name).then_some(owner)
    }

    #[cold]
    #[inline(never)]
    fn check_private_const(&mut self, c: ClassId, name: Sym) -> Result<()> {
        match self.private_const_owner(c, name) {
            Some(o) => {
                err_named(ClassId::NAME_ERROR, format!("private constant {}::{} referenced", crate::builtins::inspect_plain(self, Value::class(o)), name.name()), name, Value::class(o))
            }
            None => Ok(()),
        }
    }

    /// Makes Time, Dir and Random (with their stubs) if `name` is one of them: startup does not pay for them.
    #[cold]
    #[inline(never)]
    pub(crate) fn lazy_names(&mut self, name: Sym) -> bool {
        if self.refinement.is_none() && name.name() == "Refinement" {
            self.refinement_class();
            return true;
        }
        if self.lazy_made || !matches!(name.name().as_str(), "Time" | "Dir" | "Random" | "Rational" | "Complex" | "Encoding" | "EncodingError") {
            return false;
        }
        self.make_lazy_classes();
        true
    }

    /// All three at once, for `constants` / `const_get` and friends.
    #[cold]
    #[inline(never)]
    pub(crate) fn make_lazy_classes(&mut self) {
        if !self.lazy_made {
            self.lazy_made = true;
            // A program's own constant of the name (`Time = ...` before any lookup made ours) stays.
            let names = [intern("Time"), intern("Dir"), intern("Random"), intern("Rational"), intern("Complex"), intern("Encoding"), intern("EncodingError")];
            let own: Vec<(Sym, Value)> = names.iter().filter_map(|n| self.classes[ClassId::OBJECT.0 as usize].constants.get(n).map(|&v| (*n, v))).collect();
            crate::builtins::time_stub(self);
            // Built-in classes have no "previous definition" place (the line that happened to make them).
            for n in names {
                self.const_places.remove(&(ClassId::OBJECT, n));
            }
            for (n, v) in own {
                self.classes[ClassId::OBJECT.0 as usize].constants.insert(n, v);
            }
            self.consts_changed(None, false);
        }
    }

    /// Math (math.rs) and Thread with the Mutex family (thread.rs) are made at the first reference to one of their names.
    #[cold]
    #[inline(never)]
    fn lazy_lib_const(&mut self, name: Sym, top: usize) -> Option<Result<()>> {
        match name.name().as_str() {
            "Math" => {
                if self.classes[ClassId::OBJECT.0 as usize].constants.contains_key(&name) {
                    return None;
                }
                crate::math::define(self);
                return Some(Ok(()));
            }
            "SystemExit" | "SignalException" | "Interrupt" | "Signal" if !self.core_loaded(lazydefs::File::Ext) => return Some(self.load_core(lazydefs::File::Ext, top)),
            "Pathname" => return Some(crate::require::load_pathname(self, top)),
            "Ractor" => return Some(crate::require::load_source(self, "<internal:ractor>", include_bytes!("ractor.rb"), top).map(|_| ())),
            n if thread::NAMES.contains(&n) && !self.threads.made() => return Some(thread::make(self, top)),
            _ => return None,
        }
    }

    /// File::Constants (fileconst.rb) is loaded at the first reference to it or one of its names, in a File / IO scope.
    #[cold]
    #[inline(never)]
    pub(crate) fn lazy_file_const(&mut self, c: ClassId, name: Sym, top: usize) -> Result<Option<Value>> {
        if self.class_name(c) == "Process" && name.name().starts_with("CLOCK_") {
            // The others of Process::CLOCK_* (CLOCK_MONOTONIC is the prelude's, for its own use).
            let list = [("CLOCK_REALTIME", 0), ("CLOCK_PROCESS_CPUTIME_ID", 2), ("CLOCK_THREAD_CPUTIME_ID", 3), ("CLOCK_MONOTONIC_RAW", 4), ("CLOCK_REALTIME_COARSE", 5), ("CLOCK_MONOTONIC_COARSE", 6), ("CLOCK_BOOTTIME", 7)];
            for (n, v) in list {
                self.classes[c.0 as usize].constants.insert(intern(n), Value::fixnum(v).unwrap());
            }
            self.consts_changed(None, false);
            return Ok(self.const_from(c, name));
        }
        if self.class_name(c) == "File" && name.name() == "Stat" {
            crate::builtins::load_fileext(self, top)?;
            return Ok(self.const_from(c, name));
        }
        if self.class_name(c) == "Errno" {
            let n = name.name();
            return Ok(crate::builtins::errno_class_named(self, &n).map(Value::class));
        }
        if self.class_name(c) == "Process" && name.name() == "Waiter" && !self.threads.made() {
            thread::make(self, top)?;
            return Ok(self.const_from(c, name));
        }
        if self.class_name(c) == "IO" && IO_RB_CONSTS.contains(&name.name().as_str()) || self.class_name(c) == "Process" && PROCESS_CONSTS.contains(&name.name().as_str()) {
            crate::stdio::load_io(self, top)?;
            return Ok(self.const_from(c, name));
        }
        if self.file_const_loaded || !FILE_CONSTS.contains(&name.name().as_str()) {
            return Ok(None);
        }
        let n = self.class_name(c);
        if n != "File" && n != "IO" {
            return Ok(None);
        }
        self.file_const_loaded = true;
        crate::require::load_source(self, "<internal:fileconst>", include_bytes!("fileconst.rb"), top)?;
        Ok(self.const_from(c, name))
    }

    /// A constant made at its first reference, else `const_missing` with the error `e`.
    #[cold]
    #[inline(never)]
    fn lazy_const(&mut self, c: ClassId, name: Sym, e: Box<RubyError>, top: usize) -> Result {
        if let Some(v) = self.lazy_file_const(c, name, top)? {
            return Ok(v);
        }
        if self.lazy_object_const(name, top)? {
            return self.classes[ClassId::OBJECT.0 as usize].constants.get(&name).copied().ok_or(e);
        }
        self.const_missing(c, name, e, top)
    }

    /// Makes the constant `name` of Object if it is one made at its first reference and not made
    /// yet (`lazy_pending`): `TOPLEVEL_BINDING` (the Binding class is not made at boot,
    /// docs/eval.md 8 E4), Time, Dir, Random, Math, Mutex, ...
    #[cold]
    #[inline(never)]
    pub(crate) fn lazy_object_const(&mut self, name: Sym, top: usize) -> Result<bool> {
        if self.lazy_names(name) {
            return Ok(true);
        }
        if !self.lazy_pending(name) {
            return Ok(false);
        }
        match name.name().as_str() {
            "FileTest" => crate::builtins::load_fileext(self, top)?,
            "ARGF" => {
                crate::stdio::load_io(self, top)?;
                crate::require::load_source(self, "<internal:argf>", include_bytes!("argf.rb"), top).map(|_| ())?
            }
            "ObjectSpace" => {
                weak::define(self);
                crate::require::load_source(self, "<internal:objspace>", include_bytes!("objspace.rb"), top).map(|_| ())?
            }
            // CRuby has RbConfig at boot (rubygems loads it); here the first reference requires it.
            "RbConfig" => crate::require::require(self, "rbconfig", None, top).map(|_| ())?,
            "Binding" => crate::binding::make_class(self),
            "TOPLEVEL_BINDING" => {
                let v = crate::binding::toplevel(self);
                self.classes[ClassId::OBJECT.0 as usize].constants.insert(name, v);
                self.consts_changed(Some(name), false);
            }
            _ => self.lazy_lib_const(name, top).unwrap_or(Ok(()))?,
        }
        Ok(true)
    }

    /// `c::name` is a constant that its first reference makes: Object's and File's / IO's.
    #[cold]
    fn lazy_pending_in(&self, c: ClassId, name: Sym) -> bool {
        match self.class_name(c) {
            _ if c == ClassId::OBJECT => self.lazy_pending(name),
            "Process" if name.name() == "Waiter" => !self.threads.made(),
            "Enumerator" => match name.name().as_str() {
                "Chain" | "ArithmeticSequence" => !self.core_loaded(lazydefs::File::Enumx),
                "Lazy" => !self.core_loaded(lazydefs::File::Lazy),
                _ => false,
            },
            "Thread" => matches!(name.name().as_str(), "Mutex" | "ConditionVariable" | "Queue" | "SizedQueue") && self.lazy_pending(name),
            "Process" if PROCESS_CONSTS.contains(&name.name().as_str()) => !crate::stdio::io_rb_loaded(self),
            "Process" => name.name().starts_with("CLOCK_") && name.name() != "CLOCK_MONOTONIC" && !self.classes[c.0 as usize].constants.contains_key(&name),
            "IO" if IO_RB_CONSTS.contains(&name.name().as_str()) => !crate::stdio::io_rb_loaded(self),
            "File" if name.name() == "Stat" => !self.classes[c.0 as usize].constants.contains_key(&name),
            "File" | "IO" => !self.file_const_loaded && FILE_CONSTS.contains(&name.name().as_str()) && !(self.class_name(c) == "IO" && name.name() == "Constants"),
            _ => false,
        }
    }

    /// Object's constant `name` is one that its first reference makes, and that is still to come
    /// (`defined?` and `const_defined?` are true of it).
    #[cold]
    pub(crate) fn lazy_pending(&self, name: Sym) -> bool {
        let made = |n: Sym| self.classes[ClassId::OBJECT.0 as usize].constants.contains_key(&n);
        match name.name().as_str() {
            "Math" | "ObjectSpace" | "FileTest" | "ARGF" | "RbConfig" | "TOPLEVEL_BINDING" | "Binding" | "Pathname" | "Ractor" => !made(name),
            "SystemExit" | "SignalException" | "Interrupt" | "Signal" => !self.core_loaded(lazydefs::File::Ext),
            n if thread::NAMES.contains(&n) => !self.threads.made(),
            _ => false,
        }
    }

    /// As CRuby's rb_const_missing: a `const_missing` the program defined gets the name, else `e`.
    #[cold]
    pub(crate) fn const_missing(&mut self, c: ClassId, name: Sym, e: Box<RubyError>, top: usize) -> Result {
        match self.lookup(self.class_of(Value::class(c)), intern("const_missing")) {
            Some(m) => self.call(m, Value::class(c), &[Value::symbol(name)], NO_BLOCK, top),
            None => Err(e),
        }
    }

    /// `name` in the scope `cref`: the classes around, innermost first, then the ancestors of
    /// the innermost.
    fn lookup_const(&self, cref: Cref, name: Sym) -> Result {
        let mut r = cref;
        while r != 0 {
            let (c, outer) = self.crefs[r as usize];
            if let Some(v) = self.own_const(c, name) {
                return Ok(v);
            }
            // An entry that gave nothing ends the search of the scopes around (vm_get_ev_const).
            if self.has_const_entry(c, name) {
                break;
            }
            r = outer;
        }
        let head = self.crefs[cref as usize].0;
        match self.const_in_ancestors(head, name) {
            Some(v) => Ok(v),
            None if head == ClassId::OBJECT => err_named(ClassId::NAME_ERROR, format!("uninitialized constant {}", name.name()), name, Value::class(head)),
            None => err_named(ClassId::NAME_ERROR, format!("uninitialized constant {}::{}", self.class_display(head), name.name()), name, Value::class(head)),
        }
    }

    /// The class or module that `scope::` names.
    fn scope_class(&self, scope: Value) -> Result<ClassId> {
        match scope.kind() {
            Kind::Class(c) => Ok(c),
            _ => {
                let s = crate::builtins::inspect_plain(self, scope);
                err(ClassId::TYPE_ERROR, format!("{s} is not a class/module"))
            }
        }
    }

    /// The classes and modules a method is looked up in for an instance of `c`, in order.
    pub(crate) fn ancestors(&self, c: ClassId) -> Vec<ClassId> {
        // (room for most: `super` makes one each time)
        let mut out = Vec::with_capacity(16);
        let mut class = Some(c);
        while let Some(c) = class {
            let k = &self.classes[c.0 as usize];
            out.extend(&k.prepends);
            out.push(c);
            out.extend(&k.includes);
            class = k.superclass;
        }
        out
    }

    /// `Module#const_source_location`: `None` if there is no such constant, `Some(None)` for a
    /// builtin one (no place), else the file and line of its (last) assignment.
    pub(crate) fn const_source_location(&self, c: ClassId, name: Sym, inherit: bool) -> Option<Option<(String, u32)>> {
        // (each class before its prepends, the superclasses too: CRuby's rb_const_location_from
        // is not rb_const_search)
        let mut from = if inherit { self.const_order(c, true) } else { vec![c] };
        if inherit && self.classes[c.0 as usize].is_module {
            from.extend(self.const_order(ClassId::OBJECT, true));
        }
        let k = from.into_iter().find(|&a| self.has_const_entry(a, name))?;
        Some(self.pending_place(k, name).as_ref().or_else(|| self.const_places.get(&(k, name))).map(|&(file, line)| (self.files[file as usize].clone(), line)))
    }

    /// The classes and modules a constant is looked up in from `c`: `c` before its own prepends
    /// (CRuby looks from the class, not its origin), a superclass after its own.
    pub(crate) fn const_ancestors(&self, c: ClassId) -> Vec<ClassId> { self.const_order(c, false) }

    /// `own_first`: a superclass before its prepends too, as CRuby walks the classes for
    /// `const_source_location`, `constants` and `defined?(A::B)`.
    pub(crate) fn const_order(&self, c: ClassId, own_first: bool) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut class = Some(c);
        while let Some(c) = class {
            let k = &self.classes[c.0 as usize];
            if own_first || out.is_empty() {
                out.push(c);
                out.extend(&k.prepends);
            } else {
                out.extend(&k.prepends);
                out.push(c);
            }
            out.extend(&k.includes);
            class = k.superclass;
        }
        out
    }

    /// The modules `m` brings when mixed in: its prepends, itself, its includes (all expanded).
    fn mixin_chain(&self, m: ClassId) -> Vec<ClassId> {
        let k = &self.classes[m.0 as usize];
        k.prepends.iter().copied().chain(std::iter::once(m)).chain(k.includes.iter().copied()).collect()
    }

    /// `include m` (`prepend m`) into `c`, with the modules `m` mixes in, as CRuby's
    /// include_modules_at: a module already in the ancestors (for prepend: already prepended) is
    /// skipped; one already in `c`'s own list moves the insertion point after it.  A module that
    /// gets `m` also gets it in what already mixes the module in (Ruby 3.0's propagation).
    #[cold]
    #[inline(never)]
    pub(crate) fn mix_in(&mut self, c: ClassId, m: ClassId, prepend: bool) -> Result<()> {
        let chain = self.mixin_chain(m);
        if chain.contains(&c) {
            return err(ClassId::ARGUMENT_ERROR, if prepend { "cyclic prepend detected" } else { "cyclic include detected" });
        }
        if self.track_defs {
            self.hold_running(&chain);
            self.mixin_time += 1;
        }
        self.insert_mixins(c, &chain, 0, prepend, true);
        if self.classes[c.0 as usize].is_module {
            for k in 0..self.classes.len() {
                let k = ClassId(k as u32);
                if k == c {
                    continue;
                }
                let kc = &self.classes[k.0 as usize];
                // (a prepend goes before the ones `c` has already, which `k` has before `c`)
                let at = |list: &[ClassId], i: usize| {
                    if !prepend {
                        return i + 1;
                    }
                    self.classes[c.0 as usize].prepends.iter().filter_map(|p| list.iter().position(|x| x == p)).filter(|&j| j < i).min().unwrap_or(i)
                };
                if let Some(i) = kc.includes.iter().position(|&x| x == c) {
                    // (an `include` that `k` has already from there on is not passed on: rb_include_module)
                    if !prepend && (kc.includes[i..].contains(&m) || kc.superclass.is_some_and(|s| self.subclass_of(s, m))) {
                        continue;
                    }
                    let at = at(&kc.includes, i);
                    self.insert_mixins(k, &chain, at, false, !prepend);
                } else if let Some(i) = kc.prepends.iter().position(|&x| x == c) {
                    let at = at(&kc.prepends, i);
                    self.insert_mixins(k, &chain, at, true, false);
                }
            }
        }
        self.serial += 1;
        self.consts_changed(None, false);
        if self.jit.has_deps() {
            self.jit_methods_changed(None);
        }
        let before = self.redefined;
        self.update_redefined_for(c, &chain);
        if !self.jit.redef_deps.is_empty() {
            self.jit_bops_redefined(&before);
        }
        Ok(())
    }

    /// Inserts `chain` into the includes (prepends) of `c` from the index `at`.  `search_super`
    /// (an `include`): a module `c`'s superclasses have is skipped; not for a `prepend` that is
    /// passed on from a module (CRuby's include_modules_at: it then looks no further than `c`'s
    /// own prepends).
    fn insert_mixins(&mut self, c: ClassId, chain: &[ClassId], mut at: usize, prepend: bool, search_super: bool) {
        let sup = self.classes[c.0 as usize].superclass;
        let in_supers = |vm: &Self, x: ClassId| sup.is_some_and(|s| vm.subclass_of(s, x));
        for &x in chain {
            let k = &self.classes[c.0 as usize];
            let (list, other) = if prepend { (&k.prepends, &k.includes) } else { (&k.includes, &k.prepends) };
            if let Some(i) = list.iter().position(|&y| y == x) {
                at = at.max(i + 1);
                continue;
            }
            if !prepend && (other.contains(&x) || search_super && in_supers(self, x)) {
                continue;
            }
            let k = &mut self.classes[c.0 as usize];
            let list = if prepend { &mut k.prepends } else { &mut k.includes };
            list.insert(at, x);
            if self.track_defs {
                self.mixin_times.insert((c, x, prepend), self.mixin_time);
            }
            const_changed();
            at += 1;
        }
    }

    /// `Module#ancestors`.
    pub(crate) fn ancestor_list(&self, c: ClassId) -> Vec<ClassId> { self.ancestors(c) }

    /// Is `c` the class or module `of`, or does it inherit, include or prepend it?
    pub(crate) fn subclass_of(&self, c: ClassId, of: ClassId) -> bool {
        let mut class = Some(c);
        // (a class is no one's mixin)
        if !self.classes[of.0 as usize].is_module {
            while class.is_some_and(|c| c != of) {
                class = class.and_then(|c| self.classes[c.0 as usize].superclass);
            }
            return class.is_some();
        }
        while let Some(c) = class {
            let k = &self.classes[c.0 as usize];
            if c == of || k.includes.contains(&of) || k.prepends.contains(&of) {
                return true;
            }
            class = self.classes[c.0 as usize].superclass;
        }
        false
    }

    /// The TypeError of `class name` / `module name` where `under::name` is something else.
    #[cold]
    fn not_reopened<T>(&self, under: ClassId, name: Sym, what: &str) -> Result<T> {
        let n = name.name();
        let place = self.const_places.get(&(under, name)).map_or(":".to_string(), |&(file, line)| format!("{}:{line}", self.files[file as usize]));
        err(ClassId::TYPE_ERROR, format!("{n} is not a {what}\n{place}: previous definition of {n} was here"))
    }

    /// `module name` in `under`: the module, new or existing.
    fn open_module(&mut self, under: ClassId, name: Sym, top: usize) -> Result<ClassId> {
        // `module Math` reopens the Math of CRuby: make ours first (not inside an internal source).
        if under == ClassId::OBJECT && self.internal_load == 0 {
            self.lazy_lib_const(name, top).transpose()?;
        }
        match self.const_to_reopen(under, name, top)?.map(|v| v.kind()) {
            Some(Kind::Class(c)) if self.classes[c.0 as usize].is_module => Ok(c),
            Some(_) => self.not_reopened(under, name, "module"),
            None => {
                let c = self.new_class(under, name, None, true);
                self.const_added(under, name, top)?;
                Ok(c)
            }
        }
    }

    /// `class name < superclass` (`superclass` is nil if none was written): the class, new or existing.
    /// A new one is given to its superclass's `inherited` (registers from `top` are free).
    #[cold]
    #[inline(never)]
    fn open_class(&mut self, under: ClassId, name: Sym, superclass: Value, top: usize) -> Result<ClassId> {
        let sup = match superclass.kind() {
            Kind::Nil => None,
            Kind::Class(c) if self.classes[c.0 as usize].is_singleton => return err(ClassId::TYPE_ERROR, "can't make subclass of singleton class"),
            Kind::Class(ClassId::CLASS) => return err(ClassId::TYPE_ERROR, "can't make subclass of Class"),
            Kind::Class(c) if !self.classes[c.0 as usize].is_module => Some(c),
            _ => {
                let given = self.class_display(self.real_class(self.class_of(superclass)));
                return err(ClassId::TYPE_ERROR, format!("superclass must be an instance of Class (given an instance of {given})"));
            }
        };
        if under == ClassId::OBJECT {
            self.lazy_names(name);
            if self.internal_load == 0 {
                self.lazy_lib_const(name, top).transpose()?;
            }
        }
        match self.const_to_reopen(under, name, top)?.map(|v| v.kind()) {
            Some(Kind::Class(c)) if !self.classes[c.0 as usize].is_module => {
                if sup.is_some() && sup != self.classes[c.0 as usize].superclass {
                    return err(ClassId::TYPE_ERROR, format!("superclass mismatch for class {}", name.name()));
                }
                Ok(c)
            }
            Some(_) => self.not_reopened(under, name, "class"),
            None => {
                let sup = sup.unwrap_or(ClassId::OBJECT);
                let c = self.new_class(under, name, Some(sup), false);
                self.const_added(under, name, top)?;
                self.hook(Value::class(sup), INHERITED, Value::class(c), top)?;
                Ok(c)
            }
        }
    }

    /// `recv.name(arg)` of a hook (`inherited`, `included`, ...), unless it is the builtin that
    /// does nothing.
    #[cold]
    #[inline(never)]
    pub(crate) fn hook(&mut self, recv: Value, name: &str, arg: Value, top: usize) -> Result<()> {
        // (a part of the core made at its first use has been there for the program)
        if self.internal_load > 0 {
            return Ok(());
        }
        gc_point!(self, recv, arg);
        match self.lookup(self.class_of(recv), intern(name)) {
            Some(Method::Builtin(f, ..)) if std::ptr::fn_addr_eq(f, nop_hook as Builtin) => Ok(()),
            Some(m) => self.call(m, recv, &[arg], NO_BLOCK, top).map(|_| ()),
            None => Ok(()),
        }
    }

    /// A method `mid` was added to `c`: `c.method_added(:mid)`, or for a singleton class
    /// `obj.singleton_method_added(:mid)` (CRuby's method_added in vm_method.c).  Nothing
    /// before a program defines one of them.
    #[inline]
    pub(crate) fn method_added(&mut self, c: ClassId, mid: Sym, top: usize) -> Result<()> { self.method_hook(c, mid, METHOD_ADDED, top) }

    /// A program has defined a method `name` (one of `insn::HOOKS`) somewhere.
    #[inline]
    pub(crate) fn hooked(&self, name: Sym) -> bool { self.hooks != 0 && self.internal_load == 0 && crate::insn::hook_index(name).is_some_and(|i| self.hooks & 1 << i != 0) }

    /// `method_added`, `method_removed`, `method_undefined` (`hook`), whose names for a singleton class follow them.
    #[inline]
    pub(crate) fn method_hook(&mut self, c: ClassId, mid: Sym, hook: Sym, top: usize) -> Result<()> {
        if self.hooks >> crate::insn::hook_index(hook).unwrap() & 3 != 0 { self.call_method_hook(c, mid, hook, top) } else { Ok(()) }
    }

    #[cold]
    #[inline(never)]
    fn call_method_hook(&mut self, c: ClassId, mid: Sym, hook: Sym, top: usize) -> Result<()> {
        let k = &self.classes[c.0 as usize];
        if !k.is_singleton {
            return self.hook(Value::class(c), &hook.name(), Value::symbol(mid), top);
        }
        match self.attached_object(c) {
            Some(obj) => self.hook(obj, &Sym(hook.0 + 1).name(), Value::symbol(mid), top),
            None => Ok(()),
        }
    }

    /// What the singleton class `c` is of.  It does not keep an object: the heap has the one of that class.
    pub(crate) fn attached_object(&self, c: ClassId) -> Option<Value> {
        match self.classes[c.0 as usize].attached {
            Some(a) => Some(Value::class(a)),
            None => self.heap.find_of_class(c),
        }
    }

    /// `c` is a singleton class with a method, an `extend`ed or a prepended module.
    fn singleton_in_use(&self, c: ClassId) -> bool {
        let k = &self.classes[c.0 as usize];
        k.is_singleton && (!k.includes.is_empty() || !k.prepends.is_empty() || self.methods.keys().any(|&(m, _)| m == c))
    }

    /// How a receiver is named in a NoMethodError: `nil`, `main`, `class Foo`, `an instance of Foo`.
    pub(crate) fn whom(&self, recv: Value) -> String {
        if let Some((prefix, c)) = self.whom_class(recv) {
            return format!("{prefix}{}", self.class_display(c));
        }
        match recv.kind() {
            Kind::Nil => "nil".into(),
            Kind::True => "true".into(),
            Kind::False => "false".into(),
            _ if recv == self.main => "main".into(),
            _ => crate::builtins::addr_to_s(self, recv),
        }
    }

    /// The class or module a NoMethodError names the receiver by, and the words before it.
    fn whom_class(&self, recv: Value) -> Option<(&'static str, ClassId)> {
        match recv.kind() {
            Kind::Nil | Kind::True | Kind::False => None,
            _ if recv == self.main => None,
            Kind::Class(c) if self.classes[c.0 as usize].is_module => Some(("module ", c)),
            Kind::Class(c) => Some(("class ", c)),
            // An object with a singleton class is shown as `#<Foo:0x...>`.
            // (garuby makes an empty singleton class lazily, e.g. for `instance_exec`, where CRuby has none: only a used one counts.)
            _ if recv.is_object() && self.singleton_in_use(self.class_of(recv)) => None,
            _ => Some(("an instance of ", self.real_class(self.class_of(recv)))),
        }
    }

    /// `missing_error`, naming the receiver's class by its `name`, else `inspect`, in Ruby when a
    /// program redefined them (CRuby's name_err_mesg_to_str; errors in them are dropped).
    #[cold]
    #[inline(never)]
    pub(crate) fn missing_error_named<T>(&mut self, recv: Value, mid: Sym, why: Missing, top: usize) -> Result<T> {
        let Some((prefix, c)) = self.whom_class(recv) else { return self.missing_error(recv, mid, why) };
        let cv = Value::class(c);
        let meta = self.class_of(cv);
        let builtin = |m: Option<Method>, s: &str| matches!(m, Some(Method::Builtin(_, _, ClassId::MODULE, n)) if n == intern(s));
        let name = self.lookup(meta, intern("name"));
        let inspect = self.lookup(meta, intern("inspect"));
        // `name` raising NoMethodError for this class again would come back here: the plain name then.
        if (builtin(name, "name") && (builtin(inspect, "inspect") || !self.class_name(c).is_empty())) || self.ec.naming {
            return self.missing_error(recv, mid, why);
        }
        self.ec.naming = true;
        let r = self.push_root(recv);
        let mut s = name.map(|m| self.call(m, cv, &[], NO_BLOCK, top));
        self.keep_kill(&s);
        if !matches!(s, Some(Ok(v)) if v != Value::NIL) {
            s = inspect.map(|m| self.call(m, cv, &[], NO_BLOCK, top));
            self.keep_kill(&s);
        }
        self.ec.naming = false;
        let recv = self.root(r);
        self.pop_root();
        let who = match s {
            Some(Ok(v)) if self.string_bytes(v).is_some() => String::from_utf8_lossy(self.string_bytes(v).unwrap()).into_owned(),
            _ => self.anon_label(c),
        };
        self.missing_error_whom(recv, mid, why, format!("{prefix}{who}"))
    }

    /// The method `mid` of `recv`, or the NoMethodError (no `method_missing`).
    pub(crate) fn find_method(&self, recv: Value, mid: Sym) -> Result<Method> {
        if let Some(m) = self.lookup(self.class_of(recv), mid) {
            return Ok(m);
        }
        self.missing_error(recv, mid, Missing::NoEntry)
    }

    /// The error of the default `method_missing` (CRuby's raise_method_missing).
    #[cold]
    #[inline(never)]
    pub(crate) fn missing_error<T>(&self, recv: Value, mid: Sym, why: Missing) -> Result<T> { self.missing_error_whom(recv, mid, why, self.whom(recv)) }

    fn missing_error_whom<T>(&self, recv: Value, mid: Sym, why: Missing, whom: String) -> Result<T> {
        let name = mid.name();
        match why {
            Missing::Vcall => err_named(ClassId::NAME_ERROR, format!("undefined local variable or method '{name}' for {whom}"), mid, recv),
            Missing::NoEntry => err_named(ClassId::NO_METHOD_ERROR, format!("undefined method '{name}' for {whom}"), mid, recv),
            Missing::Private => err_named(ClassId::NO_METHOD_ERROR, format!("private method '{name}' called for {whom}"), mid, recv),
            Missing::Protected => err_named(ClassId::NO_METHOD_ERROR, format!("protected method '{name}' called for {whom}"), mid, recv),
            Missing::Super => err_named(ClassId::NO_METHOD_ERROR, format!("super: no superclass method '{name}' for {whom}"), mid, recv),
        }
    }

    /// A call of `mid` on `recv` that found no method it may call: `recv.method_missing(:mid,
    /// *args, &blk)`, or the error if that is the default one (CRuby's method_missing in
    /// vm_eval.c).
    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn method_missing(&mut self, recv: Value, mid: Sym, args: &[Value], blk: Blk, kw: bool, top: usize, why: Missing) -> Result {
        self.ec.missing_reason = why;
        let mm = self.missing_sym;
        match self.send_lookup(self.class_of(recv), mm) {
            Some(m) if mid != mm && !matches!(m, Method::Builtin(_, _, ClassId::BASIC_OBJECT, s) if s == mm) => {
                let mut argv = Vec::with_capacity(args.len() + 1);
                argv.push(Value::symbol(mid));
                argv.extend_from_slice(args);
                self.call_kw(m, recv, &argv, blk, kw, top)
            }
            _ => self.missing_error_named(recv, mid, why, top),
        }
    }

    /// The methods of an IO, of File, Dir, Time or Encoding are not made until a call of one
    /// (the builtin `method_missing` of the class): makes them, for `method` and `respond_to?`.
    #[cold]
    #[inline(never)]
    pub(crate) fn load_stubbed(&mut self, v: Value, mid: Sym, top: usize) -> Result<()> {
        let mm = intern("method_missing");
        match self.lookup_entry(self.class_of(v), mm) {
            // (the implicit conversions are asked of any object)
            Some((Method::Builtin(..), _, owner)) if owner != ClassId::BASIC_OBJECT && !mid.name().starts_with("to_") => self.send(v, mm, &[Value::symbol(intern("object_id"))], top).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// The program defined the method `mid` of `c`.
    pub(crate) fn user_defined(&self, c: ClassId, mid: Sym) -> bool { self.user_defs.contains_key(&(c, mid)) }

    /// The method `mid` of `v` is one the program defined.
    pub(crate) fn program_defines(&self, v: Value, mid: Sym) -> bool { self.lookup_entry(self.class_of(v), mid).is_some_and(|(_, _, c)| self.user_defs.contains_key(&(c, mid))) }

    /// The method `mid` of instances of `c`.
    pub(crate) fn lookup(&self, c: ClassId, mid: Sym) -> Option<Method> { self.lookup_entry(c, mid).map(|e| e.0) }

    /// The method `mid` of instances of `c`, its visibility, and the class or module whose
    /// entry gave the visibility.
    pub(crate) fn lookup_entry(&self, c: ClassId, mid: Sym) -> Option<(Method, Visibility, ClassId)> {
        let mut vis = None;
        let mut class = Some(c);
        // (most names are of no file that is still to load)
        let lazy = self.lazy.defines(mid);
        while let Some(c) = class {
            let kc = &self.classes[c.0 as usize];
            for k in kc.prepends.iter().copied().chain(std::iter::once(c)).chain(kc.includes.iter().copied()) {
                match if lazy { self.entry_at(k, mid) } else { self.methods.get(&(k, mid)).copied() } {
                    None => {}
                    Some(Method::Undef) => return None,
                    Some(m) => {
                        let v = *vis.get_or_insert_with(|| (self.entry_visibility(k, mid, m), k));
                        if !matches!(m, Method::ZSuper) {
                            return Some((m, v.0, v.1));
                        }
                    }
                }
            }
            class = self.classes[c.0 as usize].superclass;
        }
        None
    }

    /// The default visibility of the frame `home`.
    pub(crate) fn default_visibility(&self, home: u64) -> DefaultVisibility {
        self.default_visibility.iter().rev().find(|e| e.0 == home).map_or(DefaultVisibility::Of(Visibility::Public), |e| e.1)
    }

    /// `private` (and the others) without arguments, called from the frame `home`.
    pub(crate) fn set_default_visibility(&mut self, home: u64, v: DefaultVisibility) {
        match self.default_visibility.iter_mut().rev().find(|e| e.0 == home) {
            Some(e) => e.1 = v,
            None => self.default_visibility.push((home, v, self.fibers.current())),
        }
    }

    /// A class body ended: drops the default visibilities of the frames made since the frame
    /// serial was `since`.  Only those this fiber made: a class body may be suspended in another.
    #[cold]
    #[inline(never)]
    fn end_default_visibility(&mut self, since: u64) {
        let cur = self.fibers.current();
        self.default_visibility.retain(|e| e.0 <= since || e.2 != cur);
    }

    /// `Kernel#block_given?`: the Ruby frame nearest below the builtin running was given a block
    /// (in a block, its method was; CRuby's rb_f_block_given_p).
    pub(crate) fn caller_block_given(&self) -> bool { self.ec.frames.iter().rev().skip(1).find(|f| f.flags & BUILTIN == 0).is_some_and(|f| f.blk != NO_BLOCK) }

    /// The source file (`Vm::files`) of the Ruby frame nearest below the builtin running.
    pub(crate) fn caller_file(&self) -> Option<u32> { self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map(|f| self.codes[f.func.0 as usize].file) }


    /// The locals of `func` for `binding` (none for the prelude's functions).
    pub(crate) fn scope_info(&self, func: FuncId) -> Option<&crate::compile::ScopeInfo> {
        let func = self.home(func);
        self.unit_of(func)?.scopes.get(&func.0)
    }

    /// `Kernel#binding`: what a Binding keeps of the Ruby frame nearest below the builtin running
    /// (docs/eval.md 3.2).
    /// Its `blk` is nil: `caller_block` is the frame's block, to make a Proc of.
    pub(crate) fn caller_binding(&self) -> Option<crate::heap::BindingData> { Some(self.frame_binding(self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0)?)) }

    /// The block of the Ruby frame nearest below the builtin running (`block_to_proc` makes it a Proc).
    pub(crate) fn caller_block(&self) -> Blk { self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(NO_BLOCK, |f| self.real_blk(f)) }

    /// `TOPLEVEL_BINDING` (docs/eval.md 8 E4): the main script's top level.  Its frame, if it
    /// runs in this context; else (before the script, in a Fiber) no environment, only the names.
    pub(crate) fn toplevel_binding(&self) -> crate::heap::BindingData {
        let main = self.units.iter().find(|u| u.file == crate::compile::SCRIPT).map(|u| u.main);
        match self.ec.frames.iter().find(|f| Some(f.func) == main) {
            // `return` in its eval ends the script (CRuby too).
            Some(f) => crate::heap::BindingData { line: 0, ..self.frame_binding(f) },
            None => {
                let func = main.unwrap_or(self.units[0].main);
                crate::heap::BindingData { env: Value::NIL, self_v: self.main, blk: Value::NIL, func, cref: 0, method: None, home: 0, file: self.codes[func.0 as usize].file, line: 0 }
            }
        }
    }

    fn frame_binding(&self, f: &Frame) -> crate::heap::BindingData {
        let code = &self.codes[f.func.0 as usize];
        let env = match self.scope_info(f.func).and_then(|s| s.env_reg) {
            Some(r) => self.ec.regs[f.base as usize + r as usize],
            // A block without its own environment sees the one it was made in (`invoke_block`).
            None if code.nenv > 0 => self.ec.regs[(f.base + code.nregs) as usize],
            None => Value::NIL,
        };
        let line = code.lines[(f.pc as usize).saturating_sub(1)];
        crate::heap::BindingData { env, self_v: self.ec.regs[f.base as usize], blk: Value::NIL, func: f.func, cref: f.cref, method: f.method(), home: f.home, file: code.file, line }
    }

    /// `Module.nesting`: the lexical scopes of the Ruby frame nearest below the builtin running,
    /// innermost first (not the top level).
    pub(crate) fn caller_nesting(&self) -> Vec<ClassId> {
        let mut r = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref);
        let mut v = Vec::new();
        // An `eval` scope (`class_eval { }`) copies the lexical one it runs in: nesting is that one's.
        while self.eval_scopes.contains_key(&r) {
            r = self.eval_scope_lexical(r).unwrap_or_else(|| self.eval_index.iter().find(|&(_, &e)| e == r).map_or(0, |(&(_, lexical), _)| lexical));
        }
        while !self.is_top_scope(r) {
            let (c, outer) = self.crefs[r as usize];
            v.push(self.string_scopes.get(&r).map_or(c, |s| s.nest));
            r = outer;
        }
        v
    }

    pub(crate) fn global(&self, name: Sym) -> Value { self.globals.get(&name).copied().unwrap_or(Value::NIL) }
    pub(crate) fn set_global(&mut self, name: Sym, v: Value) { self.globals.insert(name, v); }

    /// The home of the frame that called the builtin running (a block's is its method's).
    /// The class `alias` / `undef` act on in the calling Ruby frame (`SetMethodAlias`'s).
    pub(crate) fn caller_definee(&self) -> Result<ClassId> {
        let cref = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| f.cref);
        self.definee(cref)
    }
    pub(crate) fn caller_home(&self) -> u64 { self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(0, |f| self.visibility_scope(f)) }

    /// What the default visibility of `def` in the frame `f` is kept by: its method's frame, or
    /// the `eval` scope it runs in (a `Class.new` block starts public, as a class body).
    fn visibility_scope(&self, f: &Frame) -> u64 {
        if self.eval_scopes.contains_key(&f.cref) || (!self.string_scopes.is_empty() && self.string_scopes.contains_key(&f.cref)) { EVAL_SCOPE | f.cref as u64 } else { f.home }
    }

    /// `private :mid` (and the others) in `c`: an inherited method gets an entry of its own
    /// (a module looks in Object too, as CRuby's rb_export_method).
    #[cold]
    #[inline(never)]
    pub(crate) fn set_visibility(&mut self, c: ClassId, mid: Sym, vis: Visibility, top: usize) -> Result<()> {
        let is_module = self.classes[c.0 as usize].is_module;
        self.settle(c, mid, top)?;
        let Some(old) = self.lookup_origin(c, mid) else {
            let what = if is_module { "module" } else { "class" };
            return err(ClassId::NAME_ERROR, format!("undefined method '{}' for {what} '{}'", mid.name(), self.class_label(c)));
        };
        let added = !self.methods.contains_key(&(c, mid));
        if added {
            self.methods.insert((c, mid), Method::ZSuper);
        }
        self.put_visibility(c, mid, vis);
        // The fast paths of the `opt_*` ops do not check the visibility.
        self.methods_changed(Some(mid));
        // CRuby adds an entry (and calls the hook) only for an inherited method of another visibility.
        if added && old != vis {
            self.method_added(c, mid, top)?;
        }
        Ok(())
    }

    /// The visibility of the method `private :mid` in `c` is about: not one of the modules prepended to `c` (CRuby's
    /// rb_export_method looks from the origin).
    fn lookup_origin(&self, c: ClassId, mid: Sym) -> Option<Visibility> {
        let k = &self.classes[c.0 as usize];
        if k.prepends.is_empty() || self.refined_class(c).is_some() {
            return self.lookup_from(c, mid).map(|e| e.1);
        }
        for &m in std::iter::once(&c).chain(&k.includes) {
            match self.entry_at(m, mid) {
                None => {}
                Some(Method::Undef) => return None,
                Some(e) => return Some(self.entry_visibility(m, mid, e)),
            }
        }
        let above = if k.is_module { Some(ClassId::OBJECT) } else { k.superclass };
        above.and_then(|s| self.lookup_entry(s, mid)).map(|e| e.1)
    }

    fn put_visibility(&mut self, c: ClassId, mid: Sym, vis: Visibility) {
        if vis == Visibility::Public {
            self.visibility.remove(&(c, mid));
        } else {
            self.visibility.insert((c, mid), vis);
        }
    }

    /// `Kernel.puts`, `Kernel.format`: the functions of Kernel are public methods of the module too.
    #[cold]
    pub(super) fn kernel_function(&self, class: ClassId, owner: ClassId, mid: Sym) -> bool { self.classes[ClassId::KERNEL.0 as usize].meta == Some(class) && owner == ClassId::KERNEL && !self.kernel_gone.contains(&mid) && !self.user_defined(owner, mid) && !mid.name().starts_with("__") }

    /// The method a send site calls when its inline cache misses: a private method only
    /// without a receiver (or with `self`), a protected one only from an instance of its
    /// class or module (not cached: that depends on `self`).  None: `Method::Missing`, not
    /// cached either.
    #[cold]
    #[inline(never)]
    fn send_miss(&mut self, class: ClassId, site: u32, base: usize) -> Method {
        let s = self.sites[site as usize];
        if s.form.refined() {
            return self.send_miss_refined(class, s, base);
        }
        if self.jit.opts.on {
            self.jit_saw_class(site, class);
        }
        // (a site of several classes comes here at each change of them)
        let Some((m, vis)) = self.send_entry(class, s.mid) else {
            let m = Method::Missing(s.mid, if s.form.vcall() { Missing::Vcall } else { Missing::NoEntry });
            // (a definition, an `include` or a load changes the serial)
            self.caches[site as usize] = Cache { serial: self.serial, class, method: m, fast: 0, nargs: 0, args: 0 };
            return m;
        };
        match vis {
            Visibility::Private if !s.fcall => {
                let owner = self.lookup_entry(class, s.mid).expect("the method found").2;
                if !self.kernel_function(class, owner, s.mid) {
                    return Method::Missing(s.mid, Missing::Private);
                }
            }
            Visibility::Protected if !s.fcall => {
                let owner = self.lookup_entry(class, s.mid).expect("the method found").2;
                if !self.subclass_of(self.class_of(self.ec.regs[base]), owner) {
                    return Method::Missing(s.mid, Missing::Protected);
                }
                return m;
            }
            _ => {}
        }
        let fast = match m {
            // (the call loads its file: the next one finds the method)
            Method::Lazy(_) => return m,
            Method::Func(id, ..) => {
                // (one that cannot be compiled raises in `enter_func`)
                if self.codes[id.0 as usize].is_deferred() {
                    let _ = self.compile_deferred(id);
                }
                let callee = &self.codes[id.0 as usize];
                let simple = callee.simple && callee.nparams as usize == s.args.len as usize && matches!(s.block, SiteBlock::None) && !s.splat.any() && !s.kw.any();
                if simple { u16::try_from(callee.nregs + callee.nenv).unwrap_or(0) } else { 0 }
            }
            // A builtin called plainly (not `send`): `send_op_other` calls it itself (1).
            // `send` / `__send__` without a block or keywords: `send_op_other` tries
            // `send_symbol` (2).
            Method::Builtin(..) if self.is_send(m) => if matches!(s.block, SiteBlock::None) && !s.splat.tail() && !s.kw.any() { SEND_SYMBOL } else { 0 },
            Method::Builtin(..) => (matches!(s.block, SiteBlock::None) && !s.splat.any() && !s.kw.any()) as u16,
            _ => 0,
        };
        let (fast, nargs) = match u16::try_from(s.args.len) {
            Ok(n) => (fast, n),
            Err(_) => (0, 0),
        };
        // An `attr_reader`'s / `attr_writer`'s cache starts without its instance variable
        // (`send_slow` fills it).
        let (args, nargs) = match m {
            Method::AttrReader(_) | Method::AttrWriter(_) => (crate::shape::NO_SHAPE, nargs),
            Method::Func(id, ..) if fast == 0 && s.form != crate::code::SiteForm::Opt => match self.bind_site(site, s, id, s.args.get(&self.code(self.cur().func).pool)) {
                Some(i) => (i, BOUND),
                None => (s.args.start, 0),
            },
            _ => (s.args.start, nargs),
        };
        self.caches[site as usize] = Cache { serial: self.serial, class, method: m, fast, nargs, args };
        if self.jit.has_bodies() && (if let Method::Func(..) = m { fast != 0 || nargs == BOUND } else { self.is_class_new(m) && (fast != 0 || matches!(s.kw.get(), Keywords::Names(_))) }) {
            self.jit_late(site);
        }
        m
    }

    /// The plain call `s` of the method `id`, whose parameters are only required, optional and
    /// named ones (`Code::direct`): which argument each gets.  None: the call is wrong, or passes a Hash.
    fn bind_site(&mut self, site: u32, s: SendSite, id: FuncId, args: &[bassan::Value]) -> Option<u32> {
        let code = self.code(id);
        if !code.direct || s.splat.any() || s.kw.get() == Keywords::Hash || !matches!(s.block, SiteBlock::None) {
            return None;
        }
        if let Some(&i) = self.bound_of.get(&(site, id.0)) {
            return Some(i);
        }
        let given: &[Sym] = if let Keywords::Names(n) = s.kw.get() { self.kw_lists[n as usize] } else { &[] };
        let info = self.infos[id.0 as usize];
        if !given.is_empty() && code.nkw == 0 {
            return None;
        }
        let npos = args.len() - given.len();
        let all = (code.nparams - code.nkw as u32) as usize;
        let names = if code.kw { self.kw_lists[info.kw_names as usize] } else { &[] };
        if npos < code.nrequired as usize || npos > all || given.iter().any(|g| !names.contains(g)) || names[..info.nkwreq as usize].iter().any(|n| !given.contains(n)) {
            return None;
        }
        let reg = |i: Option<usize>| i.map_or(NOT_GIVEN, |i| args[i].index() as u32);
        let list = (0..all).map(|i| reg((i < npos).then_some(i))).chain(names.iter().map(|n| reg(given.iter().position(|g| g == n).map(|j| npos + j))));
        self.bound.push(list.collect());
        let i = self.bound.len() as u32 - 1;
        self.bound_of.insert((site, id.0), i);
        Some(i)
    }

    /// What the send with the cache `c` calls that a frame of required, optional and named
    /// parameters is made for: the size of that frame, and for a bound call which of the
    /// arguments `args` each parameter gets.
    fn site_call(&self, c: &Cache, args: &[bassan::Value]) -> Option<(u32, Option<Vec<Option<u32>>>)> {
        let Method::Func(id, ..) = c.method else { return None };
        if c.fast != 0 {
            return Some((c.fast as u32, None));
        }
        (c.nargs == BOUND).then(|| (self.codes[id.0 as usize].frame, Some(self.bound_args(c.args, args))))
    }

    /// The list `at` of `bind_site` by the arguments' numbers.
    fn bound_args(&self, at: u32, args: &[bassan::Value]) -> Vec<Option<u32>> {
        self.bound[at as usize].iter().map(|&r| args.iter().position(|a| a.index() as u32 == r).map(|i| i as u32)).collect()
    }

    /// A call by the list `at` of `bind_site`: the frame of `id`, on `r`.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn send_bound(&mut self, base: usize, top: usize, dst: usize, r: Value, (id, owner, mid, cref): (FuncId, ClassId, Sym, Cref), at: u32) -> Result<bool> {
        let frame = self.codes[id.0 as usize].frame as usize;
        self.reserve(top + frame)?;
        let list = &self.bound[at as usize];
        let (caller, callee) = self.ec.regs.split_at_mut(top);
        let caller = &caller[base..];
        let (params, more) = callee[..frame].split_at_mut(1 + list.len());
        params[0] = r;
        for (x, &a) in params[1..].iter_mut().zip(list) {
            *x = if a == NOT_GIVEN { Value::UNDEF } else { caller[a as usize] };
        }
        more.fill(Value::NIL);
        let home = self.next_frame();
        self.push_frame(Frame { func: id, base: top as u32, pc: 0, dst: dst as u32, blk: NO_BLOCK, own: NO_BLOCK, cref, flags: IS_HOME, method: (owner, mid), home })?;
        if crate::interrupt::pending() { self.run_pushed(dst) } else { Ok(true) }
    }

    /// `invoke` of `Method::Missing`: `method_missing` with the receiver, arguments and block
    /// of the call (in registers `a.at ..`).
    #[cold]
    #[inline(never)]
    fn invoke_missing(&mut self, mid: Sym, why: Missing, a: Args) -> Result {
        let args = self.ec.regs[a.at + 1..a.top()].to_vec();
        self.method_missing(self.ec.regs[a.at], mid, &args, a.blk, a.kw, a.at, why)
    }

    /// The `Missing` of a call of a private or protected method.
    pub(crate) fn missing_of(vis: Visibility) -> Missing { if vis == Visibility::Private { Missing::Private } else { Missing::Protected } }

    /// `def mid` (`singleton`: `def obj.mid`) in `c`, from the frame running.
    #[cold]
    #[inline(never)]
    fn define_method(&mut self, c: ClassId, mid: Sym, m: Method, singleton: bool, top: usize) -> Result<()> {
        self.check_class_frozen(c)?;
        const ALWAYS_PRIVATE: [&str; 5] = ["initialize", "initialize_copy", "initialize_clone", "initialize_dup", "respond_to_missing?"];
        let default = if singleton { DefaultVisibility::Of(Visibility::Public) } else { self.default_visibility(self.visibility_scope(self.cur())) };
        let vis = match default {
            _ if !singleton && ALWAYS_PRIVATE.contains(&mid.name().as_str()) => Visibility::Private,
            DefaultVisibility::Of(v) => v,
            DefaultVisibility::ModuleFunction => Visibility::Private,
        };
        self.set_method(c, mid, m, vis);
        self.method_added(c, mid, top)?;
        if default == DefaultVisibility::ModuleFunction {
            self.module_function(c, mid, m, top)?;
        }
        Ok(())
    }

    /// The public copy of `m` (the method `mid` of the module `c`) in its singleton class.
    pub(crate) fn module_function(&mut self, c: ClassId, mid: Sym, m: Method, top: usize) -> Result<()> {
        let meta = self.classes[c.0 as usize].meta.expect("a module without a singleton class");
        let m = match m {
            Method::Func(id, _, mid, cref) => Method::Func(id, meta, mid, cref),
            Method::Builtin(f, arity, _, mid) => Method::Builtin(f, arity, meta, mid),
            Method::Proc(i, _, mid) => Method::Proc(i, meta, mid),
            m => m,
        };
        self.set_method(meta, mid, m, Visibility::Public);
        self.method_added(meta, mid, top)
    }

    /// The ArgumentError of a builtin of any arity (-1) that takes `min..=max` arguments
    /// (`u32::MAX`: any more): before it reads one.
    #[inline]
    pub(crate) fn check_args(a: &Args, min: u32, max: u32) -> Result<()> { Self::check_arity(a.argc, min, max) }

    #[inline]
    fn check_arity(given: usize, min: u32, max: u32) -> Result<()> {
        if given < min as usize || given > max as usize {
            return Self::arity_error(given, min, max);
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn arity_error(given: usize, min: u32, max: u32) -> Result<()> {
        let expected = match max {
            _ if min == max => min.to_string(),
            u32::MAX => format!("{min}+"),
            _ => format!("{min}..{max}"),
        };
        err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {given}, expected {expected})"))
    }

    /// Pushes a frame, unless there are too many.
    #[inline(always)]
    fn push_frame(&mut self, f: Frame) -> Result<()> {
        if self.ec.frames.len() >= MAX_FRAMES {
            return Self::stack_too_deep();
        }
        self.ec.frames.push(f);
        debug_assert!(self.ec.frames.as_ptr() == self.ec.frames_base, "the frames moved");
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn stack_too_deep<T>() -> Result<T> { err(ClassId::SYSTEM_STACK_ERROR, "stack level too deep") }

    /// Rust calling Ruby nests a `run` on the native stack: a SystemStackError before it runs out
    /// (`native_limit` bytes below where `run_main` started).
    pub fn set_native_limit(&mut self, bytes: usize) { self.ec.native_limit = bytes; }

    /// The lowest native stack address `run` allows on this fiber (0: unchecked), for the
    /// compiler's recursion (`CompileState::native_floor`).
    /// A SystemStackError where `run` would raise one: for Rust's own recursion into nested values.
    pub(crate) fn check_native_stack(&self) -> Result<()> {
        if native_sp() < self.native_floor() { Self::stack_too_deep() } else { Ok(()) }
    }

    pub(crate) fn native_floor(&self) -> usize {
        if self.ec.native_limit == NO_NATIVE_LIMIT { 0 } else { self.ec.native_base.saturating_sub(self.ec.native_limit) }
    }

    /// `alias new old` in `c`: the method `old` as it is now (a module also finds Object's).
    #[cold]
    #[inline(never)]
    pub(crate) fn alias_method(&mut self, c: ClassId, new: Sym, old: Sym, top: usize) -> Result<()> {
        self.check_class_frozen(c)?;
        let is_module = self.classes[c.0 as usize].is_module;
        self.settle(c, old, top)?;
        let Some((m, vis, _)) = self.lookup_from(c, old) else {
            let what = if is_module { "module" } else { "class" };
            return err_named(ClassId::NAME_ERROR, format!("undefined method '{}' for {what} '{}'", old.name(), self.class_label(c)), old, Value::class(c));
        };
        // An alias in a refinement of a class's method is the refinement's: `super` in it calls that
        // method.  (A module's goes on from the module.)
        let taken = |vm: &Vm, owner: ClassId| vm.refined_class(c).is_some() && vm.refined_class(owner).is_none() && !vm.classes[owner.0 as usize].is_module;
        let m = match m {
            Method::Func(id, owner, n, cref) if taken(self, owner) => {
                self.label_owners.entry((id.0, c)).or_insert(owner);
                Method::Func(id, c, n, cref)
            }
            Method::Proc(i, owner, n) if taken(self, owner) => {
                let p = self.bmethods[i as usize];
                self.bmethod(p, c, n)
            }
            m => m,
        };
        self.set_method(c, new, m, vis);
        self.method_added(c, new, top)
    }

    /// `undef name` in `c` (a NameError if `c` has no such method; a module does not look in Object).
    #[cold]
    #[inline(never)]
    pub(crate) fn undef_method(&mut self, c: ClassId, mid: Sym, top: usize) -> Result<()> {
        self.check_class_frozen(c)?;
        if self.lookup(c, mid).is_none() && (self.refined_class(c).is_none() || self.lookup_from(c, mid).is_none()) {
            let what = if self.classes[c.0 as usize].is_module { "module" } else { "class" };
            return err_named(ClassId::NAME_ERROR, format!("undefined method '{}' for {what} '{}'", mid.name(), self.class_label(c)), mid, Value::class(c));
        }
        self.set_method(c, mid, Method::Undef, Visibility::Public);
        self.method_hook(c, mid, METHOD_UNDEFINED, top)
    }

    /// Puts `m` in the method table of `c` (invalidating the inline caches).
    pub(crate) fn set_method(&mut self, c: ClassId, mid: Sym, m: Method, vis: Visibility) {
        // A lazily loaded core source keeps what the program defined before it (a cold path: definitions only).
        if self.track_defs {
            if self.internal_load > 0 {
                if self.user_defs.contains_key(&(c, mid)) {
                    crate::cext::keep_core(self, c, mid, m);
                    return;
                }
            } else if self.user_defs.insert((c, mid), ()).is_none()
                && let Some(&was) = self.methods.get(&(c, mid))
            {
                // What a C extension means by `rb_str_append` stays garuby's.
                crate::cext::keep_core(self, c, mid, was);
            }
        }
        if let Some(i) = crate::insn::hook_index(mid) {
            self.hooks |= 1 << i;
        }
        self.to_ary_defined |= mid == self.to_ary_sym;
        self.default_defined |= mid == self.default_sym && self.track_defs;
        self.methods.insert((c, mid), m);
        self.put_visibility(c, mid, vis);
        self.methods_changed(Some(mid));
    }

    /// A method table changed (the entry `mid`; None: any, as an `include`): invalidates the
    /// inline caches and, for an operator of `redefined`, updates it.
    pub(crate) fn methods_changed(&mut self, mid: Option<Sym>) {
        self.serial += 1;
        if self.jit.has_deps() {
            self.jit_methods_changed(mid);
        }
        if mid.is_none_or(|m| m.0 < NBOPS as u32) {
            if self.jit.redef_deps.is_empty() {
                self.update_redefined(mid);
            } else {
                self.update_redefined_jit(mid);
            }
        }
    }

    /// `update_redefined` when bodies assume operators not redefined (`Jit::redef_deps`).
    #[cold]
    #[inline(never)]
    fn update_redefined_jit(&mut self, mid: Option<Sym>) {
        let before = self.redefined;
        self.update_redefined(mid);
        self.jit_bops_redefined(&before);
    }

    /// The JIT's switches.
    pub fn set_jit(&mut self, opts: crate::jit::Options) { self.jit.opts = opts; }

    /// Recomputes `redefined`: a class's bit is clear when its instances find a builtin method of
    /// that name, public (only aliasing could make another builtin's entry of the name).  Unlike
    /// YARV's flags, a bit clears again when the redefinition goes (`remove_method`).  `mid`: the
    /// name whose methods changed (None: any).
    #[cold]
    #[inline(never)]
    fn update_redefined(&mut self, mid: Option<Sym>) {
        // (`!=` and `===` depend on `==`)
        let also = |i: usize| i == BinaryOp::Neq as usize || i == BinaryOp::Eqq as usize;
        for i in (0..NBOPS).filter(|&i| mid.is_none_or(|m| m.0 as usize == i || m == BinaryOp::Eq.sym() && also(i))) {
            self.recompute_redefined(i, u16::MAX);
        }
        crate::interrupt::set_ops(&self.redefined);
    }

    /// `update_redefined` after `chain` was mixed into `c`: only the operators the modules define,
    /// for the classes that inherit `c` (an include costs ~150K instructions otherwise).
    fn update_redefined_for(&mut self, c: ClassId, chain: &[ClassId]) {
        let classes = BOP_CLASSES.iter().enumerate().filter(|&(_, &k)| self.subclass_of(k, c)).fold(0u16, |m, (j, _)| m | 1 << j);
        for i in 0..NBOPS {
            if classes != 0 && chain.iter().any(|&m| self.methods.contains_key(&(m, Sym(i as u32)))) {
                self.recompute_redefined(i, classes);
                if i == BinaryOp::Eq as usize {
                    self.recompute_redefined(BinaryOp::Neq as usize, classes);
                    self.recompute_redefined(BinaryOp::Eqq as usize, classes);
                }
            }
        }
        crate::interrupt::set_ops(&self.redefined);
    }

    /// Recomputes the bits `classes` of `redefined[i]`.
    fn recompute_redefined(&mut self, i: usize, classes: u16) {
        let mid = |i: usize| Sym(i as u32);
        let builtin = |vm: &Self, c: ClassId, mid: Sym| matches!(vm.lookup_entry(c, mid), Some((Method::Builtin(_, _, _, m), Visibility::Public, _)) if m == mid);
        for (j, &c) in BOP_CLASSES.iter().enumerate() {
            let bit = 1 << j;
            if classes & bit == 0 {
                continue;
            }
            let mut redefined = !builtin(self, c, mid(i));
            // The builtin `!=` is Object's, which sends `==`; so does `===`.
            if i == BinaryOp::Neq as usize || i == BinaryOp::Eqq as usize {
                redefined |= !builtin(self, c, mid(BinaryOp::Eq as usize));
            }
            if redefined {
                self.redefined[i] |= bit;
            } else {
                self.redefined[i] &= !bit;
            }
        }
    }

    /// The method `super` in `method` (owner, name) calls on `recv` (`Method::Missing` if none),
    /// resuming after the occurrence `skip` (0: the first) of the owner in the ancestors; and
    /// which occurrence of its owner the method found is.
    fn find_super(&self, recv: Value, method: Option<(ClassId, Sym)>, place: u32) -> Result<(Method, Holder)> {
        let Some((owner, mid)) = method else { return err(ClassId::RUNTIME_ERROR, "super called outside of method") };
        if self.refine.is_some() && let Some(found) = self.find_super_refined(recv, owner, mid, place) {
            return found;
        }
        if self.any_rebound && let Some(c) = self.rebound_class() {
            return self.find_super_from(c, recv, owner, mid, place);
        }
        let (m, h, _) = self.search_super(recv, owner, mid, place);
        Ok((m, h))
    }

    /// `find_super` in the ancestors of the class of `recv`; and whether `owner` is there only once (or not at all), so that
    /// `place` says nothing.
    fn search_super(&self, recv: Value, owner: ClassId, mid: Sym, place: u32) -> (Method, Holder, bool) {
        let mro = self.mro(self.class_of(recv));
        let first = mro.iter().position(|e| e.0 == owner);
        let once = first.is_none_or(|i| !mro[i + 1..].iter().any(|e| e.0 == owner));
        let after = match if once { first } else { self.place_in(&mro, owner, place) } {
            Some(i) => i + 1,
            // (a module's method bound to an object without the module: the object's own)
            None if self.classes[owner.0 as usize].is_module => 0,
            None => mro.len(),
        };
        for &(k, h) in &mro[after..] {
            match self.entry_at(k, mid) {
                Some(Method::Undef) => break,
                Some(Method::ZSuper) | None => {}
                Some(m) => return (m, h, once),
            }
        }
        (Method::Missing(mid, Missing::Super), Holder::NONE, once)
    }

    /// `ancestors`, each with its place.
    pub(crate) fn mro(&self, c: ClassId) -> Vec<(ClassId, Holder)> {
        let mut out = Vec::with_capacity(16);
        let mut class = Some(c);
        while let Some(c) = class {
            let k = &self.classes[c.0 as usize];
            out.extend(k.prepends.iter().map(|&m| (m, Holder::new(c, true))));
            out.push((c, Holder::NONE));
            out.extend(k.includes.iter().map(|&m| (m, Holder::new(c, false))));
            class = k.superclass;
        }
        out
    }

    /// The place `place` (`super_place`) of `owner` in `mro`.
    fn place_in(&self, mro: &[(ClassId, Holder)], owner: ClassId, place: u32) -> Option<usize> {
        let first = mro.iter().position(|e| e.0 == owner)?;
        // (there once: that one)
        if !mro[first + 1..].iter().any(|e| e.0 == owner) {
            return Some(first);
        }
        let there = |e: &(ClassId, Holder)| {
            e.0 == owner
                && if place & HELD != 0 {
                    e.1.0 == place & !HELD
                } else {
                    // (a place not listed was there when the program started)
                    let at = (ClassId(e.1.0.wrapping_sub(1) >> 1), owner, e.1.0 & 1 == 0);
                    self.mixin_times.get(&at).is_none_or(|&t| t <= place)
                }
        };
        Some(mro.iter().position(there).unwrap_or(first))
    }

    /// The class of the self of the method that the block running is in, if the block has another
    /// self (`instance_exec`): `super` goes on in its ancestors.
    #[cold]
    #[inline(never)]
    fn rebound_class(&self) -> Option<ClassId> {
        let f = self.cur();
        if f.own == NO_BLOCK || f.flags & BMETHOD != 0 { None } else { self.block_class(&self.ec.blocks[f.own as usize]) }
    }

    /// `rebound_class` for the block `b`: its own, or that of the block with the same self it is in.
    #[cold]
    #[inline(never)]
    fn block_class(&self, b: &BlockRef) -> Option<ClassId> {
        if b.self_class != NO_CLASS {
            return Some(b.self_class);
        }
        // A Proc knows (`ProcData::self_class`); a literal's method, or the lambda around it, runs.
        if !self.any_rebound || b.place != ASK_HOME || b.method.0 == NO_CLASS {
            return None;
        }
        for g in self.ec.frames.iter().rev() {
            if g.own != NO_BLOCK && g.flags & BMETHOD == 0 && g.method == b.method && self.ec.regs[g.base as usize] == b.self_v {
                let o = &self.ec.blocks[g.own as usize];
                if o.self_class != NO_CLASS && (o.home == b.home || g.home == b.home) {
                    return Some(o.self_class);
                }
            }
            if g.flags & IS_HOME != 0 && g.home == b.home {
                return None;
            }
        }
        None
    }

    /// The methods of `owner` may be in more than one place of the ancestors (a refinement: those of a module).
    fn is_module_method(&self, owner: ClassId) -> bool { owner != NO_CLASS && self.classes[owner.0 as usize].is_module }

    /// `ProcData::place` and `self_class` of a lambda made in the frame running.
    #[inline]
    fn lambda_origin(&self) -> (u32, ClassId) {
        let self_class = if self.any_rebound { self.rebound_class().unwrap_or(NO_CLASS) } else { NO_CLASS };
        let place = if self.is_module_method(self.cur().method.0) { self.super_place() } else { 0 };
        (place, self_class)
    }

    /// Before the modules `chain` are mixed in: a method of one that runs now, as the first of its
    /// places, keeps that place.
    fn hold_running(&mut self, chain: &[ClassId]) {
        let hold = |f: &Frame, regs: &[Value]| -> Option<u32> {
            if f.flags == COMPACT || f.flags & IS_HOME == 0 || f.flags >> HOLDER_SHIFT != 0 || f.own != NO_BLOCK && f.flags & BMETHOD == 0 || f.method.0 == NO_CLASS {
                return None;
            }
            let owner = self.refined_class(f.method.0).unwrap_or(f.method.0);
            if !chain.contains(&owner) {
                return None;
            }
            let (_, h) = self.mro(self.class_of(*regs.get(f.base as usize)?)).into_iter().find(|e| e.0 == owner)?;
            Some(h.flags())
        };
        let here: Vec<(usize, u32)> = self.ec.frames.iter().enumerate().filter_map(|(i, f)| Some((i, hold(f, &self.ec.regs)?))).collect();
        // (and in the fibers that do not run)
        let mut held = Vec::new();
        for (n, ec) in self.fibers.contexts().enumerate() {
            held.extend(ec.frames.iter().enumerate().filter_map(|(i, f)| Some((n, i, hold(f, &ec.regs)?))));
        }
        for (i, h) in here {
            self.ec.frames[i].flags |= h;
        }
        for (n, i, h) in held {
            if let Some(ec) = self.fibers.contexts_mut().nth(n) {
                ec.frames[i].flags |= h;
            }
        }
    }

    /// CRuby's vm_super_check_self: a method of the class `k`, found by `super` in a block with
    /// another self, needs an instance of it.
    fn check_super_self(&self, recv: Value, k: ClassId) -> Result<()> {
        if self.classes[k.0 as usize].is_module || self.subclass_of(self.class_of(recv), k) {
            return Ok(());
        }
        err(ClassId::TYPE_ERROR, format!("self has wrong type to call super in this context: {} (expected {})", self.class_display(self.real_class(self.class_of(recv))), self.class_display(k)))
    }

    /// `find_super` in a block with another self, in the ancestors of `c` (`rebound_class`).
    #[cold]
    #[inline(never)]
    fn find_super_from(&self, c: ClassId, recv: Value, owner: ClassId, mid: Sym, place: u32) -> Result<(Method, Holder)> {
        if !self.classes[owner.0 as usize].is_module {
            self.check_super_self(recv, owner)?;
        }
        let mro = self.mro(c);
        let after = self.place_in(&mro, owner, place).map_or(mro.len(), |i| i + 1);
        for &(k, h) in &mro[after..] {
            match self.entry_at(k, mid) {
                Some(Method::Undef) => break,
                Some(Method::ZSuper) | None => {}
                Some(m) => {
                    self.check_super_self(recv, k)?;
                    return Ok((m, h));
                }
            }
        }
        Ok((Method::Missing(mid, Missing::Super), Holder::NONE))
    }

    /// Which place of its owner in the ancestors the method of the frame running is (its method
    /// frame's, in a block): `super` goes on after that one, as CRuby's per-iclass.  A `Holder` with
    /// `HELD`, or a time.
    #[inline]
    fn super_place(&self) -> u32 {
        let f = self.cur();
        // (a method's own frame, or that of a `define_method` method)
        if f.own == NO_BLOCK || f.flags & BMETHOD != 0 { self.frame_place(f) } else { self.place_of(f.own) }
    }

    /// (`mix_in` keeps the first place true: so it is the first of now)
    #[inline]
    fn frame_place(&self, f: &Frame) -> u32 {
        match f.flags >> HOLDER_SHIFT {
            0 => self.mixin_time,
            h => HELD | h,
        }
    }

    /// `super_place` in the block `h`.
    #[cold]
    #[inline(never)]
    fn place_of(&self, h: Blk) -> u32 { self.place_below(h, self.ec.frames.len()).0 }

    /// `place_of`, looking for its method among the first `top` frames; and how many of them are left
    /// up to that method (the blocks around `h` are of methods below it).
    fn place_below(&self, mut h: Blk, mut top: usize) -> (u32, usize) {
        loop {
            let b = &self.ec.blocks[h as usize];
            if b.place != ASK_HOME {
                return (b.place, top);
            }
            // Its method, the lambda around it, or a Proc of a method that has ended.
            let around = |g: &Frame| g.home == b.home && (g.flags & IS_HOME != 0 || g.own != NO_BLOCK && g.own != h && self.ec.blocks[g.own as usize].place != ASK_HOME);
            let Some(i) = self.ec.frames[..top].iter().rposition(around) else { return (self.mixin_time, top) };
            let g = &self.ec.frames[i];
            top = i + 1;
            if g.own == NO_BLOCK || g.flags & BMETHOD != 0 {
                return (self.frame_place(g), top);
            }
            // In a lambda.
            if g.own == h {
                return (self.mixin_time, top);
            }
            h = g.own;
        }
    }

    /// `find_super` for the frame running, through `super_cache` (docs/super.md).  Not cached: what depends on more than
    /// the class of self and the method (refinements, a block with another self, an owner that is in the ancestors twice).
    fn super_target(&mut self, recv: Value) -> Result<(Method, Holder)> {
        let method = self.cur().method();
        let (Some(method), None) = (method, &self.refine) else { return self.find_super(recv, method, self.super_place()) };
        if self.any_rebound && self.rebound_class().is_some() {
            return self.find_super(recv, Some(method), self.super_place());
        }
        let class = self.class_of(recv);
        let i = (class.0.wrapping_mul(0x9e37_79b9) ^ method.0.0.wrapping_mul(31) ^ method.1.0) as usize & (SUPER_CACHE - 1);
        let e = &self.super_cache[i];
        if e.serial == self.serial && e.class == class && e.method == method {
            return Ok((e.found, e.holder));
        }
        self.super_cache_miss(i, recv, class, method)
    }

    #[cold]
    #[inline(never)]
    fn super_cache_miss(&mut self, i: usize, recv: Value, class: ClassId, method: (ClassId, Sym)) -> Result<(Method, Holder)> {
        let (found, holder, once) = self.search_super(recv, method.0, method.1, self.super_place());
        // (the first call of a `Method::Lazy` loads its file)
        if once && !matches!(found, Method::Missing(..) | Method::Lazy(_)) {
            self.super_cache[i] = SuperCache { serial: self.serial, class, method, found, holder };
        }
        Ok((found, holder))
    }

    /// `super`: the call, and the occurrence of the method found on its frame (`super_skip`).
    #[cold]
    #[inline(never)]
    fn op_super(&mut self, s: SendSite, args: &[bassan::Value], base: usize, top: usize, dst: usize) -> Result<bool> {
        let r = self.ec.regs[base];
        let (m, holder) = self.super_target(r)?;
        self.call_site_flags(m, r, args, s.block, self.real_blk(self.cur()), base, top, dst, s.splat, s.kw, holder.flags())
    }

    /// The home a `return` in the block running leaves: its method's or lambda's frame, None if that
    /// has ended.  A class body is not one (vm_throw_start): the `return` goes on to where the
    /// class was opened, but does not end the top level.
    #[cold]
    #[inline(never)]
    fn return_home(&self) -> Option<u64> {
        let frames = &self.ec.frames;
        let (mut end, mut home, mut in_class) = (frames.len(), self.cur().home, false);
        loop {
            let i = frames[..end].iter().rposition(|f| f.flags & IS_HOME != 0 && f.home == home)?;
            let info = &self.infos[frames[i].func.0 as usize];
            if !info.class_body {
                let top_level = !info.block && frames[i].method().is_none();
                return if in_class && top_level { None } else { Some(home) };
            }
            // The frame below opened the class.
            (end, home, in_class) = (i, frames[i.checked_sub(1)?].home, true);
        }
    }

    /// The program's `respond_to_missing?` of `recv` answers true for `name` (`defined?(recv.name)`;
    /// what it raises is "not defined").
    fn responds_missing(&mut self, recv: Value, name: Sym, private: bool) -> bool {
        let missing = intern("respond_to_missing?");
        match self.lookup(self.class_of(recv), missing) {
            _ if self.is_default(self.class_of(recv), missing) => false,
            None => false,
            Some(m) => self.call(m, recv, &[Value::symbol(name), Value::bool(private)], NO_BLOCK, self.ec.sp).is_ok_and(Value::truthy),
        }
    }

    /// `defined?`: never raises (an error looking is "not defined").  Not inlined: in `slow_op` it
    /// cost fib about 10 instructions a call (the registers of the send path).
    #[cold]
    #[inline(never)]
    fn defined(&mut self, what: DefinedType, recv: Value, name: Sym, self_v: Value) -> bool {
        let fr = self.cur();
        match what {
            DefinedType::Ivar => match recv.kind() {
                Kind::Object | Kind::Class(_) => self.has_ivar(recv, name),
                _ => false,
            },
            DefinedType::Gvar => {
                let e = self.global_entry(name);
                if e == name {
                    if let Some(d) = crate::regexp::special_defined(self, e) {
                        return d;
                    }
                }
                // An alias of a match variable is defined even without a match (CRuby).
                self.globals.contains_key(&e) || PREDEFINED_GLOBALS.contains(&e.name().as_str()) || (e != name && matches!(e.name().as_bytes(), [b'$', b'&' | b'`' | b'\'' | b'+'] | [b'$', b'1'..=b'9', ..]))
            }
            DefinedType::Const if self.may_autoload(name) => self.lexical_entry_defined(fr.cref, name),
            DefinedType::Const => self.lookup_const(fr.cref, name).is_ok() || self.lazy_pending(name) || self.lazy_names(name),
            DefinedType::ConstFrom => match recv.kind() {
                Kind::Class(c) if self.lazy_pending_in(c, name) => true,
                Kind::Class(ClassId::OBJECT) if self.lazy_names(name) => self.classes[ClassId::OBJECT.0 as usize].constants.contains_key(&name),
                Kind::Class(c) if self.may_autoload(name) => self.const_entry_defined(c, name, true, true, true),
                Kind::Class(c) => {
                    // (without Object's own, but with what is mixed into it)
                    let mut from = self.const_order(c, true).into_iter().filter(|&a| a != ClassId::OBJECT || c == ClassId::OBJECT);
                    from.find(|a| self.classes[a.0 as usize].constants.contains_key(&name)).is_some_and(|a| !self.classes[a.0 as usize].constants.is_private(name))
                }
                _ => false,
            },
            DefinedType::Func => self.lookup_here(self.class_of(recv), name).is_some() || self.responds_missing(recv, name, true),
            // With a receiver (`self` too): public, or protected and asked from its class.
            DefinedType::Method => match self.lookup_here(self.class_of(recv), name) {
                Some((_, Visibility::Public, _)) => true,
                Some((_, Visibility::Protected, owner)) => self.subclass_of(self.class_of(self_v), self.refined_class(owner).unwrap_or(owner)),
                Some(_) => false,
                None => self.responds_missing(recv, name, false),
            },
            DefinedType::Super => self.super_target(recv).is_ok_and(|m| !matches!(m.0, Method::Missing(..))),
            DefinedType::Yield => fr.blk != NO_BLOCK,
            DefinedType::Cvar => self.cvar_base(fr.cref).is_ok_and(|c| self.cvar_owner(c, name).is_some()),
        }
    }

    // --- instance variables

    fn try_get_ivar(&self, obj: Value, name: Sym) -> Option<Value> {
        match obj.kind() {
            Kind::Object => self.shapes.get(&self.heap, obj, name),
            Kind::Class(c) => self.classes[c.0 as usize].ivars.iter().find(|(n, _)| *n == name).map(|&(_, v)| v),
            _ => None,
        }
    }

    pub(crate) fn get_ivar(&self, obj: Value, name: Sym) -> Value { self.try_get_ivar(obj, name).unwrap_or(Value::NIL) }

    pub(crate) fn has_ivar(&self, obj: Value, name: Sym) -> bool { self.try_get_ivar(obj, name).is_some() }

    /// The names of all the instance variables of `obj`, the interpreter's own too, in the order they were first set.
    pub(crate) fn all_ivar_names(&self, obj: Value) -> Vec<Sym> {
        match obj.kind() {
            Kind::Object => self.shapes.names(self.heap.shape(obj)),
            Kind::Class(c) => self.classes[c.0 as usize].ivars.iter().map(|&(n, _)| n).collect(),
            _ => Vec::new(),
        }
    }

    /// The names of the instance variables of `obj` that a program made (`@x`; not the interpreter's own).
    pub(crate) fn ivar_names(&self, obj: Value) -> Vec<Sym> {
        let mut v = self.all_ivar_names(obj);
        v.retain(|n| { let s = n.name(); s.starts_with('@') && !s.starts_with("@__") });
        v
    }

    // --- frozen state (docs/frozen.md)

    /// `frozen?`: immediates and Symbols always are.
    pub(crate) fn is_frozen(&self, v: Value) -> bool {
        match v.kind() {
            Kind::Object => crate::shape::is_frozen(self.heap.shape(v)),
            Kind::Class(c) => self.classes[c.0 as usize].frozen,
            _ => true,
        }
    }

    pub(crate) fn freeze(&mut self, v: Value) {
        match v.kind() {
            Kind::Object => {
                self.heap.set_shape(v, self.heap.shape(v) | crate::shape::FROZEN);
                // The singleton class goes with it: a later `def o.x` is a FrozenError.
                let k = self.heap.class(v);
                if self.classes[k.0 as usize].is_singleton {
                    self.classes[k.0 as usize].frozen = true;
                }
            }
            Kind::Class(c) => self.classes[c.0 as usize].frozen = true,
            _ => {}
        }
    }

    /// Before a change to the methods, constants or class variables of `c`: a FrozenError if it
    /// is frozen, or is the singleton class of a frozen class (rb_class_modify_check).
    pub(crate) fn check_class_frozen(&mut self, c: ClassId) -> Result<()> {
        let k = &self.classes[c.0 as usize];
        let target = if k.is_singleton && let Some(a) = k.attached { a } else { c };
        if !(self.classes[target.0 as usize].frozen || k.frozen) {
            return Ok(());
        }
        // A frozen object's singleton class: the error is about the object.
        if k.is_singleton && k.attached.is_none() && let Some(o) = self.heap.find_of_class(c) {
            return self.frozen_error(o);
        }
        self.frozen_error(Value::class(target))
    }

    /// Raises a FrozenError if `v` is frozen (CRuby's rb_check_frozen).
    #[inline]
    pub(crate) fn check_frozen(&mut self, v: Value) -> Result<()> { if self.is_frozen(v) { self.frozen_error(v) } else { Ok(()) } }

    /// "can't modify frozen Foo: <inspect>", with `v` as its receiver.
    #[cold]
    #[inline(never)]
    pub(crate) fn frozen_error<T>(&mut self, v: Value) -> Result<T> {
        let class = self.class_display(self.real_class(self.class_of(v)));
        self.push_root(v);
        // `ec.sp` covers the registers in use (a builtin's arguments too).
        let s = crate::builtins::inspect(self, v, self.ec.sp);
        let v = self.pop_root();
        let s = s?;
        let s = String::from_utf8_lossy(self.string_bytes(s).unwrap_or_default()).into_owned();
        err_named(ClassId::FROZEN_ERROR, format!("can't modify frozen {class}: {s}"), intern("receiver"), v)
    }

    pub(crate) fn set_ivar(&mut self, obj: Value, name: Sym, v: Value) -> Result<()> {
        self.check_frozen(obj)?;
        self.set_ivar_unchecked(obj, name, v)
    }

    /// `set_ivar` for the interpreter's own hidden ivars, which a frozen object may still get (an
    /// exception's backtrace); it never collects.
    pub(crate) fn set_ivar_unchecked(&mut self, obj: Value, name: Sym, v: Value) -> Result<()> {
        match obj.kind() {
            Kind::Object => {
                let len = self.shapes.set(&mut self.heap, obj, name, v);
                if len != 0 {
                    if self.heap.shape(obj) & crate::heap::SHAPE_EXT != 0 {
                        self.slots_went_out(obj, len);
                    } else {
                        self.note_slots(self.heap.class(obj), len);
                    }
                }
            }
            Kind::Class(c) => {
                if name == crate::insn::ALLOC_LIKE {
                    self.reset_alloc();
                }
                let ivars = &mut self.classes[c.0 as usize].ivars;
                match ivars.iter_mut().find(|(n, _)| *n == name) {
                    Some(slot) => slot.1 = v,
                    None => {
                        let before = ivars.capacity();
                        ivars.push((name, v));
                        let grown = ivars.capacity() - before;
                        self.heap.charge(grown * size_of::<(Sym, Value)>());
                    }
                }
            }
            _ => {
                let class = self.class_name(self.class_of(obj)).to_string();
                return err(ClassId::FROZEN_ERROR, format!("can't modify frozen {class}"));
            }
        }
        Ok(())
    }

    /// Forgets every class's `alloc`: an `@__alloc_like` changes the kind of its subclasses too.
    #[cold]
    pub(crate) fn reset_alloc(&mut self) {
        for k in &mut self.classes {
            k.alloc = None;
        }
    }

    /// `remove_instance_variable`: the value, or None if `obj` has no `name`.
    pub(crate) fn remove_ivar(&mut self, obj: Value, name: Sym) -> Option<Value> {
        match obj.kind() {
            Kind::Object => self.shapes.remove(&mut self.heap, obj, name),
            Kind::Class(c) => {
                if name == crate::insn::ALLOC_LIKE {
                    self.reset_alloc();
                }
                let ivars = &mut self.classes[c.0 as usize].ivars;
                let i = ivars.iter().position(|(n, _)| *n == name)?;
                Some(ivars.remove(i).1)
            }
            _ => None,
        }
    }

    /// The slot of an instance variable as an inline cache holds it beside the shape: `i` for
    /// a plain object's in-line slot (the hit is one load, `Heap::slot`); `NO_SLOT` for a shape
    /// that has no such variable (nil); `i | SLOW_SLOT` where the slots are not in line
    /// (`SHAPE_EXT`, `SHAPE_SIDE`: the hit goes through `Heap::slots`).
    #[inline]
    fn ivar_slot(shape: ShapeId, i: Option<u32>) -> u32 {
        match i {
            None => NO_SLOT,
            Some(i) if shape & (crate::heap::SHAPE_EXT | crate::heap::SHAPE_SIDE) != 0 => i | SLOW_SLOT,
            Some(i) => i,
        }
    }

    /// `ivar_slot` in the 16 bits of `Cache::nargs` (sign-extended when read); `None`: does not fit.
    fn ivar_slot16(shape: ShapeId, i: Option<u32>) -> Option<u16> {
        match Self::ivar_slot(shape, i) {
            NO_SLOT => Some(u16::MAX),
            s if s & SLOW_SLOT != 0 => (s & !SLOW_SLOT < 0x7fff).then_some((s & 0x7fff) as u16 | 0x8000),
            s => (s < 0x8000).then_some(s as u16),
        }
    }

    /// The instance variable of a cache hit: `s`'s shape word is the one `index` was made for (`ivar_slot`).
    #[inline(always)]
    pub(crate) fn ivar_hit(heap: &Heap, s: Value, index: u32) -> Value { if index & SLOW_SLOT == 0 { heap.slot(s, index as usize) } else { Self::ivar_hit_slow(heap, s, index) } }

    #[cold]
    #[inline(never)]
    fn ivar_hit_slow(heap: &Heap, s: Value, index: u32) -> Value {
        // A slot of 16 bits was sign-extended: its index is the low 15.
        let i = if index >> 15 == (1 << 17) - 1 { index & 0x7fff } else { index & !SLOW_SLOT };
        if index == NO_SLOT { Value::NIL } else { heap.slots(s)[i as usize] }
    }

    /// As `ivar_hit`, for a set (never `NO_SLOT`).
    #[inline(always)]
    pub(crate) fn ivar_store(heap: &mut Heap, s: Value, index: u32, x: Value) {
        if index & SLOW_SLOT == 0 {
            heap.set_slot(s, index as usize, x)
        } else {
            Self::ivar_store_slow(heap, s, index, x)
        }
    }

    #[cold]
    #[inline(never)]
    fn ivar_store_slow(heap: &mut Heap, s: Value, index: u32, x: Value) {
        let i = if index >> 15 == (1 << 17) - 1 { index & 0x7fff } else { index & !SLOW_SLOT };
        heap.slots_mut(s)[i as usize] = x;
    }

    /// `get_instance_variable` past its inline cache: the value, and the cache filled for `obj`.
    #[inline(never)]
    fn get_ivar_miss(&mut self, code: &Code, pc: usize, obj: Value) -> Value {
        let name = code.ivar_name(pc - 1).0;
        if let Kind::Object = obj.kind() {
            let shape = self.heap.shape(obj);
            let index = Self::ivar_slot(shape, self.shapes.index(shape, name));
            let at = code.ops.get(pc - 1).expect("the op");
            at.set(match at.get() {
                Op::GetInstanceVariable(d, ..) => Op::GetInstanceVariable(d, shape, index),
                Op::GetInstanceVariableBranch(d, ..) => Op::GetInstanceVariableBranch(d, shape, index),
                op => unreachable!("not get_instance_variable: {op:?}"),
            });
        }
        self.get_ivar(obj, name)
    }

    /// `set_instance_variable` past its inline cache; fills it for the shape `obj` had.
    #[inline(never)]
    fn set_ivar_miss(&mut self, code: &Code, pc: usize, obj: Value, name: Sym, v: Value, ic: u32) -> Result<()> {
        let shape = match obj.kind() {
            Kind::Object => self.heap.shape(obj),
            _ => return self.set_ivar(obj, name, v),
        };
        self.set_ivar(obj, name, v)?;
        let next = self.heap.shape(obj);
        let index = self.shapes.index(next, name).expect("just set");
        self.ivcs[ic as usize] = IvarCache { shape, next, index };
        if next == shape {
            let at = code.ops.get(pc - 1).expect("the op");
            if let Op::SetInstanceVariable(v, ..) = at.get() {
                at.set(Op::SetInstanceVariable(v, shape, Self::ivar_slot(shape, Some(index))));
            }
        }
        Ok(())
    }

    // --- class variables

    /// The class whose class variables the scope `cref` sees: its class, past singleton classes
    /// (as CRuby's vm_get_cvar_base).
    fn cvar_base(&self, mut cref: Cref) -> Result<ClassId> {
        while cref != 0 && self.classes[self.crefs[cref as usize].0.0 as usize].is_singleton {
            cref = self.crefs[cref as usize].1;
        }
        if self.is_top_scope(cref) {
            return err(ClassId::RUNTIME_ERROR, "class variable access from toplevel");
        }
        Ok(self.crefs[cref as usize].0)
    }

    /// The first of the ancestors of `c` that has `@@name`.
    pub(crate) fn cvar_owner(&self, c: ClassId, name: Sym) -> Option<ClassId> { self.ancestors(c).into_iter().find(|a| self.classes[a.0 as usize].cvars.iter().any(|(n, _)| *n == name)) }

    /// `cvar_owner`, which must also be the last ancestor that has it: else it was set in a
    /// subclass first and later in an ancestor, which "overtakes" it (CRuby's cvar_overtaken_check).
    fn cvar_owner_checked(&self, c: ClassId, name: Sym) -> Result<Option<ClassId>> {
        let mut has = self.ancestors(c).into_iter().filter(|a| self.classes[a.0 as usize].cvars.iter().any(|(n, _)| *n == name));
        let Some(front) = has.next() else { return Ok(None) };
        match has.last() {
            Some(target) if target != front => err(ClassId::RUNTIME_ERROR, format!("class variable {} of {} is overtaken by {}", name.name(), self.class_name(front), self.class_name(target))),
            _ => Ok(Some(front)),
        }
    }

    #[cold]
    #[inline(never)]
    fn get_cvar(&self, cref: Cref, name: Sym) -> Result {
        let c = self.cvar_base(cref)?;
        self.get_cvar_in(c, name)
    }

    /// `@@name` as seen from the class `c` (Module#class_variable_get).
    #[cold]
    #[inline(never)]
    pub(crate) fn get_cvar_in(&self, c: ClassId, name: Sym) -> Result {
        match self.cvar_owner_checked(c, name)? {
            Some(o) => Ok(self.classes[o.0 as usize].cvars.iter().find(|(n, _)| *n == name).unwrap().1),
            None => err(ClassId::NAME_ERROR, format!("uninitialized class variable {} in {}", name.name(), self.class_name(c))),
        }
    }

    #[cold]
    #[inline(never)]
    fn set_cvar(&mut self, cref: Cref, name: Sym, v: Value) -> Result<()> {
        let c = self.cvar_base(cref)?;
        self.set_cvar_in(c, name, v)
    }

    /// `@@name = v` in the class `c` (Module#class_variable_set).
    #[cold]
    #[inline(never)]
    pub(crate) fn set_cvar_in(&mut self, c: ClassId, name: Sym, v: Value) -> Result<()> {
        self.check_class_frozen(c)?;
        let owner = self.cvar_owner_checked(c, name)?.unwrap_or(c);
        let cvars = &mut self.classes[owner.0 as usize].cvars;
        match cvars.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = v,
            None => cvars.push((name, v)),
        }
        Ok(())
    }

    // --- exceptions

    /// The exception as a Ruby value, for a handler.
    fn exception_value(&mut self, e: RubyError) -> Value {
        let ends = self.classes[e.class.0 as usize].name == EPIPE;
        let RubyError { class, msg, obj, extra, cause, jump, backtrace } = e;
        match obj {
            Some(v) => {
                if let Some(d) = self.heap.external_mut::<ExceptionData>(v) {
                    d.backtrace = backtrace;
                }
                v
            }
            None => {
                // (as `rb_raise` makes it; a NameError's is made of names)
                let enc = if !msg.is_ascii() { Enc::UTF8 } else if matches!(class, ClassId::NAME_ERROR | ClassId::NO_METHOD_ERROR) { Enc::US_ASCII } else { Enc::BINARY };
                let data = ExceptionData { msg, enc, raw: None, backtrace, jump };
                let mut ivars = Vec::new();
                if let Some((name, recv)) = extra.filter(|_| ends) {
                    ivars.push((name, recv));
                } else if let Some((name, recv)) = extra {
                    ivars.extend([(intern("name"), Value::symbol(name)), (intern("receiver"), recv)]);
                }
                if cause != Value::NIL {
                    ivars.push((crate::builtins::cause_sym(), cause));
                }
                self.new_exception(class, data, &ivars)
            }
        }
    }

    /// `$!`: the exception of the innermost `rescue` clause running, or nil.
    pub(crate) fn errinfo(&self) -> Value { self.ec.errinfo }
    pub(crate) fn set_errinfo(&mut self, v: Value) { self.ec.errinfo = v; }

    /// `e`, on its way out of a call, as an object; `error_from` makes it `e` again.
    pub(crate) fn error_value(&mut self, mut e: Box<RubyError>) -> Value {
        if e.jump.is_none() && e.backtrace.is_empty() {
            self.fill_backtrace(&mut e, false);
        }
        self.exception_value(*e)
    }

    /// `$~` of the method running (of the caller, for a builtin).
    pub(crate) fn last_match(&self) -> Value { self.matches.get(&self.match_home()).copied().unwrap_or(Value::NIL) }

    pub(crate) fn set_last_match(&mut self, md: Value) {
        let home = self.match_home();
        if md == Value::NIL {
            self.matches.remove(&home);
        } else {
            self.matches.insert(home, md);
        }
    }

    /// Whose `$~` it is now: the method frame's serial, for a block that of the method it was
    /// made in.  Found here by walking the frames, so that calls pay nothing for it.
    fn match_home(&self) -> u64 {
        let frames = &self.ec.frames;
        let mut i = frames.len();
        let f = loop {
            let Some(at) = frames[..i].iter().rposition(|f| f.flags & BUILTIN == 0) else { return 0 };
            let f = &frames[at];
            if !self.match_is_callers(f) {
                break f;
            }
            // (its block: the caller of the method, not what yields to the block)
            i = frames[..=at].iter().rposition(|h| h.flags & (IS_HOME | BUILTIN) == IS_HOME && h.home == f.home).unwrap_or(at);
        };
        self.own_home(self.outer_home(self.frame_match_home(f)))
    }

    /// The block of a fiber or a Thread has a `$~` and a `$_` of its own, not those of the method it was made in.
    fn own_home(&self, home: u64) -> u64 { if home == self.ec.root_home && self.ec.root_match != 0 { self.ec.root_match } else { home } }

    fn outer_home(&self, mut home: u64) -> u64 {
        let frames = &self.ec.frames;
        // A block in a lambda: its home is the lambda's frame, while that runs.
        while let Some(l) = frames.iter().rev().find(|l| l.flags & (IS_HOME | BUILTIN) == IS_HOME && l.home == home) {
            let outer = self.frame_match_home(l);
            if outer == home {
                break;
            }
            home = outer;
        }
        home
    }

    /// `$_` of the method running (of the program's, for one of the core).
    pub(crate) fn last_line(&self) -> Value { self.last_lines.get(&self.line_home()).copied().unwrap_or(Value::NIL) }

    pub(crate) fn set_last_line(&mut self, v: Value) {
        let home = self.line_home();
        if self.last_lines.len() > 64 {
            let live: std::collections::HashSet<u64> = self.fibers.contexts().chain([&self.ec]).flat_map(|ec| ec.frames.iter().map(|f| f.home).chain(ec.blocks.iter().map(|b| b.home)).chain([ec.root_match, ec.root_home])).collect();
            self.last_lines.retain(|h, _| live.contains(h));
        }
        self.last_lines.insert(home, v);
    }

    fn line_home(&self) -> u64 {
        let f = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0 && !self.files[self.codes[f.func.0 as usize].file as usize].starts_with("<internal:") && !self.embedded.contains(&self.codes[f.func.0 as usize].file));
        f.map_or(0, |f| self.own_home(self.outer_home(self.frame_match_home(f))))
    }

    fn frame_match_home(&self, f: &Frame) -> u64 {
        match self.ec.blocks.get(f.own as usize) {
            Some(b) if b.lambda => b.home,
            _ => f.home,
        }
    }

    /// A method of the core written in Ruby that sets its caller's `$~`, as CRuby's in C does
    /// (`String#index`, `Array#grep`, ...), and its blocks.  The other sources have their own.
    fn match_is_callers(&self, f: &Frame) -> bool {
        let file = &self.files[self.codes[f.func.0 as usize].file as usize];
        let Some(name) = file.strip_prefix("<internal:") else { return false };
        matches!(name, "prelude>" | "ext>" | "enumx>" | "lazy>" | "late>" | "yielder>") && !matches!(f.method.1.name().as_str(), "full_message" | "hex")
    }

    /// The first step of a collection for `matches`: forwards those of the frames there are
    /// (`all`: every one); the homes of the others wait for a Proc or a Binding that was made
    /// in the frame (`trace_dead_matches`).
    fn trace_matches(&mut self, c: &mut crate::heap::Collector, all: bool) -> Vec<u64> {
        let mut live = std::collections::HashSet::new();
        if !all {
            for ec in self.fibers.contexts().chain([&self.ec]) {
                live.extend(ec.frames.iter().map(|f| f.home).chain(ec.blocks.iter().map(|b| b.home)).chain([ec.root_match]).filter(|h| self.matches.contains_key(h)));
            }
        }
        let mut dead = Vec::new();
        for (home, v) in &mut self.matches {
            if all || live.contains(home) {
                c.forward(v);
            } else {
                dead.push(*home);
            }
        }
        dead.sort_unstable();
        dead
    }

    /// One pass (after a drain): looks at the objects copied since `scanned` (none has a walk to
    /// pay for unless a frame that matched is gone) and forwards the matches of the Procs and
    /// Bindings among them.  Whether there was one (a MatchData may have more in an instance
    /// variable).
    #[cold]
    #[inline(never)]
    fn trace_dead_matches(&mut self, c: &mut crate::heap::Collector, dead: &mut Vec<u64>, scanned: &mut Option<crate::heap::Pos>) -> bool {
        let mut reached = Vec::new();
        *scanned = Some(c.each_copied(*scanned, |v| {
            let home = match c.class_refs(v) {
                ClassRefs::Proc(p) => p.home,
                ClassRefs::Binding(b) => b.home,
                _ => return,
            };
            if dead.binary_search(&home).is_ok() {
                reached.push(home);
            }
        }));
        reached.sort_unstable();
        reached.dedup();
        for home in &reached {
            c.forward(self.matches.get_mut(home).expect("a match"));
        }
        dead.retain(|h| reached.binary_search(h).is_err());
        !reached.is_empty()
    }

    #[cold]
    #[inline(never)]
    fn regexp_literal(&mut self, i: usize) -> Result {
        let (src, tag, flags, _) = self.regexps[i];
        let v = crate::regexp::literal(self, src, tag, flags)?;
        self.regexps[i].3 = v;
        Ok(v)
    }

    /// A global nothing set: nil, one of the match variables (`$~`, `$1`, ...), or an alias
    /// (whose name is never set itself).
    #[cold]
    #[inline(never)]
    fn global_miss(&mut self, name: Sym, top: usize) -> Result {
        // `$VERBOSE = true`: reading a global that is not defined warns (CRuby -w).
        if self.global(intern("$VERBOSE")) == Value::TRUE && !name.name().contains('#') && !self.defined(DefinedType::Gvar, Value::NIL, name, Value::NIL) {
            let mut msg = String::new();
            if let Some((file, line)) = self.here() {
                msg += &format!("{}:{line}: ", self.files[file as usize]);
            }
            msg += &format!("warning: global variable '{}' not initialized\n", name.name());
            self.warning_warn(msg, top)?;
        }
        Ok(self.global_miss_value(name))
    }

    #[cold]
    #[inline(never)]
    fn global_miss_value(&mut self, name: Sym) -> Value {
        if self.global_entry(name) == self.backtrace_gvar {
            return if self.ec.errinfo == Value::NIL { Value::NIL } else { crate::builtins::exc_backtrace(self, self.ec.errinfo) };
        }
        if name.name() == "$-W" {
            // 0 for nil, 1 for false, 2 for true.
            let v = self.global(intern("$VERBOSE"));
            return Value::fixnum(if v == Value::NIL { 0 } else if v == Value::FALSE { 1 } else { 2 }).unwrap();
        }
        match self.global_aliases.get(&name) {
            Some(&t) if t == self.errinfo_sym => self.ec.errinfo,
            Some(&t) => match self.globals.get(&t) {
                Some(&v) => v,
                None => crate::regexp::special_global(self, t).unwrap_or(Value::NIL),
            },
            None => crate::regexp::special_global(self, name).unwrap_or(Value::NIL),
        }
    }

    /// `$name = v`: through an alias, and with the checks of CRuby's hooked variables.
    #[cold]
    #[inline(never)]
    fn set_global_checked(&mut self, name: Sym, v: Value, top: usize) -> Result<()> {
        let t = self.global_aliases.get(&name).copied().unwrap_or(name);
        if !self.special_globals.contains(&t) {
            self.globals.insert(t, v);
            return Ok(());
        }
        let tn = t.name();
        if t == self.errinfo_sym || matches!(tn.as_bytes(), [b'$', b'&' | b'`' | b'\'' | b'+' | b'1'..=b'9']) {
            return err(ClassId::NAME_ERROR, format!("{} is a read-only variable", name.name()));
        }
        if tn.as_str() == "$@" {
            if self.ec.errinfo == Value::NIL {
                return err(ClassId::ARGUMENT_ERROR, "$! not set");
            }
            crate::builtins::exc_set_backtrace(self, self.ec.errinfo, v)?;
            return Ok(());
        }
        let v = self.check_special_global(&tn, &name.name(), v, top)?;
        if tn.as_str() == "$~" {
            self.set_last_match(v);
            return Ok(());
        }
        if tn.as_str() == "$_" {
            self.set_last_line(v);
            return Ok(());
        }
        // Stored first, as CRuby: the warning's own `print` sees `$\`.
        self.globals.insert(t, v);
        if v != Value::NIL && matches!(tn.as_str(), "$/" | "$," | "$\\" | "$;") {
            self.warn_deprecated(format!("non-nil '{}' is deprecated", name.name()), top)?;
        }
        Ok(())
    }

    /// The type a special global takes (CRuby's setters: string.c, re.c, ruby.c, io.c).
    /// The value to store: `$.` is made an Integer, `$VERBOSE` true, false or nil.
    fn check_special_global(&mut self, target: &str, name: &str, v: Value, top: usize) -> Result {
        let is_string = || self.string_bytes(v).is_some();
        let what = || crate::builtins::operand_name(self, v);
        match target {
            "$stdout" | "$stderr" => {
                let class = what();
                self.push_root(v);
                let r = match self.lookup(self.class_of(v), intern("respond_to?")) {
                    Some(m) => self.call(m, v, &[Value::symbol(intern("write"))], NO_BLOCK, top).map(Value::truthy),
                    None => Ok(self.lookup(self.class_of(v), intern("write")).is_some()),
                };
                let v = self.pop_root();
                if r? { Ok(v) } else { err(ClassId::TYPE_ERROR, format!("{name} must have write method, {} given", if class == "nil" { "NilClass" } else { &class })) }
            }
            "$$" | "$?" | "$FILENAME" | "$LOAD_PATH" | "$:" | "$-I" | "$LOADED_FEATURES" | "$\"" | "$*" | "$-a" | "$-l" | "$-p" | "$<" | "$-W" => err(ClassId::NAME_ERROR, format!("{name} is a read-only variable")),
            "$/" | "$," | "$\\" if v != Value::NIL && !is_string() => err(ClassId::TYPE_ERROR, format!("value of {name} must be String")),
            "$;" if v != Value::NIL && !is_string() && !self.heap.is_a(v, HeapKind::Regexp) => err(ClassId::TYPE_ERROR, format!("value of {name} must be String or Regexp")),
            "$0" | "$PROGRAM_NAME" if !is_string() => {
                if v == Value::NIL || self.lookup(self.class_of(v), intern("to_str")).is_none() {
                    return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into String", what()));
                }
                self.push_root(v);
                let s = self.send(v, intern("to_str"), &[], top);
                // `to_str` may have collected.
                let v = self.pop_root();
                let s = s?;
                if self.string_bytes(s).is_none() {
                    let (from, got) = (crate::builtins::operand_name(self, v), self.class_name(self.real_class(self.class_of(s))).to_string());
                    return err(ClassId::TYPE_ERROR, format!("can't convert {from} into String ({from}#to_str gives {got})"));
                }
                Ok(s)
            }
            "$~" if v != Value::NIL && !self.heap.is_a(v, HeapKind::MatchData) => {
                err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected MatchData)", self.class_name(self.real_class(self.class_of(v)))))
            }
            "$-i" if v != Value::NIL && !is_string() => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into String", what())),
            "$VERBOSE" => Ok(if v == Value::NIL || v == Value::FALSE { v } else { Value::TRUE }),
            "$." if v.is_fixnum() => Ok(v),
            "$." => match self.float_of(v) {
                Some(d) => crate::float::to_integer(self, d.trunc()),
                None if v != Value::NIL && self.lookup(self.class_of(v), intern("to_int")).is_some() => {
                    self.push_root(v);
                    let i = self.send(v, intern("to_int"), &[], top);
                    let v = self.pop_root();
                    let i = i?;
                    if i.is_fixnum() { Ok(i) } else { err(ClassId::TYPE_ERROR, format!("can't convert {} to Integer", crate::builtins::operand_name(self, v))) }
                }
                None => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", what())),
            },
            _ => Ok(v),
        }
    }

    /// `alias $new $old`: `$new` reads and writes the entry `$old` does now.
    pub(crate) fn alias_global(&mut self, new: Sym, old: Sym) {
        let target = self.global_aliases.get(&old).copied().unwrap_or(old);
        if target == new {
            return;
        }
        // The aliases bound to `new`'s entry keep it, under a name no program can write.
        if self.global_aliases.values().any(|&t| t == new) {
            let hidden = intern(&format!("{}#{}", new.name(), self.global_aliases.len()));
            if let Some(v) = self.globals.remove(&new) {
                self.globals.insert(hidden, v);
            }
            for t in self.global_aliases.values_mut() {
                if *t == new {
                    *t = hidden;
                }
            }
        }
        self.globals.remove(&new);
        self.global_aliases.insert(new, target);
    }

    /// `Kernel#global_variables`: the predefined ones, then those set or aliased (by name order
    /// of interning; CRuby: its table's order).
    pub(crate) fn global_names(&self) -> Vec<Sym> {
        let mut out: Vec<Sym> = PREDEFINED_GLOBALS.iter().map(|n| intern(n)).collect();
        let mut more: Vec<Sym> = self.globals.keys().chain(self.global_aliases.keys()).copied().filter(|s| !out.contains(s) && !s.name().contains('#')).collect();
        more.sort_by_key(|s| s.0);
        more.dedup();
        out.extend(more);
        out
    }

    /// `$name` is an alias: the name of its entry.
    /// A global variable by its name (`rb_gv_get`), as the program's `$x`.
    pub(crate) fn gvar_get(&mut self, name: Sym, top: usize) -> Result {
        let name = self.global_entry(name);
        match self.globals.get(&name) {
            Some(&v) => Ok(v),
            None => self.global_miss(name, top),
        }
    }
    pub(crate) fn gvar_set(&mut self, name: Sym, v: Value, top: usize) -> Result<()> {
        let name = self.global_entry(name);
        self.set_global_checked(name, v, top)
    }

    fn global_entry(&self, name: Sym) -> Sym { self.global_aliases.get(&name).copied().unwrap_or(name) }

    /// What `raise v` raises: an exception object.
    pub(crate) fn error_from(&self, v: Value) -> Box<RubyError> {
        if let Some(d) = self.heap.external::<ExceptionData>(v) {
            return Box::new(RubyError { class: self.real_class(self.heap.class(v)), msg: d.msg.clone(), obj: Some(v), extra: None, cause: Value::NIL, jump: d.jump, backtrace: d.backtrace.clone() });
        }
        Box::new(RubyError { class: ClassId::TYPE_ERROR, msg: "exception class/object expected".into(), obj: None, extra: None, cause: Value::NIL, jump: None, backtrace: Vec::new() })
    }

    // --- calls

    /// Calls `m` with arguments that are not in registers; `top` is the first free slot.
    pub(crate) fn call(&mut self, m: Method, recv: Value, args: &[Value], blk: Blk, top: usize) -> Result { self.call_kw(m, recv, args, blk, false, top) }

    /// `call`; `kw`: the last argument is the Hash of keyword arguments.
    pub(crate) fn call_kw(&mut self, m: Method, recv: Value, args: &[Value], blk: Blk, kw: bool, top: usize) -> Result {
        self.reserve(top + 1 + args.len())?;
        self.ec.regs[top] = recv;
        self.ec.regs[top + 1..top + 1 + args.len()].copy_from_slice(args);
        self.invoke(m, Args { at: top, argc: args.len(), blk, kw, own: false })
    }

    /// Pushes the frame of a call of the method `id` on the receiver and arguments in registers
    /// `a.at ..`, its parameters laid out.  `dst` and `flags` are the frame's.  Inlined: a call
    /// of it cost fib about 20 instructions a call.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn enter_func(&mut self, id: FuncId, owner: ClassId, mid: Sym, cref: Cref, a: Args, dst: u32, flags: u32) -> Result<()> {
        let code = self.code(id);
        let frame = code.frame as usize;
        if self.ec.regs.len() < a.at + frame {
            return self.enter_func_slow(id, owner, mid, cref, a, dst, flags);
        }
        // The keyword arguments go to the parameters of a method that takes them;
        // to one that does not, they are a positional Hash.
        let mut argc = a.argc;
        let mut keywords = Value::UNDEF;
        let mut npos = code.nparams as usize;
        if code.kw {
            npos -= code.nkw as usize;
            if a.kw && argc > 0 {
                argc -= 1;
                keywords = self.ec.regs[a.at + 1 + argc];
            }
        }
        let end = a.at + 1 + argc;
        if argc < code.nrequired as usize || argc > npos && !code.rest {
            self.no_keywords(id, keywords)?;
            return Err(self.callee_arity(id, (owner, mid), a.at, argc));
        }
        if code.rest_or_post {
            if a.kw {
                self.mark_keywords(id, argc.checked_sub(1).map(|i| self.ec.regs[a.at + 1 + i]));
            }
            if code.kw {
                let r = self.push_root(keywords);
                self.enter_rest(id, a.at, argc);
                let keywords = self.root(r);
                self.pop_root();
                return self.enter_bind(id, owner, mid, cref, a, dst, flags, keywords);
            }
            self.enter_rest(id, a.at, argc);
        } else {
            // The registers past the parameters start nil: a value left by an earlier frame is
            // no root.
            self.ec.regs[(a.at + 1 + code.nparams as usize).min(a.at + frame)..a.at + frame].fill(Value::NIL);
            self.ec.regs[end..a.at + 1 + npos].fill(Value::UNDEF);
            if code.kw {
                return self.enter_bind(id, owner, mid, cref, a, dst, flags, keywords);
            }
        }
        let home = self.next_frame();
        self.push_frame(Frame { func: id, base: a.at as u32, pc: 0, dst, blk: a.blk, own: NO_BLOCK, cref, flags: flags | IS_HOME, method: (owner, mid), home })
    }

    /// `enter_func` of a method that is not compiled yet, or whose frame needs more registers.
    #[cold]
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn enter_func_slow(&mut self, id: FuncId, owner: ClassId, mid: Sym, cref: Cref, a: Args, dst: u32, flags: u32) -> Result<()> {
        if self.code(id).is_deferred() {
            self.compile_deferred(id)?;
        }
        self.reserve(a.at + self.code(id).frame as usize)?;
        self.enter_func(id, owner, mid, cref, a, dst, flags)
    }

    /// `enter_func` of a method with `*rest` or required parameters after the optional ones:
    /// its `argc` positional arguments laid out.  (Not in line: binary_trees +0.3 %.)
    #[inline(never)]
    fn enter_rest(&mut self, id: FuncId, at: usize, argc: usize) {
        let code = self.code(id);
        let frame = at + code.frame as usize;
        if code.npost == 0 {
            // (all but those of `*rest` are in their places)
            let nfix = (code.nparams - code.nkw as u32 - code.block_param as u32) as usize - 1;
            let fixed = argc.min(nfix);
            let extra = self.ec.regs[at + 1 + fixed..at + 1 + argc].to_vec();
            self.ec.regs[at + 1 + fixed..at + 1 + nfix].fill(Value::UNDEF);
            self.ec.regs[at + 1 + nfix..frame].fill(Value::NIL);
            if code.kw {
                self.clear_keywords(id, at);
            }
            let outer = std::mem::replace(&mut self.ec.sp, frame);
            let arr = self.new_array(extra);
            self.ec.sp = outer;
            self.ec.regs[at + 1 + nfix] = arr;
            return;
        }
        let given = self.ec.regs[at + 1..at + 1 + argc].to_vec();
        // The registers past the parameters start nil, those that held arguments too: before
        // the allocation of `*rest`, when the frame is a root.
        self.ec.regs[(at + 1 + code.nparams as usize).min(frame)..frame].fill(Value::NIL);
        if code.kw {
            self.clear_keywords(id, at);
        }
        self.lay_out_params(id, at, &given);
    }

    /// The end of `enter_func` of a method that takes keywords (or `*rest`): its frame, then its
    /// keywords from the Hash `keywords` (UNDEF: none given).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn enter_bind(&mut self, id: FuncId, owner: ClassId, mid: Sym, cref: Cref, a: Args, dst: u32, flags: u32, keywords: Value) -> Result<()> {
        self.no_keywords(id, keywords)?;
        let home = self.next_frame();
        self.clear_keywords(id, a.at);
        self.push_frame(Frame { func: id, base: a.at as u32, pc: 0, dst, blk: a.blk, own: NO_BLOCK, cref, flags: flags | IS_HOME, method: (owner, mid), home })?;
        self.bind_keywords(id, a.at, keywords, a.own)
    }

    /// The registers of the keywords of a frame of `id` at `at`: none given.
    #[inline]
    fn clear_keywords(&mut self, id: FuncId, at: usize) {
        let (code, info) = (&self.codes[id.0 as usize], &self.infos[id.0 as usize]);
        let end = at + 1 + (code.nparams - code.block_param as u32) as usize;
        self.ec.regs[end - code.nkw as usize..end].fill(Value::UNDEF);
        if info.kwrest {
            self.ec.regs[end - 1] = Value::NIL;
        }
    }

    /// The keywords of the frame on top, of `id` at `at` (`clear_keywords`), from the Hash
    /// `keywords` (UNDEF: none given).  Missing and unknown ones are an ArgumentError in the
    /// callee, whose frame is dropped.  `own`: `Args::own`.
    fn bind_keywords(&mut self, id: FuncId, at: usize, keywords: Value, own: bool) -> Result<()> {
        let (code, info) = (self.code(id), &self.infos[id.0 as usize]);
        if !code.kw || keywords == Value::UNDEF && info.nkwreq == 0 && (!info.kwrest || info.kwanon) || info.nokey {
            return Ok(());
        }
        // (`Op::Shadow` has not run yet: what `GARUBY_CHECK_LOCALS` has there is of a frame before)
        self.ec.shadows.truncate(self.ec.frames.len() - 1);
        let outer = std::mem::replace(&mut self.ec.sp, at + code.frame as usize);
        let mut r = self.bind_keyword_hash(id, at, keywords, own);
        self.ec.sp = outer;
        if let Err(e) = &mut r {
            self.leave_unentered(id, e);
        }
        r
    }

    fn bind_keyword_hash(&mut self, id: FuncId, at: usize, keywords: Value, own: bool) -> Result<()> {
        let (code, info) = (self.code(id), self.infos[id.0 as usize]);
        let names = self.kw_lists[info.kw_names as usize];
        let end = at + 1 + (code.nparams - code.block_param as u32) as usize;
        let first = end - code.nkw as usize;
        let (mut found, mut size, mut special) = (0, 0, false);
        if keywords != Value::UNDEF {
            let h = self.heap.external::<crate::hash::RHash>(keywords).expect("the Hash of the keywords");
            size = h.len();
            special = h.special() || self.class_of(keywords) != ClassId::HASH;
            for (i, &name) in names.iter().enumerate() {
                if let Some(v) = h.symbol_value(name) {
                    self.ec.regs[first + i] = v;
                    found += 1;
                }
            }
        }
        if self.ec.regs[first..first + info.nkwreq as usize].contains(&Value::UNDEF) {
            let missing: Vec<String> = (0..info.nkwreq as usize).filter(|&i| self.ec.regs[first + i] == Value::UNDEF).map(|i| Value::symbol(names[i]).literal_inspect()).collect();
            let s = if missing.len() == 1 { "" } else { "s" };
            return err(ClassId::ARGUMENT_ERROR, format!("missing keyword{s}: {}", missing.join(", ")));
        }
        let top = self.ec.sp;
        // (an anonymous `**` that gets nothing stays nil: only calls, `super` and eval read it)
        if info.kwrest && (!info.kwanon || size != found || special) {
            // The others: a copy without the named ones, with its class, its default and `compare_by_identity`, as CRuby.
            let rest = if size == found && !special {
                self.new_hash()
            } else if own {
                keywords
            } else {
                self.push_root(keywords);
                let mut h = self.keyword_hash(keywords, false);
                // (a method of the core written in Ruby reads it with methods: not those of a subclass, no default)
                if special && self.internal_func(id) {
                    h = self.super_hash(h);
                }
                self.pop_root();
                h
            };
            self.ec.regs[end - 1] = rest;
            if found > 0 && (size != found || special) {
                for &name in names {
                    // (read again: the search may run the `eql?` of a key)
                    self.hash_delete(self.ec.regs[end - 1], Value::symbol(name), self.ec.sp)?;
                }
            }
            return Ok(());
        }
        if size == found {
            return Ok(());
        }
        let unknown: Vec<Value> = self.hash(keywords).unwrap().pairs().map(|p| p.0).filter(|k| !matches!(k.kind(), Kind::Symbol(k) if names.contains(&k))).collect();
        let n = unknown.len();
        // `inspect` of each may collect: the keys are in a rooted Array meanwhile.
        let list = self.new_array(unknown);
        let r = self.push_root(list);
        let mut shown = Vec::new();
        let mut done = Ok(());
        for i in 0..n {
            let u = self.array(self.root(r)).unwrap()[i];
            match self.send(u, intern("inspect"), &[], top) {
                Ok(s) => shown.push(String::from_utf8_lossy(self.string_bytes(s).unwrap_or(b"?")).into_owned()),
                Err(e) => {
                    done = Err(e);
                    break;
                }
            }
        }
        self.pop_root();
        done?;
        let s = if n == 1 { "" } else { "s" };
        err(ClassId::ARGUMENT_ERROR, format!("unknown keyword{s}: {}", shown.join(", ")))
    }

    /// `**nil` and a call with `keywords`: an error before anything else is looked at.
    #[inline]
    fn no_keywords(&self, id: FuncId, keywords: Value) -> Result<()> {
        if self.infos[id.0 as usize].nokey && self.hash(keywords).is_some_and(|h| !h.is_empty()) { err(ClassId::ARGUMENT_ERROR, "no keywords accepted") } else { Ok(()) }
    }

    /// `e` was raised for the arguments of the frame on top, of `id`: the backtrace has it, at
    /// the line of its `def` (CRuby's raise_argument_error), and it is dropped.
    #[cold]
    #[inline(never)]
    fn leave_unentered(&mut self, id: FuncId, e: &mut RubyError) {
        if e.jump.is_none() && e.backtrace.is_empty() {
            self.fill_backtrace(e, false);
            if let Some(p) = e.backtrace.first_mut() {
                // (that frame of CRuby's knows no method of a block)
                if self.codes[id.0 as usize].block_level > 0 {
                    p.method = None;
                }
                // (one of the core has the place of its caller: `fill_backtrace`)
                if let Some(&(_, line)) = self.sigs.get(&id.0)
                    && line != 0
                    && !self.internal_func(id)
                {
                    p.at.1 = line;
                }
                // (a method of the core: in C there, whose place is its caller's)
                let core = |at: (u32, u32)| self.files[at.0 as usize].starts_with("<internal:");
                if core(p.at) && let Some(at) = e.backtrace.iter().map(|p| p.at).find(|at| !core(*at)) {
                    e.backtrace[0].at = at;
                }
            }
        }
        self.ec.frames.pop();
    }

    /// The ArgumentError of a call of `id` with `argc` positional arguments.
    #[cold]
    #[inline(never)]
    fn callee_arity(&mut self, id: FuncId, method: (ClassId, Sym), at: usize, argc: usize) -> Box<RubyError> {
        let code = self.code(id);
        let r = Self::arity_error(argc, code.nrequired, if code.rest { u32::MAX } else { code.nparams - code.nkw as u32 - code.block_param as u32 });
        let mut e = r.expect_err("an error");
        self.name_required(id, &mut e);
        // (no more frames: without it)
        if self.push_frame(Frame { func: id, base: at as u32, pc: 0, dst: 0, blk: NO_BLOCK, own: NO_BLOCK, cref: 0, flags: IS_HOME, method, home: 0 }).is_ok() {
            self.leave_unentered(id, &mut e);
        }
        e
    }

    /// CRuby's rb_arity_error_new names the required keywords, if one was not given.
    fn name_required(&self, id: FuncId, e: &mut RubyError) {
        let info = &self.infos[id.0 as usize];
        if info.nkwreq > 0 {
            let names: Vec<String> = self.kw_lists[info.kw_names as usize][..info.nkwreq as usize].iter().map(|n| n.name().to_string()).collect();
            e.msg.pop();
            e.msg += &format!("; required keyword{}: {})", if names.len() == 1 { "" } else { "s" }, names.join(", "));
        }
    }

    /// A call whose last arguments are the values of the keywords `names`, laid out in the
    /// registers `a.at ..`, of a method that takes them by name: its frame (true).  False,
    /// nothing done: they have to be a Hash (`collect_keywords`).
    #[allow(clippy::too_many_arguments)]
    fn enter_names(&mut self, id: FuncId, owner: ClassId, mid: Sym, cref: Cref, a: Args, names: u32, dst: u32, flags: u32) -> Result<bool> {
        let (code, info) = (self.code(id), self.infos[id.0 as usize]);
        let given = self.kw_lists[names as usize];
        let argc = a.argc - given.len();
        let npos = (code.nparams - code.nkw as u32) as usize;
        if code.nkw == 0 || info.kwrest || argc < code.nrequired as usize || argc > npos && !code.rest {
            return Ok(false);
        }
        let params = self.kw_lists[info.kw_names as usize];
        let mut found = 0;
        for (i, p) in params.iter().enumerate() {
            match given.contains(p) {
                true => found += 1,
                false if i < info.nkwreq as usize => return Ok(false),
                false => {}
            }
        }
        if found != given.len() {
            return Ok(false);
        }
        if code.is_deferred() {
            self.compile_deferred(id)?;
        }
        let code = self.code(id);
        let frame = code.frame as usize;
        self.reserve((a.at + frame).max(a.top()))?;
        // (no allocation until they are in the frame)
        let values = self.ec.regs[a.at + 1 + argc..a.top()].to_vec();
        let positional = code.rest_or_post.then(|| self.ec.regs[a.at + 1..a.at + 1 + argc].to_vec());
        self.ec.regs[(a.at + 1 + code.nparams as usize).min(a.at + frame)..a.at + frame].fill(Value::NIL);
        self.ec.regs[a.at + 1 + argc.min(npos)..a.at + 1 + npos].fill(Value::UNDEF);
        for (i, p) in params.iter().enumerate() {
            self.ec.regs[a.at + 1 + npos + i] = given.iter().position(|g| g == p).map_or(Value::UNDEF, |j| values[j]);
        }
        if let Some(positional) = positional {
            self.lay_out_params(id, a.at, &positional);
        }
        let home = self.next_frame();
        self.push_frame(Frame { func: id, base: a.at as u32, pc: 0, dst, blk: a.blk, own: NO_BLOCK, cref, flags: flags | IS_HOME, method: (owner, mid), home })?;
        Ok(true)
    }

    /// `enter_names` of a method of `...`: the values of the keywords stay the last ones of its hidden Array, and its
    /// hidden `**` is the number of their names, for `tail_args`.  False, nothing done: fewer arguments than its others.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn enter_dots(&mut self, id: FuncId, owner: ClassId, mid: Sym, cref: Cref, a: Args, names: u32, dst: u32, flags: u32) -> Result<bool> {
        let code = self.code(id);
        let nfix = (code.nparams - code.nkw as u32) as usize - 1;
        if a.argc - self.kw_lists[names as usize].len() < nfix {
            return Ok(false);
        }
        let r = self.enter_func(id, owner, mid, cref, a, dst, flags);
        if r.is_err() && flags & PUSHED != 0 {
            self.ec.blocks.truncate(a.blk as usize);
        }
        r?;
        self.ec.regs[a.at + code.nparams as usize] = Value::fixnum(names as i64).expect("a small number");
        Ok(true)
    }

    /// `call_site_flags` of a call with the keywords `names`, its arguments laid out: done (as that
    /// says), or (Err) the arguments with a Hash of them.
    #[inline(never)]
    fn call_names(&mut self, m: Method, a: Args, names: u32, dst: usize, flags: u32) -> Result<std::result::Result<bool, Args>> {
        match m {
            Method::Func(id, owner, mid, cref) if self.infos[id.0 as usize].dots && self.enter_dots(id, owner, mid, cref, a, names, dst as u32, flags)? => {
                return if crate::interrupt::pending() { self.run_pushed(dst) } else { Ok(true) }.map(Ok);
            }
            Method::Func(id, owner, mid, cref) if self.codes[id.0 as usize].nkw != 0 => match self.enter_names(id, owner, mid, cref, a, names, dst as u32, flags) {
                Ok(true) => return if crate::interrupt::pending() { self.run_pushed(dst) } else { Ok(true) }.map(Ok),
                Ok(false) => {}
                Err(e) => {
                    if flags & PUSHED != 0 {
                        self.ec.blocks.truncate(a.blk as usize);
                    }
                    return Err(e);
                }
            },
            m if self.is_class_new(m) && self.sends_new() => {
                if let Some(r) = self.new_names(a, names) {
                    self.ec.regs[dst] = r?;
                    return Ok(Ok(false));
                }
            }
            _ => {}
        }
        Ok(Err(self.collect_keywords(a, names)))
    }

    /// The op that runs is a send of `new` without a block: CRuby makes the object there, with no frame of
    /// `Class#new` (`is_opt_new`); by `super`, an alias or with `&b` there is one, which `class_new` has.
    fn sends_new(&self) -> bool {
        let f = self.cur();
        let Op::Send(_, _, site) = self.codes[f.func.0 as usize].ops[(f.pc as usize).saturating_sub(1)].get() else { return false };
        let s = &self.sites[site as usize];
        s.mid == crate::insn::NEW && matches!(s.block, SiteBlock::None)
    }

    /// The keywords `names` of a call laid out in the registers `a.at ..` as a Hash, its last argument.
    #[inline(never)]
    fn collect_keywords(&mut self, a: Args, names: u32) -> Args {
        let names = self.kw_lists[names as usize];
        let first = a.top() - names.len();
        let outer = std::mem::replace(&mut self.ec.sp, a.top());
        let h = self.new_hash_for(names.len());
        let r = self.push_root(h);
        for (i, &name) in names.iter().enumerate() {
            let v = self.ec.regs[first + i];
            self.hash_set(self.root(r), Value::symbol(name), v, a.top()).expect("a Symbol key");
        }
        self.ec.regs[first] = self.pop_root();
        self.ec.sp = outer;
        Args { argc: a.argc - names.len() + 1, kw: true, own: true, ..a }
    }

    /// `C.new(k: 1)` of a class of plain objects whose `initialize` takes the keywords by name:
    /// the object, without a Hash.  None: `class_new` does it.
    fn new_names(&mut self, a: Args, names: u32) -> Option<Result> {
        let Kind::Class(c) = self.ec.regs[a.at].kind() else { return None };
        if c == ClassId::CLASS || c == ClassId::MODULE || self.classes[c.0 as usize].is_singleton || crate::builtins::class_alloc_kind(self, c) != Some(crate::heap::Kind::Plain) {
            return None;
        }
        let Some(Method::Func(id, owner, mid, cref)) = self.send_lookup(c, crate::insn::INITIALIZE) else { return None };
        if self.codes[id.0 as usize].nkw == 0 {
            return None;
        }
        let outer = std::mem::replace(&mut self.ec.sp, a.top());
        let obj = self.new_object(c);
        self.ec.sp = outer;
        let recv = std::mem::replace(&mut self.ec.regs[a.at], obj);
        let r = self.push_root(obj);
        let v = match self.enter_names(id, owner, mid, cref, a, names, 0, ENTRY) {
            Ok(true) => self.run().map(|_| ()),
            Ok(false) => {
                self.pop_root();
                self.ec.regs[a.at] = recv;
                return None;
            }
            Err(e) => Err(e),
        };
        let obj = self.root(r);
        self.pop_root();
        Some(v.map(|()| obj))
    }

    /// Calls `m` on the receiver and arguments in registers `a.at ..`, from Rust (a method runs
    /// in a `run` of its own).
    #[inline]
    fn invoke(&mut self, m: Method, a: Args) -> Result {
        // (a function's frame: `run` does, once its registers are laid out)
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        if !matches!(m, Method::Func(..)) {
            self.gc_point_regs(a.at, a.top());
        }
        match m {
            Method::Func(id, owner, mid, cref) => {
                self.enter_func(id, owner, mid, cref, a, 0, ENTRY)?;
                self.run()
            }
            Method::Builtin(f, arity, owner, mid) => self.invoke_builtin(f, arity, owner, mid, a),
            Method::AttrReader(name) => {
                Self::check_arity(a.argc, 0, 0)?;
                Ok(self.get_ivar(self.ec.regs[a.at], name))
            }
            Method::AttrWriter(name) => {
                Self::check_arity(a.argc, 1, 1)?;
                let v = self.ec.regs[a.at + 1];
                self.set_ivar(self.ec.regs[a.at], name, v)?;
                Ok(v)
            }
            Method::Proc(i, owner, mid) => self.invoke_bmethod(i, owner, mid, a),
            Method::Missing(mid, why) => self.invoke_missing(mid, why, a),
            Method::Lazy(i) => self.invoke_lazy(i, a),
            Method::Undef | Method::ZSuper => unreachable!("a call of an entry that is not a method"),
        }
    }

    /// `invoke` of `Method::Builtin`.
    #[inline(always)]
    fn invoke_builtin(&mut self, f: Builtin, arity: i32, owner: ClassId, mid: Sym, a: Args) -> Result {
        self.push_frame(Frame { func: NO_FUNC, base: a.at as u32, pc: 0, dst: 0, blk: a.blk, own: NO_BLOCK, cref: 0, flags: BUILTIN, method: (owner, mid), home: 0 })?;
        // Its receiver and arguments are roots while it runs.
        let outer = std::mem::replace(&mut self.ec.sp, a.top());
        let r = if arity >= 0 { Self::check_arity(a.argc, arity as u32, arity as u32).and_then(|()| f(self, a)) } else { f(self, a) };
        self.ec.sp = outer;
        // A checking build: what a builtin returns is current (a value kept across a GC
        // point would be caught only where it is followed, or as "a stale root").
        if let Ok(v) = r && !self.heap.is_current(v) {
            panic!("{} returned a stale reference {:#x}", self.method_label(owner, mid), v.raw());
        }
        let r = match r {
            // The backtrace from where it was raised: here, unless it is `raise` or the
            // default `method_missing` (CRuby pops its frame), which are not in it.
            Err(mut e) if e.jump.is_none() && e.backtrace.is_empty() => {
                self.fill_backtrace(&mut e, mid == self.raise_sym || mid == self.missing_sym);
                Err(e)
            }
            r => r,
        };
        self.ec.frames.pop();
        r
    }

    /// `invoke` of `Method::Proc`: its Proc as a lambda with the receiver as self, given the
    /// call's block (CRuby's vm_call_bmethod).
    #[cold]
    #[inline(never)]
    fn invoke_bmethod(&mut self, i: u32, owner: ClassId, mid: Sym, a: Args) -> Result { self.invoke_bmethod_as(i, owner, mid, a, Holder::NONE) }

    /// `invoke_bmethod` of the place `holder` of its owner (`super_place`).
    #[inline(never)]
    fn invoke_bmethod_as(&mut self, i: u32, owner: ClassId, mid: Sym, a: Args, holder: Holder) -> Result {
        let p = self.proc_data(self.bmethods[i as usize]).expect("a bmethod without its Proc");
        let args = self.ec.regs[a.at + 1..a.top()].to_vec();
        let h = self.push_proc(&p);
        if p.sym.is_some() {
            // `define_method(:x, &:name)`: the first argument is the receiver of `name`.
            let v = self.invoke_block(h, &args, a.kw, a.blk, a.top());
            self.ec.blocks.truncate(h as usize);
            return v;
        }
        let b = &mut self.ec.blocks[h as usize];
        b.self_v = self.ec.regs[a.at];
        b.lambda = true;
        let v = match self.enter_block(h, &args, a.kw, a.blk, a.top(), 0, ENTRY | BMETHOD) {
            Ok(Some(v)) => Ok(v),
            Ok(None) => {
                let f = self.ec.frames.last_mut().unwrap();
                f.method = (owner, mid);
                f.flags |= holder.flags();
                self.run()
            }
            Err(e) => Err(e),
        };
        self.ec.blocks.truncate(h as usize);
        v
    }

    /// Adds a method that runs the Proc `p` (`Method::Proc`).
    pub(crate) fn bmethod(&mut self, p: Value, owner: ClassId, mid: Sym) -> Method {
        let i = match self.bmethod_free.pop() {
            Some(i) => {
                self.bmethods[i as usize] = p;
                self.bmethod_owners[i as usize] = owner;
                i
            }
            None => {
                self.bmethods.push(p);
                self.bmethod_owners.push(owner);
                self.bmethods.len() as u32 - 1
            }
        };
        Method::Proc(i, owner, mid)
    }

    /// `define_method` (a builtin) of `m` as `mid` in `c`: the default visibility of the caller
    /// if it runs in `c` itself (its self is `c`; as CRuby's rb_vm_cref_in_context), else public.
    pub(crate) fn define_method_from_builtin(&mut self, c: ClassId, mid: Sym, m: Method, top: usize) -> Result<()> {
        self.check_class_frozen(c)?;
        let caller = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0);
        let default = match caller {
            Some(f) if self.ec.regs[f.base as usize] == Value::class(c) => self.default_visibility(self.visibility_scope(f)),
            _ => DefaultVisibility::Of(Visibility::Public),
        };
        let vis = match default {
            DefaultVisibility::Of(v) => v,
            DefaultVisibility::ModuleFunction => Visibility::Private,
        };
        self.set_method(c, mid, m, vis);
        self.method_added(c, mid, top)?;
        if default == DefaultVisibility::ModuleFunction {
            self.module_function(c, mid, m, top)?;
        }
        Ok(())
    }

    /// The method of the Ruby frame nearest below the builtin running (None: a class body, the
    /// top level; in a block, the method it is in).
    pub(crate) fn caller_method(&self) -> Option<(ClassId, Sym)> { self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).and_then(|f| f.method()) }

    /// A send without an inline cache.
    pub(crate) fn send(&mut self, recv: Value, mid: Sym, args: &[Value], top: usize) -> Result { self.send_kw(recv, mid, args, NO_BLOCK, false, top) }

    /// A send from a builtin, passing a block.
    pub(crate) fn send_with_block(&mut self, recv: Value, mid: Sym, args: &[Value], blk: Blk, top: usize) -> Result { self.send_kw(recv, mid, args, blk, false, top) }

    /// A send from a builtin that passes on its own arguments' keywords (`Class#new`, `send`).
    pub(crate) fn send_passing(&mut self, recv: Value, mid: Sym, args: &[Value], a: &Args) -> Result { self.send_kw(recv, mid, args, a.blk, a.kw, a.top()) }

    /// A send from a builtin, which may call a private method; `method_missing` if there is none.
    pub(crate) fn send_kw(&mut self, recv: Value, mid: Sym, args: &[Value], blk: Blk, kw: bool, top: usize) -> Result {
        let class = self.class_of(recv);
        match self.send_lookup(class, mid) {
            Some(m) => self.call_kw(m, recv, args, blk, kw, top),
            None => self.method_missing(recv, mid, args, blk, kw, top, Missing::NoEntry),
        }
    }

    /// `send_kw`; `public`: as a call with an explicit receiver, which finds no private or protected method.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn send_as(&mut self, recv: Value, mid: Sym, args: &[Value], blk: Blk, kw: bool, public: bool, top: usize) -> Result {
        match self.send_entry(self.class_of(recv), mid) {
            Some((_, vis @ (Visibility::Private | Visibility::Protected))) if public => self.method_missing(recv, mid, args, blk, kw, top, Self::missing_of(vis)),
            Some((m, _)) => self.call_kw(m, recv, args, blk, kw, top),
            None => self.method_missing(recv, mid, args, blk, kw, top, Missing::NoEntry),
        }
    }

    /// The constant `name` of `c` itself (a core one that is made at its first use is made, an `autoload` loaded).
    pub(crate) fn own_constant(&mut self, c: ClassId, name: Sym, top: usize) -> Result<Option<Value>> {
        if c == ClassId::OBJECT {
            self.lazy_names(name);
            self.lazy_lib_const(name, top).transpose()?;
        }
        self.const_to_reopen(c, name, top)
    }

    /// `send_kw` with the block `p` (a Proc, a Symbol, nil), as `recv.mid(*args, &p)`.
    pub(crate) fn send_with_proc(&mut self, recv: Value, mid: Sym, args: &[Value], p: Value, kw: bool, public: bool, top: usize) -> Result {
        let h = self.push_passed_block(p)?;
        if h == TO_PROC {
            let class = self.class_name(self.real_class(self.class_of(p)));
            return err(ClassId::TYPE_ERROR, format!("wrong argument type {class} (expected Proc)"));
        }
        let r = self.send_as(recv, mid, args, h, kw, public, top);
        if h == NO_BLOCK { r } else { self.after_block_call(r, h) }
    }

    /// `call_kw` with the block `p`, a Proc.
    pub(crate) fn call_with_proc(&mut self, m: Method, recv: Value, args: &[Value], p: Value, kw: bool, top: usize) -> Result {
        let h = self.push_passed_block(p)?;
        let r = self.call_kw(m, recv, args, h, kw, top);
        if h == NO_BLOCK { r } else { self.after_block_call(r, h) }
    }

    /// `yield_block` with the last argument as keywords.
    pub(crate) fn yield_block_kw(&mut self, a: &Args, args: &[Value], kw: bool) -> Result { self.invoke_block(a.blk, args, kw, NO_BLOCK, a.top()) }

    /// `yield_block_kw` passing the block `p` (a Proc or nil) on.
    pub(crate) fn yield_block_with(&mut self, a: &Args, args: &[Value], kw: bool, p: Value) -> Result {
        if p == Value::NIL {
            return self.yield_block_kw(a, args, kw);
        }
        let h = self.push_passed_block(p)?;
        if h == TO_PROC {
            return err(ClassId::TYPE_ERROR, "wrong argument type (expected Proc)");
        }
        let r = self.invoke_block(a.blk, args, kw, h, a.top());
        self.after_block_call(r, h)
    }

    /// `super` from a builtin that is `method` (its owner and name).
    pub(crate) fn super_of(&mut self, recv: Value, method: Option<(ClassId, Sym)>, args: &[Value], blk: Blk, kw: bool, top: usize) -> Result {
        let (m, _) = self.find_super(recv, method, 0)?;
        self.call_kw(m, recv, args, blk, kw, top)
    }

    pub(crate) fn frame_depth(&self) -> u32 { self.ec.frames.len() as u32 }
    /// The method of the frame `depth` counts to (None: 0).
    pub(crate) fn method_at(&self, depth: u32) -> Option<(ClassId, Sym)> { self.ec.frames.get((depth as usize).wrapping_sub(1)).and_then(|f| f.method()).map(|(c, m)| (c, m.plain())) }

    /// Runs `f` as a builtin that was called with nil and no arguments at `top`.
    pub(crate) fn with_no_args(&mut self, top: usize, blk: Blk, f: impl FnOnce(&mut Self, Args) -> Result) -> Result {
        let a = Args { at: top, argc: 0, blk, kw: false, own: false };
        self.reserve(a.top())?;
        self.ec.regs[top] = Value::NIL;
        let outer = std::mem::replace(&mut self.ec.sp, a.top());
        let r = f(self, a);
        self.ec.sp = outer;
        r
    }

    /// Puts the positional arguments `given` (as many as the parameters of `id` take) in the
    /// parameters of the frame at `at`, which are past `given`'s values in the registers:
    /// the leading required ones, the optional ones (UNDEF if not given), `*rest` (an Array of
    /// what is left) and the required ones after.
    /// The registers of the frame must hold values: they are roots for the Array.
    #[inline(never)]
    fn lay_out_params(&mut self, id: FuncId, at: usize, given: &[Value]) {
        let code = &self.codes[id.0 as usize];
        let (nlead, npost) = ((code.nrequired - code.npost) as usize, code.npost as usize);
        let nopt = code.nparams as usize - code.nrequired as usize - code.rest as usize - code.nkw as usize - code.block_param as usize;
        let (rest, frame) = (code.rest, code.frame as usize);
        let n = given.len();
        let opts = (n - nlead - npost).min(nopt);
        let p = at + 1;
        self.ec.regs[p..p + nlead].copy_from_slice(&given[..nlead]);
        self.ec.regs[p + nlead..p + nlead + opts].copy_from_slice(&given[nlead..nlead + opts]);
        self.ec.regs[p + nlead + opts..p + nlead + nopt].fill(Value::UNDEF);
        let mut q = p + nlead + nopt;
        if rest {
            self.ec.regs[q] = Value::NIL;
            q += 1;
        }
        self.ec.regs[q..q + npost].copy_from_slice(&given[n - npost..]);
        if rest {
            let extra = given[nlead + opts..n - npost].to_vec();
            let outer = std::mem::replace(&mut self.ec.sp, at + frame);
            let arr = self.new_array(extra);
            self.ec.sp = outer;
            self.ec.regs[p + nlead + nopt] = arr;
        }
    }

    pub(crate) fn next_frame(&mut self) -> u64 {
        self.frame_serial += 1;
        self.frame_serial
    }

    /// Calls the block `h`: missing arguments are nil, extra ones are dropped, and one Array
    /// given to a block of several parameters is its elements; a lambda checks them as a method.
    /// `blk` is the block given to the block (for its `&b`).
    /// `kw`: the last argument is the Hash of keyword arguments.  From Rust: the block runs in a
    /// `run` of its own.
    fn invoke_block(&mut self, h: Blk, args: &[Value], kw: bool, blk: Blk, top: usize) -> Result {
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        if self.heap.stress_calls() {
            let mut args = args.to_vec();
            self.collect(ClassId::OBJECT, &mut args);
            return self.invoke_block_checked(h, &args, kw, blk, top);
        }
        self.invoke_block_checked(h, args, kw, blk, top)
    }

    #[inline(always)]
    fn invoke_block_checked(&mut self, h: Blk, args: &[Value], kw: bool, blk: Blk, top: usize) -> Result {
        if self.enter_block_fast(h, args, top, 0, ENTRY) {
            return self.run();
        }
        match self.enter_block(h, args, kw, blk, top, 0, ENTRY)? {
            Some(v) => Ok(v),
            None => self.run(),
        }
    }

    /// `yield` from the interpreter, into register `dst`: true if it pushed the block's frame.
    #[inline]
    fn yield_op(&mut self, h: Blk, args: &[Value], kw: bool, top: usize, dst: usize) -> Result<bool> {
        match self.enter_block(h, args, kw, NO_BLOCK, top, dst as u32, 0)? {
            Some(v) => {
                self.ec.regs[dst] = v;
                Ok(false)
            }
            None => Ok(true),
        }
    }

    /// `enter_block` of a plain block (not `&:name`, not a lambda) whose parameters are only
    /// required or optional ones, given at least as many arguments (extra ones are dropped; so
    /// one Array is not spread), whose frame has at most SMALL_FRAME registers and fits in
    /// `regs` as it is: pushes the frame, true.  Else false, nothing done.
    #[inline(always)]
    fn enter_block_fast(&mut self, h: Blk, args: &[Value], top: usize, dst: u32, flags: u32) -> bool {
        let Some(br) = self.ec.blocks.get(h as usize) else { return false };
        // `&:name` has no function.
        if br.sym.is_some() || br.lambda {
            return false;
        }
        let code = crate::code::share(&self.codes[br.func.0 as usize]);
        let n = code.fast_lo as usize;
        // One unsigned compare for `n <= args.len() <= n + fast_span`.
        if !code.fast_block || args.len().wrapping_sub(n) > code.fast_span as usize || self.ec.frames.len() >= MAX_FRAMES {
            return false;
        }
        let Some(callee) = self.ec.regs.get_mut(top..).and_then(|r| r.first_chunk_mut::<SMALL_FRAME>()) else { return false };
        // As `send_op`: SMALL_FRAME nils in fixed stores, past the frame is unused.
        callee[0] = br.self_v;
        if code.frame <= 8 {
            callee[1..8].fill(Value::NIL);
        } else {
            callee[1..].fill(Value::NIL);
        }
        // The usual counts by fixed stores: `copy_from_slice` (and a loop, which LLVM turns into
        // one) called `index_mut` and `memcpy`, about 55 instructions a call.
        match (n, args) {
            (0, _) => {}
            (1, [a, ..]) => callee[1] = *a,
            (2, [a, b, ..]) => (callee[1], callee[2]) = (*a, *b),
            _ => callee[1..=n].copy_from_slice(&args[..n]),
        }
        callee[code.nregs as usize] = br.env;
        let f = Frame { func: br.func, base: top as u32, pc: 0, dst, blk: br.outer, own: h, cref: br.cref, flags, method: br.method, home: br.home };
        self.ec.frames.push(f);
        true
    }

    /// `yield` of plain arguments (`Op::InvokeBlock`) to a block `enter_block_fast` takes; the
    /// others go to `other_op`.
    #[inline(never)]
    fn invoke_block_op(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::InvokeBlock(d, start, len, _, false) = code.ops[pc - 1].get() else { unreachable!("not a plain yield") };
        if let Some(f) = self.ec.frames.last_mut()
            && let Some(args) = code.pool.get(start as usize..(start + len) as usize)
            && args.len() < SMALL_FRAME
        {
            // For the backtrace of what it calls, and the call's return.
            f.pc = pc as u32;
            let h = f.blk;
            let dst = (base + d as usize) as u32;
            // One or two arguments (the usual) staged in two, not SMALL_FRAME - 1, values.
            let pushed = if let Some(two) = args.first_chunk::<2>() {
                if args.len() == 2 {
                    let argv = [self.ec.regs[base + two[0].index()], self.ec.regs[base + two[1].index()]];
                    self.enter_block_fast(h, &argv, top, dst, 0)
                } else {
                    let mut argv = [Value::NIL; SMALL_FRAME - 1];
                    for (x, a) in argv.iter_mut().zip(args) {
                        *x = self.ec.regs[base + a.index()];
                    }
                    self.enter_block_fast(h, &argv[..args.len()], top, dst, 0)
                }
            } else if let Some(a) = args.first() {
                let argv = [self.ec.regs[base + a.index()]];
                self.enter_block_fast(h, &argv, top, dst, 0)
            } else {
                self.enter_block_fast(h, &[], top, dst, 0)
            };
            if pushed {
                return Ok(true);
            }
        }
        self.other_op(code, base, top, pc)
    }

    /// Pushes the frame of a call of the block `h` at `top` (`dst` and `flags` are the frame's),
    /// or calls it if it is `&:name` (its value).
    #[allow(clippy::too_many_arguments)]
    fn enter_block(&mut self, h: Blk, args: &[Value], kw: bool, blk: Blk, top: usize, dst: u32, flags: u32) -> Result<Option<Value>> {
        if h >= VALUES_BLOCK {
            if h == NO_BLOCK {
                return err(ClassId::LOCAL_JUMP_ERROR, "no block given (yield)");
            }
            return self.yield_values(args, kw, blk, top, dst, flags);
        }
        let mut br = self.ec.blocks[h as usize];
        if let Some(name) = br.sym.map(crate::insn::SymKey::get) {
            let Some((&recv, rest)) = args.split_first() else { return err(ClassId::ARGUMENT_ERROR, "no receiver given") };
            // (a builtin has no frame that `run` runs: this is the check of a loop around the block)
            let rest = rest.to_vec();
            let v = if self.refine.is_some() { self.call_refined_sym(br.cref, br.home == 1, recv, name, &rest, kw, top)? } else { self.send_as(recv, name, &rest, NO_BLOCK, kw, true, top)? };
            return if crate::interrupt::pending() { self.check_ints_with(v) } else { Ok(v) }.map(Some);
        }
        let code = self.code(br.func);
        if code.block_args_slow {
            let keywords = self.block_args(h, args, kw, blk, top)?;
            self.push_block_frame(h, self.ec.blocks[h as usize], top, dst, flags)?;
            return self.bind_keywords(br.func, top, keywords, false).map(|()| None);
        }
        if br.lambda {
            if args.len() < code.nrequired as usize || args.len() > code.nparams as usize && !code.rest {
                return Err(self.callee_arity(br.func, (NO_CLASS, Sym(0)), top, args.len()));
            }
        }
        let spread;
        let packed;
        let args = match args {
            [_] if code.pack => args,
            // rb_enum_values_pack: nil or an Array of the values.
            _ if code.pack => {
                let v = if args.is_empty() { Value::NIL } else { self.new_array(args.to_vec()) };
                br = self.ec.blocks[h as usize];
                packed = [v];
                if code.values && br.outer != NO_BLOCK {
                    return self.enter_values_block(h, br, v, top, dst, flags);
                }
                &packed[..]
            }
            // Not for `|a|`, `|*a|` or `|a = 1, *r|` (CRuby spreads it if a parameter is
            // required, or two are optional).
            [one] if !br.lambda && code.nparams > 1 && (code.nrequired > 0 || code.nparams - code.rest as u32 > 1) => {
                spread = match self.array(*one) {
                    Some(a) => a.to_vec(),
                    None => {
                        let v = self.block_arg0(*one, top)?;
                        br = self.ec.blocks[h as usize];
                        v
                    }
                };
                &spread[..]
            }
            _ => args,
        };
        if kw && code.rest {
            self.mark_keywords(br.func, args.last().copied());
        }
        let frame = code.frame as usize;
        self.reserve(top + frame)?;
        self.ec.regs[top] = br.self_v;
        let fixed = code.nparams as usize - code.rest as usize;
        for i in 0..fixed {
            let missing = if i < code.nrequired as usize { Value::NIL } else { Value::UNDEF };
            self.ec.regs[top + 1 + i] = args.get(i).copied().unwrap_or(missing);
        }
        self.ec.regs[top + 1 + fixed..top + frame].fill(Value::NIL);
        self.ec.regs[top + code.nregs as usize] = br.env;
        if code.rest {
            // The frame is a root during the allocation; `extra` is in the new Array.
            let extra = args.get(fixed..).unwrap_or(&[]).to_vec();
            let outer = std::mem::replace(&mut self.ec.sp, top + frame);
            let arr = self.new_array(extra);
            self.ec.sp = outer;
            self.ec.regs[top + 1 + fixed] = arr;
        }
        self.push_block_frame(h, br, top, dst, flags).map(|()| None)
    }

    /// Pushes the frame of the `|__mv|` block `h` given other than one value (`v`, them packed):
    /// `yield` in it goes to `yield_values`.
    #[cold]
    #[inline(never)]
    fn enter_values_block(&mut self, h: Blk, br: BlockRef, v: Value, top: usize, dst: u32, flags: u32) -> Result<Option<Value>> {
        let code = self.code(br.func);
        let frame = code.frame as usize;
        self.reserve(top + frame)?;
        self.ec.regs[top] = br.self_v;
        self.ec.regs[top + 1] = v;
        self.ec.regs[top + 2..top + frame].fill(Value::NIL);
        self.ec.regs[top + code.nregs as usize] = br.env;
        self.push_block_frame(h, br, top, dst, flags)?;
        self.ec.frames.last_mut().expect("the frame just pushed").blk = VALUES_BLOCK;
        Ok(None)
    }

    /// `yield(__mv)` in a `|__mv|` block given other than one value (`enter_values_block`):
    /// the values again, to the block of the block's method.
    #[cold]
    #[inline(never)]
    fn yield_values(&mut self, args: &[Value], kw: bool, blk: Blk, top: usize, dst: u32, flags: u32) -> Result<Option<Value>> {
        let h = self.real_blk(self.cur());
        let vs = match args {
            [v] if *v == Value::NIL => Vec::new(),
            [v] => self.array(*v).map(<[Value]>::to_vec).unwrap_or_else(|| vec![*v]),
            _ => args.to_vec(),
        };
        self.enter_block(h, &vs, kw, blk, top, dst, flags)
    }

    /// The block of the frame `f` (`VALUES_BLOCK` is its own block's).
    fn real_blk(&self, f: &Frame) -> Blk { if f.blk == VALUES_BLOCK { self.ec.blocks[f.own as usize].outer } else { f.blk } }

    /// The arguments of a block whose parameters `invoke_block` does not lay out itself, in its
    /// frame at `top`.  As in CRuby's vm_callee_setup_block_arg: a proc takes the elements of
    /// one Array (unless keywords are given), then is given nil for missing required arguments
    /// and drops extra ones.  Keyword arguments (`kw`) go to the keyword parameters; to a block
    /// without them they are a positional Hash.
    /// Gives that Hash back (UNDEF: none).
    #[inline(never)]
    fn block_args(&mut self, h: Blk, args: &[Value], kw: bool, blk: Blk, top: usize) -> Result {
        let br = self.ec.blocks[h as usize];
        let code = self.code(br.func);
        let (min, rest) = (code.nrequired as usize, code.rest);
        let nopt = code.nparams as usize - min - rest as usize - code.nkw as usize - code.block_param as usize;
        let max = if rest { usize::MAX } else { min + nopt };
        let mut given = args.to_vec();
        let keywords = if code.kw && kw { given.pop().unwrap_or(Value::UNDEF) } else { Value::UNDEF };
        self.no_keywords(br.func, keywords)?;
        if br.lambda {
            if given.len() < min || given.len() > max {
                return Err(self.callee_arity(br.func, (NO_CLASS, Sym(0)), top, given.len()));
            }
        } else {
            // `|a, &b|` takes the Array as `a`, as `|a|` does; so do `|a, k: 1|` and `|a = 1, k: 1|`
            // (vm_callee_setup_block_arg; `|*a, k: 1|` gets it in `a`).
            let one_param = min == 1 && code.npost == 0 && nopt == 0 && !rest;
            if let [one] = given[..]
                && !kw
                && (min > 0 || nopt > 1)
                && !one_param
            {
                given = match self.array(one) {
                    Some(a) => a.to_vec(),
                    None => self.block_arg0(one, top)?,
                };
            }
            if given.len() < min {
                given.resize(min, Value::NIL);
            }
            given.truncate(max);
        }
        if kw && rest {
            self.mark_keywords(br.func, given.last().copied());
        }
        // Read again: `block_arg0` may have collected.
        let br = self.ec.blocks[h as usize];
        let frame = code.frame as usize;
        self.reserve(top + frame)?;
        self.ec.regs[top] = br.self_v;
        self.ec.regs[top + 1..top + frame].fill(Value::NIL);
        self.ec.regs[top + code.nregs as usize] = br.env;
        let r = self.push_root(keywords);
        self.clear_keywords(br.func, top);
        self.lay_out_params(br.func, top, &given);
        if code.block_param {
            let outer = std::mem::replace(&mut self.ec.sp, top + frame);
            let p = self.block_to_proc(blk);
            self.ec.sp = outer;
            self.ec.regs[top + code.nparams as usize] = p;
        }
        let keywords = self.root(r);
        self.pop_root();
        Ok(keywords)
    }

    /// Pushes the frame of the block `h` (`br`) at `top`, which holds its arguments.
    #[inline]
    fn push_block_frame(&mut self, h: Blk, br: BlockRef, top: usize, dst: u32, flags: u32) -> Result<()> {
        let (home, flags) = if br.lambda { (self.next_frame(), flags | IS_HOME) } else { (br.home, flags) };
        self.push_frame(Frame { func: br.func, base: top as u32, pc: 0, dst, blk: br.outer, own: h, cref: br.cref, flags, method: br.method, home })
    }

    /// Runs eval's top level `func` (docs/eval.md 3.4) as a block of the frame the Binding `d`
    /// was made of, in the environment `env`.  `implicit`: that frame is the caller's, and
    /// `yield` in the code calls its block.
    /// Otherwise the Binding's block (a Proc) is.
    pub(crate) fn run_eval(&mut self, a: &Args, func: FuncId, d: &crate::heap::BindingData, env: Value, implicit: bool) -> Result {
        let mark = self.ec.blocks.len();
        let outer = match self.proc_data(d.blk) {
            _ if implicit => self.caller_block(),
            Some(p) => self.push_proc(&p),
            None => NO_BLOCK,
        };
        let cref = if self.refine.is_some() && implicit { self.eval_unit_scope(d.cref, func, None) } else { d.cref };
        // (a String `instance_eval`: another self than the caller's)
        let caller = self.ec.frames.iter().rev().find(|f| f.flags & BUILTIN == 0).map_or(d.self_v, |f| self.ec.regs[f.base as usize]);
        let self_class = if implicit && d.method.is_some() && caller != d.self_v { self.class_of(caller) } else { NO_CLASS };
        self.any_rebound |= self_class != NO_CLASS;
        let br = BlockRef { func, self_v: d.self_v, env, outer, home: d.home, method: d.method.unwrap_or((NO_CLASS, Sym(0))), cref, lambda: false, sym: None, brk: NO_BLOCK, place: ASK_HOME, self_class };
        let h = self.ec.blocks.len() as Blk;
        self.ec.push_block(br);
        let v = self.invoke_block(h, &[], false, NO_BLOCK, a.top());
        self.ec.blocks.truncate(mark);
        v
    }

    /// `yield` from a builtin.
    pub(crate) fn yield_block(&mut self, a: &Args, args: &[Value]) -> Result { self.invoke_block(a.blk, args, false, NO_BLOCK, a.top()) }

    /// `yield` from a builtin with `self_v` as the block's self and `c` as the class its `def`
    /// defines in (CRuby's yield_under: `class_exec`, `Class.new { }`).  `break` leaves the
    /// builtin's call, as from `yield_block`.
    pub(crate) fn yield_under(&mut self, a: &Args, self_v: Value, c: ClassId, args: &[Value]) -> Result { self.yield_under_kw(a, self_v, c, args, false) }

    /// `yield_under`; `kw`: the last argument is the Hash of keyword arguments (`instance_exec`, `class_exec`).
    pub(crate) fn yield_under_kw(&mut self, a: &Args, self_v: Value, c: ClassId, args: &[Value], kw: bool) -> Result {
        if a.blk == NO_BLOCK {
            return err(ClassId::LOCAL_JUMP_ERROR, "no block given (yield)");
        }
        let mut br = self.ec.blocks[a.blk as usize];
        if br.sym.is_none() {
            if br.method.0 != NO_CLASS {
                br.self_class = self.block_class(&br).unwrap_or(self.class_of(br.self_v));
                self.any_rebound = true;
            }
            br.self_v = self_v;
            br.cref = if self.refine.is_some() { self.eval_scope_refined(c, br.cref, br.func) } else { self.eval_scope(c, br.cref) };
        }
        let h = self.ec.blocks.len() as Blk;
        self.ec.push_block(br);
        let v = self.invoke_block(h, args, kw, NO_BLOCK, a.top());
        self.ec.blocks.truncate(h as usize);
        // `private` in the block lasts as long as it (the scope is used again by the next call).
        let scope = EVAL_SCOPE | br.cref as u64;
        if self.default_visibility.iter().any(|e| e.0 == scope) {
            self.default_visibility.retain(|e| e.0 != scope);
        }
        v
    }

    /// The block `h` as a Proc; the block of its method (`yield` in it) is a Proc too.
    pub(crate) fn block_to_proc(&mut self, h: Blk) -> Value { self.block_to_proc_at(h, self.ec.frames.len()) }

    /// `top`: the frames to look for its method in (`place_below`).
    fn block_to_proc_at(&mut self, h: Blk, top: usize) -> Value {
        gc_point!(self);
        if h == NO_BLOCK {
            return Value::NIL;
        }
        let b = &self.ec.blocks[h as usize];
        let (place, top) = if b.place == ASK_HOME && !self.is_module_method(b.method.0) { (0, top) } else { self.place_below(h, top) };
        let outer = self.block_to_proc_at(b.outer, top);
        // `blocks` are roots: `b` is read after the allocation of `outer`, which is a root
        // of the next one (the object being allocated).
        let b = self.ec.blocks[h as usize];
        let self_class = if self.any_rebound { self.block_class(&b).unwrap_or(NO_CLASS) } else { NO_CLASS };
        let data = ProcData { func: b.func, self_v: b.self_v, env: b.env, method: (b.method.0 != NO_CLASS).then_some(b.method), cref: b.cref, home: b.home, lambda: b.lambda, sym: b.sym, outer, brk: b.brk, place, self_class };
        self.new_proc(data)
    }

    /// Pushes the Proc `p` as a block, and the block of its method above it (so that
    /// truncating `blocks` to the handle drops both).
    fn push_proc(&mut self, p: &ProcData) -> Blk {
        let h = self.ec.blocks.len() as Blk;
        let mut b = BlockRef::of_proc(p);
        // `break` ends the call of the block literal it was made of if that call still runs.
        let live = self.ec.blocks.get(p.brk as usize).is_some_and(|o| o.func == p.func && o.home == p.home && o.env == p.env && o.self_v == p.self_v && o.brk == p.brk);
        if !live {
            b.brk = NO_BLOCK;
        }
        self.ec.push_block(b);
        if let Some(o) = self.proc_data(p.outer) {
            let outer = self.push_proc(&o);
            self.ec.blocks[h as usize].outer = outer;
        }
        h
    }

    pub(crate) fn proc_data(&self, v: Value) -> Option<ProcData> { self.heap.proc(v).copied() }

    /// Pushes the block that `&v` passes: a Proc, a Symbol (`&:name`), or none for nil.
    /// `TO_PROC` for anything else (`push_to_proc`).
    fn push_passed_block(&mut self, v: Value) -> Result<Blk> {
        let b = match v.kind() {
            Kind::Nil => return Ok(NO_BLOCK),
            Kind::Symbol(s) => BlockRef { func: FuncId(u32::MAX), self_v: Value::NIL, env: Value::NIL, outer: NO_BLOCK, home: 0, method: (NO_CLASS, Sym(0)), cref: self.pass_scope(), lambda: true, sym: Some(crate::insn::SymKey::new(s)), brk: NO_BLOCK, place: 0, self_class: NO_CLASS },
            _ => match self.proc_data(v) {
                Some(p) => return Ok(self.push_proc(&p)),
                None => return Ok(TO_PROC),
            },
        };
        self.ec.push_block(b);
        Ok(self.ec.blocks.len() as Blk - 1)
    }

    /// `&v` of a `v` that is no Proc: pushes what `v.to_proc` gives (CRuby's vm_to_proc).  A
    /// Ruby call: the receiver of the call being made is rooted across it, and given back.
    #[cold]
    #[inline(never)]
    fn push_to_proc(&mut self, v: Value, recv: Value, top: usize) -> Result<(Blk, Value)> {
        let m = self.lookup_here(self.class_of(v), intern("to_proc")).map(|e| e.0);
        let class = self.class_name(self.real_class(self.class_of(v))).to_string();
        self.push_root(recv);
        let p = match m {
            Some(m) => self.call(m, v, &[], NO_BLOCK, top),
            // (one that only `method_missing` answers)
            None => self.check_conversion(v, "to_proc", top).and_then(|p| match p {
                Some(p) => Ok(p),
                None => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {class} into Proc")),
            }),
        };
        let recv = self.pop_root();
        let p = p?;
        let Some(d) = self.proc_data(p) else {
            let got = self.class_name(self.real_class(self.class_of(p))).to_string();
            return err(ClassId::TYPE_ERROR, format!("can't convert {class} into Proc ({class}#to_proc gives {got})"));
        };
        Ok((self.push_proc(&d), recv))
    }

    /// `p.call(*args)` from Rust; a lambda's `break` is its value.
    pub(crate) fn call_proc(&mut self, p: Value, args: &[Value], top: usize) -> Result {
        self.call_proc_with(p, args, false, NO_BLOCK, top)
    }

    /// `kw`: the last argument is the Hash of keyword arguments.
    pub(crate) fn call_proc_with(&mut self, p: Value, args: &[Value], kw: bool, blk: Blk, top: usize) -> Result {
        let data = self.proc_data(p).expect("not a Proc");
        let h = self.push_proc(&data);
        let v = self.invoke_block(h, args, kw, blk, top);
        self.ec.blocks.truncate(h as usize);
        v
    }

    /// A `break` from `Op::Break` (its tag the handle of the block running, `UNRESOLVED_BREAK`
    /// set), in the block's frame: in a lambda it leaves the lambda (as `return`); else it ends
    /// the call the block literal was given to (`BlockRef::brk`), or is a LocalJumpError if that
    /// call has ended (a Proc called later).
    #[cold]
    #[inline(never)]
    fn resolve_break(&mut self, e: &mut Box<RubyError>) {
        let j = e.jump.as_mut().unwrap();
        let b = self.ec.blocks[j.tag & !UNRESOLVED_BREAK];
        if b.lambda {
            j.kind = JumpKind::Return;
            j.tag = self.cur().home as usize;
        } else if b.brk == NO_BLOCK {
            *e = err::<()>(ClassId::LOCAL_JUMP_ERROR, "break from proc-closure").unwrap_err();
        } else {
            j.tag = b.brk as usize;
        }
    }

    /// A call from the frame at `base` (its environment at `env`, its first free slot `top`) of
    /// `m` on `recv`, with the arguments in the frame's registers `args`, and the block literal
    /// `block` or else the block `pass`; its value goes to register `dst`.  A method's frame is
    /// pushed (true: `run` continues in it); anything else is called here.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn call_site(&mut self, m: Method, recv: Value, args: &[bassan::Value], block: SiteBlock, pass: Blk, base: usize, top: usize, dst: usize, splat: Splat, kw: KwCode) -> Result<bool> {
        self.call_site_flags(m, recv, args, block, pass, base, top, dst, splat, kw, 0)
    }

    /// `call_site`; `flags`: more of the frame of the method, if it is one of the program's (they are there before it runs:
    /// it may have run to its end when this returns, `run_pushed`).
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn call_site_flags(&mut self, m: Method, mut recv: Value, args: &[bassan::Value], block: SiteBlock, pass: Blk, base: usize, top: usize, dst: usize, splat: Splat, kw: KwCode, flags: u32) -> Result<bool> {
        let (blk, pushed) = match block {
            SiteBlock::Literal(func, env) => {
                let fr = self.cur();
                let b = BlockRef { func, self_v: self.ec.regs[base], env: self.ec.regs[base + env as usize], outer: fr.blk, home: fr.home, method: fr.method, cref: fr.cref, lambda: false, sym: None, brk: self.ec.blocks.len() as Blk, place: ASK_HOME, self_class: NO_CLASS };
                self.ec.push_block(b);
                (self.ec.blocks.len() as Blk - 1, true)
            }
            SiteBlock::Pass(r) | SiteBlock::Forward(r) => {
                let v = self.ec.regs[base + r as usize];
                let h = match self.push_passed_block(v)? {
                    TO_PROC => {
                        let (h, r) = self.push_to_proc(v, recv, top)?;
                        recv = r;
                        h
                    }
                    h => h,
                };
                (h, h != NO_BLOCK)
            }
            SiteBlock::None => (pass, false),
        };
        // The receiver and the arguments go to the callee's frame (a builtin's `Args`).
        let mut names = kw.names();
        let a = if splat.tail() {
            self.tail_args(m, recv, args, base, blk, kw.any(), splat == Splat::TailOwn, top).map(|(a, n)| {
                names = n;
                a
            })
        } else if splat.any() && self.marked_hashes && !kw.any() && self.marked_splat(args, base) {
            self.splat_marked(m, recv, self.ec.regs[base + args[0].index()], blk, top)
        } else if splat.any() {
            self.splat_args(recv, self.ec.regs[base + args[0].index()], blk, kw.any(), top)
        } else {
            self.reserve(top + 1 + args.len()).map(|()| {
                for (i, a) in args.iter().enumerate() {
                    self.ec.regs[top + 1 + i] = self.ec.regs[base + a.index()];
                }
                self.ec.regs[top] = recv;
                Args { at: top, argc: args.len(), blk, kw: kw == KwCode::HASH, own: false }
            })
        };
        // Out of registers (SystemStackError): the block pushed above goes, as below.
        if a.is_err() && pushed {
            self.ec.blocks.truncate(blk as usize);
        }
        let mut a = a?;
        if let Some(names) = names {
            match self.call_names(m, a, names, dst, if pushed { PUSHED } else { 0 } | flags)? {
                Ok(entered) => return Ok(entered),
                Err(hash) => a = hash,
            }
        }
        let (m, a) = match m {
            Method::Func(..) => (m, a),
            Method::Missing(mid, why) => self.through_missing(mid, why, a),
            m => self.through_send(m, a),
        };
        if let Method::Func(id, owner, mid, cref) = m {
            let r = self.enter_func(id, owner, mid, cref, a, dst as u32, if pushed { PUSHED } else { 0 } | flags);
            if r.is_err() && pushed {
                self.ec.blocks.truncate(blk as usize);
            }
            r?;
            return if crate::interrupt::pending() { self.run_pushed(dst) } else { Ok(true) };
        }
        let v = match m {
            Method::Proc(i, owner, mid) if flags != 0 => self.invoke_bmethod_as(i, owner, mid, a, Holder(flags >> HOLDER_SHIFT)),
            _ => self.invoke(m, a),
        };
        let v = if pushed { self.after_block_call(v, blk) } else { v };
        self.ec.regs[dst] = v?;
        Ok(false)
    }

    /// A call of the builtin `send` / `__send__` with a Symbol naming a method: that method, its
    /// arguments shifted down over the name (as CRuby's vm_call_opt_send, no frame of `send`).
    /// Else (no method: `method_missing`; a String) the builtin does it.
    #[inline(always)]
    fn through_send(&mut self, m: Method, a: Args) -> (Method, Args) {
        if self.is_send(m)
            && a.argc > 0
        {
            return self.through_send_slow(m, a);
        }
        (m, a)
    }

    /// A call that found no method, of a receiver whose `method_missing` is a `def`: that method, its
    /// arguments shifted up for the name.  Else `m` as it is (`invoke_missing`).
    #[inline(never)]
    fn through_missing(&mut self, mid: Sym, why: Missing, a: Args) -> (Method, Args) {
        let (class, mm) = (self.class_of(self.ec.regs[a.at]), self.missing_sym);
        if mid != mm
            && let Some(m @ Method::Func(..)) = self.send_lookup(class, mm)
            && self.reserve(a.top() + 1).is_ok()
        {
            self.ec.missing_reason = why;
            self.ec.regs.copy_within(a.at + 1..a.top(), a.at + 2);
            self.ec.regs[a.at + 1] = Value::symbol(mid);
            return (m, Args { argc: a.argc + 1, ..a });
        }
        (Method::Missing(mid, why), a)
    }

    /// `lookup` through `send_cache`.  Optcarrot's CPU sends a Symbol a few times per instruction
    /// (`send(*DISPATCH[op])`, `send(mode, ...)`).
    #[inline]
    pub(crate) fn send_lookup(&mut self, class: ClassId, name: Sym) -> Option<Method> {
        let i = Self::send_slot(class, name);
        let e = &self.send_cache[i];
        if e.serial == self.serial && e.class == class && e.name == name {
            return e.method;
        }
        self.send_cache_miss(i, class, name).map(|e| e.0)
    }

    #[inline]
    fn send_slot(class: ClassId, name: Sym) -> usize { (class.0.wrapping_mul(0x9e37_79b9) ^ name.0) as usize & (SEND_CACHE - 1) }

    #[inline(never)]
    fn send_cache_miss(&mut self, i: usize, class: ClassId, name: Sym) -> Option<(Method, Visibility)> {
        let entry = self.lookup_entry(class, name).map(|e| (e.0, e.1));
        self.send_cache[i] = SendCache { serial: self.serial, class, name, method: entry.map(|e| e.0), vis: entry.map_or(Visibility::Public, |e| e.1) };
        entry
    }

    /// `lookup_entry` through `send_cache` (that there is no method, too).
    #[inline]
    pub(crate) fn send_entry(&mut self, class: ClassId, name: Sym) -> Option<(Method, Visibility)> {
        let i = Self::send_slot(class, name);
        let e = &self.send_cache[i];
        if e.serial == self.serial && e.class == class && e.name == name {
            return e.method.map(|m| (m, e.vis));
        }
        self.send_cache_miss(i, class, name)
    }

    /// Are `initialize_dup` and `initialize_copy` of `class` the builtins (Kernel's change nothing,
    /// String's sets the bytes that a copy has)?
    #[inline]
    pub(crate) fn copies_plainly(&mut self, class: ClassId) -> bool {
        use crate::insn::{INITIALIZE_COPY, INITIALIZE_DUP};
        let own = |h: Sym, m: Option<Method>| matches!(m, Some(Method::Builtin(_, _, ClassId::KERNEL | ClassId::STRING, m)) if m == h);
        own(INITIALIZE_DUP, self.send_lookup(class, INITIALIZE_DUP)) && own(INITIALIZE_COPY, self.send_lookup(class, INITIALIZE_COPY))
    }

    /// Is `mid` in `c` garuby's own builtin of that name, or no method?
    pub(crate) fn is_default(&self, c: ClassId, mid: Sym) -> bool { Self::default_entry(self.lookup(c, mid), mid) }

    /// `is_default` through `send_cache`.
    pub(crate) fn send_default(&mut self, c: ClassId, mid: Sym) -> bool { Self::default_entry(self.send_lookup(c, mid), mid) }

    fn default_entry(m: Option<Method>, mid: Sym) -> bool {
        match m {
            None => true,
            Some(Method::Builtin(_, _, _, m)) => m == mid,
            Some(Method::Lazy(_)) => true,
            Some(_) => false,
        }
    }

    /// Does `x` respond to the public method `mid` (rb_respond_to)?  Calls a `respond_to?` of the program's.
    pub(crate) fn responds_to(&mut self, x: Value, mid: Sym, top: usize) -> Result<bool> {
        let (class, ask) = (self.class_of(x), intern("respond_to?"));
        match self.send_lookup(class, ask) {
            Some(Method::Builtin(_, _, _, m)) if m == ask && self.send_lookup(class, mid).is_none() => Ok(false),
            Some(_) => Ok(self.send(x, ask, &[Value::symbol(mid)], top)?.truthy()),
            None => Ok(self.send_lookup(class, mid).is_some()),
        }
    }

    /// Is `m` the builtin `send` / `__send__`?
    #[inline]
    fn is_send(&self, m: Method) -> bool {
        matches!(m, Method::Builtin(_, _, owner, mid) if (owner == ClassId::KERNEL && mid == self.send_syms[0]) || (owner == ClassId::BASIC_OBJECT && mid == self.send_syms[1]))
    }

    /// `send_slow` of `send(:name, args)` or `send(*array)` without a block or keywords, naming a
    /// method `send_op` would call itself (`Code::simple`, as many arguments, a small frame that
    /// fits): pushes its frame as `send_op` does, true.  Else false, nothing done (`call_site`).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn send_symbol(&mut self, code: &Code, base: usize, top: usize, d: u32, r: Value, s: SendSite) -> bool {
        let mut argv = [Value::NIL; SMALL_FRAME];
        let args = s.args.get(&code.pool);
        let n = if s.splat.any() {
            let arr = self.ec.regs[base + args[0].index()];
            let Some(v) = self.heap.array(arr) else { return false };
            if self.marked_hashes && v.last().is_some_and(|&h| self.is_marked(h)) {
                return false;
            }
            // Up to 4 (Optcarrot's `send(*DISPATCH[op])`) by fixed stores, not `memcpy`.
            match *v {
                [a] => argv[0] = a,
                [a, b] => argv[..2].copy_from_slice(&[a, b]),
                [a, b, c] => argv[..3].copy_from_slice(&[a, b, c]),
                [a, b, c, d] => argv[..4].copy_from_slice(&[a, b, c, d]),
                _ => {
                    let Some(x) = argv.get_mut(..v.len()) else { return false };
                    x.copy_from_slice(v);
                }
            }
            v.len()
        } else {
            let Some(x) = argv.get_mut(..args.len()) else { return false };
            for (x, a) in x.iter_mut().zip(args) {
                *x = self.ec.regs[base + a.index()];
            }
            args.len()
        };
        let Kind::Symbol(name) = argv[0].kind() else { return false };
        let class = if r.is_object() { self.heap.class(r) } else { self.class_of(r) };
        let Some(Method::Func(id, owner, mid, cref)) = self.send_target(class, name) else { return false };
        let callee = &self.codes[id.0 as usize];
        if !callee.simple || callee.nparams as usize + 1 != n || callee.frame as usize > SMALL_FRAME || self.ec.frames.len() >= MAX_FRAMES {
            return false;
        }
        let Some(frame) = self.ec.regs.get_mut(top..).and_then(|x| x.first_chunk_mut::<SMALL_FRAME>()) else { return false };
        // `argv` is nil past the arguments: the registers past them start nil.
        frame[0] = r;
        frame[1..].copy_from_slice(&argv[1..]);
        let home = self.next_frame();
        self.ec.frames.push(Frame { func: id, base: top as u32, pc: 0, dst: (base + d as usize) as u32, blk: NO_BLOCK, own: NO_BLOCK, cref, flags: IS_HOME, method: (owner, mid), home });
        true
    }

    #[inline(never)]
    fn through_send_slow(&mut self, m: Method, a: Args) -> (Method, Args) {
        let Kind::Symbol(name) = self.ec.regs[a.at + 1].kind() else { return (m, a) };
        let Some(target) = self.send_target(self.class_of(self.ec.regs[a.at]), name) else { return (m, a) };
        self.ec.regs.copy_within(a.at + 2..a.top(), a.at + 1);
        (target, Args { argc: a.argc - 1, ..a })
    }

    /// `v`, given to a handler, is a `Jump` and not an exception.
    fn is_jump(&self, v: Value) -> bool { v.is_object() && self.heap.class(v) == ClassId::JUMP }

    /// `Kernel#catch(tag) { }`: calls the block with the tag; a `throw` to it is the value.
    pub(crate) fn catch_tag(&mut self, a: &Args, tag: Value) -> Result {
        let depth = self.ec.catches.len();
        let id = self.next_frame() as usize;
        self.ec.catches.push((tag, id));
        let r = self.yield_block(a, &[tag]);
        self.ec.catches.truncate(depth);
        match r {
            Err(e) if e.jump.is_some_and(|j| j.kind == JumpKind::Throw && j.tag == id) => {
                self.taken(e.jump.unwrap().value)
            }
            r => r,
        }
    }

    /// `Kernel#throw`: leaves for the innermost `catch` of the same object `tag`; None: there
    /// is none in this fiber.
    pub(crate) fn throw_tag(&self, tag: Value, value: Value) -> Option<Result> {
        let &(_, id) = self.ec.catches.iter().rev().find(|c| c.0 == tag)?;
        Some(jump(JumpKind::Throw, id, value))
    }

    /// After a call that was given the block `blk` it pushed: drops the block; `break` in it is
    /// the value of the call.
    #[cold]
    #[inline(never)]
    fn after_block_call(&mut self, v: Result, blk: Blk) -> Result {
        self.ec.blocks.truncate(blk as usize);
        match v {
            Err(e) if e.jump.is_some_and(|j| j.kind == JumpKind::Break && j.tag == blk as usize) => self.taken(e.jump.unwrap().value),
            v => v,
        }
    }

    /// `f(*a)`: puts the elements of the Array `arr` as the arguments at `top` (an empty `**h`
    /// passes nothing).  Not inlined into `call_site`: it cost fib instructions a call.
    #[inline(never)]
    fn splat_args(&mut self, recv: Value, arr: Value, blk: Blk, kw: bool, top: usize) -> Result<Args> {
        let elems = self.array(arr).expect("a splat that is not an Array");
        let mut n = elems.len();
        let mut kw = kw && n > 0;
        if kw && self.hash(elems[n - 1]).is_some_and(|h| h.is_empty()) {
            n -= 1;
            kw = false;
        }
        self.reserve(top + 1 + n)?;
        // Straight from the heap (no copy in a Vec): `reserve` does not collect.
        let elems = self.heap.array(arr).expect("not an Array");
        self.ec.regs[top + 1..top + 1 + n].copy_from_slice(&elems[..n]);
        self.ec.regs[top] = recv;
        Ok(Args { at: top, argc: n, blk, kw, own: false })
    }

    /// The arguments of `Splat::Tail` (`args`, registers of the frame at `base`) at `top`: the values, the elements of the
    /// Array, and the Hash (`kw`) if it has any.  A Hash that is not `own` is copied, but for a method that takes keywords:
    /// it only reads them (docs/keywords.md 6).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn tail_args(&mut self, m: Method, recv: Value, args: &[bassan::Value], base: usize, blk: Blk, kw: bool, own: bool, top: usize) -> Result<(Args, Option<u32>)> {
        let (args, h) = match args {
            [args @ .., h] if kw => (args, self.ec.regs[base + h.index()]),
            _ => (args, Value::NIL),
        };
        let [lead @ .., rest] = args else { unreachable!("a splat without its Array") };
        let rest = self.ec.regs[base + rest.index()];
        let takes = matches!(m, Method::Func(id, ..) if self.codes[id.0 as usize].kw);
        // (an empty one with a default, too: `**opts` is a copy of it)
        // (a number, only from `...`: that of the names of the last values)
        let names = h.is_fixnum().then(|| h.as_fixnum() as u32);
        let given = h != Value::NIL && names.is_none() && { let h = self.hash(h).expect("the keywords are a Hash"); !h.is_empty() || takes && h.special() };
        let n = lead.len() + self.array(rest).map_or(0, |a| a.len());
        self.reserve(top + 2 + n)?;
        for (i, a) in lead.iter().enumerate() {
            self.ec.regs[top + 1 + i] = self.ec.regs[base + a.index()];
        }
        // (straight from the heap: `reserve` does not collect)
        if let Some(elems) = self.heap.array(rest) {
            self.ec.regs[top + 1 + lead.len()..top + 1 + n].copy_from_slice(elems);
        }
        self.ec.regs[top] = recv;
        let a = Args { at: top, argc: n, blk, kw: false, own: false };
        if !given {
            let marked = !kw && self.marked_hashes && n > lead.len() && self.is_marked(self.ec.regs[top + n]);
            return Ok((if marked { self.marked_args(m, a) } else { a }, names));
        }
        self.ec.regs[top + 1 + n] = h;
        let a = Args { argc: n + 1, kw: true, own, ..a };
        if !own && !takes {
            let outer = std::mem::replace(&mut self.ec.sp, a.top());
            self.ec.regs[top + 1 + n] = self.keyword_hash(h, false);
            self.ec.sp = outer;
        }
        Ok((a, None))
    }

    /// `splat_args` of an Array whose last element is a marked Hash: a copy of it is the keywords
    /// (nothing, if it is empty).  A method `m` that would mark them gets the Hash itself, as CRuby.
    #[cold]
    #[inline(never)]
    fn splat_marked(&mut self, m: Method, recv: Value, arr: Value, blk: Blk, top: usize) -> Result<Args> {
        let a = self.splat_args(recv, arr, blk, false, top)?;
        Ok(self.marked_args(m, a))
    }

    /// The arguments `a`, laid out, whose last is a marked Hash (`splat_marked`).
    #[cold]
    #[inline(never)]
    fn marked_args(&mut self, m: Method, a: Args) -> Args {
        // The arguments are roots while the copy is made.
        let outer = std::mem::replace(&mut self.ec.sp, a.top());
        let last = a.top() - 1;
        let h = self.ec.regs[last];
        if self.hash(h).is_some_and(|h| h.is_empty()) {
            self.ec.sp = outer;
            return Args { argc: a.argc - 1, kw: false, ..a };
        }
        let to = match (m, self.ec.regs[a.at + 1].kind()) {
            (m, Kind::Symbol(name)) if a.argc > 1 && self.is_send(m) => self.send_target(self.class_of(self.ec.regs[a.at]), name),
            _ => Some(m),
        };
        let h = if matches!(to, Some(Method::Func(id, ..)) if self.r2k_funcs.contains(&id.0)) { h } else { self.keyword_hash(h, false) };
        self.ec.sp = outer;
        self.ec.regs[last] = h;
        // (CRuby: to a method with `**nil` it stays a positional Hash, but with `*rest` it is the error of keywords)
        let nokey = matches!(to, Some(Method::Func(id, ..)) if self.infos[id.0 as usize].nokey && !self.codes[id.0 as usize].rest);
        Args { kw: !nokey, ..a }
    }

    /// The last element of the splat `args` (`Insn::Send`), registers of the frame at `base`, is a
    /// marked Hash.
    #[cold]
    #[inline(never)]
    fn marked_splat(&self, args: &[bassan::Value], base: usize) -> bool {
        self.array(self.ec.regs[base + args[args.len() - 1].index()]).and_then(|a| a.last()).is_some_and(|&v| self.is_marked(v))
    }

    /// `v` is a Hash that a `ruby2_keywords` method marked.
    fn is_marked(&self, v: Value) -> bool { v.is_object() && self.hash(v).is_some_and(|h| h.keywords.0) }

    /// A copy of the Hash `h` (rb_hash_dup), marked or not.
    pub(crate) fn keyword_hash(&mut self, h: Value, mark: bool) -> Value {
        let mut copy = self.hash(h).expect("not a Hash").clone();
        copy.keywords.0 = mark;
        self.marked_hashes |= mark;
        self.new_external(self.real_class(self.class_of(h)), copy)
    }

    /// A function with `*rest` is entered with keywords, `last` of its arguments: marks them if the
    /// function is a `ruby2_keywords` one.
    #[cold]
    #[inline(never)]
    fn mark_keywords(&mut self, id: FuncId, last: Option<Value>) {
        if let Some(h) = last
            && self.r2k_funcs.contains(&id.0)
            && self.hash(h).is_some()
        {
            self.hash_mut(h).keywords.0 = true;
            self.marked_hashes = true;
        }
    }

    /// The Ruby code that called the builtin running is the core's own.
    pub(crate) fn called_by_core(&self) -> bool { self.caller_file().is_some_and(|f| self.files[f as usize].starts_with("<internal:")) }

    pub(crate) fn func_file(&self, id: FuncId) -> &str { &self.files[self.codes[id.0 as usize].file as usize] }

    /// The function is of the core's own Ruby code.
    pub(crate) fn internal_func(&self, id: FuncId) -> bool { self.files[self.codes[id.0 as usize].file as usize].starts_with("<internal:") }

    /// The parameters of `id` as they are written: without the `**` of `ruby2_keywords`.
    pub(crate) fn written_params(&self, id: FuncId, sig: &str) -> String {
        match sig.rfind(", **") {
            Some(i) if self.r2k_funcs.contains(&id.0) => [&sig[..i], &sig[i + 4..]].concat(),
            _ => sig.to_string(),
        }
    }

    /// `ruby2_keywords` of the function `id`: false (nothing done) if it takes keywords or no `*rest`.
    pub(crate) fn set_ruby2_keywords(&mut self, id: FuncId) -> bool {
        let code = self.code(id);
        // (`**nil` is no parameter: marked, as CRuby, and still refuses keywords)
        let info = &self.infos[id.0 as usize];
        if !code.rest || code.kw && !info.nokey || code.npost > 0 {
            return false;
        }
        if self.r2k_funcs.insert(id.0)
            && let Some((sig, _)) = self.sigs.get_mut(&id.0)
        {
            // (its `parameters` have a `**`)
            let at = sig.find(", &").unwrap_or(sig.len());
            sig.insert_str(at, ", **");
        }
        true
    }

    /// The block `h`, given one Array, takes its elements (`enter_block`, `block_args`), and has other than required parameters.
    fn spreads_not_simply(&self, h: Blk) -> bool {
        let Some(br) = self.ec.blocks.get(h as usize).filter(|b| b.sym.is_none() && !b.lambda) else { return false };
        let code = &self.codes[br.func.0 as usize];
        let nopt = code.nparams - code.nrequired - code.rest as u32 - code.nkw as u32 - code.block_param as u32;
        let one_param = code.nrequired == 1 && code.npost == 0 && nopt == 0 && !code.rest;
        code.nrequired != code.nparams && (code.nrequired > 0 || nopt > 1) && !one_param
    }

    /// `yield *a` into register `dst`: the elements of an Array (`args`, as `Insn::Send`) are the arguments (an
    /// empty `**h` passes nothing).
    #[cold]
    #[inline(never)]
    fn yield_splat(&mut self, args: &[bassan::Value], base: usize, kw: bool, blk: Blk, top: usize, dst: usize) -> Result<bool> {
        let at = base + args[0].index();
        let mut argv = self.array(self.ec.regs[at]).expect("a splat that is not an Array").to_vec();
        let named = kw;
        let mut kw = kw && !argv.is_empty();
        let marked = !kw && self.marked_hashes && self.marked_splat(args, base);
        if (kw || marked) && self.hash(*argv.last().unwrap()).is_some_and(|h| h.is_empty()) {
            argv.pop();
            kw = false;
            // CRuby does not spread the Array of a call with `**k`, empty or not, but for `|a, b|`.
            if named && argv.len() == 1 && self.spreads_not_simply(blk) {
                argv = vec![self.new_array(argv)];
            }
        } else if marked {
            let h = self.keyword_hash(*argv.last().unwrap(), false);
            // (it may have collected: the elements again)
            argv = self.array(self.ec.regs[at]).expect("a splat that is not an Array").to_vec();
            *argv.last_mut().unwrap() = h;
            kw = true;
        }
        self.yield_op(blk, &argv, kw, top, dst)
    }

    /// `checkmatch` of an Array: an element matches `target` (registers of the frame at `base`).
    #[cold]
    #[inline(never)]
    fn check_match(&mut self, kind: CheckMatchType, target: usize, pattern: usize, top: usize) -> Result {
        if kind == CheckMatchType::Jump {
            return Ok(Value::bool(self.is_jump(self.ec.regs[target])));
        }
        let mut i = 0;
        // The Array and the target are read from their registers after each `===`.
        while let Some(&e) = self.array(self.ec.regs[pattern]).unwrap().get(i) {
            let hit = match kind {
                CheckMatchType::When => e.truthy(),
                _ => {
                    if kind == CheckMatchType::Rescue && !matches!(e.kind(), Kind::Class(_)) {
                        // `$!` is the exception being rescued: the cause.
                        let mut e = err::<()>(ClassId::TYPE_ERROR, "class or module required for rescue clause").unwrap_err();
                        let old = std::mem::replace(&mut self.ec.errinfo, self.ec.regs[target]);
                        self.fill_backtrace(&mut e, false);
                        self.ec.errinfo = old;
                        return Err(e);
                    }
                    let x = self.ec.regs[target];
                    match self.lookup_here(self.class_of(e), BinaryOp::Eqq.sym()) {
                        Some((m, ..)) => self.call(m, e, &[x], NO_BLOCK, top)?,
                        None => self.method_missing(e, BinaryOp::Eqq.sym(), &[x], NO_BLOCK, false, top, Missing::NoEntry)?,
                    }
                    .truthy()
                }
            };
            if hit {
                return Ok(Value::TRUE);
            }
            i += 1;
        }
        Ok(Value::FALSE)
    }

    // --- the interpreter

    /// Runs the frame on top of `frames` (pushed with `ENTRY`) until it returns, and pops it.
    /// The registers of the frames are roots meanwhile.
    /// (In its callers, `invoke_block` above all: a call of it is 5 instructions a block.)
    #[inline(always)]
    fn run(&mut self) -> Result {
        // (`NO_NATIVE_LIMIT`: never)
        if self.ec.native_base.saturating_sub(native_sp()) > self.ec.native_limit {
            self.ec.frames.pop();
            return Self::stack_too_deep();
        }
        // Here pass all calls that Rust makes: a recursion through builtins has no other check.  (The
        // handlers run when the frame has returned.)
        if crate::interrupt::pending() {
            return self.run_checked();
        }
        self.run_now()
    }

    /// `run` once an interrupt was looked for.
    #[inline(always)]
    fn run_now(&mut self) -> Result {
        // A frame whose function has machine code runs there (docs/jit.md 5.9).
        if self.jit.has_bodies() {
            return self.run_jit();
        }
        self.run_interp()
    }

    /// `run` in the interpreter.
    #[inline]
    fn run_interp(&mut self) -> Result {
        let outer = self.ec.sp;
        let r = self.run_body();
        self.ec.sp = outer;
        r
    }

    #[inline]
    fn run_body(&mut self) -> Result {
        // The frame's top is `self.ec.sp`, not a local: one fewer value to keep in a register.
        use crate::interrupt::OPS;
        let (mut code, mut base, mut pc, mut ops): (CodeRef<'p>, usize, usize, &[std::cell::Cell<Op>]);
        // The frame's registers, so that an access does not reload `regs`' pointer and length.
        // Taken again after anything that may grow `regs` or move what is in it (GC): every
        // call out of this loop is followed by `reload!` or `window!`.
        let mut r: &mut [Value];
        macro_rules! window {
            () => {
                r = &mut self.ec.regs[base..self.ec.sp]
            };
        }
        // Continues the frame on top of `frames`.
        macro_rules! reload {
            () => {{
                let f = self.cur();
                (base, pc) = (f.base as usize, f.pc as usize);
                code = self.code(f.func);
                ops = &code.ops[..];
                self.ec.sp = base + code.frame as usize;
                // A frame at its start: the call into it, whoever made it.
                #[cfg(any(debug_assertions, feature = "gc_check"))]
                if pc == 0 {
                    // (`Op::Shadow` has not run yet: what is there is of a frame before)
                    self.ec.shadows.truncate(self.ec.frames.len() - 1);
                    self.gc_point([]);
                }
                window!();
            }};
        }
        reload!();
        macro_rules! reg {
            ($v:expr) => {
                r[$v as usize]
            };
        }
        // A binary operator on two Fixnums; anything else goes to `slow_op`.
        macro_rules! binop {
            ($op:ident, $d:expr, $a:expr, $b:expr, |$x:ident, $y:ident| $fast:expr) => {{
                let ($x, $y) = (reg!($a), reg!($b));
                if $x.both_fixnum($y) && self.redefined[BinaryOp::$op as usize] & INTEGER_FLAG == 0 && let Some(v) = $fast {
                    reg!($d) = v;
                    continue;
                }
            }};
        }
        // `binop!` with a case for two flonums whose result is one.
        macro_rules! fbinop {
            ($op:ident, $d:expr, $a:expr, $b:expr, |$x:ident, $y:ident| $fast:expr) => {{
                let ($x, $y) = (reg!($a), reg!($b));
                // `else`: a Fixnum overflow does not come to the flonum test (it kept `x` alive: +1 an op).
                if $x.both_fixnum($y) {
                    if self.redefined[BinaryOp::$op as usize] & INTEGER_FLAG == 0 && let Some(v) = $fast {
                        reg!($d) = v;
                        continue;
                    }
                } else if $x.both_flonum($y) && self.redefined[BinaryOp::$op as usize] & (FLOAT_FLAG | FLOAT_PROFILE_FLAG) == 0 && let Some(v) = flo_op(BinaryOp::$op, $x.as_flonum(), $y.as_flonum()) {
                    reg!($d) = v;
                    continue;
                }
            }};
        }
        // The same with a literal Integer argument.
        macro_rules! binop_imm {
            ($op:ident, $d:expr, $a:expr, $i:expr, |$x:ident, $y:ident| $fast:expr) => {{
                let ($x, $y) = (reg!($a), Value::from_i32($i));
                if $x.is_fixnum() && self.redefined[BinaryOp::$op as usize] & INTEGER_FLAG == 0 && let Some(v) = $fast {
                    reg!($d) = v;
                    continue;
                }
            }};
        }
        // A comparison of two Fixnums and the `Branch` after it (`Op::OptLtBranch` etc.).  `OPS`: a signal
        // makes these ops slow, and `other_op` runs its handlers.  No other op: between the operands of `x += 1`
        // and its store CRuby looks for no signal either (docs/interrupts.md).
        macro_rules! cmp_branch {
            ($op:ident, $d:expr, $x:expr, $y:expr, $fix:expr, |$a:ident, $b:ident| $cmp:expr) => {{
                let ($a, $b) = ($x, $y);
                if $fix && OPS.get(BinaryOp::$op as usize) & INTEGER_FLAG as u8 == 0 {
                    let c = $cmp;
                    reg!($d) = Value::bool(c);
                    let Op::Branch(_, t, f) = ops[pc].get() else { unreachable!("no branch after a fused op") };
                    pc = if c { t } else { f } as usize;
                    continue;
                }
            }};
        }
        // `cmp_branch!` of two registers with a case for two flonums.
        macro_rules! fcmp_branch {
            ($op:ident, $d:expr, $x:expr, $y:expr, |$a:ident, $b:ident| $cmp:expr, |$p:ident, $q:ident| $fcmp:expr) => {{
                let ($a, $b) = ($x, $y);
                if $a.both_fixnum($b) && OPS.get(BinaryOp::$op as usize) & INTEGER_FLAG as u8 == 0 {
                    let c = $cmp;
                    reg!($d) = Value::bool(c);
                    let Op::Branch(_, t, f) = ops[pc].get() else { unreachable!("no branch after a fused op") };
                    pc = if c { t } else { f } as usize;
                    continue;
                }
                if $a.both_flonum($b) && OPS.get(BinaryOp::$op as usize) & FLOAT_FLAG as u8 == 0 {
                    let ($p, $q) = ($a.as_flonum(), $b.as_flonum());
                    let c = $fcmp;
                    reg!($d) = Value::bool(c);
                    let Op::Branch(_, t, f) = ops[pc].get() else { unreachable!("no branch after a fused op") };
                    pc = if c { t } else { f } as usize;
                    continue;
                }
            }};
        }
        // After an op done out of this loop: true, it pushed or left a frame.
        macro_rules! resume {
            ($r:expr) => {
                match $r {
                    Ok(false) => window!(),
                    Ok(true) => reload!(),
                    Err(e) => match self.unwind(e) {
                        Ok(()) => reload!(),
                        Err(r) => return r,
                    },
                }
            };
        }
        // The ops that run often and cannot raise or allocate are here; the others are in
        // `slow_op`, so that this loop keeps its few variables in machine registers.
        loop {
            let op = ops[pc].get();
            pc += 1;
            match op {
                Op::Lit(d, v) => {
                    reg!(d) = v;
                    continue;
                }
                Op::Move(d, s) => {
                    reg!(d) = reg!(s);
                    continue;
                }
                Op::Jump(t) => {
                    pc = t as usize;
                    continue;
                }
                Op::Branch(c, t, f) => {
                    pc = if reg!(c).truthy() { t } else { f } as usize;
                    continue;
                }
                Op::BranchNil(c, t, f) => {
                    pc = if reg!(c) == Value::NIL { t } else { f } as usize;
                    continue;
                }
                Op::Return(v) => {
                    let x = reg!(v);
                    // A plain return to a caller in this `run`: one length check covers both
                    // frames, and the caller's fields are read before the pop.
                    if let [.., caller, callee] = &self.ec.frames[..]
                        && callee.flags & (ENTRY | PUSHED) == 0
                    {
                        let (dst, func) = (callee.dst as usize, caller.func);
                        (base, pc) = (caller.base as usize, caller.pc as usize);
                        let n = self.ec.frames.len() - 1;
                        self.ec.frames.truncate(n);
                        self.ec.regs[dst] = x;
                        code = self.code(func);
                        ops = &code.ops[..];
                        self.ec.sp = base + code.frame as usize;
                        window!();
                        continue;
                    }
                    if self.leave(x) {
                        return Ok(x);
                    }
                    reload!();
                    continue;
                }
                Op::OptPlus(d, a, b, _) => fbinop!(Plus, d, a, b, |x, y| x.fix_add(y)),
                Op::OptMinus(d, a, b, _) => fbinop!(Minus, d, a, b, |x, y| x.fix_sub(y)),
                Op::OptMult(d, a, b, _) => fbinop!(Mult, d, a, b, |x, y| x.fix_mul(y)),
                Op::OptDiv(d, a, b, _) => fbinop!(Div, d, a, b, |x, y| x.fix_div(y)),
                Op::OptMod(d, a, b, _) => binop!(Mod, d, a, b, |x, y| x.fix_mod(y)),
                Op::OptLt(d, a, b, _) => fbinop!(Lt, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_lt()))),
                Op::OptLe(d, a, b, _) => fbinop!(Le, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_le()))),
                Op::OptGt(d, a, b, _) => fbinop!(Gt, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_gt()))),
                Op::OptGe(d, a, b, _) => fbinop!(Ge, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_ge()))),
                Op::OptEq(d, a, b, _) => binop!(Eq, d, a, b, |x, y| Some(Value::bool(x == y))),
                Op::OptNeq(d, a, b, _) => binop!(Neq, d, a, b, |x, y| Some(Value::bool(x != y))),
                Op::OptAnd(d, a, b, _) => binop!(And, d, a, b, |x, y| Some(x.fix_and(y))),
                Op::OptOr(d, a, b, _) => binop!(Or, d, a, b, |x, y| Some(x.fix_or(y))),
                Op::OptGtgt(d, a, b, _) => binop!(Gtgt, d, a, b, |x, y| x.fix_shr(y)),
                Op::OptEqq(d, a, b, _) => binop!(Eqq, d, a, b, |x, y| Some(Value::bool(x == y))),
                Op::OptPlusImm(d, a, i, _) => binop_imm!(Plus, d, a, i, |x, y| x.fix_add(y)),
                Op::OptMinusImm(d, a, i, _) => binop_imm!(Minus, d, a, i, |x, y| x.fix_sub(y)),
                Op::OptLtImm(d, a, i, _) => binop_imm!(Lt, d, a, i, |x, y| Some(Value::bool(x.fix_cmp(y).is_lt()))),
                Op::OptLeImm(d, a, i, _) => binop_imm!(Le, d, a, i, |x, y| Some(Value::bool(x.fix_cmp(y).is_le()))),
                Op::OptGtImm(d, a, i, _) => binop_imm!(Gt, d, a, i, |x, y| Some(Value::bool(x.fix_cmp(y).is_gt()))),
                Op::OptGeImm(d, a, i, _) => binop_imm!(Ge, d, a, i, |x, y| Some(Value::bool(x.fix_cmp(y).is_ge()))),
                Op::OptEqImm(d, a, i, _) => binop_imm!(Eq, d, a, i, |x, y| Some(Value::bool(x == y))),
                Op::OptNeqImm(d, a, i, _) => binop_imm!(Neq, d, a, i, |x, y| Some(Value::bool(x != y))),
                Op::OptAndImm(d, a, i, _) => binop_imm!(And, d, a, i, |x, y| Some(x.fix_and(y))),
                Op::OptModImm(d, a, i, _) => binop_imm!(Mod, d, a, i, |x, y| x.fix_mod(y)),
                Op::OptOrImm(d, a, i, _) => binop_imm!(Or, d, a, i, |x, y| Some(x.fix_or(y))),
                Op::OptLtBranch(d, a, b, _) => fcmp_branch!(Lt, d, reg!(a), reg!(b), |x, y| x.fix_cmp(y).is_lt(), |p, q| p < q),
                Op::OptLeBranch(d, a, b, _) => fcmp_branch!(Le, d, reg!(a), reg!(b), |x, y| x.fix_cmp(y).is_le(), |p, q| p <= q),
                Op::OptGtBranch(d, a, b, _) => fcmp_branch!(Gt, d, reg!(a), reg!(b), |x, y| x.fix_cmp(y).is_gt(), |p, q| p > q),
                Op::OptGeBranch(d, a, b, _) => fcmp_branch!(Ge, d, reg!(a), reg!(b), |x, y| x.fix_cmp(y).is_ge(), |p, q| p >= q),
                Op::OptEqBranch(d, a, b, _) => cmp_branch!(Eq, d, reg!(a), reg!(b), x.both_fixnum(y), |x, y| x == y),
                Op::OptNeqBranch(d, a, b, _) => cmp_branch!(Neq, d, reg!(a), reg!(b), x.both_fixnum(y), |x, y| x != y),
                Op::OptLtImmBranch(d, a, i, _) => cmp_branch!(Lt, d, reg!(a), Value::from_i32(i), x.is_fixnum(), |x, y| x.fix_cmp(y).is_lt()),
                Op::OptLeImmBranch(d, a, i, _) => cmp_branch!(Le, d, reg!(a), Value::from_i32(i), x.is_fixnum(), |x, y| x.fix_cmp(y).is_le()),
                Op::OptGtImmBranch(d, a, i, _) => cmp_branch!(Gt, d, reg!(a), Value::from_i32(i), x.is_fixnum(), |x, y| x.fix_cmp(y).is_gt()),
                Op::OptGeImmBranch(d, a, i, _) => cmp_branch!(Ge, d, reg!(a), Value::from_i32(i), x.is_fixnum(), |x, y| x.fix_cmp(y).is_ge()),
                Op::OptEqImmBranch(d, a, i, _) => cmp_branch!(Eq, d, reg!(a), Value::from_i32(i), x.is_fixnum(), |x, y| x == y),
                Op::OptNeqImmBranch(d, a, i, _) => cmp_branch!(Neq, d, reg!(a), Value::from_i32(i), x.is_fixnum(), |x, y| x != y),
                Op::OptAref(d, a, b, _) => {
                    let (x, i) = (reg!(a), reg!(b));
                    if i.is_fixnum() {
                        let redefined = self.redefined[BinaryOp::Aref as usize];
                        if x.is_object() {
                            if redefined & ARRAY_FLAG == 0 && self.heap.class(x) == ClassId::ARRAY {
                                let v = self.heap.elems(x);
                                let i = i.as_fixnum();
                                let i = if i < 0 { i.wrapping_add(v.len() as i64) } else { i };
                                reg!(d) = v.get(i as usize).copied().unwrap_or(Value::NIL);
                                continue;
                            }
                        } else if x.is_fixnum() && redefined & INTEGER_FLAG == 0 {
                            reg!(d) = x.fix_aref(i);
                            continue;
                        }
                    }
                }
                // An Array's only: the String and Hash cases are in `opt_size`.
                Op::OptSize(d, a, _) => {
                    let x = reg!(a);
                    if x.is_object() {
                        if (self.redefined[BOP_SIZE] | self.redefined[BOP_LENGTH]) & ARRAY_FLAG == 0 && self.heap.class(x) == ClassId::ARRAY {
                            reg!(d) = Value::from_i32(self.heap.elems(x).len() as i32);
                            continue;
                        }
                    }
                }
                Op::GetLocal(d, e, p) => {
                    let e = Self::env_in(&self.heap, reg!(e), p >> 24);
                    reg!(d) = self.heap.env_var(e, (p & 0xff_ffff) as usize);
                    continue;
                }
                Op::SetLocal(e, p, v) => {
                    let e = Self::env_in(&self.heap, reg!(e), p >> 24);
                    let x = reg!(v);
                    self.heap.set_env_var(e, (p & 0xff_ffff) as usize, x);
                    continue;
                }
                Op::OuterEnv(d) => {
                    reg!(d) = reg!(code.nregs);
                    continue;
                }
                Op::ArgumentMissing(d, v) => {
                    reg!(d) = Value::bool(reg!(v) == Value::UNDEF);
                    continue;
                }
                Op::GetInstanceVariable(d, shape, index) => {
                    // `r[..=d]` first: its one bounds check covers `r[0]` and the store to `r[d]`.
                    let s = r[..=d as usize][0];
                    // A slot that is not in line (`SLOW_SLOT`) is `other_op`'s: no call here.
                    if s.is_object() && self.heap.shape(s) == shape && index & SLOW_SLOT == 0 {
                        reg!(d) = self.heap.slot(s, index as usize);
                        continue;
                    }
                }
                Op::GetInstanceVariableBranch(d, shape, index) => {
                    // `r[..=d]` first: its one bounds check covers `r[0]` and the store to `r[d]`.
                    let s = r[..=d as usize][0];
                    if s.is_object() && self.heap.shape(s) == shape && index & SLOW_SLOT == 0 {
                        let x = self.heap.slot(s, index as usize);
                        reg!(d) = x;
                        let Op::Branch(_, t, f) = ops[pc].get() else { unreachable!("no branch after a fused op") };
                        pc = if x.truthy() { t } else { f } as usize;
                        continue;
                    }
                }
                Op::SetInstanceVariable(v, shape, index) => {
                    // One bounds check for `r[0]` and `r[v]`.
                    let w = &r[..=v as usize];
                    let (s, x) = (w[0], w[v as usize]);
                    if s.is_object() && self.heap.shape(s) == shape && index & SLOW_SLOT == 0 {
                        self.heap.set_slot(s, index as usize, x);
                        continue;
                    }
                }
                // Listed, not `_`: an exhaustive match drops the tag range check before the jump
                // table (2 instructions an op).
                Op::OptLtlt(..) | Op::OptAset(..) | Op::OptNot(..) | Op::Send(..) | Op::DefineMethod(..) | Op::DefineSingletonMethod(..)
                | Op::SingletonClass(..) | Op::SetMethodAlias(..) | Op::UndefMethod(..) | Op::Super(..) | Op::DefineClass(..)
                | Op::GetConstant(..) | Op::SetConstant(..) | Op::GetConstantFrom(..) | Op::SetConstantIn(..) | Op::GetGlobal(..)
                | Op::SetGlobal(..) | Op::Raise(..) | Op::InvokeBlock(..) | Op::CheckMatch(..) | Op::OptBlockGiven(..) | Op::Defined(..)
                | Op::NewEnv(..) | Op::BlockProc(..) | Op::NewLambda(..) | Op::NewString(..) | Op::NewArray(..) | Op::SplatArray(..)
                | Op::NewHash(..) | Op::ConcatArray(..) | Op::ToArray(..) | Op::ArrayElement(..) | Op::ArrayRest(..) | Op::ArrayPost(..)
                | Op::NewRange(..) | Op::NewRangeExclusive(..) | Op::ConcatStrings(..) | Op::ToS(..) | Op::ToSRefined(..) | Op::Intern(..)
                | Op::GetClassVariable(..) | Op::SetClassVariable(..) | Op::Break(..) | Op::NonlocalReturn(..) | Op::Unreachable
                | Op::Enter(..) | Op::LoopHead(..) | Op::CheckInts(_) | Op::Shadow(..) => {}
            }
            resume!(self.slow_op(&code, base, pc));
        }
    }

    /// The backtrace of `e`, from the frames (innermost first; without the innermost if
    /// `skip_top`).  A builtin's line is its caller's.
    #[cold]
    #[inline(never)]
    pub(crate) fn fill_backtrace(&self, e: &mut RubyError, skip_top: bool) {
        e.backtrace = self.frame_places(skip_top);
        // (CRuby's SystemStackError has none.)
        if e.obj.is_none() && e.class != ClassId::SYSTEM_STACK_ERROR {
            e.cause = self.ec.errinfo;
        }
    }

    /// `e` came from another fiber and is raised here: `$!` is its cause if it has none.
    pub(crate) fn cause_here(&mut self, e: &mut RubyError) {
        match e.obj {
            Some(v) => crate::builtins::set_cause(self, v, None).unwrap_or(()),
            None if e.cause == Value::NIL => e.cause = self.ec.errinfo,
            None => {}
        }
    }

    /// The places of the frames now, innermost first (`Kernel#caller_locations`, `fill_backtrace`).
    #[cold]
    #[inline(never)]
    pub(crate) fn frame_places(&self, skip_top: bool) -> Vec<Place> {
        let frames = &self.ec.frames[..self.ec.frames.len() - skip_top as usize];
        let mut at = (crate::compile::SCRIPT, 0);
        let mut places = Vec::with_capacity(frames.len());
        // As CRuby since 3.4: a method of the core that is written in Ruby is where it was called, and what it calls is not
        // shown (until a block of the program).
        // (but the `each` that a method of Enumerable calls: both are C in CRuby)
        let (mut inside, mut each) = (false, false);
        for (i, f) in frames.iter().enumerate() {
            let internal = f.flags & BUILTIN == 0 && self.files[self.codes[f.func.0 as usize].file as usize].starts_with("<internal:");
            if f.flags & BUILTIN == 0 && !internal {
                inside = false;
            } else {
                let hidden = inside && !(each && !internal && f.method.1 == intern("each")) || internal && self.codes[f.func.0 as usize].block_level > 0;
                each = internal && self.classes.get(f.method.0.0 as usize).is_some_and(|c| c.name == "Enumerable");
                inside |= internal;
                if hidden {
                    continue;
                }
            }
            if f.flags & BUILTIN != 0 && (f.home == HIDDEN || f.method == (ClassId::CLASS, crate::insn::NEW) && i > 0 && self.is_opt_new(&frames[i - 1], f)) {
                continue;
            }
            // (a Proc is called without a frame of `call` in CRuby)
            if f.flags & BUILTIN != 0 && f.method.0 == ClassId::PROC && matches!(f.method.1.plain().name().as_str(), "call" | "()" | "[]" | "yield" | "===") {
                continue;
            }
            let func = if f.flags & BUILTIN == 0 && !internal {
                let code = &self.codes[f.func.0 as usize];
                at = (code.file, code.lines[(f.pc as usize).saturating_sub(1)]);
                Some(f.func)
            } else {
                None
            };
            let method = if f.flags & BMETHOD != 0 { Some(self.ec.blocks[f.own as usize].method).filter(|m| m.0 != NO_CLASS) } else { f.method() };
            // (the top level, or a class body, of a file of the core that is being loaded)
            if internal && method.is_none() {
                continue;
            }
            places.push(Place { func, method, at });
        }
        places.reverse();
        places
    }

    /// `caller` calls `Class#new` (the frame `f`) as CRuby's `opt_new` does, which makes the
    /// object in the caller's frame, as machine code does (docs/jit.md 5.15): by a send named
    /// `new` without a block or `&b`, to a class whose `new` is `Class#new` in CRuby too (Array
    /// and Class have their own).
    fn is_opt_new(&self, caller: &Frame, f: &Frame) -> bool {
        if caller.flags & BUILTIN != 0 {
            return false;
        }
        let Op::Send(_, _, site) = self.codes[caller.func.0 as usize].ops[(caller.pc as usize).saturating_sub(1)].get() else { return false };
        let s = &self.sites[site as usize];
        let Kind::Class(c) = self.ec.regs[f.base as usize].kind() else { return false };
        s.mid == crate::insn::NEW
            && matches!(s.block, SiteBlock::None | SiteBlock::Forward(_))
            && c != ClassId::CLASS
            && !self.classes[c.0 as usize].is_singleton
            && !self.subclass_of(c, ClassId::ARRAY)
    }

    /// Pops the frame running, which returns `x`: true if it was entered from Rust (`run`
    /// returns `x`), else `x` goes to its caller's register.
    #[inline]
    fn leave(&mut self, x: Value) -> bool {
        // Reads two fields and truncates: popping would copy the whole frame.
        let f = self.cur();
        let (flags, dst) = (f.flags, f.dst);
        if flags & (ENTRY | PUSHED) != 0 {
            let f = self.ec.frames.pop().expect("no frame");
            return self.leave_rare(f, x);
        }
        // The register first: then `reload!` need not read the frame count again.
        self.ec.regs[dst as usize] = x;
        let n = self.ec.frames.len() - 1;
        self.ec.frames.truncate(n);
        false
    }

    #[cold]
    #[inline(never)]
    fn leave_rare(&mut self, f: Frame, x: Value) -> bool {
        if f.flags & PUSHED != 0 {
            self.ec.blocks.truncate(f.blk as usize);
        }
        if f.flags & ENTRY != 0 {
            return true;
        }
        self.ec.regs[f.dst as usize] = x;
        false
    }

    /// An exception out of the op before the pc of the frame running: it goes to the handler of
    /// that op (Ok: `run` continues there), else the frame is left and its caller's call op is
    /// tried, and so on.  `return` and `break` (a `Jump`) stop at the frame they leave and give
    /// its caller the value.  Err: what `run` returns, its `ENTRY` frame having been left.
    #[cold]
    #[inline(never)]
    fn unwind(&mut self, mut e: Box<RubyError>) -> std::result::Result<(), Result> {
        if e.jump.is_some_and(|j| j.kind == JumpKind::Break && j.tag & UNRESOLVED_BREAK != 0) {
            self.resolve_break(&mut e);
        }
        // Raised here: the frames are still those it was raised in.  (One raised before, and
        // raised again, keeps its backtrace.)
        if e.jump.is_none() && e.backtrace.is_empty() {
            self.fill_backtrace(&mut e, false);
            // (an object the compiled code made: a pattern that did not match)
            if e.obj.is_some() {
                self.cause_here(&mut e);
            }
        }
        loop {
            let fr = *self.cur();
            let code = &self.codes[fr.func.0 as usize];
            let (pc, base) = (fr.pc as usize - 1, fr.base as usize);
            if let Some(&h) = code.handler(pc) {
                let exc = self.exception_value(*e);
                self.ec.regs[base + h.exc as usize] = exc;
                self.ec.frames.last_mut().unwrap().pc = h.target;
                return Ok(());
            }
            self.ec.frames.pop();
            if fr.flags & PUSHED != 0 {
                self.ec.blocks.truncate(fr.blk as usize);
            }
            // `return` in a block of this method or in this lambda; `break` in its block.
            let value = match e.jump {
                Some(j) if j.kind == JumpKind::Return && fr.flags & IS_HOME != 0 && j.tag == fr.home as usize => Some(j.value),
                Some(j) if j.kind == JumpKind::Break && fr.flags & PUSHED != 0 && j.tag == fr.blk as usize => Some(j.value),
                _ => None,
            };
            match value {
                Some(v) if fr.flags & ENTRY != 0 => return Err(Ok(v)),
                Some(v) => {
                    self.ec.regs[fr.dst as usize] = v;
                    return Ok(());
                }
                None if fr.flags & ENTRY != 0 => return Err(Err(e)),
                None => {}
            }
        }
    }

    /// `Op::Send` (`code.ops[pc - 1]`), from `run`.  A call that hits its cache, of a method that
    /// takes only required parameters (`Code::simple`), with as many plain arguments and no
    /// block, pushes the frame here (as `enter_func`) when the frame has at most SMALL_FRAME
    /// registers and fits in `regs` and `frames` as they are (no call to grow them); such a call
    /// that does not fit goes to `send_op_full`, the others to `send_slow`.  Not in `slow_op`:
    /// its prologue and dispatch cost a call about 40 instructions.
    #[inline(never)]
    fn send_op(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::Send(d, recv, site) = code.ops[pc - 1].get() else { unreachable!("not a send") };
        // For the backtrace of what it calls, and the call's return (on every path).
        if let Some(f) = self.ec.frames.last_mut() {
            f.pc = pc as u32;
        }
        let r = self.ec.regs[base + recv as usize];
        // Not a heap object (`class_of`, a call): `send_op_full`.  `is_object`'s two tests with
        // a target each: the compiler keeps them two fused test-and-branch pairs (with one
        // target it combines the flags, 6 instructions; fib +0.3 %).
        if r.raw() & 7 != 0 {
            return self.send_op_full(code, base, top, pc);
        }
        if r == Value::FALSE {
            return self.send_op_false(code, base, top, pc);
        }
        let class = self.heap.class(r);
        let c = &self.caches[site as usize];
        // `fast` was decided when the cache was filled (`send_miss`).
        if c.serial == self.serial && c.class == class && c.fast != 0 && let Method::Func(id, owner, mid, cref) = c.method {
            let frame = c.fast as usize;
            let ec = &mut self.ec;
            // (`SMALL_FRAME`; 0 when a signal came: `send_op_full` checks)
            if c.fast <= crate::interrupt::SMALL.get(0)
                && ec.frames.len() < MAX_FRAMES
                && let Some((caller, rest)) = ec.regs.split_at_mut_checked(top)
                && let Some(callee) = rest.first_chunk_mut::<SMALL_FRAME>()
            {
                // The registers past the arguments start nil (no root left by an earlier frame):
                // 8 or SMALL_FRAME of them in fixed stores, past the frame is unused.
                callee[0] = r;
                if frame <= 8 {
                    callee[1..8].fill(Value::NIL);
                } else {
                    callee[1..].fill(Value::NIL);
                }
                // Most calls pass none: the pool is not sliced then.
                if c.nargs != 0 {
                    let args = &code.pool[c.args as usize..][..c.nargs as usize];
                    // At most frame - 1 arguments: the zip does not stop early.
                    let caller = &caller[base..];
                    for (x, a) in callee[1..].iter_mut().zip(args) {
                        *x = caller[a.index()];
                    }
                }
                self.frame_serial += 1;
                ec.frames.push(Frame { func: id, base: top as u32, pc: 0, dst: (base + d as usize) as u32, blk: NO_BLOCK, own: NO_BLOCK, cref, flags: IS_HOME, method: (owner, mid), home: self.frame_serial });
                return Ok(true);
            }
            return self.send_op_full(code, base, top, pc);
        }
        self.send_op_other(code, base, top, pc, d, r, class, site)
    }

    /// `send_op` of `false`.
    #[cold]
    #[inline(never)]
    fn send_op_false(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> { self.send_op_full(code, base, top, pc) }

    /// `send_op` of a heap object past its fast call: an `attr_reader` / `attr_writer` whose
    /// instance variable is cached for the object's shape is read / set here, a builtin called plainly (`Cache::fast`)
    /// is called here; the others go to `send_slow`.  Not in `send_op`: there it cost fib
    /// +2.0 % (the fast call's registers).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn send_op_other(&mut self, code: &Code, base: usize, top: usize, pc: usize, d: u32, r: Value, class: ClassId, site: u32) -> Result<bool> {
        let c = &self.caches[site as usize];
        match c.method {
            Method::AttrReader(_) if c.serial == self.serial && c.class == class => {
                if self.heap.shape(r) == c.args {
                    self.ec.regs[base + d as usize] = Self::ivar_hit(&self.heap, r, c.nargs as i16 as u32);
                    return Ok(false);
                }
            }
            // The shape is not frozen and has the slot: no FrozenError, no new shape.
            Method::AttrWriter(_) if c.serial == self.serial && c.class == class => {
                let (shape, slot, x) = (c.args, c.nargs as i16 as u32, self.ec.regs[base + c.fast as usize]);
                if self.heap.shape(r) == shape {
                    Self::ivar_store(&mut self.heap, r, slot, x);
                    self.ec.regs[base + d as usize] = x;
                    return Ok(false);
                }
            }
            Method::Builtin(f, arity, owner, mid) if c.fast != 0 && c.serial == self.serial && c.class == class => {
                if let Some(fr) = self.ec.frames.last_mut() {
                    fr.pc = pc as u32;
                }
                if c.fast == SEND_SYMBOL {
                    let s = self.sites[site as usize];
                    if self.send_symbol(code, base, top, d, r, s) {
                        return if crate::interrupt::pending() { self.run_pushed(base + d as usize) } else { Ok(true) };
                    }
                    return self.send_slow(code, base, top, d, r, class, site);
                }
                let (start, n) = (c.args as usize, c.nargs as usize);
                return self.plain_builtin(code, base, top, d, r, (f, arity, owner, mid), start, n);
            }
            _ => {}
        }
        if let Some(f) = self.ec.frames.last_mut() {
            f.pc = pc as u32;
        }
        self.send_slow(code, base, top, d, r, class, site)
    }

    /// `send_op` for a receiver that is not a heap object, and for a call of the fast kind that
    /// does not fit as they are: a frame of over SMALL_FRAME registers, `regs` or `frames` to
    /// grow, too deep.
    #[inline(never)]
    fn send_op_full(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::Send(d, recv, site) = code.ops[pc - 1].get() else { unreachable!("not a send") };
        // For the backtrace of what it calls, and the call's return.
        if let Some(f) = self.ec.frames.last_mut() {
            f.pc = pc as u32;
        }
        let r = self.ec.regs[base + recv as usize];
        let class = if r.is_object() { self.heap.class(r) } else { self.class_of(r) };
        let c = &self.caches[site as usize];
        // `fast` was decided when the cache was filled (`send_miss`).
        if c.serial == self.serial && c.class == class && c.fast != 0 && let Method::Func(id, owner, mid, cref) = c.method {
            let frame = c.fast as usize;
            let args = self.sites[site as usize].args.get(&code.pool);
            {
                if self.ec.frames.len() >= MAX_FRAMES {
                    return Self::stack_too_deep();
                }
                // The registers past the arguments start nil (no root left by an earlier frame).
                // A small frame gets 8 or SMALL_FRAME nils in fixed stores: past the frame is unused.
                self.reserve(top + frame.max(SMALL_FRAME))?;
                let (caller, callee) = self.ec.regs.split_at_mut(top);
                if frame <= 8 {
                    callee[..8].copy_from_slice(&[Value::NIL; 8]);
                } else if frame <= SMALL_FRAME {
                    callee[..SMALL_FRAME].copy_from_slice(&[Value::NIL; SMALL_FRAME]);
                } else {
                    callee[..frame].fill(Value::NIL);
                }
                let (caller, callee) = (&caller[base..], &mut callee[..=args.len()]);
                callee[0] = r;
                for (x, a) in callee[1..].iter_mut().zip(args) {
                    *x = caller[a.index()];
                }
                let home = self.next_frame();
                self.ec.frames.push(Frame { func: id, base: top as u32, pc: 0, dst: (base + d as usize) as u32, blk: NO_BLOCK, own: NO_BLOCK, cref, flags: IS_HOME, method: (owner, mid), home });
                return if crate::interrupt::pending() { self.run_pushed(base + d as usize) } else { Ok(true) };
            }
        }
        // (`5.succ`, `:a.size`: as `send_op_other` for a heap object)
        if c.serial == self.serial && c.class == class && c.fast == 1 && let Method::Builtin(f, arity, owner, mid) = c.method {
            let (start, n) = (c.args as usize, c.nargs as usize);
            return self.plain_builtin(code, base, top, d, r, (f, arity, owner, mid), start, n);
        }
        self.send_slow(code, base, top, d, r, class, site)
    }

    /// A builtin called plainly, with the `n` arguments from `start` in the pool.  As `call_site`: the receiver
    /// and the arguments at `top`, the builtin's `Args`.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn plain_builtin(&mut self, code: &Code, base: usize, top: usize, d: u32, r: Value, (f, arity, owner, mid): (Builtin, i32, ClassId, Sym), start: usize, n: usize) -> Result<bool> {
        let args = &code.pool[start..][..n];
        self.reserve(top + 1 + n)?;
        for (i, a) in args.iter().enumerate() {
            self.ec.regs[top + 1 + i] = self.ec.regs[base + a.index()];
        }
        self.ec.regs[top] = r;
        let a = Args { at: top, argc: n, blk: NO_BLOCK, kw: false, own: false };
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        self.gc_point_regs(a.at, a.top());
        let v = self.invoke_builtin(f, arity, owner, mid, a)?;
        self.ec.regs[base + d as usize] = v;
        Ok(false)
    }

    /// `send_op` but for its fast case: the cache missed, or the call or the method is not simple.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn send_slow(&mut self, code: &Code, base: usize, top: usize, d: u32, r: Value, class: ClassId, site: u32) -> Result<bool> {
        let s = self.sites[site as usize];
        let c = &self.caches[site as usize];
        let m = if c.serial == self.serial && c.class == class { c.method } else { self.send_miss(class, site, base) };
        if matches!(s.block, SiteBlock::None)
            && let Method::Func(id, owner, mid, cref) = m
        {
            // (a method of this class that the cache does not hold is no `Func`, or refined)
            let c = &self.caches[site as usize];
            if c.nargs == BOUND && c.fast == 0 && c.serial == self.serial && c.class == class {
                return self.send_bound(base, top, base + d as usize, r, (id, owner, mid, cref), c.args);
            }
        }
        // `attr_reader` / `attr_writer` called plainly: `invoke`'s, without `call_site`'s setup.
        if matches!(s.block, SiteBlock::None) && !s.splat.any() && !s.kw.any() {
            match (m, s.args.len) {
                (Method::AttrReader(name), 0) => {
                    self.fill_attr_cache(site, class, r, name);
                    self.ec.regs[base + d as usize] = self.get_ivar(r, name);
                    return Ok(false);
                }
                (Method::AttrWriter(name), 1) => {
                    let a = s.args.get(&code.pool)[0].index();
                    let at = base + a;
                    self.set_ivar(r, name, self.ec.regs[at])?;
                    self.fill_attrw_cache(site, class, r, name, a);
                    // Read again: the register is the root if setting it collected.
                    self.ec.regs[base + d as usize] = self.ec.regs[at];
                    return Ok(false);
                }
                _ => {}
            }
        }
        if matches!(s.block, SiteBlock::None) && !s.splat.tail() && !s.kw.any() && self.is_send(m) && self.send_symbol(code, base, top, d, r, s) {
            return if crate::interrupt::pending() { self.run_pushed(base + d as usize) } else { Ok(true) };
        }
        self.call_site(m, r, s.args.get(&code.pool), s.block, NO_BLOCK, base, top, base + d as usize, s.splat, s.kw)
    }

    /// The instance variable of an `attr_reader` in the cache of `site` (valid for `class`), for
    /// the shape of `r` (`Cache::args`), so that `send_op` reads it itself.
    fn fill_attr_cache(&mut self, site: u32, class: ClassId, r: Value, name: Sym) {
        if !r.is_object() {
            return;
        }
        let shape = self.heap.shape(r);
        let Some(slot) = Self::ivar_slot16(shape, self.shapes.index(shape, name)) else { return };
        let c = &mut self.caches[site as usize];
        if c.serial == self.serial && c.class == class && matches!(c.method, Method::AttrReader(n) if n == name) {
            (c.args, c.nargs) = (shape, slot);
        }
    }

    /// The slot of an `attr_writer` in the cache of `site` (valid for `class`) for the shape `r`
    /// has after setting it (`Cache::args`, `nargs`; `fast` is the argument's register), so that
    /// `send_op_other` sets it itself while the shape stays.
    fn fill_attrw_cache(&mut self, site: u32, class: ClassId, r: Value, name: Sym, arg: usize) {
        if !r.is_object() {
            return;
        }
        let shape = self.heap.shape(r);
        let (Some(i), Ok(arg)) = (self.shapes.index(shape, name), u16::try_from(arg)) else { return };
        let Some(slot) = Self::ivar_slot16(shape, Some(i)) else { return };
        let c = &mut self.caches[site as usize];
        if c.serial == self.serial && c.class == class && matches!(c.method, Method::AttrWriter(n) if n == name) {
            (c.args, c.nargs, c.fast) = (shape, slot, arg);
        }
    }

    /// The ops that `run` does not do itself: it writes the destination register, or pushes the
    /// frame of a call (true: `run` continues in the frame on top).  The op is `code.ops[pc - 1]`,
    /// read again here: an `Op` argument would make `run` keep each op in memory.
    #[inline(never)]
    fn slow_op(&mut self, code: &Code, base: usize, pc: usize) -> Result<bool> {
        let top = self.ec.sp;
        // `send_op` is called from here, not from `run`: a second call site cost `run` a
        // register (the jump table's base: 1 instruction an op on `while`).  This function is
        // small so that it saves no registers before it jumps to either.
        // Only `Op::Send` tested here, the rest in `opt_op`: with the opt ops' arms here the
        // `match` became a jump table (call0 +4 instructions a call), and with `OptLtlt` alone
        // tested here too call0 was +3 a call, Optcarrot +0.23 % (opt-4).
        if let Op::Send(..) = code.ops[pc - 1].get() {
            return self.send_op(code, base, top, pc);
        }
        self.opt_op(code, base, top, pc)
    }

    /// `slow_op` but for `Op::Send`: the opt ops with a fallback of their own, then `other_op`.
    #[inline(never)]
    fn opt_op(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        match code.ops[pc - 1].get() {
            Op::OptLtlt(..) => self.opt_ltlt(code, base, top, pc),
            Op::OptAref(..) => self.opt_plain(code, base, top, pc),
            Op::OptAset(..) => self.opt_aset(code, base, top, pc),
            Op::OptSize(..) => self.opt_size(code, base, top, pc),
            Op::GetConstant(..) => self.get_constant(code, base, top, pc),
            Op::InvokeBlock(.., false) => self.invoke_block_op(code, base, top, pc),
            Op::Enter(n) if n >= crate::code::ENTER_JIT && !crate::interrupt::came() => self.enter_jit((n - crate::code::ENTER_JIT) as usize),
            Op::Enter(_) => self.count_op(code, pc),
            Op::ConcatStrings(..) => self.concat_strings(code, base, top, pc),
            Op::ToS(..) => self.op_to_s(code, base, top, pc),
            _ => self.other_op(code, base, top, pc),
        }
    }

    /// The arithmetic and comparison `opt_*` ops (not fused) on a flonum and a flonum or an
    /// Integer that a double holds exactly (`flo_op`); the others go to `opt_send`.  `run`'s own
    /// case is two flonums only, and none while the JIT learns (`jit_learn`).
    #[inline(never)]
    fn opt_float(&mut self, op: Op, base: usize, top: usize) -> Result<bool> {
        // 2^53: up to it `as f64` is exact, so the order of an Integer and a Float is the doubles'.
        let small = |v: Value| v.is_fixnum() && v.as_fixnum().unsigned_abs() <= 1 << 53;
        let reg = |v: u32| self.ec.regs[base + v as usize];
        let (d, x, y) = match op {
            Op::OptPlus(d, a, b, _) | Op::OptMinus(d, a, b, _) | Op::OptMult(d, a, b, _) | Op::OptDiv(d, a, b, _) => (d, reg(a), reg(b)),
            Op::OptLt(d, a, b, _) | Op::OptLe(d, a, b, _) | Op::OptGt(d, a, b, _) | Op::OptGe(d, a, b, _) => (d, reg(a), reg(b)),
            Op::OptPlusImm(d, a, i, _) | Op::OptMinusImm(d, a, i, _) | Op::OptLtImm(d, a, i, _) | Op::OptLeImm(d, a, i, _) | Op::OptGtImm(d, a, i, _) | Op::OptGeImm(d, a, i, _) => (d, reg(a), Value::from_i32(i)),
            _ => unreachable!("no Float case"),
        };
        let bop = op.binary_op().expect("a binary op");
        // The receiver's class decides whose operator it is.
        let case = match () {
            _ if x.both_flonum(y) => Some((x.as_flonum(), y.as_flonum(), FLOAT_FLAG, crate::jit::SAW_FLONUM)),
            _ if x.is_flonum() && small(y) => Some((x.as_flonum(), y.as_fixnum() as f64, FLOAT_FLAG, crate::jit::SAW_FLO_FIX)),
            _ if y.is_flonum() && small(x) => Some((x.as_fixnum() as f64, y.as_flonum(), INTEGER_FLAG, crate::jit::SAW_FIX_FLO)),
            _ => None,
        };
        if let Some((p, q, flag, saw)) = case
            && self.redefined[bop as usize] & flag == 0
            && let Some(v) = flo_op(bop, p, q)
        {
            // As `opt_send` would have: the builder must not type this op as a Fixnum one.
            if self.jit.opts.on && (self.jit.learn != 0 || op.binary_site().is_none_or(|s| self.jit.profile.get(s as usize).is_none_or(|p| p & saw == 0))) {
                self.jit_saw(op, saw);
            }
            self.ec.regs[base + d as usize] = v;
            return Ok(false);
        }
        self.opt_send(op, base, top)
    }

    /// `get_constant` whose cache holds its value in this scope; the others go to `other_op`.
    #[inline(never)]
    fn get_constant(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::GetConstant(d, _, ic) = code.ops[pc - 1].get() else { unreachable!("not get_constant") };
        let c = self.const_caches[ic as usize];
        if c.serial == CONST_SERIAL.load(std::sync::atomic::Ordering::Relaxed) && c.cref == self.cur().cref {
            self.ec.regs[base + d as usize] = c.value;
            return Ok(false);
        }
        self.other_op(code, base, top, pc)
    }

    /// `r << x` of two Strings (`x` of any class of Strings), if `r` is no subclass's nor
    /// frozen and `String#<<` is the builtin.  Not a GC point.
    #[inline(always)]
    pub(crate) fn append_string(&mut self, r: Value, x: Value) -> bool {
        let done = self.heap.class(r) == ClassId::STRING
            && self.redefined[BinaryOp::Ltlt as usize] & STRING_FLAG == 0
            && !crate::shape::is_frozen(self.heap.shape(r))
            && self.heap.string(x).is_some();
        if !done {
            return false;
        }
        // (incompatible, or it takes a look at the bytes: the send's)
        let Some(tag) = self.heap.tag(r).join(self.heap.tag(x)) else { return false };
        self.heap.string_append(r, x, tag);
        true
    }

    /// `opt_plus`, `opt_eq` and `opt_neq` of two Strings, the receiver of the class String
    /// itself, whose builtin is not redefined; the others go to `opt_send`.
    #[inline(never)]
    fn opt_str(&mut self, op: Op, base: usize, top: usize) -> Result<bool> {
        let (Op::OptPlus(d, a, b, site) | Op::OptEq(d, a, b, site) | Op::OptNeq(d, a, b, site)) = op else { unreachable!("no String case") };
        let (r, x) = (self.ec.regs[base + a as usize], self.ec.regs[base + b as usize]);
        let bop = op.binary_op().expect("a binary op");
        if r.is_object()
            && self.heap.class(r) == ClassId::STRING
            && self.redefined[bop as usize] & STRING_FLAG == 0
            && let (Some(s), Some(t)) = (self.heap.str(r), self.heap.str(x))
        {
            let v = match bop {
                BinaryOp::Plus => match s.tag.join(t.tag) {
                    Some(tag) => self.new_string_sum(r, x, tag),
                    None => return self.opt_send(op, base, top),
                },
                BinaryOp::Eq => Value::bool(crate::enc::equal(s, t)),
                _ => Value::bool(!crate::enc::equal(s, t)),
            };
            if self.jit.opts.on {
                self.jit_saw_other(site.get());
            }
            self.ec.regs[base + d as usize] = v;
            return Ok(false);
        }
        self.opt_send(op, base, top)
    }

    /// `concat_strings`: the literals of the template `t` between the Strings in the registers
    /// `pool[start..][..len]`.  Not in `other_op`, as `op_to_s`: they use few of its registers.
    #[inline(never)]
    fn concat_strings(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::ConcatStrings(d, start, len, t) = code.ops[pc - 1].get() else { unreachable!("not concat_strings") };
        let parts = &code.pool[start as usize..][..len.get() as usize];
        let (mut lits, lit_tag) = self.strings[t as usize];
        // The template is a length (4 bytes) and the bytes before, between and after the parts.
        let mut n = lits.len() - 4 * (parts.len() + 1);
        // An interpolation starts as an empty String of the literal's encoding: in a UTF-8 one,
        // UTF-8 and what is known to be ASCII need no look at the bytes.
        let (mut common, mut fast) = (lit_tag.0, lit_tag.enc() == Enc::UTF8);
        for a in parts {
            let s = self.heap.str(self.ec.regs[base + a.index()]).expect("a part of an interpolation that is not a String");
            n += s.b.len();
            common &= s.tag.0;
            fast &= s.enc() == Enc::UTF8 || s.tag.ascii();
        }
        if !fast {
            self.set_pc(pc);
            return self.concat_strings_mixed(base, top, d, parts, lits, lit_tag);
        }
        let tag = Tag::new(Enc::UTF8, if common & CR_VALID != 0 { common & CR_ASCII } else { CR_UNKNOWN });
        // The parts are read after the collection, if there is one: they are in registers.
        if self.heap.due(Heap::string_bytes(n)) {
            self.collect(ClassId::STRING, &mut ());
        }
        let regs = &self.ec.regs;
        let s = self.heap.new_string_filled(ClassId::STRING, n, tag, |f| {
            for a in parts {
                let (n, rest) = lits.split_first_chunk::<4>().expect("a template");
                let (l, rest) = rest.split_at(u32::from_le_bytes(*n) as usize);
                f.bytes(l);
                f.string(regs[base + a.index()]);
                lits = rest;
            }
            f.bytes(&lits[4..]);
        });
        self.ec.regs[base + d as usize] = s;
        Ok(false)
    }

    /// `concat_strings` of other encodings (`rb_str_concat_literals`): a String of the literal's
    /// encoding, to which each is appended; one that is US-ASCII takes the next one's.
    #[cold]
    #[inline(never)]
    fn concat_strings_mixed(&mut self, base: usize, top: usize, d: u32, parts: &[bassan::Value], mut lits: &[u8], lit_tag: Tag) -> Result<bool> {
        let mut o = crate::vm_str::Builder::new(lit_tag.enc());
        let mut bad = None;
        let mut add = |s: Str| {
            if let Err(e) = o.push(s) {
                bad = bad.or(Some(e));
            } else if o.tag.enc() == Enc::US_ASCII && s.enc() != Enc::US_ASCII {
                o.tag = Tag::new(s.enc(), if s.enc().ascii_compat() { o.tag.cr() } else { CR_UNKNOWN });
            }
        };
        for i in 0..=parts.len() {
            let (n, rest) = lits.split_first_chunk::<4>().expect("a template");
            let (l, rest) = rest.split_at(u32::from_le_bytes(*n) as usize);
            if !l.is_empty() {
                add(Str { b: l, tag: lit_tag });
            }
            if let Some(a) = parts.get(i) {
                add(self.heap.str(self.ec.regs[base + a.index()]).expect("a String"));
            }
            lits = rest;
        }
        if let Some((x, y)) = bad {
            return self.incompatible(x, y, top);
        }
        let s = o.finish(self);
        self.ec.regs[base + d as usize] = s;
        Ok(false)
    }

    /// `to_s`: a part of an interpolation as a String.
    #[inline(never)]
    fn op_to_s(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::ToS(d, v) = code.ops[pc - 1].get() else { unreachable!("not to_s") };
        let x = self.ec.regs[base + v as usize];
        let s = if self.string_bytes(x).is_some() {
            x
        } else if let Some(s) = self.to_s_fast(x) {
            s
        } else {
            self.set_pc(pc);
            let s = self.send(x, crate::insn::TO_S, &[], top)?;
            if self.string_bytes(s).is_some() { s } else { self.new_string(crate::builtins::addr_to_s(self, self.ec.regs[base + v as usize]).into_bytes()) }
        };
        self.ec.regs[base + d as usize] = s;
        Ok(false)
    }

    /// `opt_ltlt` on an Array (the builtin's push) and on a String; the others go to `opt_send`.  Not in `run`:
    /// a push may call the allocator.  Not through `other_op`: its prologue and dispatch cost a
    /// push about 100 instructions (Optcarrot ~14M a run).
    #[inline(never)]
    fn opt_ltlt(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::OptLtlt(d, a, b, _) = code.ops[pc - 1].get() else { unreachable!("not opt_ltlt") };
        let r = self.ec.regs[base + a as usize];
        if r.is_object() && self.redefined[BinaryOp::Ltlt as usize] & ARRAY_FLAG == 0 {
            let x = self.ec.regs[base + b as usize];
            if self.heap.class(r) == ClassId::ARRAY && !crate::shape::is_frozen(self.heap.shape(r)) {
                self.heap.array_push(r, x);
                self.ec.regs[base + d as usize] = r;
                return Ok(false);
            }
            if self.append_string(r, x) {
                self.ec.regs[base + d as usize] = r;
                return Ok(false);
            }
        } else if let x = self.ec.regs[base + b as usize]
            && r.both_fixnum(x)
            && self.redefined[BinaryOp::Ltlt as usize] & INTEGER_FLAG == 0
            && let Some(v) = r.fix_shl(x)
        {
            self.ec.regs[base + d as usize] = v;
            return Ok(false);
        }
        self.opt_plain(code, base, top, pc)
    }

    /// `opt_op` but for the opt ops with a fallback of their own.
    #[inline(never)]
    fn other_op(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let op = code.ops[pc - 1].get();
        // For the backtrace of what it calls, and the call's return.
        if let Some(f) = self.ec.frames.last_mut() {
            f.pc = pc as u32;
        }
        let pool = &code.pool[..];
        macro_rules! reg {
            ($v:expr) => {
                self.ec.regs[base + $v as usize]
            };
        }
        let (d, v) = match op {
            // A flonum receiver, or a flonum to a Fixnum: `opt_float` first.  A fused op's `Branch` is the next op.
            Op::OptPlus(_, a, b, _) | Op::OptMinus(_, a, b, _) | Op::OptMult(_, a, b, _) | Op::OptDiv(_, a, b, _) | Op::OptLt(_, a, b, _) | Op::OptLe(_, a, b, _) | Op::OptGt(_, a, b, _) | Op::OptGe(_, a, b, _) => {
                return if reg!(a).is_flonum() || reg!(a).is_fixnum() && reg!(b).is_flonum() {
                    self.opt_float(op, base, top)
                } else if let Op::OptPlus(..) = op {
                    self.opt_str(op, base, top)
                } else {
                    self.opt_send(op, base, top)
                };
            }
            Op::OptLtBranch(_, a, b, _) | Op::OptLeBranch(_, a, b, _) | Op::OptGtBranch(_, a, b, _) | Op::OptGeBranch(_, a, b, _) => {
                self.check_branch()?;
                return if reg!(a).is_flonum() || reg!(a).is_fixnum() && reg!(b).is_flonum() { self.opt_float(op.unfused(), base, top) } else { self.opt_send(op.unfused(), base, top) };
            }
            Op::OptPlusImm(_, a, _, _) | Op::OptMinusImm(_, a, _, _) | Op::OptLtImm(_, a, _, _) | Op::OptLeImm(_, a, _, _) | Op::OptGtImm(_, a, _, _) | Op::OptGeImm(_, a, _, _) => {
                return if reg!(a).is_flonum() { self.opt_float(op, base, top) } else { self.opt_send(op, base, top) };
            }
            Op::OptLtImmBranch(_, a, _, _) | Op::OptLeImmBranch(_, a, _, _) | Op::OptGtImmBranch(_, a, _, _) | Op::OptGeImmBranch(_, a, _, _) => {
                self.check_branch()?;
                return if reg!(a).is_flonum() { self.opt_float(op.unfused(), base, top) } else { self.opt_send(op.unfused(), base, top) };
            }
            // `==` and `!=` have no Float case: the test of the operands here would cost every other `==` 18 instructions.
            Op::OptEq(..) | Op::OptNeq(..) => return self.opt_str(op, base, top),
            Op::OptEqImm(..) | Op::OptNeqImm(..) | Op::OptAndImm(..) | Op::OptOrImm(..) | Op::OptModImm(..) | Op::OptMod(..) | Op::OptAnd(..) | Op::OptOr(..) | Op::OptGtgt(..) => return self.opt_send(op, base, top),
            Op::OptEqBranch(..) | Op::OptNeqBranch(..) => {
                self.check_branch()?;
                return self.opt_str(op.unfused(), base, top);
            }
            Op::OptEqImmBranch(..) | Op::OptNeqImmBranch(..) => {
                self.check_branch()?;
                return self.opt_send(op.unfused(), base, top);
            }
            Op::OptEqq(d, a, b, s) => {
                let (r, x) = (reg!(a), reg!(b));
                match self.eqq(r, x, s.get()) {
                    Some(v) => {
                        // (it is no Fixnum op to the compiler)
                        if self.jit.opts.on && !r.both_fixnum(x) {
                            self.jit_profile(op, s.get(), r, x);
                        }
                        (d, Value::bool(v))
                    }
                    None => return self.opt_send(op, base, top),
                }
            }
            // `slow_op` sends the first three to their fallbacks itself.
            Op::OptAref(..) => return self.opt_plain(code, base, top, pc),
            Op::OptLtlt(..) => return self.opt_ltlt(code, base, top, pc),
            Op::OptAset(..) => return self.opt_aset(code, base, top, pc),
            Op::OptNot(d, a, site) => return self.opt_not(d, a, site, base, top),
            Op::OptBlockGiven(d, a, site) => return self.opt_block_given(d, a, site, base, top),
            Op::OptSize(..) => return self.opt_size(code, base, top, pc),
            Op::Super(d, site) => {
                let s = self.sites[site as usize];
                return self.op_super(s, s.args.get(pool), base, top, base + d as usize);
            }
            Op::InvokeBlock(d, start, len, kw, true) => return self.yield_splat(&pool[start as usize..(start + len) as usize], base, kw, self.cur().blk, top, base + d as usize),
            Op::InvokeBlock(d, start, len, kw, false) => {
                let mut argv = std::mem::take(&mut self.scratch);
                argv.clear();
                argv.extend(pool[start as usize..(start + len) as usize].iter().map(|a| reg!(a.0)));
                let r = self.yield_op(self.cur().blk, &argv, kw, top, base + d as usize);
                self.scratch = argv;
                return r;
            }
            Op::CheckMatch(d, t, p, kind) => (d, self.check_match(kind, base + t as usize, base + p as usize, top)?),
            Op::Defined(d, what, recv, name) => (d, Value::bool(self.defined(what, reg!(recv), name, reg!(0)))),
            Op::Break(v) => return jump(JumpKind::Break, self.cur().own as usize | UNRESOLVED_BREAK, reg!(v)),
            Op::NonlocalReturn(v) => {
                let Some(home) = self.return_home() else {
                    return err(ClassId::LOCAL_JUMP_ERROR, "unexpected return");
                };
                return jump(JumpKind::Return, home as usize, reg!(v));
            }
            Op::NewEnv(d, outer, size) => {
                (d, self.new_env(reg!(outer), size as usize))
            }
            Op::BlockProc(d) => (d, self.block_to_proc(self.real_blk(self.cur()))),
            Op::NewLambda(d, e, func) => {
                // `outer` is in the object being allocated (a root of that allocation); the
                // registers are read after it was made.
                let outer = self.block_to_proc(self.real_blk(self.cur()));
                let home = self.frame_match_home(self.cur());
                let (place, self_class) = self.lambda_origin();
                let data = ProcData { func, self_v: reg!(0), env: reg!(e), method: self.cur().method(), cref: self.cur().cref, home, lambda: true, sym: None, outer, brk: NO_BLOCK, place, self_class };
                (d, self.new_proc(data))
            }
            Op::DefineMethod(mid, func) | Op::DefineSingletonMethod(_, mid, func) => {
                let c = match op {
                    Op::DefineSingletonMethod(obj, ..) => self.singleton_class(reg!(obj))?,
                    _ => self.definee(self.cur().cref)?,
                };
                let cref = if self.refine.is_some() { self.snapshot(self.cur().cref) } else { self.cur().cref };
                self.define_method(c, mid, Method::Func(func, c, mid, cref), matches!(op, Op::DefineSingletonMethod(..)), top)?;
                return Ok(false);
            }
            Op::DefineClass(d, superclass, def) => {
                let def = self.class_defs[def as usize];
                let under = match def.under {
                    Some(u) => {
                        let c = self.scope_class(reg!(u))?;
                        if self.any_private_consts {
                            self.check_private_const(c, def.name)?;
                        }
                        c
                    }
                    None => self.crefs[self.cur().cref as usize].0,
                };
                let c = if def.module { self.open_module(under, def.name, top)? } else { self.open_class(under, def.name, reg!(superclass), top)? };
                let cref = self.body_scope(c, self.cur().cref, def.body);
                let since = self.frame_serial;
                let v = self.call(Method::Func(def.body, NO_CLASS, def.name, cref), Value::class(c), &[], NO_BLOCK, top);
                self.end_default_visibility(since);
                (d, v?)
            }
            Op::GetConstant(d, name, ic) => {
                if self.may_autoload(name) {
                    if let Some(v) = self.autoload_lexical(self.cur().cref, name, top)? {
                        self.ec.regs[base + d as usize] = v;
                        return Ok(false);
                    }
                }
                // The warning calls into Ruby: read the constant after it (the value may move).
                // (a name not made yet, `lazy_const` below, warns of nothing)
                if self.any_deprecated_consts && self.lookup_const(self.cur().cref, name).is_ok() {
                    self.warn_deprecated_const(self.lexical_const_owner(self.cur().cref, name), name, true, top)?;
                }
                match self.lookup_const(self.cur().cref, name) {
                    Ok(v) => {
                        // Not while a constant is deprecated: each read warns.
                        if !self.any_deprecated_consts {
                            let serial = CONST_SERIAL.load(std::sync::atomic::Ordering::Relaxed);
                            self.const_caches[ic as usize] = ConstCache { serial, cref: self.cur().cref, value: v };
                            self.const_cache_objects |= v.is_object();
                        }
                        (d, v)
                    }
                    Err(e) => {
                        let c = self.crefs[self.cur().cref as usize].0;
                        (d, self.lazy_const(c, name, e, top)?)
                    }
                }
            }
            Op::SetMethodAlias(new, old) => {
                let c = self.definee(self.cur().cref)?;
                self.alias_method(c, new, old, top)?;
                return Ok(false);
            }
            Op::UndefMethod(name) => {
                let c = self.definee(self.cur().cref)?;
                let Kind::Symbol(mid) = reg!(name).kind() else { unreachable!("undef of something that is not a Symbol") };
                self.undef_method(c, mid, top)?;
                return Ok(false);
            }
            Op::SingletonClass(d, target, body) => {
                let c = self.singleton_class(reg!(target))?;
                let cref = self.body_scope(c, self.cur().cref, body);
                let since = self.frame_serial;
                let v = self.call(Method::Func(body, NO_CLASS, Sym(0), cref), Value::class(c), &[], NO_BLOCK, top);
                self.end_default_visibility(since);
                (d, v?)
            }
            Op::SetConstant(name, v) => {
                // An Integer's String `instance_eval`: TypeError as `def`.
                if self.string_no_def(self.cur().cref) {
                    self.definee(self.cur().cref)?;
                }
                if self.refine.is_some() {
                    self.warn_not_at_refinement(reg!(0), top)?;
                }
                let c = self.crefs[self.cur().cref as usize].0;
                self.set_constant(c, name, reg!(v), top)?;
                return Ok(false);
            }
            Op::GetConstantFrom(d, scope, name) => {
                let c = self.scope_class(reg!(scope))?;
                if self.may_autoload(name) {
                    self.autoload_search(c, name, true, true, true, top)?;
                }
                if self.any_private_consts
                    && let Err(e) = self.check_private_const(c, name)
                {
                    // (a `const_missing` of the program is asked first)
                    if self.is_default(self.class_of(Value::class(c)), intern("const_missing")) {
                        return Err(e);
                    }
                    let v = self.const_missing(c, name, e, top)?;
                    self.ec.regs[base + d as usize] = v;
                    return Ok(false);
                }
                if self.any_deprecated_consts && self.const_from(c, name).is_some() {
                    self.warn_deprecated_const(self.const_owner_from(c, name, true), name, true, top)?;
                }
                match self.const_from(c, name) {
                    Some(v) => (d, v),
                    None if c == ClassId::OBJECT => match err_named(ClassId::NAME_ERROR, format!("uninitialized constant {}", name.name()), name, Value::class(c)) {
                        Err(e) => (d, self.lazy_const(c, name, e, top)?),
                        Ok(v) => (d, v),
                    },
                    None if self.lazy_file_const(c, name, top)?.is_some() => (d, self.const_from(c, name).unwrap()),
                    None => match err_named(ClassId::NAME_ERROR, format!("uninitialized constant {}::{}", self.class_display(c), name.name()), name, Value::class(c)) {
                        Err(e) => (d, self.const_missing(c, name, e, top)?),
                        Ok(v) => (d, v),
                    },
                }
            }
            Op::SetConstantIn(scope, name, v) => {
                let c = self.scope_class(reg!(scope))?;
                if self.refine.is_some() {
                    self.warn_not_at_refinement(reg!(0), top)?;
                }
                self.set_constant(c, name, reg!(v), top)?;
                return Ok(false);
            }
            Op::GetGlobal(d, Global::Regexp(i)) => {
                let v = self.regexps[i as usize].3;
                (d, if v != Value::NIL { v } else { self.regexp_literal(i as usize)? })
            }
            Op::GetGlobal(d, Global::Array(i)) => (d, self.new_array(self.arrays[i as usize].to_vec())),
            Op::GetGlobal(d, Global::Special(k)) => (d, crate::regexp::last_group(self, k as usize)),
            Op::GetGlobal(d, Global::Name(name)) if name == self.errinfo_sym => (d, self.ec.errinfo),
            Op::GetGlobal(d, Global::Name(name)) => match self.globals.get(&name) {
                Some(&v) => (d, v),
                None => (d, self.global_miss(name, top)?),
            },
            Op::SetGlobal(name, v) if name == self.errinfo_sym => {
                // (an `ensure` clause that a `break`, `return` or `throw` passes: no exception)
                if !self.is_jump(reg!(v)) {
                    self.ec.errinfo = reg!(v);
                }
                return Ok(false);
            }
            Op::SetGlobal(name, v) => {
                self.set_global_checked(name, reg!(v), top)?;
                return Ok(false);
            }
            Op::NewString(d, i) => {
                let (b, tag) = self.strings[(i & !crate::insn::FROZEN_STRING) as usize];
                let s = self.new_string_tagged(ClassId::STRING, b, tag);
                if i & crate::insn::FROZEN_STRING != 0 {
                    self.freeze(s);
                }
                (d, s)
            }
            // `opt_op` sends these two to their functions itself.
            Op::ConcatStrings(..) => return self.concat_strings(code, base, top, pc),
            Op::ToS(..) => return self.op_to_s(code, base, top, pc),
            Op::ToSRefined(d, v) => (d, self.to_s_refined(base + v as usize, top)?),
            Op::Intern(d, v) => {
                let name = self.intern_string(reg!(v))?;
                (d, Value::symbol(name))
            }
            Op::NewArray(d, start, len) => {
                // The registers are read after the collection, if there is one.
                let args = &pool[start as usize..(start + len) as usize];
                if self.heap.due(Heap::array_bytes(args.len())) {
                    self.collect(ClassId::ARRAY, &mut ());
                }
                let regs = &self.ec.regs;
                (d, self.heap.new_array_from(ClassId::ARRAY, args.len(), |i| regs[base + args[i].0 as usize]))
            }
            Op::NewHash(d, start, len) => {
                // Each insertion may run Ruby code (a key's `hash`): the Hash is rooted, and the
                // keys and values are read from the registers each time.
                let h = self.new_hash_for(len as usize / 2);
                let r = self.push_root(h);
                let mut result = Ok(());
                for pair in pool[start as usize..(start + len) as usize].chunks(2) {
                    let (k, v) = (reg!(pair[0].0), reg!(pair[1].0));
                    if let Err(e) = self.hash_set(self.root(r), k, v, top) {
                        result = Err(e);
                        break;
                    }
                }
                let h = self.pop_root();
                result?;
                (d, h)
            }
            Op::SplatArray(d, v, mode @ 2..) => {
                let x = reg!(v);
                let h = if x == Value::NIL || self.hash(x).is_some() { x } else { self.splat_to_hash(base + v as usize, top)? };
                (d, match mode {
                    3 if h != Value::NIL => self.plain_hash(h, top)?,
                    4 => self.super_hash(h),
                    _ => h,
                })
            }
            // The lone `*x` argument of a send: an Array is only read (CRuby's `splatarray false`).
            Op::SplatArray(d, v, 1) if self.array(reg!(v)).is_some() => (d, reg!(v)),
            Op::SplatArray(d, v, _) => {
                let x = reg!(v);
                let elems = match self.array(x) {
                    Some(a) => a.to_vec(),
                    None if x == Value::NIL => Vec::new(),
                    None => match self.heap.range(x) {
                        Some((b, ..)) if b.is_fixnum() || b == Value::NIL => self.range_to_a(x)?,
                        _ => self.splat_to_a(x, top)?,
                    },
                };
                (d, self.new_array(elems))
            }
            Op::ConcatArray(d, a, b) => {
                let mut elems = self.array(reg!(a)).unwrap().to_vec();
                elems.extend_from_slice(self.array(reg!(b)).unwrap());
                (d, self.new_array(elems))
            }
            Op::ToArray(d, v) => {
                let x = reg!(v);
                if self.array(x).is_some() { (d, x) } else { (d, self.to_ary(base + v as usize, top)?) }
            }
            Op::ArrayElement(d, v, i) => (d, self.array(reg!(v)).unwrap().get(i as usize).copied().unwrap_or(Value::NIL)),
            Op::ArrayRest(d, v, p) | Op::ArrayPost(d, v, p) => {
                let a = self.array(reg!(v)).unwrap();
                let (before, after) = ((p >> 16) as usize, (p & 0xffff) as usize);
                let split = a.len().saturating_sub(after).max(before).min(a.len());
                let elems = if matches!(op, Op::ArrayRest(..)) { a.get(before..split).unwrap_or(&[]) } else { &a[split..] }.to_vec();
                (d, self.new_array(elems))
            }
            Op::NewRange(d, b, e) | Op::NewRangeExclusive(d, b, e) => {
                let (rb, re) = (b, e);
                let (b, e) = (reg!(rb), reg!(re));
                // The shapes known to work; else range_init's `b <=> e` (a Rational end, ...)
                if !self.range_ends_ok(b, e) && b != Value::NIL && e != Value::NIL {
                    crate::array::check_range_ends(self, b, e, top)?;
                }
                // read again: the `<=>` call may have moved them
                let (b, e) = (reg!(rb), reg!(re));
                (d, self.new_range(ClassId::RANGE, b, e, matches!(op, Op::NewRangeExclusive(..))))
            }
            // `run` did the cache hits but the set that adds a slot.
            // A hit whose slot is not in line, else a miss.
            Op::GetInstanceVariable(d, shape, index) | Op::GetInstanceVariableBranch(d, shape, index) => {
                let s = reg!(0);
                if s.is_object() && self.heap.shape(s) == shape { (d, Self::ivar_hit(&self.heap, s, index)) } else { (d, self.get_ivar_miss(code, pc, s)) }
            }
            Op::SetInstanceVariable(v, shape, index) => {
                let (name, ic) = code.ivar_name(pc - 1);
                let (s, x, c) = (reg!(0), reg!(v), self.ivcs[ic as usize]);
                if s.is_object() && self.heap.shape(s) == shape {
                    Self::ivar_store(&mut self.heap, s, index, x);
                    return Ok(false);
                }
                // A set that adds the slot (one of an existing slot whose op missed fills the op).
                if s.is_object() && c.shape != c.next && self.heap.shape(s) == c.shape {
                    if self.heap.push_slot_to(s, c.index as usize, x, c.next) {
                        self.slots_went_out(s, c.index as usize + 1);
                    }
                } else {
                    self.set_ivar_miss(code, pc, s, name, x, ic)?;
                }
                return Ok(false);
            }
            Op::GetClassVariable(d, name) => (d, self.get_cvar(self.cur().cref, name)?),
            Op::SetClassVariable(name, v) => {
                if self.refine.is_some() {
                    self.warn_not_at_refinement(reg!(0), top)?;
                }
                self.set_cvar(self.cur().cref, name, reg!(v))?;
                return Ok(false);
            }
            Op::Raise(v) => return Err(self.error_from(reg!(v))),
            Op::Unreachable => unreachable!("{}: reached an unreachable op", code.name),
            Op::Enter(_) | Op::LoopHead(_) => return self.count_op(code, pc),
            Op::CheckInts(_) => return self.check_ints().map(|()| false),
            Op::Shadow(var, r) => {
                self.shadow(var, r);
                return Ok(false);
            }
            Op::Lit(..) | Op::Move(..) | Op::Jump(_) | Op::Branch(..) | Op::BranchNil(..) | Op::Return(_) | Op::Send(..) | Op::GetLocal(..) | Op::SetLocal(..) | Op::OuterEnv(_) | Op::ArgumentMissing(..) => {
                unreachable!("{op:?} is done by run")
            }
        };
        reg!(d) = v;
        Ok(false)
    }

    /// `to_array` of the value in register `r`, not an Array: its `to_ary` if it has one that
    /// gives an Array, else `[v]` (CRuby's rb_check_array_type).
    #[cold]
    #[inline(never)]
    fn to_ary(&mut self, r: usize, top: usize) -> Result {
        match self.check_array_type(self.ec.regs[r], top)? {
            Some(a) => Ok(a),
            None => Ok(self.new_array(vec![self.ec.regs[r]])),
        }
    }

    /// `*x` of something that is not an Array or nil: its `to_a` if it has one (CRuby's
    /// rb_check_to_array), else `[x]`.  A GC point; `x` is rooted by the caller's register.
    #[cold]
    #[inline(never)]
    pub(crate) fn splat_to_a(&mut self, x: Value, top: usize) -> Result<Vec<Value>> {
        gc_point!(self, x);
        let c = self.class_name(self.real_class(self.class_of(x))).to_string();
        let r = self.push_root(x);
        let a = self.check_conversion(x, "to_a", top);
        let x = self.root(r);
        self.pop_root();
        let Some(a) = a? else { return Ok(vec![x]) };
        match a {
            _ if self.array(a).is_some() => Ok(self.array(a).unwrap().to_vec()),
            _ if a == Value::NIL => Ok(vec![x]),
            _ => {
                let g = crate::builtins::operand_name(self, a);
                err(ClassId::TYPE_ERROR, format!("can't convert {c} into Array ({c}#to_a gives {g})"))
            }
        }
    }

    /// A new Hash of the pairs of `h`: `{**h}`.
    #[cold]
    #[inline(never)]
    fn plain_hash(&mut self, h: Value, top: usize) -> Result {
        let from = self.push_root(h);
        let to = self.new_hash();
        self.push_root(to);
        let done = self.walking(from, |vm| vm.put_all(from, from + 1, true, top));
        let to = self.pop_root();
        self.pop_root();
        done.map(|()| to)
    }

    /// `HashCopy::Super` of a Hash or nil.
    #[cold]
    #[inline(never)]
    fn super_hash(&mut self, h: Value) -> Value {
        if h == Value::NIL { self.new_hash() } else { self.bare_copy(h) }
    }

    /// `**x` of the value in register `r`, neither a Hash nor nil: its `to_hash`.
    #[cold]
    #[inline(never)]
    fn splat_to_hash(&mut self, r: usize, top: usize) -> Result {
        let h = crate::builtins::check_funcall(self, |vm| vm.ec.regs[r], "to_hash", |_| [], top)?;
        let from = crate::builtins::operand_name(self, self.ec.regs[r]);
        match h {
            Some(h) if self.hash(h).is_some() => Ok(h),
            None => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {from} into Hash")),
            Some(h) => {
                let got = crate::builtins::operand_name(self, h);
                err(ClassId::TYPE_ERROR, format!("can't convert {from} into Hash ({from}#to_hash gives {got})"))
            }
        }
    }

    /// The one argument `v` (not an Array) given to a block that spreads an Array: the elements
    /// of its `to_ary`, else itself (CRuby's vm_callee_setup_block_arg_arg0_check).
    #[cold]
    #[inline(never)]
    fn block_arg0(&mut self, v: Value, top: usize) -> Result<Vec<Value>> {
        let r = self.push_root(v);
        let a = self.check_array_type(v, top);
        let v = self.root(r);
        self.pop_root();
        Ok(match a? {
            Some(a) => self.array(a).unwrap().to_vec(),
            None => vec![v],
        })
    }

    /// `x.to_ary` / `x.to_a` (rb_check_funcall: a `respond_to?` or `method_missing` of the
    /// program is asked), None if `x` has none.  A GC point.
    fn check_conversion(&mut self, x: Value, name: &str, top: usize) -> Result<Option<Value>> {
        let class = self.class_of(x);
        let m = self.send_lookup(class, intern(name));
        if self.send_default(class, intern("respond_to?")) && (m.is_some() || self.send_default(class, self.missing_sym)) {
            return m.map(|m| self.call(m, x, &[], NO_BLOCK, top)).transpose();
        }
        let r = self.push_root(x);
        let v = crate::builtins::check_funcall(self, |vm| vm.root(r), name, |_| [], top);
        self.pop_root();
        v
    }

    /// `x.to_ary` if it has one that gives an Array (`None` if not, or nil): CRuby's
    /// rb_check_array_type of something that is not an Array.  A GC point.
    pub(crate) fn check_array_type(&mut self, x: Value, top: usize) -> Result<Option<Value>> {
        gc_point!(self, x);
        let class = self.real_class(self.class_of(x));
        let Some(a) = self.check_conversion(x, "to_ary", top)? else { return Ok(None) };
        match a {
            _ if self.array(a).is_some() => Ok(Some(a)),
            _ if a == Value::NIL => Ok(None),
            _ => {
                // `x` may have moved: its class has not.
                let (g, c) = (crate::builtins::operand_name(self, a), self.class_name(class).to_string());
                err(ClassId::TYPE_ERROR, format!("can't convert {c} into Array ({c}#to_ary gives {g})"))
            }
        }
    }

    /// The method the send site `site` calls on `r`, through its inline cache.
    #[inline]
    fn site_method(&mut self, r: Value, site: u32, base: usize) -> Method {
        let class = self.class_of(r);
        let c = &self.caches[site as usize];
        if c.serial == self.serial && c.class == class { c.method } else { self.send_miss(class, site, base) }
    }

    /// An `opt_*` op whose fast path did not apply: its send, as `Op::Send`'s, the receiver and
    /// the argument (if any) in its registers.  No type cases here (user 2026-12-10): an op's
    /// own cases are in its own fallback (`opt_ltlt`, `opt_aset`, `opt_not`,
    /// `opt_block_given`), which ends here or in `call_site`.  Given the op whole: `slow_op`
    /// keeps its registers for `Op::Send`.
    #[inline(never)]
    fn opt_send(&mut self, op: Op, base: usize, top: usize) -> Result<bool> {
        let (d, recv, arg, site) = match op {
            Op::OptPlus(d, a, b, s) | Op::OptMinus(d, a, b, s) | Op::OptMult(d, a, b, s) | Op::OptDiv(d, a, b, s) | Op::OptMod(d, a, b, s) => (d, a, Some(b), s.get()),
            Op::OptLt(d, a, b, s) | Op::OptLe(d, a, b, s) | Op::OptGt(d, a, b, s) | Op::OptGe(d, a, b, s) | Op::OptEq(d, a, b, s) | Op::OptNeq(d, a, b, s) => (d, a, Some(b), s.get()),
            Op::OptAref(d, a, b, s) | Op::OptLtlt(d, a, b, s) | Op::OptAnd(d, a, b, s) | Op::OptOr(d, a, b, s) | Op::OptGtgt(d, a, b, s) | Op::OptEqq(d, a, b, s) => (d, a, Some(b), s.get()),
            Op::OptPlusImm(d, a, i, s) | Op::OptMinusImm(d, a, i, s) | Op::OptLtImm(d, a, i, s) | Op::OptLeImm(d, a, i, s) | Op::OptGtImm(d, a, i, s) | Op::OptGeImm(d, a, i, s) | Op::OptEqImm(d, a, i, s) | Op::OptNeqImm(d, a, i, s) | Op::OptAndImm(d, a, i, s) | Op::OptOrImm(d, a, i, s) | Op::OptModImm(d, a, i, s) => {
                // The argument goes to the scratch register: the send reads its arguments there.
                let scratch = self.code(self.cur().func).nregs - 1;
                self.ec.regs[base + scratch as usize] = Value::from_i32(i);
                (d, a, Some(scratch), s.get())
            }
            _ => unreachable!("not a binary opt_* op"),
        };
        let r = self.ec.regs[base + recv as usize];
        if self.jit.opts.on {
            self.jit_profile(op, site, r, self.ec.regs[base + arg.unwrap_or(0) as usize]);
        }
        let m = self.site_method(r, site, base);
        if let (Op::OptAref(..), Method::Builtin(f, ..)) = (op, m)
            && std::ptr::fn_addr_eq(f, crate::hash::hash_aref as Builtin)
            && let Some(v) = self.hash_quick(r, self.ec.regs[base + arg.unwrap_or(0) as usize])
        {
            self.ec.regs[base + d as usize] = v;
            return Ok(false);
        }
        let args = [bassan::Value(arg.unwrap_or(0))];
        self.call_site(m, r, &args[..arg.is_some() as usize], SiteBlock::None, NO_BLOCK, base, top, base + d as usize, Splat::No, KwCode::NONE)
    }

    /// The send of `code.ops[pc - 1]`, an opt op whose own cases did not apply (`opt_aref`'s
    /// Integer and Array cases are in `run`).
    #[inline(never)]
    fn opt_plain(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        self.set_pc(pc);
        self.opt_send(code.ops[pc - 1].get(), base, top)
    }

    /// `opt_aset` on an Array with a Fixnum index inside it; the others are its send (into the
    /// scratch register: `recv[i] = v` is `v`).
    #[inline(never)]
    fn opt_aset(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::OptAset(a, i, v, s) = code.ops[pc - 1].get() else { unreachable!("not opt_aset") };
        let (r, x, y) = (self.ec.regs[base + a as usize], self.ec.regs[base + i as usize], self.ec.regs[base + v as usize]);
        if x.is_fixnum() && r.is_object() && self.redefined[BOP_ASET] & ARRAY_FLAG == 0 {
            if self.heap.class(r) == ClassId::ARRAY && !crate::shape::is_frozen(self.heap.shape(r)) {
                let elems = self.heap.elems_mut(r);
                let x = x.as_fixnum();
                let x = if x < 0 { x.wrapping_add(elems.len() as i64) } else { x };
                // Past the end (filling with nil) and the errors are the builtin's.
                if let Some(e) = elems.get_mut(x as usize) {
                    *e = y;
                    return Ok(false);
                }
            }
        }
        self.set_pc(pc);
        let m = self.site_method(r, s.get(), base);
        let scratch = base + code.nregs as usize - 1;
        self.call_site(m, r, &[bassan::Value(i), bassan::Value(v)], SiteBlock::None, NO_BLOCK, base, top, scratch, Splat::No, KwCode::NONE)
    }

    /// `r === x` (`opt_eqq`) where the builtin answers and no Ruby code runs; None: the send at
    /// `site`.  The numbers of a `when`, Symbols, nil, true and false, a String; a Range of Integers,
    /// a class or a module, which have no bit in `redefined`: their method is the cache's.
    #[inline(always)]
    fn eqq(&self, r: Value, x: Value, site: u32) -> Option<bool> {
        let redefined = self.redefined[BinaryOp::Eqq as usize];
        let own = |class: ClassId, owner: ClassId| {
            let e = &self.caches[site as usize];
            e.serial == self.serial && e.class == class && matches!(e.method, Method::Builtin(_, _, o, m) if o == owner && m == BinaryOp::Eqq.sym())
        };
        if r.is_object() {
            let class = self.heap.class(r);
            if class == ClassId::RANGE && x.is_fixnum() && self.redefined[BOP_CMP] & INTEGER_FLAG == 0 && own(class, class) {
                // `Range#cover?` of Integers (`array::compare_or_none`)
                let (b, e, excl) = self.heap.range(r)?;
                let int = |v: Value| v == Value::NIL || v.is_fixnum();
                return (int(b) && int(e)).then(|| (b == Value::NIL || b.fix_cmp(x).is_le()) && (e == Value::NIL || if excl { x.fix_cmp(e).is_lt() } else { x.fix_cmp(e).is_le() }));
            }
            if class != ClassId::STRING || redefined & STRING_FLAG != 0 {
                return None;
            }
            // (an object that is no String may have `to_str`: the builtin's to say)
            return if x.is_object() { Some(crate::enc::equal(self.heap.str(x)?, self.heap.str(r)?)) } else { Some(false) };
        }
        match r.kind() {
            // Kernel#=== asks `==` of another Integer, `x == r` of what is no number.
            _ if r.is_fixnum() => (redefined & INTEGER_FLAG == 0 && (x.is_fixnum() || !x.is_object() && !x.is_flonum() && self.is_plain_eq(x))).then_some(r == x),
            _ if r.is_flonum() => (redefined & FLOAT_FLAG == 0 && x.is_flonum()).then(|| r.as_flonum() == x.as_flonum()),
            Kind::Class(c) => {
                own(self.class_of(r), ClassId::MODULE).then(|| self.subclass_of(self.class_of(x), c))
            }
            _ => self.is_plain_eq(r).then_some(r == x),
        }
    }

    /// `<=>` is the builtin's for the class of the flag (`INT_CMP`, `STR_CMP`).
    #[inline(always)]
    pub(crate) fn cmp_builtin(&self, flag: u16) -> bool { self.redefined[BOP_CMP] & flag == 0 }

    /// `v` is nil, true, false or a Symbol whose `===` and `==` are the builtins (the same object).
    #[inline(always)]
    pub(crate) fn is_plain_eq(&self, v: Value) -> bool {
        let flag = match v.kind() {
            Kind::Nil => NIL_FLAG,
            Kind::True => TRUE_FLAG,
            Kind::False => FALSE_FLAG,
            Kind::Symbol(_) => SYMBOL_FLAG,
            _ => return false,
        };
        self.redefined[BinaryOp::Eqq as usize] & flag == 0
    }

    /// `opt_not`: `!` without a call while it is the builtin's.
    #[inline(never)]
    fn opt_not(&mut self, d: u32, a: u32, site: u32, base: usize, top: usize) -> Result<bool> {
        let r = self.ec.regs[base + a as usize];
        let flag = bop_flag(self.class_of(r));
        if flag != 0 && self.redefined[BOP_NOT] & flag == 0 {
            self.ec.regs[base + d as usize] = Value::bool(!r.truthy());
            return Ok(false);
        }
        let m = self.site_method(r, site, base);
        if matches!(m, Method::Builtin(_, _, ClassId::OBJECT, NOT)) {
            self.ec.regs[base + d as usize] = Value::bool(!r.truthy());
            return Ok(false);
        }
        self.call_site(m, r, &[], SiteBlock::None, NO_BLOCK, base, top, base + d as usize, Splat::No, KwCode::NONE)
    }

    /// `opt_size` / `opt_length`: the length of an Array, a String or a Hash (exactly of the
    /// class) whose builtin is not redefined; the others the send.
    #[inline(never)]
    fn opt_size(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let (d, a, site, bop) = match code.ops[pc - 1].get() {
            Op::OptSize(d, a, site) if site & crate::code::OPT_LENGTH != 0 => (d, a, site & !crate::code::OPT_LENGTH, BOP_LENGTH),
            Op::OptSize(d, a, site) => (d, a, site, BOP_SIZE),
            op => unreachable!("not opt_size: {op:?}"),
        };
        let r = self.ec.regs[base + a as usize];
        if r.is_object() {
            let redefined = self.redefined[bop];
            if let Some(n) = self.size_of_kind(r, redefined) {
                self.ec.regs[base + d as usize] = Value::fixnum(n as i64).expect("a length");
                return Ok(false);
            }
        }
        self.opt_size_send(d, r, site, base, top, pc)
    }

    /// The send of `opt_size` / `opt_length`.  Not in `opt_size`: its registers cost the fast
    /// case a longer prologue.
    #[inline(never)]
    fn opt_size_send(&mut self, d: u32, r: Value, site: u32, base: usize, top: usize, pc: usize) -> Result<bool> {
        self.set_pc(pc);
        let m = self.site_method(r, site, base);
        if let Method::Builtin(f, arity, owner, mid) = m {
            self.reserve(top + 1)?;
            self.ec.regs[top] = r;
            let a = Args { at: top, argc: 0, blk: NO_BLOCK, kw: false, own: false };
            #[cfg(any(debug_assertions, feature = "gc_check"))]
            self.gc_point_regs(a.at, a.top());
            self.ec.regs[base + d as usize] = self.invoke_builtin(f, arity, owner, mid, a)?;
            return Ok(false);
        }
        self.call_site(m, r, &[], SiteBlock::None, NO_BLOCK, base, top, base + d as usize, Splat::No, KwCode::NONE)
    }

    /// `x.to_s` for a Fixnum, flonum, Symbol, nil, true or false whose class's builtin `to_s`
    /// is not redefined (CRuby's vm_objtostring), without its call.
    #[inline(always)]
    fn to_s_fast(&mut self, x: Value) -> Option<Value> {
        let redefined = self.redefined[BOP_TO_S];
        if x.is_fixnum() {
            return (redefined & INTEGER_FLAG == 0).then(|| self.new_decimal(x.as_fixnum()));
        }
        let (flag, b) = match x.kind() {
            _ if x.is_flonum() => (FLOAT_FLAG, crate::float::to_s(x.as_flonum()).into_bytes()),
            Kind::Symbol(s) => return (redefined & bop_flag(ClassId::SYMBOL) == 0).then(|| self.symbol_string(s)),
            _ if x == Value::NIL => (bop_flag(ClassId::NIL_CLASS), Vec::new()),
            _ if x == Value::TRUE => (bop_flag(ClassId::TRUE_CLASS), b"true".to_vec()),
            _ if x == Value::FALSE => (bop_flag(ClassId::FALSE_CLASS), b"false".to_vec()),
            _ => return None,
        };
        (redefined & flag == 0).then(|| self.new_ascii(b))
    }

    /// A String with the decimal digits of `n`.
    pub(crate) fn new_decimal(&mut self, n: i64) -> Value {
        // From the end: 19 digits and the sign at most.
        let (mut buf, mut i, mut m) = ([0u8; 20], 20, n.unsigned_abs());
        while m >= 10 {
            i -= 1;
            buf[i] = b'0' + (m % 10) as u8;
            m /= 10;
        }
        i -= 1;
        buf[i] = b'0' + m as u8;
        if n < 0 {
            i -= 1;
            buf[i] = b'-';
        }
        self.new_string_tagged(ClassId::STRING, &buf[i..], Tag::ASCII)
    }

    /// `opt_block_given`: the frame's block, without a call while it is the builtin's.
    #[inline(never)]
    fn opt_block_given(&mut self, d: u32, a: u32, site: u32, base: usize, top: usize) -> Result<bool> {
        let r = self.ec.regs[base + a as usize];
        let m = self.site_method(r, site, base);
        if matches!(m, Method::Builtin(_, _, ClassId::KERNEL, BLOCK_GIVEN)) {
            self.ec.regs[base + d as usize] = Value::bool(self.cur().blk != NO_BLOCK);
            return Ok(false);
        }
        self.call_site(m, r, &[], SiteBlock::None, NO_BLOCK, base, top, base + d as usize, Splat::No, KwCode::NONE)
    }

    /// For the backtrace of what an op calls, and the call's return.
    fn set_pc(&mut self, pc: usize) {
        if let Some(f) = self.ec.frames.last_mut() {
            f.pc = pc as u32;
        }
    }

    // --- objects that builtins and the interpreter share

    // The typed constructors (docs/heap2.md 6.2).  Each is an allocation: it collects first if
    // a collection is due, with the values it was handed as roots (6.5.3 (2)), and makes the
    // object after it.

    /// An object with instance variables only.
    #[inline]
    pub(crate) fn new_object(&mut self, class: ClassId) -> Value {
        let cap = self.classes[class.0 as usize].slots_hint as usize;
        if self.heap.due(Heap::object_bytes(cap)) {
            self.collect(class, &mut ());
        }
        self.heap.new_object(class, crate::shape::ROOT, cap)
    }

    #[inline]
    pub(crate) fn new_string(&mut self, bytes: Vec<u8>) -> Value { self.new_string_from(ClassId::STRING, &bytes) }

    /// A String of `class` with a copy of `bytes` (which are not the heap's).
    #[inline]
    pub(crate) fn new_string_from(&mut self, class: ClassId, bytes: &[u8]) -> Value {
        if self.heap.due(Heap::string_bytes(bytes.len())) {
            self.collect(class, &mut ());
        }
        self.heap.new_string(class, bytes)
    }

    /// `a + b` of two Strings, whose tag is `tag`.
    #[inline]
    pub(crate) fn new_string_sum(&mut self, a: Value, b: Value, tag: Tag) -> Value {
        let len = |s: Value| self.heap.string(s).expect("a String").len();
        let n = len(a) + len(b);
        let mut v = [a, b];
        if self.heap.due(Heap::string_bytes(n)) {
            self.collect(ClassId::STRING, &mut v);
        }
        self.heap.new_string_filled(ClassId::STRING, n, tag, |f| {
            f.string(v[0]);
            f.string(v[1]);
        })
    }

    /// An empty String with room for `n` bytes.
    #[inline]
    pub(crate) fn new_string_with_capacity(&mut self, n: usize) -> Value {
        if self.heap.due(Heap::string_bytes(n)) {
            self.collect(ClassId::STRING, &mut ());
        }
        self.heap.new_string_with_capacity(ClassId::STRING, n)
    }

    /// A String of `class` with the bytes `start..end` of the String `s`; `chars`: cut between characters.
    #[inline]
    pub(crate) fn new_string_part(&mut self, class: ClassId, s: Value, start: usize, end: usize, chars: bool) -> Value {
        let mut v = [s];
        if self.heap.due(Heap::string_bytes(end - start)) {
            self.collect(class, &mut v);
        }
        self.heap.new_string_part(class, v[0], start, end, chars)
    }

    #[inline]
    pub(crate) fn new_array(&mut self, elems: Vec<Value>) -> Value { self.new_array_of(ClassId::ARRAY, elems) }

    /// An Array of `class` (Array or a subclass).
    #[inline]
    pub(crate) fn new_array_of(&mut self, class: ClassId, mut elems: Vec<Value>) -> Value {
        if self.heap.due(Heap::array_bytes(elems.len())) {
            self.collect(class, &mut elems);
        }
        self.heap.new_array(class, &elems)
    }

    /// A Float that is not a flonum (`new_float` chooses).
    pub(crate) fn new_float_object(&mut self, d: f64) -> Value {
        if self.heap.due(Heap::FLOAT_BYTES) {
            self.collect(ClassId::FLOAT, &mut ());
        }
        self.heap.new_float(ClassId::FLOAT, d)
    }

    /// A Range (frozen from the start).
    pub(crate) fn new_range(&mut self, class: ClassId, b: Value, e: Value, excl: bool) -> Value {
        let mut ends = [b, e];
        if self.heap.due(Heap::RANGE_BYTES) {
            self.collect(class, &mut ends);
        }
        let r = self.heap.new_range(class, ends[0], ends[1], excl);
        if class != ClassId::RANGE {
            // (only Range itself makes frozen ones: range_initialize)
            self.heap.set_shape(r, self.heap.shape(r) & !crate::shape::FROZEN);
        }
        r
    }

    /// An environment of `n` variables (nil) inside `parent`.
    pub(crate) fn new_env(&mut self, mut parent: Value, n: usize) -> Value {
        if self.heap.due(Heap::env_bytes(n)) {
            self.collect(ClassId::ENV, &mut parent);
        }
        self.heap.new_env(ClassId::ENV, parent, n)
    }

    pub(crate) fn new_proc(&mut self, mut data: ProcData) -> Value {
        if self.heap.due(Heap::inline_bytes::<ProcData>()) {
            self.collect(ClassId::PROC, &mut data);
        }
        self.heap.new_proc(ClassId::PROC, &data)
    }

    pub(crate) fn new_method(&mut self, class: ClassId, mut data: MethodData) -> Value {
        if self.heap.due(Heap::inline_bytes::<MethodData>()) {
            self.collect(class, &mut data);
        }
        self.heap.new_method(class, &data)
    }

    pub(crate) fn new_binding(&mut self, class: ClassId, mut data: BindingData) -> Value {
        if self.heap.due(Heap::inline_bytes::<BindingData>()) {
            self.collect(class, &mut data);
        }
        self.heap.new_binding(class, &data)
    }

    /// A Fiber object for entry `i` of the table of fibers.
    pub(crate) fn new_fiber(&mut self, class: ClassId, i: u32) -> Value {
        if self.heap.due(Heap::FIBER_BYTES) {
            self.collect(class, &mut ());
        }
        self.heap.new_fiber(class, i)
    }

    /// A Hash (`RHash`), a Bignum (`BigInt`), a Regexp (`RegexpData`), a MatchData
    /// (`MatchDataData`) or an exception (`ExceptionData`) of `class`.
    #[inline]
    pub(crate) fn new_external<T: External + Pending>(&mut self, class: ClassId, payload: T) -> Value {
        let mut payload = Box::new(payload);
        if self.heap.due(Heap::EXTERNAL_BYTES) {
            self.collect(class, &mut *payload);
        }
        self.heap.new_external(class, payload)
    }

    /// An exception with the instance variables `ivars`: their values are roots of the
    /// allocation, and set after it (no GC point between).
    pub(crate) fn new_exception(&mut self, class: ClassId, data: ExceptionData, ivars: &[(Sym, Value)]) -> Value {
        let mut pending = (data, ivars.iter().map(|x| x.1).collect::<Vec<Value>>());
        if self.heap.due(Heap::EXTERNAL_BYTES) {
            self.collect(class, &mut pending);
        }
        let o = self.heap.new_external(class, Box::new(pending.0));
        for (&(name, _), &v) in ivars.iter().zip(&pending.1) {
            self.shapes.set(&mut self.heap, o, name, v);
        }
        o
    }

    /// The largest number of slots an instance of `class` was seen with (`Class::slots_hint`):
    /// of the class its objects are allocated with, not of an object's singleton class.
    pub(crate) fn note_slots(&mut self, class: ClassId, slots: usize) {
        let class = self.real_class(class);
        let hint = &mut self.classes[class.0 as usize].slots_hint;
        if (*hint as usize) < slots {
            *hint = slots as u32;
            if !self.jit.alloc_deps.is_empty() {
                self.jit_slots_grew(class);
            }
        }
    }

    /// `o`'s slots are out of line after a set: its class learns the count, and a collection
    /// soon puts them back (the inline caches of the other instances hold the in-line shape).
    #[cold]
    #[inline(never)]
    fn slots_went_out(&mut self, o: Value, slots: usize) {
        self.note_slots(self.heap.class(o), slots);
        self.heap.request_tidy();
    }

    // --- The readers and writers; the rest are `self.heap`'s (heap/object.rs).

    #[inline]
    pub(crate) fn string_bytes(&self, v: Value) -> Option<&[u8]> { self.heap.string(v) }

    #[inline]
    pub(crate) fn array(&self, v: Value) -> Option<&[Value]> { self.heap.array(v) }

    /// Changes the elements of Array `v`; growth of its capacity counts as allocation.
    #[inline]
    pub(crate) fn with_array<R>(&mut self, v: Value, f: impl FnOnce(&mut ArrayBuf) -> R) -> R { self.heap.with_array(v, f) }

    /// Changes the bytes of String `v`; growth of its capacity counts as allocation.
    #[inline]
    pub(crate) fn with_string<R>(&mut self, v: Value, f: impl FnOnce(&mut StrBuf) -> R) -> R { self.heap.with_string(v, f) }

    /// The environment `hops` parents out from `e`.
    #[inline]
    fn env_in(heap: &Heap, mut e: Value, hops: u32) -> Value {
        for _ in 0..hops {
            e = heap.env_outer(e);
        }
        e
    }

    #[inline]
    pub(crate) fn env_vars(&self, e: Value) -> &[Value] { self.heap.env_vars(e) }

    /// `opt_size`'s cases for the object `r`: the length of an Array, a String or a Hash whose
    /// method is not redefined (`redefined`: the flags of `size` or `length`).
    #[inline(always)]
    pub(crate) fn size_of_kind(&self, r: Value, redefined: u16) -> Option<usize> {
        let class = self.heap.class(r);
        if class == ClassId::ARRAY && redefined & ARRAY_FLAG == 0 {
            Some(self.heap.elems(r).len())
        } else if class == ClassId::STRING && redefined & STRING_FLAG == 0 {
            Some(self.str_size(r))
        } else if class == ClassId::HASH && redefined & HASH_FLAG == 0 {
            self.heap.external::<crate::hash::RHash>(r).map(|h| h.len())
        } else {
            None
        }
    }

    /// Range#to_a (and a splat of a Range): an endless one is a RangeError, as CRuby's.
    pub(crate) fn range_to_a(&self, r: Value) -> Result<Vec<Value>> {
        if let Some((b, Value::NIL, _)) = self.heap.range(r)
            && b != Value::NIL
        {
            return err(ClassId::RANGE_ERROR, "cannot convert endless range to an array");
        }
        self.range_to_vec(r)
    }

    /// The elements of a Range of Integers.
    pub(crate) fn range_to_vec(&self, r: Value) -> Result<Vec<Value>> {
        let Some((b, e, excl)) = self.heap.range(r) else { unreachable!() };
        let hi = self.range_hi(e, excl).filter(|_| b.is_fixnum() && e != Value::NIL);
        let Some(end) = hi else {
            let cls = self.class_name(self.real_class(self.class_of(b)));
            return err(ClassId::TYPE_ERROR, format!("can't iterate from {cls}"));
        };
        let Some(end) = end else { return err(ClassId::RANGE_ERROR, "cannot convert endless range to an array") };
        if end.saturating_sub(b.as_fixnum()) >= crate::array::MAX_ALLOC_ELEMS {
            return err(ClassId::ARGUMENT_ERROR, "array size too big");
        }
        Ok((b.as_fixnum()..=end).map(|i| Value::fixnum(i).unwrap()).collect())
    }

    /// Whether `b..e` is a Range (CRuby calls `b <=> e` and rejects nil; here a check of the classes).
    pub(crate) fn range_ends_ok(&self, b: Value, e: Value) -> bool {
        // (a String while `String#<=>` is the builtin)
        let ok = |v: Value| self.is_integer(v) || v == Value::NIL || self.string_bytes(v).is_some() && self.cmp_builtin(STR_CMP);
        let sym = |v: Value| matches!(v.kind(), Kind::Symbol(_));
        (ok(b) && ok(e) && (b == Value::NIL || e == Value::NIL || self.is_integer(b) == self.is_integer(e) && self.string_bytes(b).is_some() == self.string_bytes(e).is_some()))
            || (sym(b) && (sym(e) || e == Value::NIL) || b == Value::NIL && sym(e))
            || self.float_range_ok(b, e)
    }


    /// `#<Foo>`: what Kernel#to_s gives.
    pub(crate) fn any_to_s(&self, v: Value) -> String {
        let c = self.real_class(self.class_of(v));
        match self.class_name(c) {
            "" => format!("#<{}>", self.class_display(c)),
            n => format!("#<{n}>"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every call (a builtin's too) pushes one: a larger frame costs stores.
    #[test]
    fn frame_is_48_bytes() {
        assert_eq!(std::mem::size_of::<Frame>(), 48);
    }
}

/// The names fileconst.rb defines (and `Constants` itself).
/// Constants of IO that io.rb makes (the first reference loads it).
const IO_RB_CONSTS: &[&str] = &["TimeoutError", "WaitReadable", "WaitWritable", "EAGAINWaitReadable", "EAGAINWaitWritable", "EWOULDBLOCKWaitReadable", "EWOULDBLOCKWaitWritable", "EINPROGRESSWaitReadable", "EINPROGRESSWaitWritable"];
/// Those of process.rb, which is loaded with io.rb.
const PROCESS_CONSTS: &[&str] = &["Status", "WNOHANG", "WUNTRACED"];
const FILE_CONSTS: &[&str] = &["READABLE", "WRITABLE", "PRIORITY", "Constants", "RDONLY", "WRONLY", "RDWR", "APPEND", "CREAT", "EXCL", "NONBLOCK", "TRUNC", "NOCTTY", "BINARY", "SHARE_DELETE", "SYNC", "DSYNC", "NOFOLLOW", "DIRECTORY", "TMPFILE", "NOATIME", "LOCK_SH", "LOCK_EX", "LOCK_NB", "LOCK_UN", "NULL", "FNM_SYSCASE", "FNM_NOESCAPE", "FNM_PATHNAME", "FNM_DOTMATCH", "FNM_CASEFOLD", "FNM_EXTGLOB", "FNM_SHORTNAME", "SEEK_SET", "SEEK_CUR", "SEEK_END", "SEEK_DATA", "SEEK_HOLE"];
