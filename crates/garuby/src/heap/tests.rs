use super::*;
use crate::enc::{CR_ASCII, Enc, Tag};
use crate::bigint::BigInt;
use crate::hash::RHash;
use super::{ExceptionData, Jump, Place};
use crate::insn::{FuncId, Sym};
use crate::value::{ClassId, Value};
use std::cell::Cell;
use std::ffi::OsString;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

/// Under Miri every space is `Alloc` (`Space::new`): the other two would only repeat it.
const BACKINGS: &[Backing] = if cfg!(miri) { &[Backing::Alloc] } else { &[Backing::Semispaces, Backing::FreshRanges, Backing::Alloc] };
/// What the range asserts are compiled for (object.rs `CHECK`).
const CHECK: bool = cfg!(any(debug_assertions, feature = "gc_check"));

/// A small heap: address space only, little memory.
fn cfg(backing: Backing, stress: u64) -> Config { Config { reserve: if backing == Backing::FreshRanges { 1 << 30 } else { 32 << 20 }, threshold_min: 64 << 10, stress, ..Config::new(backing) } }

/// Under Miri, `normal` would not finish in the time: `miri` (still past each test's thresholds).
const fn sized(normal: usize, miri: usize) -> usize { if cfg!(miri) { miri } else { normal } }

fn fix(n: i64) -> Value { Value::fixnum(n).unwrap() }

/// What `Vm` is to the heap: the roots, and the allocation that is a GC point.
struct Mini {
    heap: Heap,
    roots: Vec<Value>,
}

impl Mini {
    fn new(c: Config) -> Mini { Mini { heap: Heap::new(c), roots: Vec::new() } }

    #[cold]
    #[inline(never)]
    fn collect(&mut self) {
        let mut c = self.heap.start();
        for r in &mut self.roots {
            c.forward(r);
        }
        self.heap.finish(c);
    }

    fn gc_point(&mut self, bytes: usize) {
        if self.heap.due(bytes) {
            self.collect();
        }
    }

    #[inline(never)]
    fn new_array3(&mut self, a: Value, b: Value, c: Value) -> Value {
        if self.heap.due(Heap::array_bytes(3)) {
            self.collect();
        }
        self.heap.new_array(ClassId::ARRAY, &[a, b, c])
    }

    /// `left` and `right` are indexes of roots (read after the GC point).
    #[inline(never)]
    fn new_node(&mut self, left: usize, right: usize) -> Value {
        if self.heap.due(Heap::object_bytes(2)) {
            self.collect();
        }
        let n = self.heap.new_object(ClassId::OBJECT, 7, 2);
        let s = self.heap.slots_mut(n);
        s[0] = self.roots[left];
        s[1] = self.roots[right];
        n
    }

    fn new_string(&mut self, s: &str) -> Value {
        self.gc_point(Heap::string_bytes(s.len()));
        self.heap.new_string(ClassId::STRING, s.as_bytes())
    }
}

/// bump.rs' churn (rubyharness gcchurn.rb): `a = [i, i + 1, i + 2]`, one in `keep + 1` kept.
fn churn(m: &mut Mini, n: u64, keep: u64) -> i64 {
    m.roots.push(Value::NIL);
    for i in 0..n as i64 {
        let a = m.new_array3(fix(i), fix(i + 1), fix(i + 2));
        if i as u64 & keep == 0 {
            m.roots[0] = a;
        }
    }
    m.heap.array(m.roots[0]).map_or(-1, |a| a[0].as_fixnum())
}

/// bump.rs' trees (binary_trees.rb): a tree of `depth` built bottom up.
fn make_tree(m: &mut Mini, depth: u32) -> Value {
    let base = m.roots.len();
    m.roots.push(Value::NIL);
    m.roots.push(Value::NIL);
    if depth > 0 {
        let l = make_tree(m, depth - 1);
        m.roots[base] = l;
        let r = make_tree(m, depth - 1);
        m.roots[base + 1] = r;
    }
    let n = m.new_node(base, base + 1);
    m.roots.truncate(base);
    n
}

fn check(h: &Heap, n: Value) -> u64 {
    let s = h.slots(n);
    if s[0] == Value::NIL { 1 } else { 1 + check(h, s[0]) + check(h, s[1]) }
}

fn trees(m: &mut Mini, n: u64, depth: u32) -> u64 {
    let mut result = 0;
    for _ in 0..n {
        let t = make_tree(m, depth);
        result = check(&m.heap, t);
    }
    result
}

#[test]
fn layout() {
    assert_eq!((HEADER_BYTES, OFF_CLASS, OFF_SHAPE, OFF_KIND, OFF_FLAGS, OFF_WORDS, OFF_IDENTITY, OFF_SLOTS), (16, 0, 4, 8, 9, 10, 12, 16));
    assert_eq!((INDEXED_PTR, INDEXED_LEN, ENV_PARENT, ENV_VARS, HEAP_TOP, HEAP_LIMIT), (16, 24, 16, 24, 0, 8));
    // docs/heap2.md 4.1–4.2: `[a, b, c]` is 64 bytes, an object of 3 slots 40.
    assert_eq!((Heap::array_bytes(3), Heap::object_bytes(0), Heap::object_bytes(3)), (64, 40, 40));
    assert_eq!((Heap::array_bytes(511), Heap::array_bytes(512), Heap::string_bytes(4088), Heap::string_bytes(4089)), (32 + 8 + 4088, 32, 32 + 8 + 4088, 32));
    assert_eq!((Heap::inline_bytes::<ProcData>(), Heap::inline_bytes::<BindingData>(), Heap::FLOAT_BYTES, Heap::RANGE_BYTES, Heap::EXTERNAL_BYTES), (16 + 72, 16 + 64, 24, 40, 24));
    let mut h = Heap::new(cfg(Backing::Semispaces, 0));
    let a = h.new_array(ClassId::ARRAY, &[fix(1), fix(2), fix(3)]);
    assert_eq!(h.used(), 64);
    let o = h.new_object(ClassId::OBJECT, 5, 3);
    assert_eq!(h.used(), 104);
    assert!(a.is_ref() && o.is_ref() && a.raw() % 8 == 0 && o.raw() == a.raw() + 64);
    assert_eq!((h.class(o), h.shape(o), h.kind(o), h.kind(a)), (ClassId::OBJECT, 5, Kind::Plain, Kind::Array));
}

/// What machine code writes for an object in line (docs/jit.md 5.15) is what the
/// constructors write: the words of `plain_header` and `literal_words`, at the same places.
#[test]
fn words_in_line() {
    use super::object::rd;
    let mut h = Heap::new(cfg(Backing::Alloc, 0));
    for cap in [3, 4, 16] {
        let before = h.used();
        let o = h.new_object(ClassId::OBJECT, crate::shape::ROOT, cap);
        assert_eq!(h.used() - before, Heap::object_bytes(cap));
        assert_eq!([rd::<u64>(o.addr()), rd::<u64>(o.addr() + 8)], Heap::plain_header(ClassId::OBJECT, cap));
        assert!((0..cap).all(|i| rd::<Value>(o.addr() + OFF_SLOTS + 8 * i) == Value::NIL));
    }
    for (string, n) in [(false, 0), (false, 3), (false, 8), (true, 0), (true, 1), (true, 8), (true, 9), (true, 24)] {
        let before = h.used();
        let v = if string { h.new_string(ClassId::STRING, &vec![b'x'; n]) } else { h.new_array(ClassId::ARRAY, &vec![fix(1); n]) };
        let tag = Tag::new(Enc(n as u8), CR_ASCII);
        if string {
            h.set_tag(v, tag);
            assert_eq!(h.tag(v).0 & 0xff00_6000, tag.0);
        }
        let (head, block, cap) = Heap::literal_words(string.then_some(tag), n).unwrap();
        let a = v.addr();
        assert_eq!(h.used() - before, Heap::array_bytes(cap));
        assert_eq!([rd::<u64>(a), rd::<u64>(a + 8)], head);
        assert_eq!((rd::<usize>(a + INDEXED_PTR), rd::<u64>(a + INDEXED_LEN), rd::<u64>(a + INDEXED_BYTES)), (a + INDEXED_BYTES + BLOCK_HEAD_BACK, 2 * n as u64 + 1, block));
    }
    assert!(Heap::literal_words(None, LARGE_BYTES / 8 - 1).is_some() && Heap::literal_words(None, LARGE_BYTES / 8).is_none());
    assert!(Heap::literal_words(Some(Tag::UTF8), LARGE_BYTES - 8).is_some() && Heap::literal_words(Some(Tag::UTF8), LARGE_BYTES - 7).is_none());
}

#[test]
fn values() {
    for v in [Value::NIL, Value::TRUE, Value::FALSE, Value::UNDEF, fix(0), fix(-1), Value::class(ClassId::ARRAY), Value::symbol(crate::insn::Sym(3))] {
        assert!(!v.is_ref(), "{v:?}");
    }
    assert_eq!(fix(-5).as_fixnum(), -5);
    assert_eq!(Value::from_i32(7), fix(7));
    assert_eq!(Value::class(ClassId::ARRAY).as_class(), Some(ClassId::ARRAY));
    assert!(Value::fixnum(Value::FIXNUM_MAX + 1).is_none() && !Value::NIL.truthy() && !Value::FALSE.truthy() && fix(0).truthy());
    let mut h = Heap::new(cfg(Backing::Alloc, 0));
    let o = h.new_object(ClassId::OBJECT, 0, 0);
    assert!(o.is_ref() && o.is_object() && !o.is_fixnum() && !o.is_flonum() && o.truthy());
}

