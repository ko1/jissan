//! The heap and its collector: a precise, moving (copying) GC in safe Rust.
//!
//! An object is an entry of a table (a semispace); a `Value` that refers to it holds its index
//! and the GC count at the time (16 bits).  A collection copies the live objects to the other
//! semispace in the order it reaches them (Cheney) and rewrites every reference it is given,
//! so objects move: an index means nothing after the next collection.  The two semispaces are
//! used in turn, as in ASTro's `copy` backend (docs/gc.md has what is the same and what not).
//!
//! The GC count in a reference is for debugging: in a debug build (or with the `gc_check`
//! feature) using a reference from before the last collection panics (`Heap::get`), and so does
//! a root that is one.  In a release build it is not checked.
//!
//! The payload of an object (bytes of a String, elements of an Array) is a Rust `Vec` that
//! moves with it; copying an object is moving the Rust value, not its contents.
//!
//! Classes and modules are not on this heap (vm.rs `Vm::classes`): they do not move.

use crate::hash::RHash;
use crate::insn::Sym;
use crate::value::{ClassId, Value};

/// A frame in a backtrace, as the control frame stack had it when the exception was raised; the
/// label (`Object#foo`, `block in ...`) is made when it is shown.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// The function of a Ruby frame; `None` for a builtin.
    pub func: Option<crate::insn::FuncId>,
    /// The method (its owner and name); `None` in a class body or the top level.
    pub method: Option<(ClassId, Sym)>,
    /// (file, line); a builtin's is its caller's.
    pub at: (u32, u32),
}

/// `break` / `return` out of a block, passing through the frames between.
#[derive(Clone, Copy, Debug)]
pub struct Jump {
    /// `break`: the handle of the block (its call returns `value`); `return`: the base of the
    /// method's frame (the method returns `value`).
    pub is_break: bool,
    pub tag: usize,
    pub value: Value,
}

#[derive(Debug)]
pub struct ExceptionData {
    pub msg: String,
    pub backtrace: Vec<Place>,
    pub jump: Option<Jump>,
}

/// A Proc: a block or lambda that outlived the call it was given to, or `&:name`.
#[derive(Debug, Clone, Copy)]
pub struct ProcData {
    pub func: crate::insn::FuncId,
    pub self_v: Value,
    /// The environment it was made in (nil if none).
    pub env: Value,
    /// The method it was made in (for `super`).
    pub method: Option<(ClassId, Sym)>,
    /// The lexical scope it was made in (`Vm::crefs`).
    pub cref: u32,
    /// The serial of the frame `return` in it leaves (0: none).
    pub home: u64,
    pub lambda: bool,
    /// `&:name`: calls `name` on its first argument.
    pub sym: Option<Sym>,
    /// The block of the method it was made in, as a Proc (nil if none): what `yield` in it
    /// calls, also after the method returned (as CRuby's vm_block_handler_escape).
    pub outer: Value,
    /// The handle (`Vm::blocks`) of the block literal it was made of, for `break` in it while
    /// that call runs (`Vm::push_proc` checks the block there is still it); `NO_BLOCK` if none.
    pub brk: u32,
}

/// A Binding (binding.rs): the frame it was made of, as far as it outlives the frame.
#[derive(Debug, Clone, Copy)]
pub struct BindingData {
    /// The environment the frame saw (nil if none); its locals in registers are lost.
    pub env: Value,
    pub self_v: Value,
    /// The frame's block as a Proc (nil if none): what `yield` in `Binding#eval` calls.
    pub blk: Value,
    /// The function of the frame: where its names start (`Vm::scope_info`).
    pub func: crate::insn::FuncId,
    pub cref: u32,
    pub method: Option<(ClassId, Sym)>,
    pub home: u64,
    pub file: u32,
    pub line: u32,
}

/// A Method (`obj.method(:x)`) or, with `recv` UNDEF, an UnboundMethod: the entry found when it
/// was made, so a later redefinition does not change what it calls (as CRuby).
#[derive(Clone, Copy)]
pub struct MethodData {
    pub recv: Value,
    pub entry: crate::vm::Method,
    pub owner: ClassId,
    pub mid: Sym,
    /// The class an UnboundMethod was taken from (where `super_method` searches).
    pub from: ClassId,
    /// Where in the ancestors of `from` (of the receiver's class for a Method) the entry was found; usize::MAX if unknown.  A module included twice has two places.
    pub at: usize,
}

impl std::fmt::Debug for MethodData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Method({:?}, {:?}#{})", self.recv, self.owner, self.mid.name()) }
}

/// The elements of an Array / the bytes of a String as `Heap::with_array` / `with_string` hand
/// them out: a slice (`Deref`) with the methods of `Vec` that change the length.  Today a
/// wrapper of a `Vec`; with docs/heap2.md's H2 a view of a block in the heap, so nothing may
/// take the `Vec` out of it.
#[derive(Debug, Clone)]
pub struct Buf<T>(Vec<T>);
pub type ArrayBuf = Buf<Value>;
pub type StrBuf = Buf<u8>;

impl<T> Default for Buf<T> {
    fn default() -> Self { Buf(Vec::new()) }
}

