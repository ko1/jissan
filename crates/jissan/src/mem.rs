//! Executable memory (docs/jit.md 4.7) and the way into generated code.
//!
//! One region of address space is reserved; code is appended to it.  A page is writable only
//! while bytes are being put on it and executable otherwise, never both.
//!
//! This is the one module of the crate that is not under the crate's `deny`.  Each site has
//! its number (J1a ...) in the project's ledger of such sites, in docs.

use std::ffi::c_void;
use std::fmt;

const PROT_NONE: i32 = 0;
const PROT_RW: i32 = 1 | 2;
const PROT_RX: i32 = 1 | 4;
const MAP_PRIVATE: i32 = 0x02;
const MAP_ANON: i32 = 0x20;
const MAP_NORESERVE: i32 = 0x4000;
const PAGE: usize = 4096;

// J1a: libc, through std's link to it.
unsafe extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemError {
    /// The region is used up.
    Full,
    /// `mmap` or `mprotect` failed.
    Os,
    /// An address outside the code written so far.
    Range,
}

impl fmt::Display for MemError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            MemError::Full => "the code region is full",
            MemError::Os => "mmap or mprotect failed",
            MemError::Range => "an address outside the code",
        })
    }
}

pub struct CodeMem {
    base: *mut u8,
    size: usize,
    used: usize,
    trampoline: usize,
}

impl CodeMem {
    /// Reserves `size` bytes of address space and installs `trampoline`
    /// (`extern "sysv64" fn(vm, regs, frame, body) -> u64`), through which [`CodeMem::enter`]
    /// goes.
    pub fn new(size: usize, trampoline: &[u8]) -> Result<CodeMem, MemError> {
        let size = size.max(PAGE).next_multiple_of(PAGE);
        // J1b: reserve; nothing is committed and nothing can be touched yet.
        let p = unsafe { mmap(std::ptr::null_mut(), size, PROT_NONE, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0) };
        if p as isize == -1 {
            return Err(MemError::Os);
        }
        let mut m = CodeMem { base: p as *mut u8, size, used: 0, trampoline: 0 };
        m.trampoline = m.install(trampoline)?;
        Ok(m)
    }

    pub fn base(&self) -> usize {
        self.base as usize
    }

    pub fn used(&self) -> usize {
        self.used
    }

    fn protect(&self, from: usize, to: usize, prot: i32) -> Result<(), MemError> {
        let (from, to) = (from / PAGE * PAGE, to.next_multiple_of(PAGE));
        assert!(to <= self.size);
        // J1c: only pages of our own region change.
        let r = unsafe { mprotect(self.base.add(from) as *mut c_void, to - from, prot) };
        if r == 0 { Ok(()) } else { Err(MemError::Os) }
    }

    fn write(&mut self, off: usize, bytes: &[u8]) -> Result<(), MemError> {
        assert!(off + bytes.len() <= self.size);
        self.protect(off, off + bytes.len(), PROT_RW)?;
        // J2: the pages are ours, in range and writable just now.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.base.add(off), bytes.len()) };
        self.protect(off, off + bytes.len(), PROT_RX)
    }

    /// Appends code (16-aligned) and returns its address.
    pub fn install(&mut self, bytes: &[u8]) -> Result<usize, MemError> {
        let start = self.used.next_multiple_of(16);
        if bytes.is_empty() || start + bytes.len() > self.size {
            return Err(MemError::Full);
        }
        self.write(start, bytes)?;
        self.used = start + bytes.len();
        Ok(self.base as usize + start)
    }

    /// Overwrites installed code at the address `at`.  No frame may be about to run the bytes
    /// replaced in a way the new bytes do not continue (a patch point is replaced whole).
    pub fn patch(&mut self, at: usize, bytes: &[u8]) -> Result<(), MemError> {
        let off = at.checked_sub(self.base as usize).ok_or(MemError::Range)?;
        if off + bytes.len() > self.used {
            return Err(MemError::Range);
        }
        self.write(off, bytes)
    }

    /// The address of the trampoline, for [`call`].
    pub fn trampoline(&self) -> usize {
        self.trampoline
    }

    /// Is `addr` in the code installed so far?
    pub fn contains(&self, addr: usize) -> bool {
        (self.base as usize..self.base as usize + self.used).contains(&addr)
    }

    /// Runs the body at `body` with the three pinned registers set to `vm`, `regs`, `frame`.
    ///
    /// # Safety
    /// As [`call`].
    pub unsafe fn enter(&self, body: usize, vm: usize, regs: usize, frame: usize) -> u64 {
        assert!(self.contains(body));
        unsafe { call(self.trampoline, body, vm, regs, frame) }
    }
}

/// Runs the body at `body` through the trampoline of a [`CodeMem`], which is not borrowed
/// meanwhile: the code may call back into what owns it (to compile more).
///
/// # Safety
/// `trampoline` is [`CodeMem::trampoline`] of a region that lives, `body` is a body the emitter
/// made and that was installed there, and the three words are what its code expects: Rust
/// checks nothing of what generated code does (docs/jit.md 4.6).
pub unsafe fn call(trampoline: usize, body: usize, vm: usize, regs: usize, frame: usize) -> u64 {
    // J3: the trampoline is code we wrote with this signature.
    unsafe {
        let f: extern "sysv64" fn(usize, usize, usize, usize) -> u64 = std::mem::transmute(trampoline);
        f(vm, regs, frame, body)
    }
}

impl Drop for CodeMem {
    fn drop(&mut self) {
        // J1d: the mapping made in `new`; nothing can point into it once the owner is gone.
        unsafe { munmap(self.base as *mut c_void, self.size) };
    }
}