#[test]
fn collection_moves_and_keeps_what_is_reachable() {
    for &b in BACKINGS {
        let mut h = Heap::new(cfg(b, 0));
        h.new_string(ClassId::STRING, b"garbage");
        let s = h.new_string(ClassId::STRING, b"kept");
        let mut a = h.new_array(ClassId::ARRAY, &[s, fix(1), s]);
        let before = a;
        let mut c = h.start();
        c.forward(&mut a);
        assert!(c.reached(before) && !c.reached(s) && !c.reached(fix(1)));
        c.drain();
        assert!(c.reached(s));
        h.finish(c);
        assert_ne!(a, before);
        let e = h.array(a).unwrap();
        assert_eq!((e[0], e[1]), (e[2], fix(1)));
        assert_eq!(h.string(e[0]), Some(&b"kept"[..]));
        let mut n = 0;
        h.each_object(|_| n += 1);
        // The Array with its 3 elements and the String with its 8 bytes of block.
        assert_eq!((n, h.used(), h.stats.collections), (2, 64 + 48, 1));
        assert_eq!(h.stats.live_bytes, 112);
        // Again (the semispaces trade places; a fresh range once more).
        let mut c = h.start();
        c.forward(&mut a);
        h.finish(c);
        assert_eq!((h.used(), h.array(a).map(|e| h.string(e[2]).unwrap().to_vec())), (112, Some(b"kept".to_vec())));
    }
}

#[test]
fn plain_objects_slots_and_ext() {
    for &b in BACKINGS {
        for stress in [0, 1] {
            let mut m = Mini::new(cfg(b, stress));
            let o = m.heap.new_object(ClassId(50), 9 | SHAPE_FROZEN, 0);
            m.roots.push(o);
            assert_eq!(m.heap.slots(o), [Value::NIL; 3]);
            // Through `&Heap`, with a slice of the object's slots alive.
            let (h, s) = (&m.heap, m.heap.slots(o));
            let id = h.identity(o);
            assert_eq!((id, h.identity(o), s.len()), (1, 1, 3));
            for i in 0..3 {
                let s = m.new_string(&format!("iv{i}"));
                m.heap.slots_mut(m.roots[0])[i] = s;
            }
            // More slots than it has: out of line, with the bit in the shape.
            let o = m.roots[0];
            m.heap.grow_slots(o, 4);
            assert_eq!(m.heap.shape(o), 9 | SHAPE_FROZEN | SHAPE_EXT);
            assert_eq!(m.heap.slots(o).len(), 6);
            assert_eq!(m.heap.slots(o)[3..], [Value::NIL; 3]);
            m.heap.set_shape(o, 11);
            assert_eq!(m.heap.shape(o), 11 | SHAPE_EXT);
            m.heap.grow_slots(o, 40);
            assert_eq!(m.heap.slots(o).len(), 40);
            for i in 3..40 {
                let s = m.new_string(&format!("iv{i}"));
                m.heap.slots_mut(m.roots[0])[i] = s;
            }
            // A collection puts it back in line and reports its class and shape.
            m.collect();
            let o = m.roots[0];
            assert_eq!((m.heap.shape(o), m.heap.slots(o).len(), m.heap.class(o), m.heap.identity(o)), (11, 40, ClassId(50), id));
            for i in 0..40 {
                assert_eq!(m.heap.string(m.heap.slots(o)[i]), Some(format!("iv{i}").as_bytes()));
            }
            assert!(m.heap.take_slot_hints().contains(&(ClassId(50), 11)) && m.heap.take_slot_hints().is_empty());
            assert_eq!(m.heap.used(), Heap::object_bytes(40) + 40 * Heap::string_bytes(4));
            assert_eq!(m.heap.find_of_class(ClassId(50)), Some(o));
            assert_eq!(m.heap.find_of_class(ClassId(51)), None);
            // Another object gets the next identity.
            let p = m.heap.new_object(ClassId(50), 0, 3);
            assert_eq!(m.heap.identity(p), 2);
        }
    }
}

/// Growth, shrinking, `dup` and large payloads of an Array and a String, with garbage allocated
/// in between (docs/heap2.md 7 "Interior pointers").
fn payloads(c: Config) {
    // Elements: past 4 KiB (512).  Pieces "<i>": past 4 KiB of bytes after 300.
    let (n, pieces) = (sized(1200, 600), sized(2000, 1000));
    let mut m = Mini::new(c);
    let a = m.heap.new_array(ClassId::ARRAY, &[]);
    m.roots.push(a);
    assert_eq!((m.heap.array(a).unwrap().len(), m.heap.array_capacity(a)), (0, 0));
    for i in 0..n {
        let s = m.new_string(&format!("s{i}"));
        m.heap.array_push(m.roots[0], s);
        if i == 100 {
            assert_eq!(m.heap.large_blocks(), 0);
        }
    }
    let all = |m: &Mini, a: Value, n: usize| {
        let e = m.heap.array(a).unwrap();
        assert_eq!(e.len(), n);
        for (i, &s) in e.iter().enumerate() {
            assert_eq!(m.heap.string(s), Some(format!("s{i}").as_bytes()));
        }
    };
    all(&m, m.roots[0], n);
    // `n` elements are past 4 KiB: the block is large; the ones it outgrew go at a collection.
    assert!(m.heap.large_blocks() >= 1 && m.heap.array_capacity(m.roots[0]) >= n);
    m.collect();
    assert_eq!(m.heap.large_blocks(), 1);
    all(&m, m.roots[0], n);
    // `dup`: its own block.
    m.gc_point(Heap::array_bytes(n));
    let d = m.heap.array_dup(m.roots[0]);
    m.roots.push(d);
    m.heap.array_truncate(m.roots[0], 10);
    assert_eq!(m.heap.array_pop(m.roots[0]).map(|s| m.heap.string(s).unwrap().to_vec()), Some(b"s9".to_vec()));
    m.collect();
    assert_eq!(m.heap.large_blocks(), 2);
    all(&m, m.roots[0], 9);
    all(&m, m.roots[1], n);
    // A small `dup` of the shrunk one, a write to it, `extend`.
    let d = m.heap.array_dup(m.roots[0]);
    m.roots.push(d);
    m.heap.array_mut(d).unwrap()[0] = fix(42);
    m.heap.array_extend(d, &[fix(1), fix(2), fix(3)]);
    m.heap.array_reserve(d, 100);
    m.collect();
    all(&m, m.roots[0], 9);
    let d = m.heap.array(m.roots[2]).unwrap();
    assert_eq!((d.len(), d[0], d[11]), (12, fix(42), fix(3)));
    assert!(m.heap.array_capacity(m.roots[2]) >= 100);
    // Dead: the large blocks are freed.
    m.roots.clear();
    m.collect();
    assert_eq!((m.heap.large_blocks(), m.heap.used()), (0, 0));

    let s = m.heap.new_string_with_capacity(ClassId::STRING, 3);
    m.roots.push(s);
    let mut want = Vec::new();
    for i in 0..300 {
        let piece = format!("<{i}>");
        m.new_string("garbage");
        m.heap.string_extend(m.roots[0], piece.as_bytes());
        want.extend_from_slice(piece.as_bytes());
    }
    assert!(want.len() < LARGE_BYTES && m.heap.large_blocks() == 0);
    assert_eq!(m.heap.string(m.roots[0]), Some(&want[..]));
    for i in 300..pieces {
        let piece = format!("<{i}>");
        m.new_string("garbage");
        m.heap.string_extend(m.roots[0], piece.as_bytes());
        want.extend_from_slice(piece.as_bytes());
    }
    m.collect();
    assert!(want.len() >= LARGE_BYTES);
    assert_eq!((m.heap.large_blocks(), m.heap.string(m.roots[0])), (1, Some(&want[..])));
    assert!(m.heap.string_capacity(m.roots[0]) >= want.len());
    let d = m.heap.string_dup(m.roots[0]);
    m.roots.push(d);
    m.heap.string_truncate(m.roots[0], 5);
    m.heap.string_mut(m.roots[0]).unwrap()[0] = b'[';
    m.collect();
    assert_eq!((m.heap.string(m.roots[0]), m.heap.string(m.roots[1])), (Some(&b"[0><1"[..]), Some(&want[..])));
    m.roots.clear();
    m.collect();
    assert_eq!(m.heap.large_blocks(), 0);
}

#[test]
fn payloads_grow_shrink_dup_and_large() {
    for &b in BACKINGS {
        payloads(cfg(b, 0));
    }
}

#[test]
fn payloads_under_stress() {
    for &b in BACKINGS {
        payloads(cfg(b, 1));
    }
}

/// A step of a fixed pseudo-random sequence.
fn next(seed: &mut u64) -> usize {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    (*seed >> 33) as usize
}