impl<T> From<Vec<T>> for Buf<T> {
    #[inline]
    fn from(v: Vec<T>) -> Self { Buf(v) }
}

impl<T> std::ops::Deref for Buf<T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] { &self.0 }
}

impl<T> std::ops::DerefMut for Buf<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] { &mut self.0 }
}

impl<'a, T> IntoIterator for &'a Buf<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter { self.0.iter() }
}

impl<'a, T> IntoIterator for &'a mut Buf<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter { self.0.iter_mut() }
}

impl<T> Extend<T> for Buf<T> {
    #[inline]
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) { self.0.extend(iter) }
}

impl<'a, T: Copy + 'a> Extend<&'a T> for Buf<T> {
    #[inline]
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) { self.0.extend(iter) }
}

impl<T> Buf<T> {
    #[inline]
    pub fn capacity(&self) -> usize { self.0.capacity() }
    #[inline]
    pub fn reserve(&mut self, n: usize) { self.0.reserve(n) }
    #[inline]
    pub fn push(&mut self, x: T) { self.0.push(x) }
    #[inline]
    pub fn pop(&mut self) -> Option<T> { self.0.pop() }
    #[inline]
    pub fn insert(&mut self, i: usize, x: T) { self.0.insert(i, x) }
    #[inline]
    pub fn remove(&mut self, i: usize) -> T { self.0.remove(i) }
    #[inline]
    pub fn truncate(&mut self, n: usize) { self.0.truncate(n) }
    #[inline]
    pub fn clear(&mut self) { self.0.clear() }
    pub fn retain(&mut self, f: impl FnMut(&T) -> bool) { self.0.retain(f) }
    /// The elements from `at` on, which leave the buffer.
    pub fn split_off(&mut self, at: usize) -> Vec<T> { self.0.split_off(at) }
    pub fn drain(&mut self, r: impl std::ops::RangeBounds<usize>) -> std::vec::Drain<'_, T> { self.0.drain(r) }
    /// Replaces the elements of `r` by `with` (`Vec::splice`, without its result).
    pub fn splice(&mut self, r: impl std::ops::RangeBounds<usize>, with: impl IntoIterator<Item = T>) { self.0.splice(r, with); }
    /// All the elements, which leave the buffer empty (`std::mem::take` of a `Vec`).
    pub fn take(&mut self) -> Vec<T> { std::mem::take(&mut self.0) }
    /// Replaces all the elements (`*vec = v`).
    pub fn set(&mut self, v: Vec<T>) { self.0 = v; }
    pub fn dedup_by(&mut self, f: impl FnMut(&mut T, &mut T) -> bool) { self.0.dedup_by(f) }
}

impl<T: Clone> Buf<T> {
    #[inline]
    pub fn extend_from_slice(&mut self, s: &[T]) { self.0.extend_from_slice(s) }
    pub fn resize(&mut self, n: usize, x: T) { self.0.resize(n, x) }
}

/// `Heap::identity`'s number (`heap2`'s is `u32`: the callers widen it).
pub type Identity = u64;

/// What an object is besides its class and instance variables (`Heap::kind`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Plain,
    Array,
    String,
    Env,
    Float,
    Range,
    Proc,
    Method,
    Binding,
    Fiber,
    Hash,
    Bignum,
    Regexp,
    MatchData,
    Exception,
}

/// A payload that is a Rust value of its own (docs/heap2.md's `EXTERNAL` kinds): read with
/// `Heap::external::<T>`, made with `Vm::new_external`.
pub trait External: Sized + 'static + Pending + sealed::InBody {
    const KIND: Kind;
    /// An Integer is frozen from the start.
    const FROZEN: bool = false;
}

// `pub` in a private module: heap.rs's own, which no other file can name.
mod sealed {
    use super::{Body, ClassId, Value};

    #[derive(Debug)]
    pub struct Object {
        pub(super) class: ClassId,
        /// Which instance variable is in which slot of `ivars` (shape.rs).
        pub(super) shape: crate::shape::ShapeId,
        /// Assigned at allocation, never reused, and unchanged when the object moves: what
        /// `object_id` and identity hashes are made of.
        pub(super) id: u64,
        /// The values of the instance variables, in the order of `shape`.
        pub(super) ivars: Vec<Value>,
        pub(super) body: Body,
    }

    /// Where a payload is in an `Object`: heap.rs's own half of `External`.
    pub trait InBody: Sized {
        fn of(o: &Object) -> Option<&Self>;
        fn of_mut(o: &mut Object) -> Option<&mut Self>;
        fn object(class: ClassId, payload: Self) -> Object;
    }
}
use sealed::Object;

/// What an allocation was handed, while the collection before it runs (docs/heap2.md 6.5.3
/// (2)): `Vm::collect` forwards its values with the roots, and the allocation reads them after.
pub trait Pending {
    /// Every reference it holds.
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value));
    /// What of it names classes besides its values (sclass_gc.rs).
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::None }
}

impl Pending for () {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

impl Pending for Value {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { f(self) }
}

impl<const N: usize> Pending for [Value; N] {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.iter_mut().for_each(f) }
}

