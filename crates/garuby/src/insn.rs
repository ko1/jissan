//! garuby's BASSAN instructions.  In every function v0 is `self` and v1.. are the arguments.

use crate::enc::Enc;
use crate::value::Value as V;
use bassan::{ArgList, Inst, Value};
use std::collections::HashMap;
use std::fmt;
use std::sync::{LazyLock, Mutex};

/// An interned name.  The table is process-wide.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Sym(pub u32);

/// A fast non-cryptographic hasher (rustc's FxHash) for tables keyed by names and ids: SipHash
/// was a visible part of the startup instruction count.
#[derive(Default, Clone, Copy)]
pub struct FxHasher(u64);

impl FxHasher {
    #[inline]
    fn add(&mut self, w: u64) { self.0 = (self.0.rotate_left(5) ^ w).wrapping_mul(0x517c_c1b7_2722_0a95); }
}

impl std::hash::Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for c in &mut chunks {
            self.add(u64::from_le_bytes(c.try_into().unwrap()));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut b = [0u8; 8];
            b[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(b));
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) { self.add(i as u64); }
    #[inline]
    fn write_u32(&mut self, i: u32) { self.add(i as u64); }
    #[inline]
    fn write_u64(&mut self, i: u64) { self.add(i); }
    #[inline]
    fn write_usize(&mut self, i: usize) { self.add(i as u64); }
    #[inline]
    fn finish(&self) -> u64 { self.0 }
}

pub type FxMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<FxHasher>>;

/// `FxHasher` for the names: its low bits, which choose the bucket, know only the first bytes of
/// each word, and names often differ in the others (`a1b`, `a2b`, ..).
#[derive(Default, Clone, Copy)]
pub struct NameHasher(FxHasher);

impl std::hash::Hasher for NameHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) { self.0.write(bytes) }
    #[inline]
    fn write_u8(&mut self, i: u8) { self.0.write_u8(i) }
    #[inline]
    fn finish(&self) -> u64 { self.0.0.rotate_left(26) }
}

#[derive(Default)]
struct Interner {
    ids: HashMap<String, u32, std::hash::BuildHasherDefault<NameHasher>>,
    names: Vec<String>,
    /// The names that are no UTF-8 text: the bytes and the encoding (`names` has a text to show).
    raw: HashMap<(Vec<u8>, Enc), u32>,
    raw_names: FxMap<u32, (Vec<u8>, Enc)>,
}

static SYMS: LazyLock<Mutex<Interner>> = LazyLock::new(|| {
    let mut t = Interner::default();
    for (i, name) in BinaryOp::ALL.iter().map(|op| op.method()).chain(["!", "[]=", "size", "length", "to_s", "<=>", "block_given?", "initialize", "@__alloc_like", "new", "initialize_dup", "initialize_copy"]).chain(HOOKS).enumerate() {
        t.ids.insert(name.to_string(), i as u32);
        t.names.push(name.to_string());
    }
    Mutex::new(t)
});

pub fn intern(name: &str) -> Sym {
    let mut t = SYMS.lock().unwrap();
    if let Some(&i) = t.ids.get(name) {
        return Sym(i);
    }
    let i = t.names.len() as u32;
    t.ids.insert(name.to_string(), i);
    t.names.push(name.to_string());
    Sym(i)
}

/// The Symbol of that name, if there is one.
pub fn find_sym(name: &str) -> Option<Sym> { SYMS.lock().unwrap().ids.get(name).map(|&i| Sym(i)) }

/// What `Insn::SplatHash` gives of a Hash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum HashCopy {
    /// It.
    No,
    /// A new Hash of its pairs (`{**v}`): what is evaluated after it may change `v`.
    Pairs,
    /// As `Pairs`, but `compare_by_identity` stays, and nil is an empty one: `super` without arguments adds the named
    /// keywords to it.
    Super,
}

impl HashCopy {
    pub fn mark(self) -> &'static str { match self { HashCopy::No => "", HashCopy::Pairs => " (copied)", HashCopy::Super => " (for super)" } }
}

/// Which of the arguments of a send is an Array of arguments.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Splat {
    No,
    /// The first is an Array of all the arguments; a second one (`f(x, *a)` before `Tail`, `yield`) is the Array at the
    /// end of it, whose last element may be keywords (docs/ruby2_keywords.md).
    Whole,
    /// The values of the first ones, then an Array of the others (or nil), then with `Keywords::Hash` the Hash (or nil)
    /// of the keywords (docs/keywords.md 6).  The Hash may be one that the program has.
    Tail,
    /// `Tail`, the Hash made for this call.
    TailOwn,
}

impl Splat {
    #[inline]
    pub fn any(self) -> bool { self != Splat::No }
    #[inline]
    pub fn tail(self) -> bool { matches!(self, Splat::Tail | Splat::TailOwn) }
    fn mark(self) -> &'static str { match self { Splat::No => "", Splat::Whole => "*", Splat::Tail => "..*", Splat::TailOwn => "..*own " } }
}