/// Every method of `Buf` against the same call on a `Vec`, with collections in between; the
/// sizes go past `big` elements (a large block) and back (Arrays by step 506, Strings by 76:
/// Miri's step counts).
fn buf_model<T: Elem + PartialEq + std::fmt::Debug>(
    c: Config,
    make: fn(&mut Heap) -> Value,
    with: fn(&mut Heap, Value, &mut dyn FnMut(&mut Buf<T>)),
    read: fn(&Heap, Value) -> &[T],
    mk: fn(usize) -> T,
    key: fn(&T) -> u64,
    big: usize,
    steps: usize,
) {
    let mut m = Mini::new(c);
    let v = make(&mut m.heap);
    m.roots.push(v);
    let mut model: Vec<T> = Vec::new();
    let (mut seed, mut was_large, mut was_small_again) = (7u64, false, false);
    for step in 0..steps {
        let r = &mut seed;
        let (op, n) = (next(r) % 18, model.len());
        let at = if n == 0 { 0 } else { next(r) % n };
        let end = at + if n == at { 0 } else { next(r) % (n - at + 1) };
        // While small it mostly grows, past `big` it mostly shrinks.
        let chunk: Vec<T> = (0..next(r) % if n > big + big / 2 { 3 } else { big / 4 }).map(|i| mk(step + i)).collect();
        let x = mk(next(r));
        let mut out: Vec<T> = Vec::new();
        let mut want: Vec<T> = Vec::new();
        let (mo, o, ch) = (&mut model, &mut out, &chunk);
        with(&mut m.heap, m.roots[0], &mut |b: &mut Buf<T>| match op {
            0 => (b.push(x), mo.push(x)).0,
            1 => assert_eq!(b.pop(), mo.pop()),
            2 => (b.insert(at, x), mo.insert(at, x)).0,
            3 if n > 0 => assert_eq!(b.remove(at), mo.remove(at)),
            4 if n > big => (b.truncate(at), mo.truncate(at)).0,
            5 => (b.extend_from_slice(ch), mo.extend_from_slice(ch)).0,
            6 => (b.extend(ch.iter().copied()), mo.extend(ch.iter().copied())).0,
            7 => (b.extend(ch.iter()), mo.extend(ch.iter())).0,
            8 => (b.retain(|e| *e != x && key(e) > 7), mo.retain(|e| *e != x && key(e) > 7)).0,
            9 if n > big => (o.extend(b.split_off(at)), want.extend(mo.split_off(at))).0,
            10 => (o.extend(b.drain(at..end)), want.extend(mo.drain(at..end))).0,
            11 => (b.splice(at..end, ch.iter().copied()), drop(mo.splice(at..end, ch.iter().copied()))).0,
            12 => {
                let (t, u) = (b.take(), std::mem::take(mo));
                assert!(b.is_empty() && t == u);
                (b.set(t), *mo = u).0
            }
            13 => (b.resize(at + ch.len(), x), mo.resize(at + ch.len(), x)).0,
            14 => (b.dedup_by(|a, b| a == b), mo.dedup_by(|a, b| a == b)).0,
            15 => {
                b.reserve(ch.len());
                assert!(b.capacity() >= n + ch.len());
                (b.sort_by_key(key), mo.sort_by_key(key)).0
            }
            16 => {
                b.iter_mut().zip(mo.iter_mut()).for_each(|(a, b)| (*a, *b) = (x, x));
                let (mut k, mut l) = (0, 0);
                (&*b).into_iter().for_each(|_| k += 1);
                b.into_iter().for_each(|_| l += 1);
                assert_eq!((k, l), (n, n));
            }
            17 if n > 2 * big => (b.clear(), mo.clear(), o.extend(b.drain(..)), b.splice(.., [x]), mo.push(x)).0,
            _ => {}
        });
        assert_eq!(out, want, "step {step} op {op}");
        assert_eq!(read(&m.heap, m.roots[0]), &model[..], "step {step} op {op}");
        was_large |= model.len() > big && m.heap.large_blocks() > 0;
        was_small_again |= was_large && model.len() < big / 4;
        if step % 5 == 0 {
            m.new_string("garbage");
        }
        if step % 16 == 0 {
            m.collect();
            assert_eq!(read(&m.heap, m.roots[0]), &model[..], "step {step} after a collection");
            assert!(m.heap.large_blocks() <= 1);
        }
    }
    assert!(was_large && was_small_again, "the sequence did not grow past {big} and shrink");
    m.roots.clear();
    m.collect();
    assert_eq!((m.heap.large_blocks(), m.heap.used()), (0, 0));
}

fn array_buf_model(c: Config) {
    let big = LARGE_BYTES / 8;
    buf_model::<Value>(c, |h| h.new_array(ClassId::ARRAY, &[]), |h, v, f| h.with_array(v, |b| f(b)), |h, v| h.array(v).unwrap(), |i| fix(i as i64 % 64), |v| v.raw(), big, sized(4000, 600));
}

fn string_buf_model(c: Config) {
    buf_model::<u8>(c, |h| h.new_string(ClassId::STRING, b""), |h, v, f| h.with_string(v, |b| f(b)), |h, v| h.string(v).unwrap(), |i| (i % 64) as u8, |&b| b as u64, LARGE_BYTES, sized(4000, 150));
}

#[test]
fn buf_methods_as_a_vec() {
    for &b in BACKINGS {
        array_buf_model(cfg(b, 0));
        string_buf_model(cfg(b, 0));
    }
}

#[test]
fn buf_methods_under_stress() {
    for &b in BACKINGS {
        array_buf_model(cfg(b, 1));
        string_buf_model(cfg(b, 1));
    }
}

/// `new_string_filled`, `new_string_part`, `string_append` (to itself too) and `repeat_front`
/// against a `Vec`, for lengths around the short copies, the words and a large block.
#[test]
fn string_copies() {
    let lens: &[usize] = &[0, 1, 2, 3, 4, 7, 8, 9, 16, 17, 40, LARGE_BYTES - 1, LARGE_BYTES];
    let text = |n: usize, c: u8| (0..n).map(|i| c + (i % 23) as u8).collect::<Vec<u8>>();
    for &b in BACKINGS {
        let mut m = Mini::new(cfg(b, 0));
        m.roots = vec![Value::NIL; 3];
        for &n in lens {
            for &k in lens.iter().filter(|&&k| !cfg!(miri) || n < 100 || k < 100) {
                let (x, y) = (text(n, b'a'), text(k, b'A'));
                m.gc_point(Heap::string_bytes(n));
                m.roots[0] = m.heap.new_string(ClassId::STRING, &x);
                m.gc_point(Heap::string_bytes(k));
                m.roots[1] = m.heap.new_string(ClassId::STRING, &y);
                m.gc_point(Heap::string_bytes(n + k + 1));
                let (r, s) = (m.roots[0], m.roots[1]);
                let t = m.heap.new_string_filled(ClassId(60), n + k + 1, Tag::UTF8, |f| {
                    f.string(r);
                    f.bytes(b"-");
                    f.string(s);
                });
                m.roots[2] = t;
                let mut want = [&x[..], b"-", &y].concat();
                assert_eq!((m.heap.string(t), m.heap.class(t)), (Some(&want[..]), ClassId(60)));
                m.gc_point(Heap::string_bytes(n));
                let part = m.heap.new_string_part(ClassId::STRING, m.roots[2], 1, n + 1, true);
                assert_eq!(m.heap.string(part), Some(&want[1..n + 1]));
                m.heap.string_append(m.roots[2], m.roots[1], Tag::UTF8);
                want.extend_from_slice(&y);
                m.heap.string_append(m.roots[2], m.roots[2], Tag::UTF8);
                want.extend_from_within(..);
                m.heap.with_string(m.roots[2], |b| b.repeat_front(n));
                want.extend_from_within(..n);
                m.collect();
                assert_eq!(m.heap.string(m.roots[2]), Some(&want[..]));
                assert_eq!((m.heap.string(m.roots[0]), m.heap.string(m.roots[1])), (Some(&x[..]), Some(&y[..])));
            }
        }
        // Too few and too many bytes, a range past the end, what is no String.
        let s = m.heap.new_string(ClassId::STRING, b"abc");
        let a = m.heap.new_array(ClassId::ARRAY, &[]);
        let fails = |m: &mut Mini, f: &mut dyn FnMut(&mut Heap)| assert!(catch_unwind(AssertUnwindSafe(|| f(&mut m.heap))).is_err());
        fails(&mut m, &mut |h| _ = h.new_string_filled(ClassId::STRING, 4, Tag::UTF8, |f| f.string(s)));
        fails(&mut m, &mut |h| _ = h.new_string_filled(ClassId::STRING, 2, Tag::UTF8, |f| f.string(s)));
        fails(&mut m, &mut |h| _ = h.new_string_filled(ClassId::STRING, 2, Tag::UTF8, |f| f.bytes(b"abc")));
        fails(&mut m, &mut |h| _ = h.new_string_filled(ClassId::STRING, 0, Tag::UTF8, |f| f.string(a)));
        fails(&mut m, &mut |h| _ = h.new_string_part(ClassId::STRING, s, 1, 4, true));
        fails(&mut m, &mut |h| h.string_append(s, a, Tag::UTF8));
        fails(&mut m, &mut |h| h.string_append(a, s, Tag::UTF8));
        fails(&mut m, &mut |h| h.with_string(s, |b| b.repeat_front(4)));
        // Lengths whose bytes wrap: no small block for them.
        for n in [usize::MAX, usize::MAX - 7, usize::MAX - 8, 1 << 63] {
            fails(&mut m, &mut |h| _ = h.new_string_filled(ClassId::STRING, n, Tag::UTF8, |f| f.string(s)));
            fails(&mut m, &mut |h| _ = h.new_string_with_capacity(ClassId::STRING, n));
            fails(&mut m, &mut |h| _ = h.new_array_with_capacity(ClassId::ARRAY, n / 8 + 1));
            fails(&mut m, &mut |h| h.with_string(s, |b| b.resize(n, 0)));
        }
        assert_eq!(m.heap.string(s), Some(&b"abc"[..]));
    }
}

