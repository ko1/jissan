//! The elements of an Array / the bytes of a String as `Heap::with_array` / `with_string` hand
//! them out: a slice (`Deref`) with the methods of `Vec` that change the length, the old heap.rs's
//! `Buf<T>` method for method.  Here it is a view: the heap and the object, whose block holds
//! the elements (docs/heap2.md 4.2, 6.7).
//!
//! Growth moves the elements to a new block (in the space, or large from 4 KiB) and is **not a
//! GC point**: it bumps past the limit and the next allocation collects.  The view borrows the
//! heap, so nothing can allocate an object or collect while it is alive.

use super::object::*;
use crate::value::Value;
use std::marker::PhantomData;
use std::ops::{Bound, Deref, DerefMut, RangeBounds};

mod sealed {
    pub trait Sealed {}
    impl Sealed for crate::value::Value {}
    impl Sealed for u8 {}
}

/// What a block holds: `Value` (an Array's elements) or `u8` (a String's bytes).
pub trait Elem: Copy + sealed::Sealed + 'static {
    #[doc(hidden)]
    const BLOCK: Kind;
}

impl Elem for Value {
    const BLOCK: Kind = Kind::Elems;
}

impl Elem for u8 {
    const BLOCK: Kind = Kind::Bytes;
}

pub struct Buf<'h, T: Elem> {
    heap: &'h mut Heap,
    /// The address of the Array or String.
    a: usize,
    _t: PhantomData<T>,
}
pub type ArrayBuf<'h> = Buf<'h, Value>;
pub type StrBuf<'h> = Buf<'h, u8>;

/// The words `n` elements take.
#[inline(always)]
const fn words<T>(n: usize) -> usize { (n * size_of::<T>()).div_ceil(8) }

fn bounds(r: impl RangeBounds<usize>, len: usize) -> (usize, usize) {
    let start = match r.start_bound() {
        Bound::Included(&i) => i,
        Bound::Excluded(&i) => i + 1,
        Bound::Unbounded => 0,
    };
    let end = match r.end_bound() {
        Bound::Included(&i) => i + 1,
        Bound::Excluded(&i) => i,
        Bound::Unbounded => len,
    };
    assert!(start <= end && end <= len, "the range {start}..{end} of a buffer of {len}");
    (start, end)
}

