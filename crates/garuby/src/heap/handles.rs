//! Handles: what a C extension sees of a heap object (docs/cext.md 1).  A handle is the number of
//! a cell of this table with the generation of the cell, and the table's reference is rewritten
//! by a collection.  An object has at most one handle, which it keeps as long as it lives: its
//! header's identity word has the number of the cell (`HANDLE`), and the cell has the identity.

use super::object::Identity;
use crate::value::Value;
use std::cell::Cell;

/// Of the identity word: the rest is the number of the object's cell.
pub(super) const HANDLE: Identity = 1 << 31;

const INDEX_SHIFT: u32 = 3;
const GEN_SHIFT: u32 = 35;
const GEN_MAX: u32 = (1 << (64 - GEN_SHIFT)) - 1;
/// What a handle costs the threshold of the next collection.
pub(super) const HANDLE_BYTES: usize = size_of::<Entry>();

struct Entry {
    /// The object; `Value::UNDEF` in a free cell.
    value: Value,
    /// The handle: the cell's number and its generation, which counts the objects the cell has
    /// had, so that a handle of an earlier one is told apart.
    word: u64,
    identity: Cell<Identity>,
    /// Reached in the collection running.
    marked: bool,
    /// A root for ever (it is in `permanent`).
    kept: bool,
}

#[derive(Default)]
pub struct Handles {
    cells: Vec<Entry>,
    free: Vec<u32>,
    /// Handles and classes that are roots for ever (`rb_gc_register_mark_object`).
    permanent: Vec<u64>,
}

impl Handles {
    /// Handles in use.
    pub fn len(&self) -> usize { self.cells.len() - self.free.len() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    /// Cells ever made: the size of the table.
    pub fn capacity(&self) -> usize { self.cells.len() }
    pub fn permanent(&self) -> &[u64] { &self.permanent }

    /// A cell for the object `v`, whose identity was `identity`.
    pub(super) fn add(&mut self, v: Value, identity: Identity) -> u32 {
        if let Some(i) = self.free.pop() {
            let e = &mut self.cells[i as usize];
            (e.value, e.marked, e.kept) = (v, false, false);
            e.identity.set(identity);
            return i;
        }
        let i = self.cells.len() as u32;
        assert!(i & HANDLE == 0, "garuby: too many handles");
        self.cells.push(Entry { value: v, word: 1 << GEN_SHIFT | (i as u64 + 1) << INDEX_SHIFT, identity: Cell::new(identity), marked: false, kept: false });
        i
    }

    #[inline(always)]
    pub(super) fn word(&self, i: u32) -> u64 { self.cells[i as usize].word }

    pub(super) fn identity(&self, i: u32) -> &Cell<Identity> { &self.cells[i as usize].identity }

    #[inline(always)]
    fn index_of(&self, h: u64) -> Option<usize> {
        let i = ((h >> INDEX_SHIFT) as u32).wrapping_sub(1) as usize;
        // (a free cell has the word of its next object already: nobody has got it)
        self.cells.get(i).filter(|e| e.word == h).map(|_| i)
    }

    /// The object of the handle `h`; None for a word that is no handle, or one whose object died.
    #[inline(always)]
    pub fn get(&self, h: u64) -> Option<Value> { self.cells.get(((h >> INDEX_SHIFT) as u32).wrapping_sub(1) as usize).filter(|e| e.word == h).map(|e| e.value) }

    /// The object of `h`, or the class that the word `h` is, lives for ever.
    pub fn keep_for_ever(&mut self, h: u64) {
        match self.index_of(h) {
            Some(i) if std::mem::replace(&mut self.cells[i].kept, true) => return,
            Some(_) => {}
            // (a singleton class is released when nothing names it)
            None if Value::from_raw(h).as_class().is_some() && !self.permanent.contains(&h) => {}
            None => return,
        }
        self.permanent.push(h);
    }

    /// Marks the cell of `h`: its number and its reference (from before the collection), once.
    pub(super) fn mark(&mut self, h: u64) -> Option<(usize, Value)> {
        let i = self.index_of(h)?;
        let e = &mut self.cells[i];
        if e.value == Value::UNDEF {
            // (a word of a C stack that looks like the next handle of a free cell)
            return None;
        }
        (!std::mem::replace(&mut e.marked, true)).then_some((i, e.value))
    }

    pub(super) fn set(&mut self, i: usize, v: Value) { self.cells[i].value = v; }

    /// The end of a collection: the cells not marked follow their object (`moved`: its new
    /// address), or are free.
    pub(super) fn settle(&mut self, moved: impl Fn(Value) -> Option<Value>) {
        for (i, e) in self.cells.iter_mut().enumerate() {
            if e.value == Value::UNDEF || std::mem::take(&mut e.marked) {
                continue;
            }
            e.value = moved(e.value).unwrap_or(Value::UNDEF);
            if e.value == Value::UNDEF {
                let generation = (e.word >> GEN_SHIFT) as u32;
                let next = if generation == GEN_MAX { 1 } else { generation + 1 };
                e.word = (next as u64) << GEN_SHIFT | e.word & ((1 << GEN_SHIFT) - 1);
                self.free.push(i as u32);
            }
        }
    }
}