/// Growth inside `with_array` is not a GC point: what the closure pushes is current when it
/// returns, and the elements are traced from the new block (a large one too).
#[test]
fn buf_growth_and_collections() {
    for &b in BACKINGS {
        // Under Miri a collection at every allocation would copy 280 Strings 560 times.
        for stress in [0, sized(1, 16) as u64] {
            let mut m = Mini::new(cfg(b, stress));
            let a = m.heap.new_array(ClassId::ARRAY, &[]);
            m.roots.push(a);
            // Past 512 elements (2 a round) the block is large.
            let n = sized(1500, 280);
            for i in 0..n {
                let s = m.new_string(&format!("s{i}"));
                let before = m.heap.stats.collections;
                let len = m.heap.with_array(m.roots[0], |a| {
                    a.push(s);
                    a.push(fix(i as i64));
                    a.reserve(3);
                    a.len()
                });
                assert_eq!((len, m.heap.stats.collections), (2 * i + 2, before));
            }
            m.collect();
            let a = m.heap.array(m.roots[0]).unwrap();
            assert_eq!((a.len(), m.heap.large_blocks()), (2 * n, 1));
            for i in 0..n {
                assert_eq!((m.heap.string(a[2 * i]), a[2 * i + 1]), (Some(format!("s{i}").as_bytes()), fix(i as i64)));
            }
            // A String through its view, and a frozen one: the heap does not look at the bit.
            let s = m.new_string("");
            m.heap.set_shape(s, SHAPE_FROZEN);
            m.roots.push(s);
            for i in 0..n {
                m.new_string("garbage");
                m.heap.with_string(m.roots[1], |b| b.extend_from_slice(format!("<{i}>").as_bytes()));
            }
            m.collect();
            let want: String = (0..n).map(|i| format!("<{i}>")).collect();
            assert_eq!((m.heap.string(m.roots[1]), m.heap.shape(m.roots[1])), (Some(want.as_bytes()), SHAPE_FROZEN | SHAPE_SIDE));
            assert!(catch_unwind(AssertUnwindSafe(|| m.heap.with_array(m.roots[1], |a| a.len()))).is_err());
        }
    }
}

fn proc_data(self_v: Value, env: Value, outer: Value) -> ProcData {
    ProcData { self_v, env, outer, home: u64::MAX, func: FuncId(3), method: Some((ClassId(60), Sym(4))), cref: 5, brk: 6, sym: Some(crate::insn::SymKey::new(Sym(7))), lambda: true, place: 0, self_class: crate::vm::NO_CLASS }
}

#[test]
fn environments_and_inline_kinds() {
    for &b in BACKINGS {
        let mut m = Mini::new(cfg(b, 0));
        let outer = m.heap.new_env(ClassId::ENV, Value::NIL, 2);
        m.roots.push(outer);
        let s = m.new_string("x");
        m.heap.env_vars_mut(m.roots[0])[1] = s;
        let inner = m.heap.new_env(ClassId::ENV, m.roots[0], 0);
        let f = m.heap.new_float(ClassId::FLOAT, 1e300);
        let r = m.heap.new_range(ClassId::RANGE, f, inner, true);
        let p = m.heap.new_proc(ClassId::PROC, &proc_data(r, inner, Value::NIL));
        m.roots[0] = p;
        m.collect();
        let p = m.roots[0];
        let d = *m.heap.proc(p).unwrap();
        assert_eq!((d.home, d.func, d.method, d.cref, d.brk, d.sym, d.lambda, d.outer), (u64::MAX, FuncId(3), Some((ClassId(60), Sym(4))), 5, 6, Some(crate::insn::SymKey::new(Sym(7))), true, Value::NIL));
        let (begin, end, excl) = m.heap.range(d.self_v).unwrap();
        assert_eq!((m.heap.float(begin), end, excl), (Some(1e300), d.env, true));
        assert_eq!((m.heap.shape(begin), m.heap.shape(d.self_v), m.heap.shape(p)), (SHAPE_FROZEN | SHAPE_SIDE, SHAPE_FROZEN | SHAPE_SIDE, SHAPE_SIDE));
        let outer = m.heap.env_parent(d.env);
        assert_eq!(m.heap.env_vars(d.env).len(), 0);
        assert_eq!((m.heap.env_vars(outer)[0], m.heap.string(m.heap.env_vars(outer)[1])), (Value::NIL, Some(&b"x"[..])));
        assert_eq!((m.heap.float(p), m.heap.range(p), m.heap.array(p), m.heap.string(fix(1)), m.heap.fiber(p)), (None, None, None, None, None));
        assert!(m.heap.method(p).is_none() && m.heap.binding(p).is_none() && m.heap.proc(d.env).is_none() && m.heap.proc(fix(1)).is_none());
        assert!(m.heap.is_a(p, Kind::Proc) && !m.heap.is_a(p, Kind::Plain) && !m.heap.is_a(Value::NIL, Kind::Proc) && m.heap.kind(d.env) == Kind::Env);
        let q = m.heap.proc_mut(p).unwrap();
        (q.outer, q.brk) = (fix(5), 9);
        m.heap.set_env_parent(d.env, Value::NIL);
        m.collect();
        // The outer environment is not reachable any more: Proc, Range, Float, the inner one.
        assert_eq!(m.heap.used(), Heap::inline_bytes::<ProcData>() + Heap::RANGE_BYTES + Heap::FLOAT_BYTES + Heap::env_bytes(0));
        assert_eq!((m.heap.len(), m.heap.is_empty()), (4, false));
        let d = m.heap.proc(m.roots[0]).unwrap();
        assert_eq!((d.outer, d.brk, d.lambda), (fix(5), 9, true));
    }
}

/// A Method, a Binding and a Fiber: their values are traced, the rest is copied as it is.
#[test]
fn method_binding_fiber() {
    fn builtin(_: &mut crate::vm::Vm, _: crate::vm::Args) -> crate::vm::Result { unreachable!() }
    for &b in BACKINGS {
        for stress in [0, 1] {
            let mut m = Mini::new(cfg(b, stress));
            let recv = m.new_string("recv");
            m.roots.push(recv);
            m.gc_point(Heap::inline_bytes::<MethodData>());
            // One pointer for both sides: Miri gives a function another address each time it is taken.
            let f0: crate::vm::Builtin = builtin;
            let entry = crate::vm::Method::Builtin(f0, -1, ClassId(70), Sym(8));
            let me = m.heap.new_method(ClassId::METHOD, &MethodData { recv: m.roots[0], entry, at: 0, owner: ClassId(71), mid: Sym(9), from: ClassId(72) });
            m.roots[0] = me;
            for (i, name) in ["env", "self", "blk"].iter().enumerate() {
                let s = m.new_string(name);
                m.roots.push(s);
                assert_eq!(m.roots.len(), i + 2);
            }
            m.gc_point(Heap::inline_bytes::<BindingData>());
            let bi = m.heap.new_binding(ClassId::OBJECT, &BindingData { env: m.roots[1], self_v: m.roots[2], blk: m.roots[3], home: 1, func: FuncId(2), cref: 3, method: None, file: 4, line: 5 });
            m.roots.truncate(1);
            m.roots.push(bi);
            m.gc_point(Heap::FIBER_BYTES);
            let fi = m.heap.new_fiber(ClassId::FIBER, 0xdead_beef);
            m.roots.push(fi);
            for _ in 0..3 {
                m.new_string("garbage");
                m.collect();
            }
            let d = m.heap.method(m.roots[0]).unwrap();
            assert_eq!((m.heap.string(d.recv), d.at, d.owner, d.mid, d.from), (Some(&b"recv"[..]), 0, ClassId(71), Sym(9), ClassId(72)));
            assert!(matches!(d.entry, crate::vm::Method::Builtin(f, -1, ClassId(70), Sym(8)) if std::ptr::fn_addr_eq(f, f0)));
            let d = m.heap.binding(m.roots[1]).unwrap();
            assert_eq!((m.heap.string(d.env), m.heap.string(d.self_v), m.heap.string(d.blk)), (Some(&b"env"[..]), Some(&b"self"[..]), Some(&b"blk"[..])));
            assert_eq!((d.home, d.func, d.cref, d.method, d.file, d.line), (1, FuncId(2), 3, None, 4, 5));
            m.heap.binding_mut(m.roots[1]).unwrap().blk = Value::NIL;
            assert_eq!((m.heap.fiber(m.roots[2]), m.heap.fiber(m.roots[1]), m.heap.class(m.roots[2])), (Some(0xdead_beef), None, ClassId::FIBER));
            m.collect();
            assert_eq!(m.heap.used(), Heap::inline_bytes::<MethodData>() + Heap::inline_bytes::<BindingData>() + Heap::FIBER_BYTES + Heap::string_bytes(4) + Heap::string_bytes(3) + Heap::string_bytes(4));
        }
    }
}