impl<'h, T: Elem> Buf<'h, T> {
    /// `a`: a current Array (`T` = `Value`) or String (`u8`) of `heap`.
    pub(super) fn new(heap: &'h mut Heap, a: usize) -> Self { Buf { heap, a, _t: PhantomData } }

    #[inline(always)]
    fn ptr(&self) -> usize { rd(self.a + INDEXED_PTR) }
    #[inline(always)]
    fn count(&self) -> usize { Heap::len_at(self.a) }
    /// `n` is at most the capacity, and the places below it hold elements.
    #[inline(always)]
    fn set_len(&mut self, n: usize) { wr(self.a + INDEXED_LEN, Value::from_len(n)) }

    #[inline]
    pub fn capacity(&self) -> usize { block_cap(self.ptr()) * 8 / size_of::<T>() }

    /// Room for `total` elements in all.
    #[inline]
    fn room(&mut self, total: usize) {
        if total > self.capacity() {
            self.heap.grow(self.a, T::BLOCK, words::<T>(self.count()), words::<T>(total));
        }
    }

    /// Room for `n` more elements.
    #[inline]
    pub fn reserve(&mut self, n: usize) { self.room(self.count() + n) }

    #[inline]
    pub fn push(&mut self, x: T) {
        let n = self.count();
        self.room(n + 1);
        wr(self.ptr() + n * size_of::<T>(), x);
        self.set_len(n + 1);
    }

    #[inline]
    pub fn pop(&mut self) -> Option<T> {
        let n = self.count().checked_sub(1)?;
        self.set_len(n);
        Some(rd(self.ptr() + n * size_of::<T>()))
    }

    pub fn insert(&mut self, i: usize, x: T) {
        let n = self.count();
        assert!(i <= n, "insert at {i} of a buffer of {n}");
        self.room(n + 1);
        wr(self.ptr() + n * size_of::<T>(), x);
        self.set_len(n + 1);
        self.copy_within(i..n, i + 1);
        self[i] = x;
    }

    pub fn remove(&mut self, i: usize) -> T {
        let x = self[i];
        self.copy_within(i + 1.., i);
        self.set_len(self.count() - 1);
        x
    }

    #[inline]
    pub fn truncate(&mut self, n: usize) {
        if n < self.count() {
            self.set_len(n);
        }
    }

    #[inline]
    pub fn clear(&mut self) { self.set_len(0) }

    pub fn retain(&mut self, mut f: impl FnMut(&T) -> bool) {
        let s: &mut [T] = self;
        let mut k = 0;
        for i in 0..s.len() {
            let x = s[i];
            if f(&x) {
                s[k] = x;
                k += 1;
            }
        }
        self.set_len(k);
    }

    /// The elements from `at` on, which leave the buffer.
    pub fn split_off(&mut self, at: usize) -> Vec<T> {
        let v = self[at..].to_vec();
        self.set_len(at);
        v
    }

    /// The elements of `r`, which leave the buffer (at once, not as the result is dropped).
    pub fn drain(&mut self, r: impl RangeBounds<usize>) -> std::vec::IntoIter<T> {
        let n = self.count();
        let (start, end) = bounds(r, n);
        let v = self[start..end].to_vec();
        self.copy_within(end.., start);
        self.set_len(n - (end - start));
        v.into_iter()
    }

    /// Replaces the elements of `r` by `with` (`Vec::splice`, without its result).
    pub fn splice(&mut self, r: impl RangeBounds<usize>, with: impl IntoIterator<Item = T>) {
        let with: Vec<T> = with.into_iter().collect();
        self.gap(r, with.len()).copy_from_slice(&with);
    }

    /// The elements of `r` become `n` places, which the caller fills: what is there is old
    /// elements.  The ones after `r` move, the length changes by the difference.
    pub fn gap(&mut self, r: impl RangeBounds<usize>, n: usize) -> &mut [T] {
        let len = self.count();
        let (start, end) = bounds(r, len);
        let after = start + n;
        let new = after + (len - end);
        if after != end {
            self.room(new);
            // (inside the capacity: the longer of the two)
            slice_mut::<T>(self.ptr(), new.max(len)).copy_within(end..len, after);
            self.set_len(new);
        }
        &mut self[start..after]
    }

    /// All the elements, which leave the buffer empty (`std::mem::take` of a `Vec`).
    pub fn take(&mut self) -> Vec<T> {
        let v = self.to_vec();
        self.set_len(0);
        v
    }

    /// Replaces all the elements (`*vec = v`).
    pub fn set(&mut self, v: Vec<T>) {
        self.set_len(0);
        self.extend_from_slice(&v);
    }

    /// `Vec::dedup_by`: `f(x, kept)` with `kept` the last element kept; true drops `x`.
    pub fn dedup_by(&mut self, mut f: impl FnMut(&mut T, &mut T) -> bool) {
        let s: &mut [T] = self;
        if s.is_empty() {
            return;
        }
        let mut k = 1;
        for i in 1..s.len() {
            let mut x = s[i];
            if !f(&mut x, &mut s[k - 1]) {
                s[k] = x;
                k += 1;
            }
        }
        self.set_len(k);
    }

    pub fn extend_from_slice(&mut self, s: &[T]) {
        let n = self.count();
        self.room(n + s.len());
        slice_mut::<T>(self.ptr() + n * size_of::<T>(), s.len()).copy_from_slice(s);
        self.set_len(n + s.len());
    }

    /// The first `n` elements again at the end.
    pub fn repeat_front(&mut self, n: usize) {
        let len = self.count();
        assert!(n <= len, "the first {n} of a buffer of {len}");
        self.room(len + n);
        slice_mut::<T>(self.ptr(), len + n).copy_within(..n, len);
        self.set_len(len + n);
    }

    pub fn resize(&mut self, n: usize, x: T) {
        let old = self.count();
        if n > old {
            self.room(n);
            slice_mut::<T>(self.ptr() + old * size_of::<T>(), n - old).fill(x);
        }
        self.set_len(n);
    }
}

impl<T: Elem> Deref for Buf<'_, T> {
    type Target = [T];
    #[inline]
    fn deref(&self) -> &[T] { slice(self.ptr(), self.count()) }
}

impl<T: Elem> DerefMut for Buf<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] { slice_mut(self.ptr(), self.count()) }
}

impl<'a, T: Elem> IntoIterator for &'a Buf<'_, T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter { self.iter() }
}

impl<'a, T: Elem> IntoIterator for &'a mut Buf<'_, T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter { self.iter_mut() }
}

impl<T: Elem> Extend<T> for Buf<'_, T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let iter = iter.into_iter();
        self.reserve(iter.size_hint().0);
        iter.for_each(|x| self.push(x));
    }
}

impl<'a, T: Elem> Extend<&'a T> for Buf<'_, T> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) { self.extend(iter.into_iter().copied()) }
}