/// The keyword arguments of a call (`Insn::Send`, `Insn::Super`; docs/keywords.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keywords {
    None,
    /// The last argument is the Hash of them (`f(**h)`, `f("a" => 1)`).
    Hash,
    /// The last arguments are their values, in the order of the names: the list of that number
    /// (`Vm::kw_lists`; `f(a, k: 1)`).
    Names(u32),
}

impl Keywords {
    #[inline]
    pub fn any(self) -> bool { self != Keywords::None }
}

impl fmt::Display for Keywords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Keywords::None => Ok(()),
            Keywords::Hash => f.write_str(" keywords"),
            Keywords::Names(n) => write!(f, " names{n}"),
        }
    }
}

/// Ends the name in the record of a C extension's method that hides a builtin of garuby (`Sym::hiding`).
const HIDING: char = '\u{200b}';

impl Sym {
    /// The name for the record (`Method::Builtin`) of a C extension's method that hides a builtin
    /// of this name: whoever asks "is it still garuby's own" compares the name there.
    pub(crate) fn hiding(self) -> Sym { intern(&format!("{}{HIDING}", self.name())) }
    /// The name a method is called by: without what `hiding` added.
    pub(crate) fn plain(self) -> Sym {
        let n = self.name();
        n.strip_suffix(HIDING).map_or(self, intern)
    }
}

/// The name `bytes` of the encoding `e`, for those `intern` cannot take: not ASCII, and not UTF-8.
pub fn intern_raw(bytes: &[u8], e: Enc) -> Sym {
    let mut t = SYMS.lock().unwrap();
    let key = (bytes.to_vec(), e);
    if let Some(&i) = t.raw.get(&key) {
        return Sym(i);
    }
    let i = t.names.len() as u32;
    let shown: String = bytes.iter().map(|b| if b.is_ascii_graphic() { (*b as char).to_string() } else { format!("\\x{b:02X}") }).collect();
    t.names.push(format!("\"{shown}\""));
    t.raw_names.insert(i, key.clone());
    t.raw.insert(key, i);
    Sym(i)
}

impl Sym {
    /// The bytes and the encoding of a name that `intern_raw` made.
    pub fn raw(self) -> Option<(Vec<u8>, Enc)> {
        let t = SYMS.lock().unwrap();
        if t.raw_names.is_empty() { None } else { t.raw_names.get(&self.0).cloned() }
    }

    pub fn name(self) -> String { SYMS.lock().unwrap().names[self.0 as usize].clone() }
}

/// A `Sym` whose `Option` is 4 bytes (`ProcData`, `BlockRef`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SymKey(std::num::NonZeroU32);

impl SymKey {
    pub fn new(s: Sym) -> Self { SymKey(std::num::NonZeroU32::new(s.0 + 1).expect("a Symbol's number")) }
    pub fn get(self) -> Sym { Sym(self.0.get() - 1) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FuncId(pub u32);

/// The block of a call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockArg {
    None,
    /// A block literal: its function, and the environment it sees (the chain at the call; nil
    /// if no scope around has one).
    Literal(FuncId, Value),
    /// `f(&x)`: a Proc, a Symbol (`&:to_s`) or nil.
    Pass(Value),
    /// `f(...)` in a `def m(...)`: the method's block, as `Pass`.  Its own variant because CRuby
    /// has no block argument there, so its `new` is an `opt_new` (`Vm::is_opt_new`).
    Forward(Value),
}

/// `!`, interned after the operators of `BinaryOp::ALL`.
pub const NOT: Sym = Sym(BinaryOp::ALL.len() as u32);
/// `[]=`, interned after `!`.
pub const ASET: Sym = Sym(BinaryOp::ALL.len() as u32 + 1);
/// `size`, `length` and `to_s` (`opt_size`, `opt_length`, `to_s`), interned after `[]=`.
pub const SIZE: Sym = Sym(BinaryOp::ALL.len() as u32 + 2);
pub const LENGTH: Sym = Sym(BinaryOp::ALL.len() as u32 + 3);
pub const TO_S: Sym = Sym(BinaryOp::ALL.len() as u32 + 4);
/// `<=>` (not an instruction: `Range#cover?` and the sorts ask whether Integer's and String's is the builtin), interned after `to_s`.
pub const CMP: Sym = Sym(BinaryOp::ALL.len() as u32 + 5);
/// `block_given?`, interned after `<=>`.
pub const BLOCK_GIVEN: Sym = Sym(BinaryOp::ALL.len() as u32 + 6);
/// `initialize` (`Class#new`), interned after `block_given?`.
pub const INITIALIZE: Sym = Sym(BinaryOp::ALL.len() as u32 + 7);
/// `@__alloc_like` (`builtins::dup_class`), interned after `initialize`.
pub const ALLOC_LIKE: Sym = Sym(BinaryOp::ALL.len() as u32 + 8);
/// `new`, interned after `@__alloc_like`.
pub const NEW: Sym = Sym(BinaryOp::ALL.len() as u32 + 9);
/// `initialize_dup` and `initialize_copy` (`Kernel#dup`), interned after `new`.
pub const INITIALIZE_DUP: Sym = Sym(BinaryOp::ALL.len() as u32 + 10);
pub const INITIALIZE_COPY: Sym = Sym(BinaryOp::ALL.len() as u32 + 11);

/// The hooks and the methods `include`, `extend` and `prepend` go through, whose definition by a
/// program is noted (`Vm::hooked`): their Symbols follow each other.
pub const HOOKS: [&str; 10] = ["method_added", "singleton_method_added", "method_removed", "singleton_method_removed", "method_undefined", "singleton_method_undefined", "const_added", "append_features", "prepend_features", "extend_object"];
const HOOK_0: u32 = BinaryOp::ALL.len() as u32 + 12;
/// The place of `s` among the `HOOKS`.
#[inline]
pub fn hook_index(s: Sym) -> Option<u32> {
    let i = s.0.wrapping_sub(HOOK_0);
    (i < HOOKS.len() as u32).then_some(i)
}
pub const METHOD_ADDED: Sym = Sym(HOOK_0);
pub const METHOD_REMOVED: Sym = Sym(HOOK_0 + 2);
pub const METHOD_UNDEFINED: Sym = Sym(HOOK_0 + 4);
pub const CONST_ADDED: Sym = Sym(HOOK_0 + 6);
pub const APPEND_FEATURES: Sym = Sym(HOOK_0 + 7);
pub const PREPEND_FEATURES: Sym = Sym(HOOK_0 + 8);
pub const EXTEND_OBJECT: Sym = Sym(HOOK_0 + 9);

/// The binary operators with an instruction of their own.  The names are YARV's (`opt_plus`, ...):
/// the name of the symbol, since what it does depends on the receiver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BinaryOp {
    Plus,
    Minus,
    Mult,
    Div,
    Mod,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Neq,
    /// `recv[arg]`
    Aref,
    Ltlt,
    And,
    Or,
    /// `recv >> arg` (no YARV instruction; named as `opt_ltlt`)
    Gtgt,
    /// `recv === arg`, a `when` too (no YARV instruction)
    Eqq,
}