/// docs/heap2.md 6.4.1: a plain object's slots by index.
#[test]
fn slots_by_index_of_a_plain_object() {
    for &b in BACKINGS {
        for stress in [0, 1] {
            let mut m = Mini::new(cfg(b, stress));
            let o = m.heap.new_object(ClassId(50), 0, 0);
            m.roots.push(o);
            for i in 0..3 {
                assert!(!m.heap.push_slot(m.roots[0], i, fix(i as i64)));
            }
            // The 4th: out of line, and the caller is told.
            let s = m.new_string("iv3");
            assert!(m.heap.push_slot(m.roots[0], 3, s));
            assert!(m.heap.push_slot(m.roots[0], 4, fix(4)));
            let o = m.roots[0];
            m.heap.set_shape(o, 5 | SHAPE_FROZEN);
            assert_eq!((m.heap.shape(o), m.heap.slots(o).len()), (5 | SHAPE_FROZEN | SHAPE_EXT, 6));
            // `dup`: the slots and the shape without the frozen bit, with the copy's own place.
            m.gc_point(Heap::object_bytes(0));
            let d = m.heap.new_object(ClassId(50), 0, 0);
            m.heap.copy_slots(m.roots[0], d);
            m.roots.push(d);
            assert_eq!((m.heap.shape(d), m.heap.slots(d).len()), (5 | SHAPE_EXT, 6));
            // Into a copy with room: in line.
            m.gc_point(Heap::object_bytes(8));
            let d = m.heap.new_object(ClassId(50), 0, 8);
            m.heap.slots_mut(d)[7] = fix(7);
            m.heap.copy_slots(m.roots[0], d);
            m.roots.push(d);
            assert_eq!((m.heap.shape(d), m.heap.slots(d).len(), m.heap.slots(d)[7]), (5, 8, Value::NIL));
            m.collect();
            for &o in &m.roots {
                let s = m.heap.slots(o);
                assert_eq!((s[0], s[1], s[2], m.heap.string(s[3]), s[4], s[5]), (fix(0), fix(1), fix(2), Some(&b"iv3"[..]), fix(4), Value::NIL));
            }
            assert_eq!(m.heap.shape(m.roots[0]), 5 | SHAPE_FROZEN);
            // Slot 1 of the 5 in use goes: the others move down, the last is nil.
            let o = m.roots[1];
            assert_eq!(m.heap.remove_slot(o, 1, 5), fix(1));
            let s = m.heap.slots(o);
            assert_eq!((s[0], s[1], m.heap.string(s[2]), s[3], s[4]), (fix(0), fix(2), Some(&b"iv3"[..]), fix(4), Value::NIL));
            assert_eq!(m.heap.remove_slot(o, 3, 4), fix(4));
            assert_eq!(m.heap.slots(o)[3], Value::NIL);
            assert_eq!(m.heap.side_objects(), 0);
        }
    }
}

/// docs/heap2.md 6.4.1: the instance variables of an object that is not plain.
#[test]
fn side_table() {
    for &b in BACKINGS {
        for stress in [0, 1] {
            let mut m = Mini::new(cfg(b, stress));
            let s = m.new_string("with ivars");
            m.roots.push(s);
            // Every kind but Plain has the bit from the start, with or without instance variables.
            assert_eq!((m.heap.shape(s), m.heap.slots(s).len(), m.heap.slots_mut(s).len(), m.heap.side_objects()), (SHAPE_SIDE, 0, 0, 0));
            m.heap.set_shape(s, 3 | SHAPE_FROZEN);
            assert_eq!(m.heap.shape(s), 3 | SHAPE_FROZEN | SHAPE_SIDE);
            for i in 0..3 {
                let x = m.new_string(&format!("iv{i}"));
                assert!(!m.heap.push_slot(m.roots[0], i, x));
            }
            assert_eq!(m.heap.side_objects(), 1);
            // An entry that only another entry's value reaches (and that refers to its own
            // object), and a dead one.
            m.gc_point(Heap::array_bytes(0));
            let a = m.heap.new_array(ClassId::ARRAY, &[]);
            m.heap.push_slot(a, 0, a);
            m.roots.push(a);
            let x = m.new_string("deep");
            m.heap.push_slot(m.roots[1], 1, x);
            let a = m.roots[1];
            m.heap.push_slot(m.roots[0], 3, a);
            m.roots.truncate(1);
            m.gc_point(Heap::FLOAT_BYTES);
            let dead = m.heap.new_float(ClassId::FLOAT, 1.5);
            m.heap.push_slot(dead, 0, fix(1));
            m.new_string("garbage");
            m.collect();
            m.collect();
            let s = m.roots[0];
            assert_eq!(m.heap.side_objects(), 2);
            assert_eq!((m.heap.string(s), m.heap.slots(s).len(), m.heap.shape(s)), (Some(&b"with ivars"[..]), 4, 3 | SHAPE_FROZEN | SHAPE_SIDE));
            for i in 0..3 {
                assert_eq!(m.heap.string(m.heap.slots(s)[i]), Some(format!("iv{i}").as_bytes()));
            }
            let a = m.heap.slots(s)[3];
            assert_eq!((m.heap.slots(a)[0], m.heap.string(m.heap.slots(a)[1]), m.heap.array(a).map(|e| e.len())), (a, Some(&b"deep"[..]), Some(0)));
            m.heap.slots_mut(s)[1] = fix(11);
            // `dup` of one with and of one without.
            m.gc_point(Heap::string_bytes(16));
            let d = m.heap.string_dup(m.roots[0]);
            m.heap.copy_slots(m.roots[0], d);
            m.roots.push(d);
            assert_eq!((m.heap.shape(d), m.heap.slots(d).len(), m.heap.slots(d)[1], m.heap.side_objects()), (3 | SHAPE_SIDE, 4, fix(11), 3));
            let plain = m.new_string("no ivars");
            m.heap.copy_slots(plain, m.roots[1]);
            assert_eq!((m.heap.shape(m.roots[1]), m.heap.slots(m.roots[1]).len(), m.heap.side_objects()), (SHAPE_SIDE, 0, 2));
            // Removing: the others move down; the last one takes the entry with it.
            let s = m.roots[0];
            assert_eq!(m.heap.remove_slot(s, 1, 4), fix(11));
            assert_eq!((m.heap.slots(s).len(), m.heap.string(m.heap.slots(s)[1])), (3, Some(&b"iv2"[..])));
            for n in (1..=3).rev() {
                m.heap.remove_slot(s, 0, n);
            }
            assert_eq!(m.heap.slots(s).len(), 0);
            m.collect();
            assert_eq!((m.heap.side_objects(), m.heap.used()), (0, 2 * Heap::string_bytes(10)));
        }
    }
}

/// A caller's own loop (`Fibers::trace`, `trace_weak`): `drain` returns with the entries of
/// what was reached traced.
#[test]
fn side_table_in_a_weak_pass() {
    let mut m = Mini::new(cfg(Backing::Alloc, 0));
    let (a, b) = (m.heap.new_array(ClassId::ARRAY, &[]), m.heap.new_array(ClassId::ARRAY, &[]));
    let (x, y) = (m.new_string("x"), m.new_string("y"));
    m.heap.push_slot(a, 0, b);
    m.heap.push_slot(b, 0, x);
    let weak = m.heap.new_array(ClassId::ARRAY, &[]);
    m.heap.push_slot(weak, 0, y);
    let mut c = m.heap.start();
    let mut root = a;
    c.forward(&mut root);
    c.drain();
    assert!(c.reached(b) && c.reached(x) && !c.reached(weak) && !c.reached(y));
    // Reached later: its entry is traced by the next `drain`.
    let mut w = weak;
    c.forward(&mut w);
    assert!(!c.reached(y));
    c.drain();
    assert!(c.reached(y));
    m.heap.finish(c);
    assert_eq!((m.heap.side_objects(), m.heap.string(m.heap.slots(w)[0])), (3, Some(&b"y"[..])));
    assert_eq!(m.heap.string(m.heap.slots(m.heap.slots(root)[0])[0]), Some(&b"x"[..]));
}

struct Table {
    vals: Vec<Value>,
    drops: Rc<Cell<u32>>,
}

impl External for Table {
    const KIND: Kind = Kind::Hash;
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.vals.iter_mut().for_each(f) }
    fn bytes(&self) -> usize { self.vals.capacity() * 8 }
}

impl Drop for Table {
    fn drop(&mut self) { self.drops.set(self.drops.get() + 1) }
}

struct Other;

impl External for Other {
    const KIND: Kind = Kind::Hash;
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
    fn bytes(&self) -> usize { 0 }
}

struct Big(u64);

impl External for Big {
    const KIND: Kind = Kind::Bignum;
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
    fn bytes(&self) -> usize { 0 }
}

#[test]
fn external_payloads() {
    for &b in BACKINGS {
        for stress in [0, 1] {
            let drops = Rc::new(Cell::new(0));
            let mut m = Mini::new(cfg(b, stress));
            let s = m.new_string("in the table");
            let t = m.heap.new_external(ClassId::HASH, Box::new(Table { vals: vec![fix(1), s], drops: drops.clone() }));
            m.roots.push(t);
            m.heap.new_external(ClassId::HASH, Box::new(Table { vals: vec![], drops: drops.clone() }));
            let n = m.heap.new_external(ClassId::OBJECT, Box::new(Big(77)));
            assert_eq!((m.heap.external_objects(), m.heap.external::<Big>(n).map(|b| b.0)), (3, Some(77)));
            assert!(m.heap.external::<Big>(t).is_none() && m.heap.external::<Other>(t).is_none() && m.heap.external::<Table>(n).is_none());
            for _ in 0..3 {
                m.new_string("garbage");
                m.collect();
                // The unreachable ones were dropped, once; the kept one's values were traced.
                assert_eq!((drops.get(), m.heap.external_objects()), (1, 1));
                let t = m.roots[0];
                let v = m.heap.external::<Table>(t).unwrap().vals.clone();
                assert_eq!((v[0], m.heap.string(v[1])), (fix(1), Some(&b"in the table"[..])));
                assert_eq!(m.heap.stats.live_bytes, 24 + Heap::string_bytes(12) + size_of::<Table>() + 16);
            }
            m.heap.external_mut::<Table>(m.roots[0]).unwrap().vals.push(Value::NIL);
            assert_eq!(m.heap.external::<Table>(m.roots[0]).unwrap().vals.len(), 3);
            let two = catch_unwind(AssertUnwindSafe(|| m.heap.new_external(ClassId::HASH, Box::new(Other))));
            assert!(two.is_err());
            drop(m);
            assert_eq!(drops.get(), 2);
        }
    }
}

