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

#[derive(Debug)]
pub enum Body {
    /// An instance of a class written in Ruby: only instance variables.
    Plain,
    String(Vec<u8>),
    /// A Float that is not a flonum (docs/float.md).
    Float(f64),
    /// An Integer past a Fixnum (docs/bignum.md), never one that fits in a Fixnum.
    Bignum(crate::bigint::BigInt),
    Array(Vec<Value>),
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

#[derive(Debug)]
pub struct Object {
    pub class: ClassId,
    /// Which instance variable is in which slot of `ivars` (shape.rs).
    pub shape: crate::shape::ShapeId,
    /// Assigned at allocation, never reused, and unchanged when the object moves: what
    /// `object_id` and identity hashes are made of.
    pub id: u64,
    /// The values of the instance variables, in the order of `shape`.
    pub ivars: Vec<Value>,
    pub body: Body,
}

impl Object {
    pub fn new(class: ClassId, body: Body) -> Self { Object { class, shape: crate::shape::ROOT, id: 0, ivars: Vec::new(), body } }

    /// A new object that is frozen from the start (a Range, a Float).
    pub fn new_frozen(class: ClassId, body: Body) -> Self { Object { shape: crate::shape::FROZEN, ..Object::new(class, body) } }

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

    /// Puts `obj` in the active semispace.  It never collects: `Vm::alloc` is the allocation
    /// that may (with `obj` as a root while it does).
    pub fn place(&mut self, mut obj: Object) -> Value {
        obj.id = self.next_id;
        self.next_id += 1;
        self.bytes_since_gc += object_bytes(&obj);
        self.allocs_since_gc += 1;
        self.objs.push(obj);
        Value::object(self.objs.len() as u32 - 1, self.epoch)
    }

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

    /// The objects copied so far, in to-space order.
    pub fn copied(&self) -> &[Object] { &self.new }

    #[cold]
    #[inline(never)]
    fn mark_class(&mut self, v: Value) {
        if let crate::value::Kind::Class(c) = v.kind() {
            if let Some(m) = self.class_marks.get_mut(c.0 as usize) {
                *m = true;
            }
        }
    }

    /// Forwards the references in an object that is not in the heap yet (the one being
    /// allocated when the collection started: ASTrust's `pending`).
    pub fn forward_fields(&mut self, o: &mut Object) { o.each_value_mut(&mut |v| self.forward(v)); }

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
        let garbage = h.place(Object::new(ClassId::OBJECT, Body::String(b"garbage".to_vec())));
        let s = h.place(Object::new(ClassId::OBJECT, Body::String(b"kept".to_vec())));
        let mut a = h.place(Object::new(ClassId::OBJECT, Body::Array(vec![s, Value::fixnum(1).unwrap(), s])));
        let mut c = h.start();
        c.forward(&mut a);
        h.finish(c);
        assert_eq!(h.len(), 2);
        let Body::Array(elems) = &h.get(a).body else { panic!() };
        assert_eq!(elems[0], elems[2]);
        assert!(matches!(&h.get(elems[0]).body, Body::String(b) if b == b"kept"));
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