impl Pending for Vec<Value> {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.iter_mut().for_each(f) }
}

/// Both of a pair (an exception's data and the values of its instance variables).
impl<A: Pending, B: Pending> Pending for (A, B) {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        self.0.trace(f);
        self.1.trace(f);
    }
    fn class_refs(&self) -> ClassRefs<'_> { self.0.class_refs() }
}

impl Pending for ProcData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        f(&mut self.self_v);
        f(&mut self.env);
        f(&mut self.outer);
    }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Proc(self) }
}

impl Pending for BindingData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        f(&mut self.env);
        f(&mut self.self_v);
        f(&mut self.blk);
    }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Binding(self) }
}

impl Pending for MethodData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { f(&mut self.recv) }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Method(self) }
}

impl Pending for RHash {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.each_value_mut(&mut |v| f(v)) }
}

impl Pending for ExceptionData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        if let Some(j) = &mut self.jump {
            f(&mut j.value);
        }
    }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Exception(self) }
}

impl Pending for crate::bigint::BigInt {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

impl Pending for crate::regexp_stub::RegexpData {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

impl Pending for crate::regexp_stub::MatchDataData {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

macro_rules! external {
    ($t:ty, $kind:ident, $frozen:expr, |$b:ident| $get:expr, |$p:ident| $make:expr) => {
        impl External for $t {
            const KIND: Kind = Kind::$kind;
            const FROZEN: bool = $frozen;
        }
        impl sealed::InBody for $t {
            #[inline]
            fn of(o: &Object) -> Option<&Self> {
                match &o.body {
                    Body::$kind($b) => Some($get),
                    _ => None,
                }
            }
            #[inline]
            fn of_mut(o: &mut Object) -> Option<&mut Self> {
                match &mut o.body {
                    Body::$kind($b) => Some($get),
                    _ => None,
                }
            }
            #[inline]
            fn object(class: ClassId, $p: Self) -> Object {
                let o = Object::new(class, Body::$kind($make));
                if $frozen { Object { shape: crate::shape::FROZEN, ..o } } else { o }
            }
        }
    };
}
external!(RHash, Hash, false, |b| b, |p| Box::new(p));
external!(crate::bigint::BigInt, Bignum, true, |b| b, |p| p);
external!(crate::regexp_stub::RegexpData, Regexp, false, |b| b, |p| Box::new(p));
external!(crate::regexp_stub::MatchDataData, MatchData, false, |b| b, |p| Box::new(p));
external!(ExceptionData, Exception, false, |b| b, |p| p);

/// What of an object names classes besides its class (sclass_gc.rs marks them).
pub enum ClassRefs<'a> {
    None,
    Proc(&'a ProcData),
    Binding(&'a BindingData),
    Method(&'a MethodData),
    Exception(&'a ExceptionData),
}

#[derive(Debug)]
enum Body {
    /// An instance of a class written in Ruby: only instance variables.
    Plain,
    String(StrBuf),
    /// A Float that is not a flonum (docs/float.md).
    Float(f64),
    /// An Integer past a Fixnum (docs/bignum.md), never one that fits in a Fixnum.
    Bignum(crate::bigint::BigInt),
    Array(ArrayBuf),
    /// (begin, end, the end is excluded)
    Range(Value, Value, bool),
    Hash(Box<RHash>),
    /// The local variables of a scope that blocks use, and the environment around it.
    Env { parent: Value, vars: Vec<Value> },
    Proc(ProcData),
    Exception(ExceptionData),
    /// A Fiber: its index in the table of fibers (fiber.rs), which does not move.
    Fiber(u32),
    Method(MethodData),
    Binding(BindingData),
    /// A Regexp / MatchData of the stopgap (regexp_stub.rs): no heap values inside.
    Regexp(Box<crate::regexp_stub::RegexpData>),
    MatchData(Box<crate::regexp_stub::MatchDataData>),
    /// During a collection: the object was copied to this index.
    Moved(u32),
}

impl Object {
    fn new(class: ClassId, body: Body) -> Self { Object { class, shape: crate::shape::ROOT, id: 0, ivars: Vec::new(), body } }

    /// A new object that is frozen from the start (a Range, a Float).
    fn new_frozen(class: ClassId, body: Body) -> Self { Object { shape: crate::shape::FROZEN, ..Object::new(class, body) } }

    fn class_refs(&self) -> ClassRefs<'_> {
        match &self.body {
            Body::Proc(p) => ClassRefs::Proc(p),
            Body::Binding(b) => ClassRefs::Binding(b),
            Body::Method(m) => ClassRefs::Method(m),
            Body::Exception(e) => ClassRefs::Exception(e),
            _ => ClassRefs::None,
        }
    }

    /// Every reference the object holds.
    fn each_value_mut(&mut self, f: &mut impl FnMut(&mut Value)) {
        self.ivars.iter_mut().for_each(&mut *f);
        match &mut self.body {
            Body::Array(a) => a.iter_mut().for_each(f),
            Body::Range(b, e, _) => {
                f(b);
                f(e);
            }
            Body::Hash(h) => h.each_value_mut(f),
            Body::Env { parent, vars } => {
                f(parent);
                vars.iter_mut().for_each(f);
            }
            Body::Proc(p) => {
                f(&mut p.self_v);
                f(&mut p.env);
                f(&mut p.outer);
            }
            Body::Method(m) => f(&mut m.recv),
            Body::Binding(b) => {
                f(&mut b.env);
                f(&mut b.self_v);
                f(&mut b.blk);
            }
            Body::Exception(e) => {
                if let Some(j) = &mut e.jump {
                    f(&mut j.value);
                }
            }
            Body::Plain | Body::String(_) | Body::Float(_) | Body::Bignum(_) | Body::Fiber(_) | Body::Regexp(_) | Body::MatchData(_) | Body::Moved(_) => {}
        }
    }
}

/// The threshold below which no collection is due: koruby_precise's (ASTro's `copy` uses
/// 16 MiB by default; koruby_precise builds with 4 MiB).  `GARUBY_GC_THRESHOLD_MIN` (bytes)
/// changes it.
const THRESHOLD_MIN: usize = 4 << 20;
/// The next threshold is the live bytes times this (ASTro's `GC_THRESHOLD_FACTOR`).
const THRESHOLD_FACTOR: usize = 2;

pub struct Heap {
    /// The active semispace, and the other one (empty, kept for its capacity).
    objs: Vec<Object>,
    spare: Vec<Object>,
    epoch: u16,
    /// Bytes allocated since the last collection: objects, their payloads, and the growth of
    /// payloads (`charge`).  A collection is due when it is over `threshold`.
    bytes_since_gc: usize,
    threshold: usize,
    threshold_min: usize,
    /// `GARUBY_GC_STRESS=N`: a collection is due after every N allocations (0: off).
    stress: u64,
    allocs_since_gc: u64,
    next_id: u64,
    pub stats: GcStats,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct GcStats {
    pub collections: u64,
    /// Bytes allocated (charged) over the whole run.
    pub total_bytes: usize,
    /// The bytes of the objects that the last collection kept.
    pub live_bytes: usize,
}

/// The bytes an object counts for: its slot and the capacity of its payload.
fn object_bytes(o: &Object) -> usize {
    let payload = match &o.body {
        Body::String(b) => b.capacity(),
        Body::Array(a) => a.capacity() * size_of::<Value>(),
        Body::Exception(e) => e.msg.capacity() + e.backtrace.capacity() * size_of::<Place>(),
        Body::Hash(h) => size_of::<crate::hash::RHash>() + h.bytes(),
        Body::Bignum(b) => b.mag.capacity() * size_of::<u32>(),
        Body::Env { vars, .. } => vars.capacity() * size_of::<Value>(),
        Body::Regexp(r) => size_of::<crate::regexp_stub::RegexpData>() + r.bytes(),
        Body::MatchData(m) => size_of::<crate::regexp_stub::MatchDataData>() + m.bytes(),
        Body::Plain | Body::Float(_) | Body::Range(..) | Body::Moved(_) | Body::Proc(_) | Body::Fiber(_) | Body::Method(_) | Body::Binding(_) => 0,
    };
    size_of::<Object>() + o.ivars.capacity() * size_of::<Value>() + payload
}

impl Heap {
    pub fn new() -> Self {
        let env = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
        let threshold_min = env("GARUBY_GC_THRESHOLD_MIN").filter(|&n| n > 0).map_or(THRESHOLD_MIN, |n| n as usize);
        let stress = env("GARUBY_GC_STRESS").unwrap_or(0);
        // As ASTro prints its banner: a run shows that the setting took effect.
        if stress > 0 && std::env::var_os("GARUBY_GC_QUIET").is_none() {
            eprintln!("garuby: GC stress (a collection after every {stress} allocations)");
        }
        Heap {
            objs: Vec::new(),
            spare: Vec::new(),
            epoch: 0,
            bytes_since_gc: 0,
            threshold: threshold_min,
            threshold_min,
            stress,
            allocs_since_gc: 0,
            next_id: 1,
            stats: GcStats::default(),
        }
    }

    /// Puts `obj` in the active semispace.  It never collects: `Vm`'s typed constructors are
    /// the allocations that may (before the object is made, docs/heap2.md 6.5.3 (2)).
    #[inline]
    fn place(&mut self, mut obj: Object) -> Value {
        obj.id = self.next_id;
        self.next_id += 1;
        self.bytes_since_gc += object_bytes(&obj);
        self.allocs_since_gc += 1;
        self.objs.push(obj);
        Value::object(self.objs.len() as u32 - 1, self.epoch)
    }

    // --- The constructors, named as `heap2`'s.  None collects.  Where the signature is not
    // `heap2`'s: no capacity for `new_object`, and `new_string`, `new_array`, `new_proc`,
    // `new_method`, `new_binding`, `new_external` take their data by value (docs/heap2.md 6.8).

    /// An object with instance variables only.
    #[inline]
    pub fn new_object(&mut self, class: ClassId) -> Value { self.place(Object::new(class, Body::Plain)) }
    #[inline]
    pub fn new_string(&mut self, class: ClassId, bytes: Vec<u8>) -> Value { self.place(Object::new(class, Body::String(Buf(bytes)))) }
    #[inline]
    pub fn new_array(&mut self, class: ClassId, elems: Vec<Value>) -> Value { self.place(Object::new(class, Body::Array(Buf(elems)))) }
    pub fn new_float(&mut self, class: ClassId, d: f64) -> Value { self.place(Object::new_frozen(class, Body::Float(d))) }
    pub fn new_range(&mut self, class: ClassId, b: Value, e: Value, excl: bool) -> Value { self.place(Object::new_frozen(class, Body::Range(b, e, excl))) }
    pub fn new_env(&mut self, class: ClassId, parent: Value, n: usize) -> Value { self.place(Object::new(class, Body::Env { parent, vars: vec![Value::NIL; n] })) }
    pub fn new_proc(&mut self, class: ClassId, data: ProcData) -> Value { self.place(Object::new(class, Body::Proc(data))) }
    pub fn new_method(&mut self, class: ClassId, data: MethodData) -> Value { self.place(Object::new(class, Body::Method(data))) }
    pub fn new_binding(&mut self, class: ClassId, data: BindingData) -> Value { self.place(Object::new(class, Body::Binding(data))) }
    pub fn new_fiber(&mut self, class: ClassId, i: u32) -> Value { self.place(Object::new(class, Body::Fiber(i))) }
    /// A Hash, a Bignum, a Regexp, a MatchData or an exception.
    #[inline]
    pub fn new_external<T: External>(&mut self, class: ClassId, payload: T) -> Value { self.place(T::object(class, payload)) }

    /// Counts `bytes` of payload growth as allocated (ASTro charges a realloc's growth).
    #[inline]
    pub fn charge(&mut self, bytes: usize) { self.bytes_since_gc += bytes; }

    /// The statistics, the allocation since the last collection included.
    pub fn stats(&self) -> GcStats { GcStats { total_bytes: self.stats.total_bytes + self.bytes_since_gc, ..self.stats } }

    /// Makes the next allocation collect (`GC.start`; the threshold is recomputed by that collection).
    pub fn request_collection(&mut self) { self.threshold = 0; }

    /// `GARUBY_GC_STRESS` is set.
    pub fn stressed(&self) -> bool { self.stress > 0 }

    /// Should the next allocation collect?
    #[inline]
    pub fn due(&self) -> bool { self.bytes_since_gc > self.threshold || (self.stress > 0 && self.allocs_since_gc >= self.stress) }

    #[inline]
    fn index(&self, v: Value) -> usize {
        let (index, epoch) = v.object_parts().expect("not a reference");
        if cfg!(any(debug_assertions, feature = "gc_check")) {
            assert!(epoch == self.epoch && (index as usize) < self.objs.len(), "a stale reference: {v:?} at GC count {} (not rooted across a GC?)", self.epoch);
        }
        index as usize
    }

    pub fn get(&self, v: Value) -> &Object { &self.objs[self.index(v)] }
    pub fn get_mut(&mut self, v: Value) -> &mut Object {
        let i = self.index(v);
        &mut self.objs[i]
    }

    // --- The accessors (docs/heap2.md 6.2): what the rest of the VM reads and writes objects
    // with, named as `heap2`'s.  A borrow they return borrows the heap, so none outlives an
    // allocation.  `v` is an object (`Value::is_object`) unless the result is an `Option`.

    #[inline]
    pub fn class(&self, v: Value) -> ClassId { self.get(v).class }
    #[inline]
    pub fn set_class(&mut self, v: Value, c: ClassId) { self.get_mut(v).class = c; }
    /// The shape id with the `FROZEN` bit.
    #[inline]
    pub fn shape(&self, v: Value) -> crate::shape::ShapeId { self.get(v).shape }
    #[inline]
    pub fn set_shape(&mut self, v: Value, s: crate::shape::ShapeId) { self.get_mut(v).shape = s; }
    /// What `object_id` and identity hashes are made of: never reused, unchanged by a move.
    #[inline]
    pub fn identity(&self, v: Value) -> Identity { self.get(v).id }

    pub fn kind(&self, v: Value) -> Kind {
        match &self.get(v).body {
            Body::Plain => Kind::Plain,
            Body::String(_) => Kind::String,
            Body::Float(_) => Kind::Float,
            Body::Bignum(_) => Kind::Bignum,
            Body::Array(_) => Kind::Array,
            Body::Range(..) => Kind::Range,
            Body::Hash(_) => Kind::Hash,
            Body::Env { .. } => Kind::Env,
            Body::Proc(_) => Kind::Proc,
            Body::Exception(_) => Kind::Exception,
            Body::Fiber(_) => Kind::Fiber,
            Body::Method(_) => Kind::Method,
            Body::Binding(_) => Kind::Binding,
            Body::Regexp(_) => Kind::Regexp,
            Body::MatchData(_) => Kind::MatchData,
            Body::Moved(_) => unreachable!("a moved object"),
        }
    }

    /// `v` is an object of `kind` (false for what is not an object).
    #[inline]
    pub fn is_a(&self, v: Value, kind: Kind) -> bool { v.is_object() && self.kind(v) == kind }

    /// The values of the instance variables, in the order of the shape.
    #[inline]
    pub fn slots(&self, v: Value) -> &[Value] { &self.get(v).ivars }
    #[inline]
    pub fn slots_mut(&mut self, v: Value) -> &mut [Value] { &mut self.get_mut(v).ivars }

    /// Stores `x` in slot `i`, the slot of the name just added (the caller sets the shape that
    /// has it); growth counts as allocation.  Not a GC point.  As `heap2`'s: true if the caller
    /// is to tell the class (`Vm::note_slots(class, i + 1)`); never here.
    #[inline(always)]
    pub fn push_slot(&mut self, v: Value, i: usize, x: Value) -> bool {
        let ivars = &mut self.get_mut(v).ivars;
        debug_assert!(i == ivars.len());
        let before = ivars.capacity();
        ivars.push(x);
        let grown = ivars.capacity() - before;
        self.charge(grown * size_of::<Value>());
        false
    }

    /// `push_slot` and `set_shape(v, shape)` at once, for the interpreter's cached transition:
    /// the two calls reload the object between them (binary_trees +0.9 %).  Not in `heap2`.
    #[inline(always)]
    pub fn push_slot_to(&mut self, v: Value, i: usize, x: Value, shape: crate::shape::ShapeId) -> bool {
        let o = self.get_mut(v);
        debug_assert!(i == o.ivars.len());
        let before = o.ivars.capacity();
        o.ivars.push(x);
        o.shape = shape;
        let grown = o.ivars.capacity() - before;
        self.charge(grown * size_of::<Value>());
        false
    }

    /// Takes slot `i` of the `n` in use out; the ones after it move down.
    pub fn remove_slot(&mut self, v: Value, i: usize, n: usize) -> Value {
        let ivars = &mut self.get_mut(v).ivars;
        debug_assert!(n == ivars.len());
        ivars.remove(i)
    }

    /// `to` gets the shape (not frozen) and the slots of `from`: `dup`.  Not a GC point.
    pub fn copy_slots(&mut self, from: Value, to: Value) {
        let o = self.get(from);
        let (shape, ivars) = (o.shape & !crate::shape::FROZEN, o.ivars.clone());
        self.charge(ivars.capacity() * size_of::<Value>());
        let o = self.get_mut(to);
        (o.shape, o.ivars) = (shape, ivars);
    }

    #[inline]
    pub fn array(&self, v: Value) -> Option<&[Value]> {
        if !v.is_object() {
            return None;
        }
        match &self.get(v).body {
            Body::Array(a) => Some(a),
            _ => None,
        }
    }

    /// The elements, to change in place (the length stays: `with_array` for the rest).
    #[inline]
    pub fn array_mut(&mut self, v: Value) -> Option<&mut [Value]> {
        if !v.is_object() {
            return None;
        }
        match &mut self.get_mut(v).body {
            Body::Array(a) => Some(a),
            _ => None,
        }
    }

    #[inline]
    fn array_buf(&mut self, v: Value) -> &mut ArrayBuf {
        match &mut self.get_mut(v).body {
            Body::Array(a) => a,
            _ => unreachable!("not an Array"),
        }
    }

    /// Changes the elements of Array `v`; growth of its capacity counts as allocation.
    #[inline]
    pub fn with_array<R>(&mut self, v: Value, f: impl FnOnce(&mut ArrayBuf) -> R) -> R {
        let a = self.array_buf(v);
        let before = a.capacity();
        let r = f(a);
        let after = self.array_buf(v).capacity();
        self.charge(after.saturating_sub(before) * size_of::<Value>());
        r
    }

    /// Appends `x` to Array `v` (`with_array(v, |a| a.push(x))`); growth counts as allocation.
    #[inline]
    pub fn array_push(&mut self, v: Value, x: Value) {
        let a = self.array_buf(v);
        let before = a.capacity();
        a.push(x);
        let grown = a.capacity() - before;
        self.charge(grown * size_of::<Value>());
    }

    #[inline]
    pub fn string(&self, v: Value) -> Option<&[u8]> {
        if !v.is_object() {
            return None;
        }
        match &self.get(v).body {
            Body::String(b) => Some(b),
            _ => None,
        }
    }

    /// The bytes, to change in place (the length stays: `with_string` for the rest).
    #[inline]
    pub fn string_mut(&mut self, v: Value) -> Option<&mut [u8]> {
        if !v.is_object() {
            return None;
        }
        match &mut self.get_mut(v).body {
            Body::String(b) => Some(b),
            _ => None,
        }
    }

    #[inline]
    fn string_buf(&mut self, v: Value) -> &mut StrBuf {
        match &mut self.get_mut(v).body {
            Body::String(b) => b,
            _ => unreachable!("not a String"),
        }
    }

    /// Changes the bytes of String `v`; growth of its capacity counts as allocation.
    #[inline]
    pub fn with_string<R>(&mut self, v: Value, f: impl FnOnce(&mut StrBuf) -> R) -> R {
        let b = self.string_buf(v);
        let before = b.capacity();
        let r = f(b);
        let after = self.string_buf(v).capacity();
        self.charge(after.saturating_sub(before));
        r
    }

    /// The environment around environment `e` (nil if none).
    #[inline]
    pub fn env_parent(&self, e: Value) -> Value {
        match &self.get(e).body {
            Body::Env { parent, .. } => *parent,
            _ => unreachable!("not an environment"),
        }
    }

    pub fn set_env_parent(&mut self, e: Value, p: Value) {
        match &mut self.get_mut(e).body {
            Body::Env { parent, .. } => *parent = p,
            _ => unreachable!("not an environment"),
        }
    }

    #[inline]
    pub fn env_vars(&self, e: Value) -> &[Value] {
        match &self.get(e).body {
            Body::Env { vars, .. } => vars,
            _ => unreachable!("not an environment"),
        }
    }

    #[inline]
    pub fn env_vars_mut(&mut self, e: Value) -> &mut [Value] {
        match &mut self.get_mut(e).body {
            Body::Env { vars, .. } => vars,
            _ => unreachable!("not an environment"),
        }
    }

    /// A Float that is not a flonum.
    #[inline]
    pub fn float(&self, v: Value) -> Option<f64> {
        if !v.is_object() {
            return None;
        }
        match self.get(v).body {
            Body::Float(d) => Some(d),
            _ => None,
        }
    }

    /// (begin, end, the end is excluded)
    #[inline]
    pub fn range(&self, v: Value) -> Option<(Value, Value, bool)> {
        if !v.is_object() {
            return None;
        }
        match self.get(v).body {
            Body::Range(b, e, x) => Some((b, e, x)),
            _ => None,
        }
    }

    /// A Fiber's index in the table of fibers.
    pub fn fiber(&self, v: Value) -> Option<u32> {
        if !v.is_object() {
            return None;
        }
        match self.get(v).body {
            Body::Fiber(i) => Some(i),
            _ => None,
        }
    }

    #[inline]
    pub fn proc(&self, v: Value) -> Option<&ProcData> {
        if !v.is_object() {
            return None;
        }
        match &self.get(v).body {
            Body::Proc(p) => Some(p),
            _ => None,
        }
    }

    pub fn proc_mut(&mut self, v: Value) -> Option<&mut ProcData> {
        if !v.is_object() {
            return None;
        }
        match &mut self.get_mut(v).body {
            Body::Proc(p) => Some(p),
            _ => None,
        }
    }

    pub fn method(&self, v: Value) -> Option<&MethodData> {
        if !v.is_object() {
            return None;
        }
        match &self.get(v).body {
            Body::Method(m) => Some(m),
            _ => None,
        }
    }

    pub fn binding(&self, v: Value) -> Option<&BindingData> {
        if !v.is_object() {
            return None;
        }
        match &self.get(v).body {
            Body::Binding(b) => Some(b),
            _ => None,
        }
    }

    pub fn binding_mut(&mut self, v: Value) -> Option<&mut BindingData> {
        if !v.is_object() {
            return None;
        }
        match &mut self.get_mut(v).body {
            Body::Binding(b) => Some(b),
            _ => None,
        }
    }

    /// The payload of a Hash (`RHash`), a Bignum (`BigInt`), a Regexp (`RegexpData`), a
    /// MatchData (`MatchDataData`) or an exception (`ExceptionData`).
    #[inline]
    pub fn external<T: External>(&self, v: Value) -> Option<&T> {
        if !v.is_object() {
            return None;
        }
        T::of(self.get(v))
    }

    #[inline]
    pub fn external_mut<T: External>(&mut self, v: Value) -> Option<&mut T> {
        if !v.is_object() {
            return None;
        }
        T::of_mut(self.get_mut(v))
    }

    /// An object of the class `c` (a scan: for a singleton class's only instance, on a cold path).
    pub fn find_of_class(&self, c: ClassId) -> Option<Value> { self.objs.iter().position(|o| o.class == c).map(|i| Value::object(i as u32, self.epoch)) }

    pub fn len(&self) -> usize { self.objs.len() }
    pub fn is_empty(&self) -> bool { self.objs.is_empty() }

    /// Starts a collection; `Collector::forward` each root, then `finish`.  The objects go
    /// from the active semispace to the other one.
    pub fn start(&mut self) -> Collector {
        let old = std::mem::take(&mut self.objs);
        let new = std::mem::take(&mut self.spare);
        let old_epoch = self.epoch;
        self.epoch = self.epoch.wrapping_add(1);
        Collector { new, old, old_epoch, new_epoch: self.epoch, scan: 0, class_marks: Vec::new() }
    }

    pub fn finish(&mut self, mut c: Collector) {
        c.drain();
        let live: usize = c.new.iter().map(object_bytes).sum();
        self.objs = c.new;
        c.old.clear();
        self.spare = c.old;
        self.stats.collections += 1;
        self.stats.total_bytes += self.bytes_since_gc;
        self.stats.live_bytes = live;
        self.bytes_since_gc = 0;
        self.allocs_since_gc = 0;
        self.threshold = (live * THRESHOLD_FACTOR).max(self.threshold_min);
    }
}

impl Default for Heap {
    fn default() -> Self { Self::new() }
}

/// Where `Collector::each_copied` ended.
#[derive(Clone, Copy)]
pub struct Pos(usize);

pub struct Collector {
    old: Vec<Object>,
    new: Vec<Object>,
    old_epoch: u16,
    new_epoch: u16,
    /// The objects of `new` below this have been scanned.
    scan: usize,
    /// While the collection sweeps singleton classes (vm.rs `sweep_classes`): by `ClassId`, set
    /// for each class value forwarded.  Empty otherwise.
    pub class_marks: Vec<bool>,
}

impl Collector {
    /// Cheney: what is copied is scanned in order, and what it refers to is copied after it.
    /// Returns when everything reachable from what was forwarded so far is copied.
    pub fn drain(&mut self) {
        // Apart from `forward`'s test of `class_marks`: +17.6M instructions (+0.04 %) on
        // Optcarrot, whose arrays of Integers are mostly values that are not references.
        let marking = !self.class_marks.is_empty();
        while self.scan < self.new.len() {
            let mut obj = std::mem::replace(&mut self.new[self.scan], Object::new(ClassId::OBJECT, Body::Moved(0)));
            if marking {
                obj.each_value_mut(&mut |v| self.forward(v));
            } else {
                obj.each_value_mut(&mut |v| self.copy(v));
            }
            self.new[self.scan] = obj;
            self.scan += 1;
        }
    }

    /// `v` (a reference from before the collection) has been reached so far: a weak reference
    /// (fiber.rs) is traced only then.
    pub fn reached(&self, v: Value) -> bool { v.object_parts().is_some_and(|(i, _)| matches!(self.old[i as usize].body, Body::Moved(_))) }

    /// Calls `f` with each object copied since `from` (`None`: all so far), in to-space order;
    /// returns where it ended.
    pub fn each_copied(&self, from: Option<Pos>, mut f: impl FnMut(Value)) -> Pos {
        for i in from.map_or(0, |p| p.0)..self.new.len() {
            f(Value::object(i as u32, self.new_epoch));
        }
        Pos(self.new.len())
    }

    /// The class of `v`, an object `each_copied` gave.
    pub fn class(&self, v: Value) -> ClassId { self.to_space(v).class }

    /// What of `v` (as `class`) names classes besides its class.
    pub fn class_refs(&self, v: Value) -> ClassRefs<'_> { self.to_space(v).class_refs() }

    fn to_space(&self, v: Value) -> &Object { &self.new[v.object_parts().expect("not a reference").0 as usize] }

    #[cold]
    #[inline(never)]
    fn mark_class(&mut self, v: Value) {
        if let crate::value::Kind::Class(c) = v.kind() {
            if let Some(m) = self.class_marks.get_mut(c.0 as usize) {
                *m = true;
            }
        }
    }

    /// Rewrites a reference for the new semispace, copying its object if it is the first.  Not
    /// a reference: unchanged.  Every root is current: frames start with their registers nil.
    pub fn forward(&mut self, v: &mut Value) {
        if !v.is_object() && !self.class_marks.is_empty() {
            self.mark_class(*v);
        }
        self.copy(v);
    }

    /// `forward` without the marks of class values.
    #[inline(always)]
    fn copy(&mut self, v: &mut Value) {
        let Some((index, epoch)) = v.object_parts() else { return };
        let index = index as usize;
        if cfg!(any(debug_assertions, feature = "gc_check")) {
            assert!(epoch == self.old_epoch && index < self.old.len(), "a stale root: {v:?} at GC count {}", self.old_epoch);
        }
        let to = match self.old[index].body {
            Body::Moved(to) => to,
            _ => {
                let to = self.new.len() as u32;
                let obj = std::mem::replace(&mut self.old[index], Object::new(ClassId::OBJECT, Body::Moved(to)));
                self.new.push(obj);
                to
            }
        };
        *v = Value::object(to, self.new_epoch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collection_moves_and_keeps_what_is_reachable() {
        let mut h = Heap::new();
        let garbage = h.place(Object::new(ClassId::OBJECT, Body::String(b"garbage".to_vec().into())));
        let s = h.place(Object::new(ClassId::OBJECT, Body::String(b"kept".to_vec().into())));
        let mut a = h.place(Object::new(ClassId::OBJECT, Body::Array(vec![s, Value::fixnum(1).unwrap(), s].into())));
        let mut c = h.start();
        c.forward(&mut a);
        h.finish(c);
        assert_eq!(h.len(), 2);
        let Body::Array(elems) = &h.get(a).body else { panic!() };
        assert_eq!(elems[0], elems[2]);
        assert!(matches!(&h.get(elems[0]).body, Body::String(b) if **b == *b"kept"));
        assert_eq!(elems[1], Value::fixnum(1).unwrap());
        assert!(h.stats.live_bytes > 0 && h.threshold == h.threshold_min);
        // A reference from before the collection that was not a root is stale (a debug build checks).
        if cfg!(debug_assertions) {
            assert!(std::panic::catch_unwind(|| h.get(garbage).class).is_err());
        }
        // The semispaces alternate: the next collection copies into the first one's table.
        let mut c = h.start();
        c.forward(&mut a);
        h.finish(c);
        assert_eq!(h.len(), 2);
    }
}