/// The payload types of the interpreter (data.rs), and what the collector tells sclass_gc.rs
/// of a copied object (`Collector::class_refs`).
#[test]
fn the_vm_payloads_and_class_refs() {
    for &b in BACKINGS {
        for stress in [0, 1] {
            let mut m = Mini::new(cfg(b, stress));
            for name in ["default", "jump"] {
                let s = m.new_string(name);
                m.roots.push(s);
            }
            m.gc_point(Heap::EXTERNAL_BYTES);
            let mut table = RHash::default();
            table.default = m.roots[0];
            let h = m.heap.new_external(ClassId::HASH, Box::new(table));
            m.roots[0] = h;
            m.gc_point(Heap::EXTERNAL_BYTES);
            let place = Place { func: None, method: Some((ClassId(80), Sym(1))), at: (2, 3) };
            let e = m.heap.new_external(ClassId::EXCEPTION, Box::new(ExceptionData { msg: "boom".into(), enc: Enc::UTF8, raw: None, backtrace: vec![place; 2], jump: Some(Jump { kind: JumpKind::Break, tag: 9, value: m.roots[1] }) }));
            m.roots[1] = e;
            m.gc_point(Heap::EXTERNAL_BYTES);
            let n = m.heap.new_external(ClassId::INTEGER, Box::new(BigInt { neg: true, mag: vec![1, 2, 3] }));
            m.roots.push(n);
            // An Integer is frozen from the start; an exception takes instance variables.
            let (h, e) = (m.roots[0], m.roots[1]);
            assert_eq!((m.heap.shape(n), m.heap.shape(e), m.heap.kind(n), m.heap.kind(h)), (SHAPE_FROZEN | SHAPE_SIDE, SHAPE_SIDE, Kind::Bignum, Kind::Hash));
            let s = m.new_string("ivar");
            m.heap.push_slot(m.roots[1], 0, s);
            m.gc_point(Heap::inline_bytes::<ProcData>());
            let p = m.heap.new_proc(ClassId::PROC, &proc_data(m.roots[0], m.roots[1], m.roots[2]));
            m.roots.truncate(0);
            m.roots.push(p);

            let mut c = m.heap.start();
            c.forward(&mut m.roots[0]);
            c.drain();
            let mut seen = Vec::new();
            c.each_copied(None, |v| {
                seen.push(match c.class_refs(v) {
                    ClassRefs::None => format!("{:?}", c.class(v)),
                    ClassRefs::Proc(p) => format!("proc {:?} {}", p.method, p.cref),
                    ClassRefs::Exception(e) => format!("exception {:?}", e.backtrace.iter().map(|p| p.method.unwrap().0).collect::<Vec<_>>()),
                    ClassRefs::Method(_) | ClassRefs::Binding(_) => unreachable!(),
                })
            });
            seen.sort();
            assert_eq!(seen, ["ClassId(2)", "ClassId(22)", "ClassId(22)", "ClassId(22)", "ClassId(30)", "exception [ClassId(80), ClassId(80)]", "proc Some((ClassId(60), Sym(4))) 5"]);
            m.heap.finish(c);

            let d = *m.heap.proc(m.roots[0]).unwrap();
            let h = m.heap.external::<RHash>(d.self_v).unwrap();
            assert_eq!((m.heap.string(h.default), h.default_proc, h.len()), (Some(&b"default"[..]), Value::NIL, 0));
            let e = m.heap.external::<ExceptionData>(d.env).unwrap();
            assert_eq!((e.msg.as_str(), e.backtrace.len(), e.jump.map(|j| (j.kind, j.tag, m.heap.string(j.value)))), ("boom", 2, Some((JumpKind::Break, 9, Some(&b"jump"[..])))));
            assert_eq!(m.heap.string(m.heap.slots(d.env)[0]), Some(&b"ivar"[..]));
            let n = m.heap.external::<BigInt>(d.outer).unwrap();
            assert_eq!((n.neg, &n.mag[..]), (true, &[1, 2, 3][..]));
            assert!(m.heap.external::<RHash>(d.outer).is_none() && m.heap.external::<BigInt>(d.env).is_none());
            m.heap.external_mut::<ExceptionData>(d.env).unwrap().msg.push('!');
            assert_eq!(m.heap.external::<ExceptionData>(d.env).unwrap().msg, "boom!");
            assert_eq!((m.heap.external_objects(), m.heap.side_objects()), (3, 1));
            m.roots.clear();
            m.collect();
            assert_eq!((m.heap.external_objects(), m.heap.side_objects(), m.heap.used()), (0, 0, 0));
        }
    }
}

#[test]
fn threshold_charge_and_request() {
    let mut m = Mini::new(cfg(Backing::Semispaces, 0));
    assert!(!m.heap.due(64) && m.heap.due((64 << 10) + 8) && !m.heap.stressed());
    // Below the minimum nothing is due; past it one collection, and the threshold is the minimum again.
    for _ in 0..1024 {
        assert!(!m.heap.due(64));
        m.heap.new_array(ClassId::ARRAY, &[fix(1), fix(2), fix(3)]);
    }
    assert!(m.heap.due(64));
    assert_eq!(m.heap.stats().total_bytes, 64 << 10);
    m.collect();
    assert_eq!((m.heap.used(), m.heap.stats.collections, m.heap.stats.live_bytes, m.heap.stats.total_bytes), (0, 1, 0, 64 << 10));
    // What Rust payloads charge counts as allocated.
    m.heap.charge(60 << 10);
    assert!(!m.heap.due(4 << 10) && m.heap.due((4 << 10) + 8));
    m.heap.request_collection();
    assert!(m.heap.due(0));
    // Not collecting is allowed: the allocation goes past the limit (growth, the one after a collection).
    let a = m.heap.new_array(ClassId::ARRAY, &[]);
    m.roots.push(a);
    m.collect();
    assert!(!m.heap.due(64) && m.heap.array(m.roots[0]).is_some());
    // The threshold follows the live bytes: twice of them.
    let n = sized(4000, 1000);
    for i in 0..n {
        let s = m.heap.new_string(ClassId::STRING, format!("{i:040}").as_bytes());
        m.heap.array_push(m.roots[0], s);
    }
    m.collect();
    let live = m.heap.stats.live_bytes;
    assert!(live > n * 80 && m.heap.used() + LARGE_BYTES < live);
    assert!(!m.heap.due(2 * live - 64) && m.heap.due(2 * live + 8));

    // Stress: every `stress` allocations.
    let mut m = Mini::new(cfg(Backing::Semispaces, 3));
    assert!(m.heap.stressed());
    for _ in 0..30 {
        m.new_array3(fix(1), fix(2), fix(3));
    }
    assert_eq!(m.heap.stats.collections, 9);
}

#[test]
fn copied_objects_and_class_marks() {
    let mut h = Heap::new(cfg(Backing::Semispaces, 0));
    let inner = h.new_array(ClassId::ARRAY, &[Value::class(ClassId(60)), fix(1)]);
    let mut o = h.new_object(ClassId(61), 0, 3);
    h.slots_mut(o)[0] = inner;
    h.slots_mut(o)[1] = Value::class(ClassId(62));
    let mut c = h.start();
    c.class_marks = vec![false; 64];
    let mut root_class = Value::class(ClassId(63));
    c.forward(&mut root_class);
    c.forward(&mut o);
    let mut seen = Vec::new();
    let pos = c.each_copied(None, |v| seen.push(c.class(v)));
    assert_eq!(seen, [ClassId(61)]);
    c.drain();
    c.each_copied(Some(pos), |v| seen.push(c.class(v)));
    assert_eq!(seen, [ClassId(61), ClassId::ARRAY]);
    let marked: Vec<usize> = (0..64).filter(|&i| c.class_marks[i]).collect();
    assert_eq!(marked, [60, 62, 63]);
    h.finish(c);
    assert_eq!(h.array(h.slots(o)[0]).unwrap()[1], fix(1));
}

#[test]
fn stale_references_are_caught_by_the_asserts() {
    if !CHECK {
        return;
    }
    for &b in BACKINGS {
        let mut m = Mini::new(cfg(b, 0));
        let a = m.heap.new_array(ClassId::ARRAY, &[fix(1)]);
        m.roots.push(a);
        m.collect();
        // A root from before the collection.
        let mut c = m.heap.start();
        let mut stale = a;
        let r = catch_unwind(AssertUnwindSafe(|| c.forward(&mut stale)));
        assert!(r.unwrap_err().downcast_ref::<String>().unwrap().contains("a stale root"));
        // A use: where the memory does not fault, the accessor's range assert.
        if b != Backing::FreshRanges {
            let r = catch_unwind(AssertUnwindSafe(|| m.heap.array(a).map(|e| e.len())));
            assert!(r.unwrap_err().downcast_ref::<String>().unwrap().contains("a stale reference"));
        }
    }
    let m = Mini::new(cfg(Backing::Alloc, 0));
    assert!(catch_unwind(AssertUnwindSafe(|| m.heap.class(fix(1)))).is_err());
}

