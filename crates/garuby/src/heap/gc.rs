//! Cheney's collector over raw memory (docs/heap2.md 4.4), with the interface of the old heap.rs:
//! `Heap::start`, `forward` each root, `drain`, `reached`, `Heap::finish`.
//!
//! To-space is its own queue.  An object is copied with its payload block right behind it
//! (`ptr` fixed), and one whose slots were out of line (`SHAPE_EXT`) is laid out in line.  Dead
//! objects are not visited.

use super::data::{ClassRefs, ExceptionData};
use super::handles::Handles;
use super::object::*;
use crate::value::{ClassId, Value};

/// A place in to-space: what was copied before it.
#[derive(Clone, Copy)]
pub struct Pos(usize);

pub struct Collector {
    pub(super) from_base: usize,
    pub(super) from_top: usize,
    pub(super) to_base: usize,
    pub(super) to_top: usize,
    /// To-space below this has been scanned.
    scan: usize,
    pub(super) larges: Vec<*mut u8>,
    pub(super) externals: Vec<usize>,
    ops: [Option<ExternalOps>; EXTERNAL_KINDS],
    /// (class, shape id) of each object put back in line.
    pub(super) hints: Vec<(ClassId, u32)>,
    /// The side table (docs/heap2.md 6.4.1): entries not traced yet by the object's old
    /// address, and the traced ones by its new address.
    side: Vec<(usize, Vec<Value>)>,
    pub(super) side_done: Vec<(usize, Vec<Value>)>,
    /// While the collection sweeps singleton classes: by `ClassId`, set for each class value
    /// forwarded.  Empty otherwise.
    pub class_marks: Vec<bool>,
    pub(super) handles: Handles,
}

impl Collector {
    pub(super) fn new(from_base: usize, from_top: usize, to: usize, larges: Vec<*mut u8>, externals: Vec<usize>, ops: [Option<ExternalOps>; EXTERNAL_KINDS], side: Vec<(usize, Vec<Value>)>, handles: Handles) -> Collector {
        Collector { from_base, from_top, to_base: to, to_top: to, scan: to, larges, externals, ops, hints: Vec::new(), side, side_done: Vec::new(), class_marks: Vec::new(), handles }
    }

    /// Rewrites a reference for to-space, copying its object if it is the first.  Not a
    /// reference: unchanged.
    pub fn forward(&mut self, v: &mut Value) {
        if !v.is_ref() && !self.class_marks.is_empty() {
            self.mark_class(*v);
        }
        self.copy(v);
    }

    /// A word a C extension holds: the object of a handle is reached, and a class value marked.
    /// Any other word (the C stack is read word by word) is nothing.
    pub fn mark_word(&mut self, w: u64) {
        if let Some((i, mut v)) = self.handles.mark(w) {
            self.forward(&mut v);
            self.handles.set(i, v);
        } else if !self.class_marks.is_empty() {
            self.mark_class(Value::from_raw(w));
        }
    }

    /// The object of the handle `w`, wherever it is while the collection runs: its kind and the
    /// address of its fields.  For a `dmark` that looks into an object.
    pub(crate) fn peek(&self, w: u64) -> Option<(Kind, usize)> {
        let mut a = self.handles.get(w).filter(|v| v.is_ref())?.addr();
        if (self.from_base..self.from_top).contains(&a) && rd::<u8>(a + OFF_FLAGS) & FORWARDED != 0 {
            a = rd(a);
        }
        Some((*KINDS.get(rd::<u8>(a + OFF_KIND) as usize)?, a + OFF_SLOTS))
    }

    /// The struct of the T_DATA `w` (a handle).
    pub(crate) fn peek_data(&self, w: u64) -> Option<*mut u8> { self.peek(w).filter(|p| p.0 == Kind::Data).map(|p| rd(p.1)) }

    /// Marks the handles that are roots for ever.
    pub fn mark_permanent(&mut self) {
        for i in 0..self.handles.permanent().len() {
            self.mark_word(self.handles.permanent()[i]);
        }
    }

