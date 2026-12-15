//! Object shapes: which instance variable of an object is in which slot (docs/ivar.md).  A shape
//! is the list of names in the order they were first set; objects that set the same names in the
//! same order share it, so an inline cache keyed by the shape gives the slot.  The table holds no
//! heap values (the collector does not see it).

use crate::heap::Object;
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
        assert!(t < FROZEN - 1, "too many shapes"); // a frozen shape must not be NO_SHAPE
        let len = self.shapes[s as usize].len + 1;
        self.shapes.push(Shape { parent: s, name, len });
        self.edges.insert((s, name), t);
        t
    }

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

    pub fn get(&self, o: &Object, name: Sym) -> Option<Value> { self.index(o.shape, name).map(|i| o.ivars[i as usize]) }

    /// Sets `name` of `o`; the bytes its slots grew by.
    pub fn set(&mut self, o: &mut Object, name: Sym, v: Value) -> usize {
        if let Some(i) = self.index(o.shape, name) {
            o.ivars[i as usize] = v;
            return 0;
        }
        let before = o.ivars.capacity();
        o.shape = self.next(o.shape, name) | (o.shape & FROZEN);
        o.ivars.push(v);
        (o.ivars.capacity() - before) * size_of::<Value>()
    }

    /// Removes `name` from `o`: the others keep their order, in a shape made again from the root.
    pub fn remove(&mut self, o: &mut Object, name: Sym) -> Option<Value> {
        let names = self.names(o.shape);
        let i = names.iter().position(|&n| n == name)?;
        let v = o.ivars.remove(i);
        o.shape = names.iter().filter(|&&n| n != name).fold(ROOT, |s, &n| self.next(s, n)) | (o.shape & FROZEN);
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heap::Body;
    use crate::insn::intern;
    use crate::value::ClassId;

    #[test]
    fn same_order_same_shape_and_remove() {
        let mut t = Shapes::new();
        let (a, b, c) = (intern("@a"), intern("@b"), intern("@c"));
        let mut x = Object::new(ClassId::OBJECT, Body::Plain);
        let mut y = Object::new(ClassId::OBJECT, Body::Plain);
        let mut z = Object::new(ClassId::OBJECT, Body::Plain);
        for (n, v) in [(a, 1), (b, 2), (c, 3)] {
            t.set(&mut x, n, Value::fixnum(v).unwrap());
            t.set(&mut y, n, Value::fixnum(v).unwrap());
        }
        t.set(&mut z, b, Value::NIL);
        t.set(&mut z, a, Value::NIL);
        assert_eq!(x.shape, y.shape);
        assert_ne!(x.shape, z.shape);
        assert_eq!(t.names(z.shape), vec![b, a]);
        assert_eq!(t.remove(&mut x, b), Some(Value::fixnum(2).unwrap()));
        assert_eq!(t.names(x.shape), vec![a, c]);
        assert_eq!(t.get(&x, c), Some(Value::fixnum(3).unwrap()));
        assert_eq!(t.get(&x, b), None);
        assert_eq!(t.remove(&mut x, b), None);
    }
}