/// What a STRESS run relies on (docs/heap2.md 6.7): every collection moves every object, and
/// the space it left is poisoned on request, whatever the build.
#[test]
fn every_collection_moves_and_poisons() {
    for &b in BACKINGS {
        if b == Backing::FreshRanges {
            continue;
        }
        let mut m = Mini::new(Config { poison: true, ..cfg(b, 1) });
        let o = m.heap.new_object(ClassId(50), 0, 0);
        m.roots.push(o);
        let mut seen = o;
        for i in 0..8 {
            // Stress: each allocation collects, and the object is not where it was.
            let s = m.new_string("x");
            m.heap.slots_mut(m.roots[0])[0] = s;
            assert_eq!(m.heap.stats.collections, i + 1);
            assert_ne!(seen, m.roots[0]);
            seen = m.roots[0];
        }
        let (stale, old) = (m.roots[0], m.heap.used());
        m.collect();
        for a in (stale.addr()..stale.addr() + old).step_by(8) {
            assert_eq!(super::object::rd::<u64>(a), POISON);
        }
        assert_eq!(m.heap.string(m.heap.slots(m.roots[0])[0]), Some(&b"x"[..]));
        // Without the range asserts (a release build), a stale reference reads no object.
        if !CHECK {
            assert!(m.heap.array(stale).is_none() && m.heap.proc(stale).is_none() && !m.heap.is_a(stale, Kind::Plain));
            assert!(catch_unwind(AssertUnwindSafe(|| m.heap.kind(stale))).is_err());
            assert!(catch_unwind(AssertUnwindSafe(|| m.heap.slots(stale)[0])).is_err());
        }
    }
}

