//! The heap and its collector: a precise, moving (copying) GC in safe Rust.
//!
//! An object is an entry of `Heap::objs`; a `Value` that refers to it holds its index and the
//! epoch (the number of collections so far, 16 bits).  A collection copies the live objects to
//! a new table in the order it reaches them (Cheney) and rewrites every reference it is given,
//! so objects move: an index means nothing after the next collection.  A reference whose epoch
//! is not the current one is stale; using it panics (`Heap::get`), and the collector turns a
//! stale root into nil (a register of a frame that has not written it yet, see docs/gc.md).
//!
//! The payload of an object (bytes of a String, elements of an Array) is a Rust `Vec` that
//! moves with it; copying an object is moving the Rust value, not its contents.
//!
//! Classes and modules are not on this heap (vm.rs `Vm::classes`): they do not move.

use crate::insn::Sym;
use crate::value::{ClassId, Value};

/// A frame in a backtrace: its label, its line (a builtin's is its caller's, filled in when the
/// exception reaches the caller), and the base of the frame (`usize::MAX` for a builtin), which
/// tells whether the frame is in the list already.
#[derive(Clone, Debug)]
pub struct Place {
    pub label: String,
    /// (file, line); a builtin's is its caller's.
    pub at: Option<(u32, u32)>,
    pub base: usize,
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

#[derive(Debug)]
pub enum Body {
    /// An instance of a class written in Ruby: only instance variables.
    Plain,
    String(Vec<u8>),
    Array(Vec<Value>),
    /// (begin, end, the end is excluded)
    Range(Value, Value, bool),
    Exception(ExceptionData),
    /// During a collection: the object was copied to this index.
    Moved(u32),
}

#[derive(Debug)]
pub struct Object {
    pub class: ClassId,
    /// Instance variables in the order they were first set.
    pub ivars: Vec<(Sym, Value)>,
    pub body: Body,
}

impl Object {
    pub fn new(class: ClassId, body: Body) -> Self { Object { class, ivars: Vec::new(), body } }

    /// Every reference the object holds.
    fn each_value_mut(&mut self, f: &mut impl FnMut(&mut Value)) {
        for (_, v) in &mut self.ivars {
            f(v);
        }
        match &mut self.body {
            Body::Array(a) => a.iter_mut().for_each(f),
            Body::Range(b, e, _) => {
                f(b);
                f(e);
            }
            Body::Exception(e) => {
                if let Some(j) = &mut e.jump {
                    f(&mut j.value);
                }
            }
            Body::Plain | Body::String(_) | Body::Moved(_) => {}
        }
    }
}

pub struct Heap {
    objs: Vec<Object>,
    epoch: u16,
    /// A collection is due once `objs` is this long.
    limit: usize,
    /// Collect at every safepoint after an allocation (`GARUBY_GC_STRESS=1`), to find
    /// references that are not rooted.
    pub stress: bool,
    allocated: bool,
    pub collections: u64,
}

const INITIAL_LIMIT: usize = 4096;

impl Heap {
    pub fn new() -> Self {
        Heap { objs: Vec::new(), epoch: 0, limit: INITIAL_LIMIT, stress: std::env::var("GARUBY_GC_STRESS").is_ok_and(|v| v == "1"), allocated: false, collections: 0 }
    }

    pub fn alloc(&mut self, obj: Object) -> Value {
        self.objs.push(obj);
        self.allocated = true;
        Value::object(self.objs.len() as u32 - 1, self.epoch)
    }

    /// Should the next safepoint collect?
    #[inline]
    pub fn due(&self) -> bool { self.objs.len() >= self.limit || (self.stress && self.allocated) }

    fn index(&self, v: Value) -> usize {
        let (index, epoch) = v.object_parts().expect("not a reference");
        assert!(epoch == self.epoch && (index as usize) < self.objs.len(), "a stale reference: {v:?} at epoch {} (not rooted across a GC?)", self.epoch);
        index as usize
    }

    pub fn get(&self, v: Value) -> &Object { &self.objs[self.index(v)] }
    pub fn get_mut(&mut self, v: Value) -> &mut Object {
        let i = self.index(v);
        &mut self.objs[i]
    }

    pub fn len(&self) -> usize { self.objs.len() }
    pub fn is_empty(&self) -> bool { self.objs.is_empty() }

    /// Starts a collection; `Collector::forward` each root, then `finish`.
    pub fn start(&mut self) -> Collector {
        let old = std::mem::take(&mut self.objs);
        let old_epoch = self.epoch;
        self.epoch = self.epoch.wrapping_add(1);
        Collector { new: Vec::with_capacity(old.len() / 2), old, old_epoch, new_epoch: self.epoch }
    }

    pub fn finish(&mut self, mut c: Collector) {
        // Cheney: what is copied is scanned in order, and what it refers to is copied after it.
        let mut scan = 0;
        while scan < c.new.len() {
            let mut obj = std::mem::replace(&mut c.new[scan], Object::new(ClassId::OBJECT, Body::Moved(0)));
            obj.each_value_mut(&mut |v| c.forward(v));
            c.new[scan] = obj;
            scan += 1;
        }
        self.objs = c.new;
        self.limit = (self.objs.len() * 2).max(INITIAL_LIMIT);
        self.allocated = false;
        self.collections += 1;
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
}

impl Collector {
    /// Rewrites a reference for the new table, copying its object if it is the first.  Not a
    /// reference: unchanged.  A stale reference: nil.
    pub fn forward(&mut self, v: &mut Value) {
        let Some((index, epoch)) = v.object_parts() else { return };
        let index = index as usize;
        if epoch != self.old_epoch || index >= self.old.len() {
            *v = Value::NIL;
            return;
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
        let garbage = h.alloc(Object::new(ClassId::OBJECT, Body::String(b"garbage".to_vec())));
        let s = h.alloc(Object::new(ClassId::OBJECT, Body::String(b"kept".to_vec())));
        let mut a = h.alloc(Object::new(ClassId::OBJECT, Body::Array(vec![s, Value::fixnum(1).unwrap(), s])));
        let mut c = h.start();
        c.forward(&mut a);
        let mut stale = garbage;
        h.finish(c);
        assert_eq!(h.len(), 2);
        let Body::Array(elems) = &h.get(a).body else { panic!() };
        assert_eq!(elems[0], elems[2]);
        assert!(matches!(&h.get(elems[0]).body, Body::String(b) if b == b"kept"));
        assert_eq!(elems[1], Value::fixnum(1).unwrap());
        // A root from before the collection that was not forwarded is stale.
        assert!(std::panic::catch_unwind(|| h.get(stale).class).is_err());
        let mut c = h.start();
        c.forward(&mut stale);
        h.finish(c);
        assert_eq!(stale, Value::NIL);
    }
}
