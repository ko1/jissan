//! The memory under the heap (docs/heap2.md 4.3, 5.5): where the active space is, where a
//! collection copies to, and what happens to the range it leaves.
//!
//! * `Semispaces`: one mapping of two halves used in turn (release builds).
//! * `FreshRanges`: the checking mode.  To-space is always a new range, taken upward from one
//!   reservation; the range left is made `PROT_NONE` and never used again, so following a stale
//!   reference faults.  `install_fault_handler` turns that fault into a message.
//! * `Alloc`: two halves from `std::alloc`, for Miri (no `mmap` there); a stale reference is
//!   not detected by the memory, only by the range asserts of object.rs and gc.rs.

use std::alloc::Layout;
use std::cell::Cell;
use std::fmt::Write;
use std::sync::OnceLock;

pub const PAGE: usize = 4096;

const PROT_NONE: i32 = 0;
const PROT_RW: i32 = 3;
const MAP_PRIVATE: i32 = 0x02;
const MAP_ANON: i32 = 0x20;
const MAP_NORESERVE: i32 = 0x4000;
const MADV_DONTNEED: i32 = 4;
const SIGSEGV: i32 = 11;
const SA_SIGINFO: i32 = 4;
const SA_ONSTACK: i32 = 0x0800_0000;

/// glibc's `struct sigaction` on x86-64 Linux.
#[repr(C)]
#[derive(Clone, Copy)]
struct SigAction {
    handler: usize,
    mask: [u64; 16],
    flags: i32,
    restorer: usize,
}

/// The head of `siginfo_t` for SIGSEGV.
#[repr(C)]
struct SigInfo {
    signo: i32,
    errno: i32,
    code: i32,
    addr: usize,
}