    #[cold]
    #[inline(never)]
    fn mark_class(&mut self, v: Value) {
        if let Some(m) = v.as_class().and_then(|c| self.class_marks.get_mut(c.0 as usize)) {
            *m = true;
        }
    }

    /// `v` (a reference from before the collection) has been reached so far.
    pub fn reached(&self, v: Value) -> bool {
        if !v.is_ref() {
            return false;
        }
        if CHECK {
            assert!(self.from_base <= v.addr() && v.addr() < self.from_top, "a stale root: {:#x}", v.raw());
        }
        rd::<u8>(v.addr() + OFF_FLAGS) & FORWARDED != 0
    }

    /// The class of an object in to-space (one that `forward` returned or `each_copied` gave).
    pub fn class(&self, v: Value) -> ClassId {
        assert!(v.is_ref() && self.to_base <= v.addr() && v.addr() < self.to_top, "not a copied object: {:#x}", v.raw());
        ClassId(rd(v.addr() + OFF_CLASS))
    }

    /// What an object in to-space names of classes besides its class.
    pub fn class_refs(&self, v: Value) -> ClassRefs<'_> {
        assert!(v.is_ref() && self.to_base <= v.addr() && v.addr() < self.to_top, "not a copied object: {:#x}", v.raw());
        let a = v.addr() + OFF_SLOTS;
        match rd::<u8>(v.addr() + OFF_KIND) {
            k if k == Kind::Proc as u8 => ClassRefs::Proc(inline_ref(a)),
            k if k == Kind::Binding as u8 => ClassRefs::Binding(inline_ref(a)),
            k if k == Kind::Method as u8 => ClassRefs::Method(inline_ref(a)),
            k if k == Kind::Exception as u8 && external_index(k).and_then(|i| self.ops[i]).is_some_and(|o| o.is::<ExceptionData>()) => ClassRefs::Exception(payload(rd(a))),
            _ => ClassRefs::None,
        }
    }

    /// Calls `f` with each object copied since `from` (`None`: all so far), in to-space order;
    /// returns where it ended.
    pub fn each_copied(&self, from: Option<Pos>, mut f: impl FnMut(Value)) -> Pos {
        walk(from.map_or(self.to_base, |p| p.0), self.to_top, |a| {
            f(Value::from_addr(a));
            true
        });
        Pos(self.to_top)
    }

    #[inline(always)]
    fn copy(&mut self, v: &mut Value) {
        if !v.is_ref() {
            return;
        }
        let old = v.addr();
        if CHECK {
            assert!(self.from_base <= old && old < self.from_top, "a stale root: {old:#x} (the collection copies {:#x}..{:#x})", self.from_base, self.from_top);
        }
        let h: Header = rd(old);
        if h.flags & FORWARDED != 0 {
            *v = Value::from_addr(rd(old));
            return;
        }
        let new = self.to_top;
        if h.kind == Kind::Array as u8 || h.kind == Kind::String as u8 {
            self.copy_indexed(old, new, h);
        } else if h.shape & SHAPE_EXT != 0 && h.kind == Kind::Plain as u8 {
            self.copy_ext(old, new, h);
        } else {
            copy_words(old, new, h.words as usize);
            self.to_top = new + h.words as usize * 8;
        }
        wr(old, new);
        wr(old + OFF_FLAGS, h.flags | FORWARDED);
        *v = Value::from_addr(new);
    }

    /// An Array or String: its block goes right behind it; a large block stays and is marked.
    #[inline(always)]
    fn copy_indexed(&mut self, old: usize, new: usize, h: Header) {
        copy_words(old, new, INDEXED_BYTES / 8);
        let p: usize = rd(old + INDEXED_PTR);
        if h.flags & LARGE != 0 {
            wr(p - BLOCK_BYTES + BLOCK_FLAGS, BLOCK | MARKED);
            self.to_top = new + INDEXED_BYTES;
            return;
        }
        let len = rd::<Value>(old + INDEXED_LEN).as_len();
        let used = if h.kind == Kind::Array as u8 { len } else { len.div_ceil(8) };
        let b = new + INDEXED_BYTES;
        copy_words(p - BLOCK_BYTES, b, 1 + used);
        wr(new + INDEXED_PTR, b + BLOCK_BYTES);
        self.to_top = b + rd::<u16>(p - BLOCK_BYTES + BLOCK_WORDS) as usize * 8;
    }

    /// A plain object whose slots are in a block: in line again, with the block's capacity.
    #[cold]
    #[inline(never)]
    fn copy_ext(&mut self, old: usize, new: usize, h: Header) {
        let p: usize = rd(old + OFF_SLOTS);
        let cap = block_cap(p);
        wr(new, Header { shape: h.shape & !SHAPE_EXT, words: (HEADER_WORDS + cap) as u16, ..h });
        copy_words(p, new + OFF_SLOTS, cap);
        self.to_top = new + (HEADER_WORDS + cap) * 8;
        self.hints.push((ClassId(h.class), h.shape & !(SHAPE_EXT | SHAPE_FROZEN)));
    }

    #[inline(always)]
    fn scan_values(&mut self, p: usize, n: usize, marking: bool) {
        for s in (p..p + n * 8).step_by(8) {
            let mut v: Value = rd(s);
            if v.is_ref() {
                self.copy(&mut v);
                wr(s, v);
            } else if marking {
                self.mark_class(v);
            }
        }
    }

    /// What is copied is scanned in order, and what it refers to is copied after it.  Returns
    /// when everything reachable from what was forwarded so far is copied, the instance
    /// variables in the side table of the objects reached included.
    pub fn drain(&mut self) {
        let marking = !self.class_marks.is_empty();
        loop {
            while self.scan < self.to_top {
                let a = self.scan;
                if rd::<u32>(a + BLOCK_MARK_AT) == BLOCK_MARK {
                    self.scan = a + rd::<u16>(a + BLOCK_WORDS) as usize * 8;
                    continue;
                }
                let h: Header = rd(a);
                let mut words = h.words as usize;
                if h.kind == Kind::Plain as u8 || h.kind == Kind::Env as u8 {
                    self.scan_values(a + OFF_SLOTS, words - HEADER_WORDS, marking);
                } else if h.kind == Kind::Array as u8 {
                    self.scan_values(rd(a + INDEXED_PTR), rd::<Value>(a + INDEXED_LEN).as_len(), marking);
                } else if h.kind == Kind::Data as u8 {
                    let d: *mut u8 = rd(a + OFF_SLOTS);
                    crate::cext::trace_data(self, payload(d));
                } else if h.kind == Kind::String as u8 {
                    // (nothing to trace; its `words` has the encoding in it)
                    #[cfg(any(debug_assertions, feature = "gc_check"))]
                    super::object::check_string(a);
                    words = INDEXED_BYTES / 8;
                } else if h.flags & EXTERNAL != 0 {
                    let ops = external_index(h.kind).and_then(|k| self.ops[k]).expect("an external object of no type");
                    (ops.trace)(rd(a + OFF_SLOTS), &mut |v| self.forward(v));
                } else {
                    self.scan_values(a + OFF_SLOTS, INLINE_VALUES[h.kind as usize] as usize, marking);
                }
                self.scan = a + words * 8;
            }
            if self.side.is_empty() || !self.trace_side() {
                return;
            }
        }
    }

    /// Forwards the values of the entries whose object has been copied; whether there was one.
    /// Not in `copy`: a test there would be on every object's path.
    #[cold]
    #[inline(never)]
    fn trace_side(&mut self) -> bool {
        let (mut any, mut i) = (false, 0);
        while i < self.side.len() {
            let old = self.side[i].0;
            if rd::<u8>(old + OFF_FLAGS) & FORWARDED == 0 {
                i += 1;
                continue;
            }
            let (_, mut vals) = self.side.swap_remove(i);
            vals.iter_mut().for_each(|v| self.forward(v));
            self.side_done.push((rd(old), vals));
            any = true;
        }
        any
    }
}