impl BinaryOp {
    pub const ALL: [BinaryOp; 17] = [
        BinaryOp::Plus,
        BinaryOp::Minus,
        BinaryOp::Mult,
        BinaryOp::Div,
        BinaryOp::Mod,
        BinaryOp::Lt,
        BinaryOp::Le,
        BinaryOp::Gt,
        BinaryOp::Ge,
        BinaryOp::Eq,
        BinaryOp::Neq,
        BinaryOp::Aref,
        BinaryOp::Ltlt,
        BinaryOp::And,
        BinaryOp::Or,
        BinaryOp::Gtgt,
        BinaryOp::Eqq,
    ];

    /// The instruction's name.
    pub fn name(self) -> &'static str {
        match self {
            BinaryOp::Plus => "opt_plus",
            BinaryOp::Minus => "opt_minus",
            BinaryOp::Mult => "opt_mult",
            BinaryOp::Div => "opt_div",
            BinaryOp::Mod => "opt_mod",
            BinaryOp::Lt => "opt_lt",
            BinaryOp::Le => "opt_le",
            BinaryOp::Gt => "opt_gt",
            BinaryOp::Ge => "opt_ge",
            BinaryOp::Eq => "opt_eq",
            BinaryOp::Neq => "opt_neq",
            BinaryOp::Aref => "opt_aref",
            BinaryOp::Ltlt => "opt_ltlt",
            BinaryOp::And => "opt_and",
            BinaryOp::Or => "opt_or",
            BinaryOp::Gtgt => "opt_gtgt",
            BinaryOp::Eqq => "opt_eqq",
        }
    }
    /// The method it calls.
    pub fn method(self) -> &'static str {
        match self {
            BinaryOp::Plus => "+",
            BinaryOp::Minus => "-",
            BinaryOp::Mult => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "%",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::Eq => "==",
            BinaryOp::Neq => "!=",
            BinaryOp::Aref => "[]",
            BinaryOp::Ltlt => "<<",
            BinaryOp::And => "&",
            BinaryOp::Or => "|",
            BinaryOp::Gtgt => ">>",
            BinaryOp::Eqq => "===",
        }
    }
    /// The method's name: these are interned first, in the order of `ALL`.
    pub fn sym(self) -> Sym { Sym(self as u32) }
    pub fn from_sym(s: Sym) -> Option<BinaryOp> { Self::ALL.get(s.0 as usize).copied() }
}

/// What a `defined` instruction asks (YARV's `defined` types).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DefinedType {
    /// `@name` of `recv` (self) is set.
    Ivar,
    /// `$name` is set (or is one of the variables Ruby defines).
    Gvar,
    /// `name` in the lexical scope.
    Const,
    /// `recv::name`, not counting Object's constants unless `recv` is Object.
    ConstFrom,
    /// `recv.name`: the method exists.
    Method,
    /// `name` without a receiver: a method of `recv` (self).
    Func,
    /// `yield`: the method was given a block.
    Yield,
    /// `super` in the method running on `recv` (self) would find a method.
    Super,
    /// `@@name` is set in the class of the lexical scope or its ancestors.
    Cvar,
}

impl DefinedType {
    pub fn name(self) -> &'static str {
        match self {
            DefinedType::Ivar => "ivar",
            DefinedType::Gvar => "gvar",
            DefinedType::Const => "const",
            DefinedType::ConstFrom => "const_from",
            DefinedType::Method => "method",
            DefinedType::Func => "func",
            DefinedType::Super => "zsuper",
            DefinedType::Yield => "yield",
            DefinedType::Cvar => "cvar",
        }
    }
}