// unsafe 1: the declarations (libc, which std links).
unsafe extern "C" {
    fn mmap(a: *mut u8, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut u8;
    fn munmap(a: *mut u8, l: usize) -> i32;
    fn mprotect(a: *mut u8, l: usize, p: i32) -> i32;
    fn madvise(a: *mut u8, l: usize, adv: i32) -> i32;
    fn sigaction(sig: i32, act: *const SigAction, old: *mut SigAction) -> i32;
    fn write(fd: i32, buf: *const std::ffi::c_void, n: usize) -> isize;
}

/// Zeroed memory from the Rust allocator (a large payload; the spaces of `Backing::Alloc`).
/// Its provenance is exposed: the heap reaches it from addresses (`object::rd`).
pub(super) fn raw_alloc(bytes: usize, align: usize) -> *mut u8 {
    let l = Layout::from_size_align(bytes, align).expect("a heap block too large");
    // unsafe 2: `bytes` is never 0 (a large block has its prefix, a space at least a page).
    let p = unsafe { std::alloc::alloc_zeroed(l) };
    if p.is_null() {
        std::alloc::handle_alloc_error(l);
    }
    p.expose_provenance();
    p
}

/// Frees what `raw_alloc(bytes, align)` returned.
pub(super) fn raw_free(p: *mut u8, bytes: usize, align: usize) {
    let l = Layout::from_size_align(bytes, align).expect("a heap block too large");
    // unsafe 3: callers pass the address and size of one `raw_alloc`, once (the large list's
    // sweep, `Drop for Space`).
    unsafe { std::alloc::dealloc(p, l) };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backing {
    Semispaces,
    FreshRanges,
    Alloc,
}

/// The ranges of the last collections the fault handler can name.
const RING: usize = 64;

/// What the fault handler reads of a `FreshRanges` space: `[lo, retired)` is unmapped for good.
struct Info {
    lo: usize,
    retired: Cell<usize>,
    /// Collections so far; `starts[n % RING]` is where the range used after collection `n` begins.
    count: Cell<u64>,
    starts: [Cell<usize>; RING],
    next: Cell<*const Info>,
}

thread_local! {
    /// The `FreshRanges` spaces of this thread (a space does not leave its thread: it is `!Send`).
    static CHECKED: Cell<*const Info> = const { Cell::new(std::ptr::null()) };
}

fn info<'a>(p: *const Info) -> Option<&'a Info> {
    // unsafe 4: the list holds the `Box<Info>` of live spaces of this thread only (`Space::new`
    // links it, `Drop for Space` unlinks it before the box goes).
    unsafe { p.as_ref() }
}

pub struct Space {
    backing: Backing,
    /// The whole mapping (or allocation): `ptr` for the calls that take it back, `lo` its address.
    ptr: *mut u8,
    lo: usize,
    len: usize,
    /// The active range: objects are in `[base, top)`, `end` is where the memory ends.
    base: usize,
    end: usize,
    info: Option<Box<Info>>,
}

impl Space {
    /// `reserve`: the bytes of address space of one semispace, or of all ranges together
    /// (`FreshRanges`).  Pages are committed as they are touched.
    pub fn new(backing: Backing, reserve: usize) -> Space {
        let backing = if cfg!(miri) { Backing::Alloc } else { backing };
        let reserve = reserve.max(PAGE).next_multiple_of(PAGE);
        let len = if backing == Backing::FreshRanges { reserve } else { 2 * reserve };
        let ptr = if backing == Backing::Alloc {
            raw_alloc(len, PAGE)
        } else {
            // unsafe 5: a new mapping at an address the kernel picks; no memory in use changes.
            let p = unsafe { mmap(std::ptr::null_mut(), len, PROT_RW, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0) };
            assert!(p.addr() != usize::MAX, "garuby: cannot reserve {len} bytes of address space for the heap");
            p
        };
        let lo = ptr.expose_provenance();
        let info = (backing == Backing::FreshRanges).then(|| {
            let i = Box::new(Info { lo, retired: Cell::new(lo), count: Cell::new(0), starts: [const { Cell::new(0) }; RING], next: Cell::new(CHECKED.get()) });
            i.starts[0].set(lo);
            CHECKED.set(&raw const *i);
            i
        });
        Space { backing, ptr, lo, len, base: lo, end: lo + reserve, info }
    }

    pub fn backing(&self) -> Backing { self.backing }
    #[inline]
    pub fn base(&self) -> usize { self.base }
    #[inline]
    pub fn end(&self) -> usize { self.end }

    /// Where a collection of the active range, used up to `top`, copies to.
    pub fn to_space(&self, top: usize) -> usize {
        if self.backing == Backing::FreshRanges {
            let b = top.next_multiple_of(PAGE);
            assert!(b + (top - self.base) <= self.end, "garuby: the checking heap used up its {} bytes of address space", self.len);
            b
        } else if self.base == self.lo {
            self.lo + self.len / 2
        } else {
            self.lo
        }
    }

    /// The collection is over: the range at `to_base` is the active one, and nothing refers
    /// into the one left.
    pub fn flip(&mut self, to_base: usize) {
        if let Some(i) = &self.info {
            if to_base > self.base {
                // unsafe 6: the range the collection left; every live object was copied out of
                // it, and it is never handed out again.  Its pages go back to the kernel.
                let p = self.ptr.with_addr(self.base);
                let r = unsafe { mprotect(p, to_base - self.base, PROT_NONE) | madvise(p, to_base - self.base, MADV_DONTNEED) };
                assert!(r == 0, "garuby: cannot retire a range of the checking heap");
            }
            let n = i.count.get() + 1;
            i.count.set(n);
            i.starts[n as usize % RING].set(to_base);
            i.retired.set(to_base);
            self.base = to_base;
        } else {
            self.base = to_base;
            self.end = to_base + self.len / 2;
        }
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        if let Some(me) = &self.info {
            let me_p = &raw const **me;
            if CHECKED.get() == me_p {
                CHECKED.set(me.next.get());
            } else {
                let mut p = CHECKED.get();
                while let Some(i) = info(p) {
                    if i.next.get() == me_p {
                        i.next.set(me.next.get());
                    }
                    p = i.next.get();
                }
            }
        }
        if self.backing == Backing::Alloc {
            raw_free(self.ptr, self.len, PAGE);
        } else {
            // unsafe 7: the whole mapping of `Space::new`; the heap that owns it is being dropped.
            unsafe { munmap(self.ptr, self.len) };
        }
    }
}

/// A message built without allocating (the fault handler).
struct Buf {
    b: [u8; 192],
    n: usize,
}

impl Write for Buf {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
        Ok(())
    }
}

static OLD: OnceLock<SigAction> = OnceLock::new();

/// SIGSEGV: a fault in a retired range of a checking heap is a stale reference; any other goes
/// to the handler that was there before (std's stack overflow check, then the default).
extern "C" fn on_fault(_sig: i32, si: *const SigInfo, _ctx: *const u8) {
    // unsafe 8: the siginfo the kernel passes to an SA_SIGINFO handler.
    let addr = unsafe { (*si).addr };
    let mut p = CHECKED.get();
    while let Some(i) = info(p) {
        if i.lo <= addr && addr < i.retired.get() {
            let now = i.count.get();
            let of = (now.saturating_sub(RING as u64 - 1)..now).rev().find(|&k| i.starts[k as usize % RING].get() <= addr);
            let mut m = Buf { b: [0; 192], n: 0 };
            let _ = match of {
                Some(n) => writeln!(m, "garuby: a stale reference {addr:#x} of collection {n} (now {now}): not rooted across a GC?"),
                None => writeln!(m, "garuby: a stale reference {addr:#x} of a collection before {} (now {now}): not rooted across a GC?", now - (RING as u64 - 1)),
            };
            // unsafe 9: the bytes of `m`, to stderr.
            unsafe { write(2, m.b.as_ptr().cast(), m.n) };
            std::process::abort();
        }
        p = i.next.get();
    }
    let old = OLD.get().copied().unwrap_or(SigAction { handler: 0, mask: [0; 16], flags: 0, restorer: 0 });
    // unsafe 10: puts back the action `install_fault_handler` replaced; the fault happens
    // again on return and is that action's.
    unsafe { sigaction(SIGSEGV, &old, std::ptr::null_mut()) };
}

/// Makes a fault in a retired range of a checking heap print "a stale reference ..." and abort.
/// Once per process; without it such a fault is a plain SIGSEGV.  It runs on the alternate
/// signal stack where the thread has one, as std's handler does, and a fault it cannot run for
/// (a fiber's guard page without one) is the kernel's as before.
pub fn install_fault_handler() {
    if cfg!(miri) {
        return;
    }
    OLD.get_or_init(|| {
        let new = SigAction { handler: on_fault as extern "C" fn(i32, *const SigInfo, *const u8) as usize, mask: [0; 16], flags: SA_SIGINFO | SA_ONSTACK, restorer: 0 };
        let mut old = SigAction { handler: 0, mask: [0; 16], flags: 0, restorer: 0 };
        // unsafe 11: installs `on_fault`, which only reads this thread's list and writes to stderr.
        let r = unsafe { sigaction(SIGSEGV, &new, &mut old) };
        assert!(r == 0, "garuby: cannot install the heap's fault handler");
        old
    });
}