/// Runs this test binary again for one ignored test, which is expected to die: (signal, stderr).
fn child(test: &str, collections: u64) -> (Option<i32>, String) {
    use std::os::unix::process::ExitStatusExt;
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("heap::tests::{test}"), "--ignored", "--nocapture", "--test-threads=1"])
        .env("HEAP2_CHILD", collections.to_string())
        .output()
        .unwrap();
    (out.status.signal(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn in_child() -> Option<u64> { std::env::var("HEAP2_CHILD").ok().and_then(|n| n.parse().ok()) }

/// The child of `stale_reference_faults`: follows a reference that was not a root, after
/// `HEAP2_CHILD` collections more.
#[test]
#[ignore]
fn child_stale() {
    let Some(n) = in_child() else { return };
    let c = cfg(Backing::FreshRanges, 0);
    assert!(init_checks(&c) && init_checks(&c));
    let mut m = Mini::new(c);
    m.collect();
    let a = m.heap.new_array(ClassId::ARRAY, &[fix(1)]);
    for _ in 0..n {
        m.heap.new_array(ClassId::ARRAY, &[fix(1)]);
        m.collect();
    }
    eprintln!("len {:?}", m.heap.array(a).map(|e| e.len()));
}

/// The child of `other_faults_stay`: a stack overflow with the heap's handler installed.
#[test]
#[ignore]
fn child_overflow() {
    if in_child().is_none() {
        return;
    }
    assert!(init_checks(&cfg(Backing::FreshRanges, 0)));
    let _m = Mini::new(cfg(Backing::FreshRanges, 0));
    fn deep(n: u64) -> u64 {
        let pad = std::hint::black_box([n; 64]);
        if n == 0 { 0 } else { std::hint::black_box(deep(n - 1) + pad[1]) }
    }
    eprintln!("depth {}", deep(u64::MAX));
}

#[test]
fn stale_reference_faults() {
    if cfg!(miri) {
        return;
    }
    let (signal, err) = child("child_stale", 1);
    assert_eq!(signal, Some(6), "{err}");
    assert!(err.contains("garuby: a stale reference 0x") && err.contains(" of collection 1 (now 2): not rooted across a GC?") && !err.contains("len "), "{err}");
    // The handler names the last 63 ranges; an older one is "before".
    let (signal, err) = child("child_stale", 63);
    assert!(signal == Some(6) && err.contains(" of collection 1 (now 64)"), "{err}");
    let (signal, err) = child("child_stale", 64);
    assert!(signal == Some(6) && err.contains(" of a collection before 2 (now 65)"), "{err}");
}

#[test]
fn other_faults_stay() {
    if cfg!(miri) {
        return;
    }
    let (signal, err) = child("child_overflow", 0);
    // std's handler still gets a stack overflow (it prints and aborts).
    assert!(signal == Some(6) && err.contains("has overflowed its stack") && !err.contains("stale"), "{signal:?} {err}");
}

/// A fiber (fiber_os.rs) that follows a stale reference, or runs off its stack.
struct OnFiber {
    stacks: Vec<crate::fiber_os::Stack<OnFiber>>,
    mini: Mini,
    stale: Option<Value>,
}

impl crate::fiber_os::Host for OnFiber {
    fn stack(&mut self, i: usize) -> &mut crate::fiber_os::Stack<Self> { &mut self.stacks[i] }
    fn fiber_main(&mut self) -> ! {
        fn deep(n: u64) -> u64 {
            let pad = std::hint::black_box([n; 64]);
            if n == 0 { 0 } else { std::hint::black_box(deep(n - 1) + pad[1]) }
        }
        match self.stale {
            Some(v) => eprintln!("len {:?}", self.mini.heap.array(v).map(|e| e.len())),
            None => eprintln!("depth {}", deep(u64::MAX)),
        }
        std::process::exit(0)
    }
}

/// The child of `faults_on_a_fiber_stack`: `HEAP2_CHILD` 1 follows a stale reference there, 0
/// runs into the stack's guard page.
#[test]
#[ignore]
fn child_fiber() {
    let Some(n) = in_child() else { return };
    let c = cfg(Backing::FreshRanges, 0);
    assert!(init_checks(&c));
    let mut m = Mini::new(c);
    let a = m.heap.new_array(ClassId::ARRAY, &[fix(1)]);
    m.collect();
    let mut h = OnFiber { stacks: vec![crate::fiber_os::Stack::thread(), crate::fiber_os::Stack::new().unwrap()], mini: m, stale: (n == 1).then_some(a) };
    crate::fiber_os::switch(&mut h, 0, 1);
}

#[test]
fn faults_on_a_fiber_stack() {
    if cfg!(miri) {
        return;
    }
    // The handler runs on the thread's alternate stack, whichever stack faulted.
    let (signal, err) = child("child_fiber", 1);
    assert!(signal == Some(6) && err.contains("garuby: a stale reference 0x") && err.contains(" of collection 0 (now 1)") && !err.contains("len "), "{signal:?} {err}");
    // A fiber's guard page is no range of the heap and no stack std knows: the plain SIGSEGV it was.
    let (signal, err) = child("child_fiber", 0);
    assert!(signal == Some(11) && !err.contains("stale") && !err.contains("depth "), "{signal:?} {err}");
}

#[test]
fn workloads() {
    for &b in BACKINGS {
        let n = sized(200_000, 20_000);
        let mut m = Mini::new(cfg(b, 0));
        assert_eq!(churn(&mut m, n as u64, 1023), (n as i64 - 1) & !1023);
        // 12.8 MB (Miri: 1.28 MB) through a 64 KiB threshold.
        assert!(m.heap.stats.collections > n as u64 * 3 / 4000 && m.heap.used() < 200 << 10, "{:?}", m.heap.stats);
        let t = sized(8, 2);
        let mut m = Mini::new(cfg(b, 0));
        assert_eq!(trees(&mut m, t as u64, 10), 2047);
        assert!(m.heap.stats.collections as usize >= t * 5 / 8, "{:?}", m.heap.stats);
    }
}

#[test]
fn workloads_under_stress() {
    for &b in BACKINGS {
        let mut m = Mini::new(cfg(b, 1));
        assert_eq!(churn(&mut m, 3000, 63), 2944);
        assert_eq!(m.heap.stats.collections, 2999);
        let mut m = Mini::new(cfg(b, 1));
        assert_eq!(trees(&mut m, 3, 7), 255);
        assert_eq!(m.heap.stats.collections, 3 * 255 - 1);
    }
}

fn vars<'a>(t: &'a [(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + 'a { move |k| t.iter().find(|(n, _)| *n == k).map(|(_, v)| v.into()) }

#[test]
fn config_from_the_environment() {
    let d = Config::default();
    assert_eq!(Config::from_vars(vars(&[])), Ok(d));
    assert_eq!(Config::from_vars(vars(&[("GARUBY_GC_STRESS", "1"), ("GARUBY_GC_THRESHOLD_MIN", "65536"), ("GARUBY_GC_QUIET", "1")])), Ok(Config { stress: 1, threshold_min: 65536, ..d }));
    assert_eq!(Config::from_vars(vars(&[("GARUBY_GC_STRESS", "0"), ("GARUBY_GC_POISON", "0")])), Ok(d));
    assert_eq!(Config::from_vars(vars(&[("GARUBY_GC_POISON", "1")])), Ok(Config { poison: true, ..d }));
    for (name, b) in [("semispaces", Backing::Semispaces), ("fresh-ranges", Backing::FreshRanges), ("alloc", Backing::Alloc)] {
        assert_eq!(Config::from_vars(vars(&[("GARUBY_GC_BACKING", name)])), Ok(Config::new(b)));
        assert_eq!(Config::from_vars(vars(&[("GARUBY_GC_BACKING", name), ("GARUBY_GC_RESERVE", "1048576")])), Ok(Config { reserve: 1 << 20, ..Config::new(b) }));
    }
    // Only a checking build has the collection at each call.
    assert_eq!(Config::from_vars(vars(&[("GARUBY_GC_STRESS_CALLS", "0")])), Ok(d));
    let calls = Config::from_vars(vars(&[("GARUBY_GC_STRESS_CALLS", "1")]));
    if CHECK {
        assert_eq!(calls, Ok(Config { stress_calls: true, ..d }));
    } else {
        assert!(calls.unwrap_err().contains("needs a checking build"));
    }
    assert!(Config::from_vars(vars(&[("GARUBY_GC_STRESS_CALLS", "2")])).unwrap_err().starts_with("garuby: GARUBY_GC_STRESS_CALLS=2"));
    // the old heap.rs takes these for the default (or 0); here they are errors that name the variable.
    for bad in [("GARUBY_GC_STRESS", "x"), ("GARUBY_GC_STRESS", "-1"), ("GARUBY_GC_STRESS", ""), ("GARUBY_GC_STRESS", " 1"), ("GARUBY_GC_THRESHOLD_MIN", "0"), ("GARUBY_GC_THRESHOLD_MIN", "4M"), ("GARUBY_GC_BACKING", "fresh"), ("GARUBY_GC_RESERVE", "0"), ("GARUBY_GC_RESERVE", "99999999999999999999"), ("GARUBY_GC_POISON", "2"), ("GARUBY_GC_POISON", "yes")] {
        let e = Config::from_vars(vars(&[bad])).unwrap_err();
        assert!(e.starts_with(&format!("garuby: {}={:?}", bad.0, bad.1)) || e.starts_with(&format!("garuby: {}={}", bad.0, bad.1)), "{e}");
    }
    use std::os::unix::ffi::OsStringExt;
    let e = Config::from_vars(|k| (k == "GARUBY_GC_STRESS").then(|| OsString::from_vec(vec![0xff]))).unwrap_err();
    assert!(e.contains("GARUBY_GC_STRESS") && e.contains("not UTF-8"), "{e}");
}

#[test]
fn banner_and_stats_line() {
    assert_eq!(stress_banner(&cfg(Backing::Alloc, 0)), None);
    // the old heap.rs's line, word for word.
    assert_eq!(stress_banner(&cfg(Backing::Alloc, 3)).as_deref(), Some("garuby: GC stress (a collection after every 3 allocations)"));
    let mut m = Mini::new(cfg(Backing::Alloc, 1));
    let s = m.new_string("kept");
    m.roots.push(s);
    m.new_string("garbage");
    m.new_string("garbage");
    // The kept one and the last garbage, made after the second collection.
    let line = stats_line(&m.heap, 40, 41);
    assert_eq!(line, format!("gc: 2 collections, {} bytes allocated, {} bytes live after the last one, 2 objects at the end, 40 classes and modules (41 slots)", 3 * Heap::string_bytes(7), Heap::string_bytes(4)));
    // What tests/run.rs reads out of main.rs's line.
    let objects: usize = line.split(" bytes live after the last one, ").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).unwrap();
    assert_eq!(objects, 2);
}

/// The encoding of a String is in the high byte of its `words`, the coderange in its flags: they
/// go through collections, no walk takes them for a size, and a write forgets the coderange only.
#[test]
fn string_tags() {
    for &b in BACKINGS {
        let mut m = Mini::new(cfg(b, 0));
        let encs = [0u8, 1, 2, 60, 101, 102];
        for (i, &e) in encs.iter().enumerate() {
            m.gc_point(Heap::string_bytes(LARGE_BYTES));
            let n = if i % 2 == 0 { i } else { LARGE_BYTES + i };
            let s = m.heap.new_string_tagged(ClassId::STRING, &vec![b'x'; n], Tag::new(Enc(e), CR_ASCII));
            m.roots.push(s);
            m.new_string("garbage");
        }
        let tags = |m: &Mini| m.roots.iter().map(|&s| (m.heap.tag(s).enc().0, m.heap.tag(s).ascii(), m.heap.tag(s).valid())).collect::<Vec<_>>();
        let want: Vec<_> = encs.iter().map(|&e| (e, true, true)).collect();
        for _ in 0..3 {
            m.collect();
            assert_eq!((tags(&m), m.heap.len()), (want.clone(), encs.len()));
            assert!(m.roots.iter().enumerate().all(|(i, &s)| m.heap.string(s).unwrap().len() == if i % 2 == 0 { i } else { LARGE_BYTES + i }));
        }
        for i in 0..encs.len() {
            m.heap.with_string(m.roots[i], |b| b.push(0xff));
        }
        m.collect();
        assert_eq!(tags(&m), encs.iter().map(|&e| (e, false, false)).collect::<Vec<_>>());
    }
}

#[test]
fn checks_only_for_fresh_ranges() {
    // `FreshRanges` installs a process-wide handler: only the children of the fault tests do.
    assert!(!init_checks(&cfg(Backing::Semispaces, 0)) && !init_checks(&cfg(Backing::Alloc, 1)));
}

fn perf_n() -> u64 { std::env::var("HEAP2_N").ok().and_then(|n| n.parse().ok()).unwrap_or(0) }

/// For `perf stat` (docs/heap2.md 6, H1a's gate): bump.rs' churn with `HEAP2_N` Arrays.
#[test]
#[ignore]
fn perf_churn() {
    let n = perf_n();
    let mut m = Mini::new(Config::new(Backing::Semispaces));
    let r = churn(&mut m, n, 65_535);
    println!("churn {n} result={r} collections={}", m.heap.stats.collections);
}

/// bump.rs' trees with `HEAP2_N` trees of depth 14.
#[test]
#[ignore]
fn perf_trees() {
    let n = perf_n();
    let mut m = Mini::new(Config::new(Backing::Semispaces));
    let r = trees(&mut m, n, 14);
    println!("trees {n} result={r} collections={}", m.heap.stats.collections);
}

/// Handles (handles.rs): one for an object as long as it lives, the identity kept, a dead one
/// told from the next object's in its cell, and what a collection keeps by them.
#[test]
fn handles() {
    for &backing in BACKINGS {
        let mut h = Heap::new(cfg(backing, 0));
        let new = |h: &mut Heap, s: &str| h.new_string(ClassId::STRING, s.as_bytes());
        let (a, b, c) = (new(&mut h, "a"), new(&mut h, "b"), new(&mut h, "c"));
        let ia = h.identity(a);
        let (ha, hb, hc) = (h.handle(a), h.handle(b), h.handle(c));
        assert_eq!((h.handle(a), h.identity(a), h.handles.get(ha)), (ha, ia, Some(a)));
        assert!(ha != hb && ha & 7 == 0 && ha != 0);
        let ib = h.identity(b);
        assert!(ib != ia && h.identity(b) == ib);
        // `a` is reached by the program, `b` by its handle twice, `c` by nothing.
        let mut root = a;
        let mut g = h.start();
        g.forward(&mut root);
        g.mark_word(hb);
        g.mark_word(hb);
        // Words that are no handle in use: a number past the table, another generation, immediates.
        for w in [0, 8, 1 << 35 | 999 << 3, hb + (1 << 35), Value::NIL.raw(), u64::MAX] {
            g.mark_word(w);
        }
        h.finish(g);
        assert_eq!((h.handles.get(ha), h.handles.len()), (Some(root), 2));
        let b = h.handles.get(hb).expect("marked");
        assert_eq!((h.identity(b), h.handle(b), h.identity(root)), (ib, hb, ia));
        assert_eq!(h.string(b), Some(&b"b"[..]));
        assert_eq!(h.handles.get(hc), None);
        // The cell of `c` again: another handle.
        let d = new(&mut h, "d");
        let hd = h.handle(d);
        assert!(hd != hc && hd as u32 == hc as u32 && h.handles.get(hc).is_none() && h.handles.get(hd) == Some(d));
        assert_eq!(h.handles.capacity(), 3);
        // For ever.
        h.handles.keep_for_ever(hd);
        for _ in 0..3 {
            let mut g = h.start();
            g.mark_permanent();
            h.finish(g);
        }
        assert_eq!((h.handles.len(), h.handles.get(hd).and_then(|d| h.string(d))), (1, Some(&b"d"[..])));
        // Bytes that stay where they are, with a NUL, until they outgrow their block.
        let d = h.handles.get(hd).unwrap();
        let p = h.string_pinned(d, 20);
        h.string_extend(d, b"efg");
        assert_eq!(h.string_pinned(d, 0), p);
        let mut g = h.start();
        g.mark_permanent();
        h.finish(g);
        let d = h.handles.get(hd).unwrap();
        assert_eq!((h.string_pinned(d, 0), h.large_blocks(), rd::<u8>(p + 4)), (p, 1, 0));
        assert_eq!(h.string(d), Some(&b"defg"[..]));
        h.string_set_len(d, 2);
        assert_eq!(h.string(d), Some(&b"de"[..]));
    }
}