/// How `checkmatch` matches an element (YARV's VM_CHECKMATCH_TYPE_*).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckMatchType {
    /// `case` without a subject: the element is true.
    When,
    /// `element === target`.
    Case,
    /// `element === target`, and the element must be a class or module.
    Rescue,
    /// No element: what a handler was given (`target`) is a `break`, `return` or `throw` that
    /// passes, which no `rescue` clause sees.
    Jump,
}

impl CheckMatchType {
    pub fn name(self) -> &'static str {
        match self {
            CheckMatchType::When => "when",
            CheckMatchType::Case => "case",
            CheckMatchType::Rescue => "rescue",
            CheckMatchType::Jump => "jump",
        }
    }
}

/// The bit of `NewString`'s literal index for a frozen literal (`# frozen_string_literal: true`).
pub const FROZEN_STRING: u32 = 1 << 31;

#[derive(Clone, Debug)]
pub enum Insn {
    /// A literal: a value known at compile time.
    Lit(Value, V),
    /// `dst = recv <op> arg`: a `Send` of the operator (`cache` and `fcall` as its), which the
    /// instruction does itself when it can (two Fixnums, Integer's operator not redefined).
    Binary { op: BinaryOp, dst: Value, recv: Value, arg: Value, cache: u32, fcall: bool },
    /// `recv[idx] = val` (the expression's value is `val`): a `Send` of `[]=` as `Binary`'s, done
    /// itself for an Array (`[]=` not redefined) and an index in it.
    Aset { recv: Value, idx: Value, val: Value, cache: u32, fcall: bool },
    /// `dst = !recv`: as `Binary`, for `!` (done itself when the method is the builtin one).
    Not { dst: Value, recv: Value, cache: u32, fcall: bool },
    /// `dst = recv.mid(args...) { block }`; `cache` is the index of its inline cache.  `vcall`:
    /// the source is a bare name, which could have been a local variable (a missing method is a
    /// NameError).  `fcall`: without a receiver or with `self`, the call may call a private
    /// method.  `block` is the function of a block literal.
    /// `splat`: which of the arguments is an Array of arguments (`Splat`).
    /// `kw`: the keyword arguments among the arguments (`Keywords`).
    /// `refined`: the method is looked up with the refinements of the lexical scope, and the
    /// inline cache is never filled (docs/refinements.md).
    Send { dst: Value, recv: Value, mid: Sym, args: ArgList, cache: u32, vcall: bool, fcall: bool, block: BlockArg, splat: Splat, kw: Keywords, refined: bool },
    /// A new Array of the values in the list.
    NewArray(Value, ArgList),
    /// `*v` in a list: a new Array of the elements of `v` (an Array), `[]` for nil, else `[v]`.
    /// `true`: only the send of it reads it, and nothing between them can change `v`: an Array itself, not copied.
    SplatArray(Value, Value, bool),
    /// `**v` alone, handed on as the keywords of a send (`Splat::Tail`): a Hash or nil itself, else its `to_hash`.
    SplatHash(Value, Value, HashCopy),
    /// A new Array of the elements of two Arrays.
    ConcatArray(Value, Value, Value),
    /// The right side of a multiple assignment: `v` if it is an Array, else its `to_ary` (an Array),
    /// or `[v]` if it has none (or it gives nil).
    ToArray(Value, Value),
    /// `arr[i]` (nil past the end) of an Array, for a multiple assignment.
    ArrayElement(Value, Value, u32),
    /// `*rest` of a multiple assignment: `arr[i .. max(i, arr.size - n)]` (`[]` past the end) of
    /// an Array whose first `i` elements go to the targets before it and the last `n` after it.
    ArrayRest(Value, Value, u32, u32),
    /// `arr[max(i, arr.size - n) ..]` of an Array: the elements for the `n` targets after `*rest`
    /// (as `ArrayRest`), fewer if it is short.
    ArrayPost(Value, Value, u32, u32),
    /// A new Hash of the keys and values in the list (`[k0, v0, k1, v1, ...]`).
    NewHash(Value, ArgList),
    /// `begin..end` (`exclusive`: `begin...end`).
    NewRange { dst: Value, begin: Value, end: Value, exclusive: bool },
    /// `dst = yield args...`: calls the block of the method.  `bool`: the last argument is the
    /// Hash of keyword arguments (`Keywords::Hash`); the second `bool`: they are in an
    /// Array, as `Send`'s `splat` (`yield *a`).
    InvokeBlock(Value, ArgList, bool, bool),
    /// `dst = target` matches one of the elements of the Array `pattern` (`when *list`,
    /// `rescue *list`): YARV's `checkmatch` with VM_CHECKMATCH_ARRAY.
    CheckMatch { dst: Value, target: Value, pattern: Value, kind: CheckMatchType },
    /// `dst = block_given?` (without a receiver, so `recv` is self): a `Send` as `Binary`'s, done
    /// itself when the method is the builtin `Kernel#block_given?`.
    BlockGiven { dst: Value, recv: Value, cache: u32 },
    /// `dst = recv.size` (`length`: `recv.length`) with a receiver but self, no arguments and
    /// no block: a `Send` as `Not`'s, done itself for an Array, a String or a Hash (the
    /// builtin not redefined).
    Size { dst: Value, recv: Value, cache: u32, length: bool },
    /// `defined?`: true if `what` of `name` (on `recv`) is defined; the compiler makes the String.
    Defined { dst: Value, what: DefinedType, name: Sym, recv: Value },
    /// `dst = env.parent^hops.vars[index]`: a local variable that a block uses lives in an
    /// environment (a heap object) instead of being an SSA value.  `env` is the first one of the
    /// chain the function sees; `hops` follows parents.
    GetLocal(Value, Value, u32, u32),
    /// (env, hops, index, value)
    SetLocal(Value, u32, u32, Value),
    /// `dst` = a new environment of `size` variables (nil) whose parent is `outer`.
    NewEnv(Value, Value, u32),
    /// The environment a block was made in (nil if there is none).
    OuterEnv(Value),
    /// `&b` parameter: the block of the method as a Proc (nil if there is none).
    BlockProc(Value),
    /// `-> { }`: a lambda of the function, seeing `env`.
    NewLambda(Value, FuncId, Value),
    /// A new String with the bytes of literal `index` of the program; frozen if `index` has `FROZEN_STRING`.
    NewString(Value, u32),
    /// A new String of the Strings in the list between the literal parts of the template (string
    /// interpolation): literal `index` of the program holds them, each a u32 (LE) length and
    /// the bytes, one more than the list (`concat_template`).
    ConcatStrings(Value, ArgList, u32),
    /// `v` if it is a String, else `v.to_s` (a String in any case): a part of an interpolation.
    ToS(Value, Value),
    /// `ToS` in a scope with refinements (docs/refinements.md): `v.to_s` may be a refined one.
    ToSRefined(Value, Value),
    /// The Symbol of the String `v` (`:"a#{x}"`; YARV's `intern`).
    Intern(Value, Value),
    /// `@name` of `self` (nil if it was never set).
    GetInstanceVariable(Value, Sym),
    /// `@name = v` on `self`.
    SetInstanceVariable(Sym, Value),
    /// `@@name` of the class of the lexical scope (past singleton classes) or its ancestors
    /// (NameError if there is none; RuntimeError at the top level).
    GetClassVariable(Value, Sym),
    /// `@@name = v`: where it is set already, else in the class of the lexical scope.
    SetClassVariable(Sym, Value),
    /// `dst = v` is an optional argument that was not given (its default must be evaluated).
    ArgumentMissing(Value, Value),
    /// `break v` in a block: the call the block was given to returns `v`.
    Break(Value),
    /// `return v` in a block: the method the block is in returns `v`.
    NonlocalReturn(Value),
    /// `def mid`: in the class of the lexical scope (Object at the top level, the class in its
    /// body or in its methods), as YARV's `definemethod`.
    DefineMethod { mid: Sym, func: FuncId },
    /// `def obj.mid`: in the singleton class of `obj` (YARV's `definesmethod`).
    DefineSingletonMethod { obj: Value, mid: Sym, func: FuncId },
    /// `alias new old` in the class of the lexical scope (YARV calls `core#set_method_alias`).
    SetMethodAlias(Sym, Sym),
    /// `undef name` in the class of the lexical scope (YARV calls `core#undef_method`); `name` is a Symbol.
    UndefMethod(Value),
    /// `class << target`: runs `body` with the singleton class as self.
    SingletonClass { dst: Value, target: Value, body: FuncId },
    /// Opens the class `name` (creating it under `superclass`, which is nil if none is given)
    /// and runs `body` with the class as `self`; the value is the body's.  `module`: a module.
    /// `class name < superclass`; `under`: `class under::name` (the lexical scope if `None`).
    DefineClass { dst: Value, name: Sym, superclass: Value, body: FuncId, module: bool, under: Option<Value> },
    /// `dst = super(args...) { block }`: the method of the same name after the current one's
    /// owner, on `self`.  Without a block literal it passes the method's block.  `cache` is the
    /// index of its call site, as for `Send`; `splat` and `kw` as `Send`'s.
    Super { dst: Value, args: ArgList, cache: u32, block: BlockArg, splat: Splat, kw: Keywords },
    /// The value of the constant `name` (NameError if there is none).
    /// A constant by its name alone: the lexical scopes, then the ancestors of the innermost.
    GetConstant(Value, Sym),
    SetConstant(Sym, Value),
    /// `scope::name`
    GetConstantFrom(Value, Value, Sym),
    /// `scope::name = v`: (scope, name, v)
    SetConstantIn(Value, Sym, Value),
    /// The value of the global variable `name` (nil if it was never set).
    GetGlobal(Value, Sym),
    /// The Regexp literal of that number: the same object each time (made at the first).
    GetRegexp(Value, u32),
    /// A new Array of the immediates of that long literal (`compile::immediate`).
    DupArray(Value, u32),
    /// `$1` and on: that group of the last match (YARV's `getspecial`).
    GetSpecial(Value, u32),
    SetGlobal(Sym, Value),
    /// Raises an exception object (or a new instance of an exception class).
    Raise(Value),
    /// At the start of every loop's turn: a signal that came is dealt with here (docs/interrupts.md).
    /// (true: only for its loop, and not needed where an op of every turn looks itself; false: at the end of a
    /// `rescue`, whose exceptions may be all that a recursion ever returns by)
    CheckInts(bool),
}

