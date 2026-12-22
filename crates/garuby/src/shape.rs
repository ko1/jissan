//! Object shapes: which instance variable of an object is in which slot (docs/ivar.md).  A shape
//! is the list of names in the order they were first set; objects that set the same names in the
//! same order share it, so an inline cache keyed by the shape gives the slot.  The table holds no
//! heap values (the collector does not see it).

use crate::heap::{Heap, Object};
use crate::insn::{FxMap, Sym};
use crate::value::Value;

pub type ShapeId = u32;

/// No instance variables.
pub const ROOT: ShapeId = 0;

/// The shape of no object: an inline cache that has not been filled.
pub const NO_SHAPE: ShapeId = u32::MAX;

/// The bit of `Object::shape` that marks the object frozen (docs/frozen.md): no ivar-set cache
/// holds a frozen shape, so a cached set needs no test of its own.
pub const FROZEN: ShapeId = 1 << 31;

/// The first id that is not a shape's: bit 30 is `heap2`'s `SHAPE_EXT` (docs/heap2.md 4.1).
pub const SHAPE_EXT: ShapeId = 1 << 30;

#[inline]
pub fn is_frozen(s: ShapeId) -> bool { s & FROZEN != 0 }

struct Shape {
    parent: ShapeId,
    /// The name added to `parent`; its slot is `len - 1`.
    name: Sym,
    len: u32,
}

pub struct Shapes {
    shapes: Vec<Shape>,
    edges: FxMap<(ShapeId, Sym), ShapeId>,
}

impl Default for Shapes {
    fn default() -> Self { Self::new() }
}

impl Shapes {
    pub fn new() -> Self { Shapes { shapes: vec![Shape { parent: ROOT, name: Sym(0), len: 0 }], edges: FxMap::default() } }

    /// The slot of `name` in an object of shape `s`.
    pub fn index(&self, s: ShapeId, name: Sym) -> Option<u32> {
        let mut s = s & !FROZEN;
        while s != ROOT {
            let sh = &self.shapes[s as usize];
            if sh.name == name {
                return Some(sh.len - 1);
            }
            s = sh.parent;
        }
        None
    }

    /// The shape of `s` with `name` added after its names.
    pub fn next(&mut self, s: ShapeId, name: Sym) -> ShapeId {
        let s = s & !FROZEN;
        if let Some(&t) = self.edges.get(&(s, name)) {
            return t;
        }
        let t = self.shapes.len() as ShapeId;
        assert!(t < SHAPE_EXT, "too many shapes"); // bit 30 is the heap's (heap2 `SHAPE_EXT`), bit 31 `FROZEN`
        let len = self.shapes[s as usize].len + 1;
        self.shapes.push(Shape { parent: s, name, len });
        self.edges.insert((s, name), t);
        t
    }

    /// How many slots an object of shape `s` uses.
    pub fn len(&self, s: ShapeId) -> usize { self.shapes[(s & !(FROZEN | SHAPE_EXT)) as usize].len as usize }

    /// The names of shape `s` in slot order.
    pub fn names(&self, s: ShapeId) -> Vec<Sym> {
        let mut s = s & !FROZEN;
        let mut v = Vec::with_capacity(self.shapes[s as usize].len as usize);
        while s != ROOT {
            v.push(self.shapes[s as usize].name);
            s = self.shapes[s as usize].parent;
        }
        v.reverse();
        v
    }

    pub fn get(&self, heap: &Heap, o: Value, name: Sym) -> Option<Value> { self.index(heap.shape(o), name).map(|i| heap.slots(o)[i as usize]) }

    /// Sets `name` of `o`; the number of its slots if it got a new one, else 0.  Not a GC point.
    pub fn set(&mut self, heap: &mut Heap, o: Value, name: Sym, v: Value) -> usize {
        let shape = heap.shape(o);
        if let Some(i) = self.index(shape, name) {
            heap.slots_mut(o)[i as usize] = v;
            return 0;
        }
        let next = self.next(shape, name);
        let n = self.shapes[next as usize].len as usize;
        heap.set_shape(o, next | (shape & FROZEN));
        heap.push_slot(o, n - 1, v);
        n
    }

    /// `set` for an object that is not in the heap yet.
    pub(crate) fn set_new(&mut self, o: &mut Object, name: Sym, v: Value) {
        if let Some(i) = self.index(o.shape, name) {
            o.ivars[i as usize] = v;
            return;
        }
        o.shape = self.next(o.shape, name) | (o.shape & FROZEN);
        o.ivars.push(v);
    }

    /// Removes `name` from `o`: the others keep their order, in a shape made again from the root.
    pub fn remove(&mut self, heap: &mut Heap, o: Value, name: Sym) -> Option<Value> {
        let shape = heap.shape(o);
        let names = self.names(shape);
        let i = names.iter().position(|&n| n == name)?;
        let v = heap.remove_slot(o, i, names.len());
        heap.set_shape(o, names.iter().filter(|&&n| n != name).fold(ROOT, |s, &n| self.next(s, n)) | (shape & FROZEN));
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::insn::intern;
    use crate::value::ClassId;

    #[test]
    fn same_order_same_shape_and_remove() {
        let mut t = Shapes::new();
        let (a, b, c) = (intern("@a"), intern("@b"), intern("@c"));
        let mut h = Heap::new();
        let [x, y, z] = [(); 3].map(|_| h.place(Object::plain(ClassId::OBJECT)));
        for (n, v) in [(a, 1), (b, 2), (c, 3)] {
            assert_eq!(t.set(&mut h, x, n, Value::fixnum(v).unwrap()), v as usize);
            t.set(&mut h, y, n, Value::fixnum(v).unwrap());
        }
        t.set(&mut h, z, b, Value::NIL);
        t.set(&mut h, z, a, Value::NIL);
        assert_eq!(h.shape(x), h.shape(y));
        assert_ne!(h.shape(x), h.shape(z));
        assert_eq!(t.names(h.shape(z)), vec![b, a]);
        assert_eq!((t.len(ROOT), t.len(h.shape(x)), t.len(h.shape(z) | FROZEN | SHAPE_EXT)), (0, 3, 2));
        assert_eq!(t.remove(&mut h, x, b), Some(Value::fixnum(2).unwrap()));
        assert_eq!(t.names(h.shape(x)), vec![a, c]);
        assert_eq!(t.get(&h, x, c), Some(Value::fixnum(3).unwrap()));
        assert_eq!(t.get(&h, x, b), None);
        assert_eq!(t.remove(&mut h, x, b), None);
    }
}