use Insn::*;

impl Insn {
    /// Runs no Ruby code and sets no instance variable but its own `SetInstanceVariable`: an
    /// instance variable of self read before it is still the same after it (docs/ivar.md).
    pub fn keeps_ivars(&self) -> bool {
        matches!(self, Lit(..) | GetLocal(..) | SetLocal(..) | OuterEnv(_) | ArgumentMissing(..) | GetInstanceVariable(..) | SetInstanceVariable(..)
            | NewString(..) | NewArray(..) | NewEnv(..) | NewLambda(..) | BlockProc(_))
    }
}

impl Inst for Insn {
    fn def(&self) -> Option<Value> {
        match *self {
            Lit(d, _) | Binary { dst: d, .. } | Not { dst: d, .. } | Send { dst: d, .. } | DefineClass { dst: d, .. } | GetConstant(d, _) | GetGlobal(d, _) | GetRegexp(d, _) | DupArray(d, _) | GetSpecial(d, _) => Some(d),
            GetConstantFrom(d, ..) | SingletonClass { dst: d, .. } => Some(d),
            InvokeBlock(d, ..) | BlockGiven { dst: d, .. } | Size { dst: d, .. } | Defined { dst: d, .. } | GetLocal(d, ..) | ArgumentMissing(d, _) | Super { dst: d, .. } | CheckMatch { dst: d, .. } => Some(d),
            NewEnv(d, ..) | OuterEnv(d) | BlockProc(d) | NewLambda(d, ..) => Some(d),
            NewString(d, _) | ConcatStrings(d, ..) | ToS(d, _) | ToSRefined(d, _) | Intern(d, _) | GetInstanceVariable(d, _) | GetClassVariable(d, _) => Some(d),
            NewArray(d, _) | SplatArray(d, ..) | SplatHash(d, ..) | ConcatArray(d, ..) | ToArray(d, _) | ArrayElement(d, ..) | ArrayRest(d, ..) | ArrayPost(d, ..) | NewRange { dst: d, .. } | NewHash(d, _) => Some(d),
            Aset { .. } | DefineMethod { .. } | DefineSingletonMethod { .. } | SetMethodAlias(..) | UndefMethod(_) | SetConstant(..) | SetConstantIn(..) | SetGlobal(..) | Raise(_) | SetLocal(..) | Break(_) | NonlocalReturn(_) | SetInstanceVariable(..) | SetClassVariable(..) | CheckInts(_) => None,
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            Lit(d, _) | Binary { dst: d, .. } | Not { dst: d, .. } | Send { dst: d, .. } | DefineClass { dst: d, .. } | GetConstant(d, _) | GetGlobal(d, _) | GetRegexp(d, _) | DupArray(d, _) | GetSpecial(d, _) => Some(d),
            GetConstantFrom(d, ..) | SingletonClass { dst: d, .. } => Some(d),
            InvokeBlock(d, ..) | BlockGiven { dst: d, .. } | Size { dst: d, .. } | Defined { dst: d, .. } | GetLocal(d, ..) | ArgumentMissing(d, _) | Super { dst: d, .. } | CheckMatch { dst: d, .. } => Some(d),
            NewEnv(d, ..) | OuterEnv(d) | BlockProc(d) | NewLambda(d, ..) => Some(d),
            NewString(d, _) | ConcatStrings(d, ..) | ToS(d, _) | ToSRefined(d, _) | Intern(d, _) | GetInstanceVariable(d, _) | GetClassVariable(d, _) => Some(d),
            NewArray(d, _) | SplatArray(d, ..) | SplatHash(d, ..) | ConcatArray(d, ..) | ToArray(d, _) | ArrayElement(d, ..) | ArrayRest(d, ..) | ArrayPost(d, ..) | NewRange { dst: d, .. } | NewHash(d, _) => Some(d),
            Aset { .. } | DefineMethod { .. } | DefineSingletonMethod { .. } | SetMethodAlias(..) | UndefMethod(_) | SetConstant(..) | SetConstantIn(..) | SetGlobal(..) | Raise(_) | SetLocal(..) | Break(_) | NonlocalReturn(_) | SetInstanceVariable(..) | SetClassVariable(..) | CheckInts(_) => None,
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        let mut copy = self.clone();
        copy.operands_mut(&mut |v| f(*v));
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            Binary { recv: a, arg: b, .. } | ConcatArray(_, a, b) | NewRange { begin: a, end: b, .. } | CheckMatch { target: a, pattern: b, .. } => {
                f(a);
                f(b);
            }
            Aset { recv, idx, val, .. } => {
                f(recv);
                f(idx);
                f(val);
            }
            Send { recv, block, .. } => {
                f(recv);
                if let BlockArg::Literal(_, v) | BlockArg::Pass(v) | BlockArg::Forward(v) = block {
                    f(v);
                }
            }
            Super { block: BlockArg::Literal(_, v) | BlockArg::Pass(v) | BlockArg::Forward(v), .. } => f(v),
            GetLocal(_, env, ..) | NewEnv(_, env, _) | NewLambda(_, _, env) => f(env),
            SetLocal(env, _, _, v) => {
                f(env);
                f(v);
            }
            DefineClass { superclass, under, .. } => {
                f(superclass);
                if let Some(u) = under {
                    f(u);
                }
            }
            GetConstantFrom(_, scope, _) | SingletonClass { target: scope, .. } => f(scope),
            SetConstantIn(scope, _, v) => {
                f(scope);
                f(v);
            }
            Not { recv: v, .. } | BlockGiven { recv: v, .. } | Size { recv: v, .. } | Defined { recv: v, .. } | DefineSingletonMethod { obj: v, .. } | SetConstant(_, v) | SetGlobal(_, v) | Raise(v) | UndefMethod(v) => f(v),
            Break(v) | NonlocalReturn(v) | ArgumentMissing(_, v) | ToS(_, v) | ToSRefined(_, v) | Intern(_, v) | SetInstanceVariable(_, v) | SetClassVariable(_, v) => f(v),
            SplatArray(_, v, _) | SplatHash(_, v, _) | ToArray(_, v) | ArrayElement(_, v, _) | ArrayRest(_, v, ..) | ArrayPost(_, v, ..) => f(v),
            Lit(..) | DefineMethod { .. } | SetMethodAlias(..) | GetConstant(..) | GetGlobal(..) | GetRegexp(..) | DupArray(..) | GetSpecial(..) | InvokeBlock(..) | Super { .. } | OuterEnv(_) | BlockProc(_) | CheckInts(_) => {}
            NewString(..) | ConcatStrings(..) | GetInstanceVariable(..) | GetClassVariable(..) | NewArray(..) | NewHash(..) => {}
        }
    }
    fn arg_list(&self) -> Option<ArgList> {
        match *self {
            Send { args, .. } | InvokeBlock(_, args, ..) | Super { args, .. } | ConcatStrings(_, args, _) | NewArray(_, args) | NewHash(_, args) => Some(args),
            _ => None,
        }
    }
    fn arg_list_mut(&mut self) -> Option<&mut ArgList> {
        match self {
            Send { args, .. } | InvokeBlock(_, args, ..) | Super { args, .. } | ConcatStrings(_, args, _) | NewArray(_, args) | NewHash(_, args) => Some(args),
            _ => None,
        }
    }
    fn can_raise(&self) -> bool { !matches!(self, Lit(..) | Defined { .. } | GetLocal(..) | SetLocal(..) | OuterEnv(_) | BlockProc(_) | ArgumentMissing(..) | NewString(..) | GetInstanceVariable(..) | NewArray(..) | DupArray(..) | ConcatArray(..) | ArrayElement(..) | ArrayRest(..) | ArrayPost(..)) }
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Lit(d, v) => write!(f, "{d} = lit {}", v.literal_inspect()),
            Binary { op, dst, recv, arg, fcall, .. } => write!(f, "{dst} = {} {recv}, {arg}{}", op.name(), if fcall { " fcall" } else { "" }),
            Aset { recv, idx, val, fcall, .. } => write!(f, "opt_aset {recv}, {idx}, {val}{}", if fcall { " fcall" } else { "" }),
            Not { dst, recv, fcall, .. } => write!(f, "{dst} = opt_not {recv}{}", if fcall { " fcall" } else { "" }),
            Send { dst, recv, mid, args, vcall, fcall, block, splat, kw, refined, .. } => {
                write!(f, "{dst} = send :{}, {recv}, {}{:?}{}", mid.name(), splat.mark(), args.get(pool), kw)?;
                print_block(f, block)?;
                if refined {
                    f.write_str(" refined")?;
                }
                if vcall {
                    f.write_str(" vcall")
                } else if fcall {
                    f.write_str(" fcall")
                } else {
                    Ok(())
                }
            }
            InvokeBlock(d, args, kw, splat) => write!(f, "{d} = invoke_block {}{:?}{}", if splat { "*" } else { "" }, args.get(pool), if kw { " keywords" } else { "" }),
            CheckMatch { dst, target, pattern, kind } => write!(f, "{dst} = checkmatch {target}, {pattern}, {}, array", kind.name()),
            BlockGiven { dst, recv, .. } => write!(f, "{dst} = opt_block_given {recv}"),
            Size { dst, recv, length: false, .. } => write!(f, "{dst} = opt_size {recv}"),
            Size { dst, recv, length: true, .. } => write!(f, "{dst} = opt_length {recv}"),
            Defined { dst, what, name, recv } => write!(f, "{dst} = defined {}, {recv}, :{}", what.name(), name.name()),
            GetLocal(d, env, hops, index) => write!(f, "{d} = get_local {env}, {hops}, {index}"),
            SetLocal(env, hops, index, v) => write!(f, "set_local {env}, {hops}, {index}, {v}"),
            NewEnv(d, outer, size) => write!(f, "{d} = new_env {outer}, {size}"),
            OuterEnv(d) => write!(f, "{d} = outer_env"),
            BlockProc(d) => write!(f, "{d} = block_proc"),
            NewLambda(d, func, env) => write!(f, "{d} = new_lambda func{}, {env}", func.0),
            ArgumentMissing(d, v) => write!(f, "{d} = argument_missing {v}"),
            NewString(d, i) => write!(f, "{d} = new_string string{}{}", i & !FROZEN_STRING, if i & FROZEN_STRING != 0 { " frozen" } else { "" }),
            NewArray(d, args) => write!(f, "{d} = new_array {:?}", args.get(pool)),
            NewHash(d, args) => write!(f, "{d} = new_hash {:?}", args.get(pool)),
            SplatArray(d, v, shared) => write!(f, "{d} = splat_array {v}{}", if shared { " (not copied)" } else { "" }),
            SplatHash(d, v, copy) => write!(f, "{d} = splat_hash {v}{}", copy.mark()),
            ConcatArray(d, a, b) => write!(f, "{d} = concat_array {a}, {b}"),
            ToArray(d, v) => write!(f, "{d} = to_array {v}"),
            ArrayElement(d, v, i) => write!(f, "{d} = array_element {v}, {i}"),
            ArrayRest(d, v, i, n) => write!(f, "{d} = array_rest {v}, {i}, {n}"),
            ArrayPost(d, v, i, n) => write!(f, "{d} = array_post {v}, {i}, {n}"),
            NewRange { dst, begin, end, exclusive } => write!(f, "{dst} = new_range {begin}, {end}{}", if exclusive { ", exclusive" } else { "" }),
            ConcatStrings(d, args, t) => write!(f, "{d} = concat_strings string{t}, {:?}", args.get(pool)),
            ToS(d, v) => write!(f, "{d} = to_s {v}"),
            ToSRefined(d, v) => write!(f, "{d} = to_s {v} refined"),
            Intern(d, v) => write!(f, "{d} = intern {v}"),
            GetInstanceVariable(d, name) => write!(f, "{d} = get_instance_variable :{}", name.name()),
            SetInstanceVariable(name, v) => write!(f, "set_instance_variable :{}, {v}", name.name()),
            GetClassVariable(d, name) => write!(f, "{d} = get_class_variable :{}", name.name()),
            SetClassVariable(name, v) => write!(f, "set_class_variable :{}, {v}", name.name()),
            Break(v) => write!(f, "break {v}"),
            NonlocalReturn(v) => write!(f, "nonlocal_return {v}"),
            DefineMethod { mid, func } => write!(f, "define_method :{}, func{}", mid.name(), func.0),
            DefineSingletonMethod { obj, mid, func } => write!(f, "define_singleton_method {obj}, :{}, func{}", mid.name(), func.0),
            DefineClass { dst, name, superclass, body, module, .. } => {
                write!(f, "{dst} = define_{} :{}, {superclass}, func{}", if module { "module" } else { "class" }, name.name(), body.0)
            }
            Super { dst, args, block, splat, kw, .. } => {
                write!(f, "{dst} = super {}{:?}{}", splat.mark(), args.get(pool), kw)?;
                print_block(f, block)
            }
            GetConstant(d, name) => write!(f, "{d} = get_constant :{}", name.name()),
            SetConstant(name, v) => write!(f, "set_constant :{}, {v}", name.name()),
            GetConstantFrom(d, scope, name) => write!(f, "{d} = get_constant_from {scope}, :{}", name.name()),
            SingletonClass { dst, target, body } => write!(f, "{dst} = singleton_class {target}, func{}", body.0),
            UndefMethod(v) => write!(f, "undef_method {v}"),
            SetMethodAlias(new, old) => write!(f, "set_method_alias :{}, :{}", new.name(), old.name()),
            SetConstantIn(scope, name, v) => write!(f, "set_constant_in {scope}, :{}, {v}", name.name()),
            GetGlobal(d, name) => write!(f, "{d} = get_global :{}", name.name()),
            GetRegexp(d, i) => write!(f, "{d} = get_regexp regexp{i}"),
            DupArray(d, i) => write!(f, "{d} = dup_array array{i}"),
            GetSpecial(d, k) => write!(f, "{d} = get_special {k}"),
            SetGlobal(name, v) => write!(f, "set_global :{}, {v}", name.name()),
            Raise(v) => write!(f, "raise {v}"),
            CheckInts(_) => write!(f, "check_ints"),
        }
    }
}

fn print_block(f: &mut fmt::Formatter<'_>, b: BlockArg) -> fmt::Result {
    match b {
        BlockArg::None => Ok(()),
        BlockArg::Literal(func, env) => write!(f, " block func{}, {env}", func.0),
        BlockArg::Pass(v) => write!(f, " &{v}"),
        BlockArg::Forward(v) => write!(f, " &{v} forward"),
    }
}

/// The literal parts of a `ConcatStrings`, as its template holds them.
pub fn concat_template(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut t = Vec::new();
    for p in parts {
        t.extend_from_slice(&(p.len() as u32).to_le_bytes());
        t.extend_from_slice(p);
    }
    t
}
