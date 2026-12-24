//! The machine side of fibers (docs/frames.md 8): a native stack per fiber and the switch between
//! them.  All the `unsafe` of fibers is here, one operation each (docs/unsafe.md); fiber.rs is
//! safe code on top of it.
//!
//! * `Stack`: an `mmap`ed native stack with a guard page below it, laid out so that the first
//!   switch to it calls `Host::fiber_main`; or the thread's own stack.  It keeps the stack
//!   pointer of its suspended code.  Released stacks are kept in a small pool.
//! * `switch`: saves the callee-saved registers on the running stack, and continues the code
//!   suspended on another one (x86-64 System V).
//!
//! What the host (the `Vm`) must keep, which this module checks where it can:
//! * its stacks are switched only with it, and it does not move while a fiber is suspended
//!   (checked: a stack remembers the address of its host);
//! * `from` is the stack running (checked: `RUNNING`);
//! * code suspended on a stack uses nothing it read from the host before the switch (the host
//!   is the same `&mut` on every stack; one runs at a time).

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;

const PAGE: usize = 4096;
/// The usable bytes of a fiber's native stack (one PROT_NONE page below them).  Ruby calling
/// Ruby takes none of it; a nested `run` (a builtin's block) takes about 1.5 KB in a release
/// build and 15 KB in a debug one (docs/frames.md 6).
pub const STACK_BYTES: usize = 16 << 20;
/// Released stacks kept for reuse; more are unmapped.
const POOL_MAX: usize = 64;
/// The bytes at the top of a pooled stack whose pages stay resident.
const WARM: usize = 64 << 10;

const PROT_NONE: i32 = 0;
const PROT_RW: i32 = 3;
const MAP_PRIVATE: i32 = 0x02;
const MAP_ANON: i32 = 0x20;
const MAP_NORESERVE: i32 = 0x4000;
const MADV_DONTNEED: i32 = 4;

// unsafe 1: the declarations (libc, which std links).
unsafe extern "C" {
    fn mmap(a: *mut u8, l: usize, p: i32, f: i32, fd: i32, o: i64) -> *mut u8;
    fn munmap(a: *mut u8, l: usize) -> i32;
    fn mprotect(a: *mut u8, l: usize, p: i32) -> i32;
    fn madvise(a: *mut u8, l: usize, adv: i32) -> i32;
}

thread_local! {
    /// The mappings (their lowest address) of released stacks.
    static POOL: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    /// The mapping of the stack the thread runs on (0: its own stack).
    static RUNNING: Cell<usize> = const { Cell::new(0) };
}

/// What fibers run for: it has their stacks, and what a new one runs.
pub trait Host: Sized {
    fn stack(&mut self, i: usize) -> &mut Stack<Self>;
    /// Runs on a new stack, at the first switch to it.  It ends with a switch to another stack.
    fn fiber_main(&mut self) -> !;
}

/// A native stack: `[lo + PAGE, lo + PAGE + STACK_BYTES)`, the page at `lo` a guard; or the
/// thread's own (`lo` is 0).
pub struct Stack<H> {
    lo: usize,
    /// The stack pointer of the code suspended on it (0: it runs, or nothing is on it).
    sp: usize,
    /// The address of the host it was switched with (0: not yet).
    host: usize,
    _host: PhantomData<fn(&mut H)>,
}

impl<H: Host> Stack<H> {
    /// The stack the thread started on.
    pub fn thread() -> Self { Stack { lo: 0, sp: 0, host: 0, _host: PhantomData } }

    /// A stack whose first switch calls `H::fiber_main`.  None if there is no memory for it.
    pub fn new() -> Option<Self> {
        let lo = match POOL.with_borrow_mut(|p| p.pop()) {
            Some(lo) => lo,
            None => {
                // unsafe 2: a new mapping at an address the kernel picks; no memory in use changes.
                let lo = unsafe { mmap(std::ptr::null_mut(), PAGE + STACK_BYTES, PROT_RW, MAP_PRIVATE | MAP_ANON | MAP_NORESERVE, -1, 0) } as usize;
                if lo == usize::MAX {
                    return None;
                }
                // unsafe 3: the lowest page of the mapping just made, which nothing uses.
                if unsafe { mprotect(lo as *mut u8, PAGE, PROT_NONE) } != 0 {
                    unmap(lo);
                    return None;
                }
                lo
            }
        };
        let mut s = Stack { lo, sp: 0, host: 0, _host: PhantomData };
        // What `switch_stack` pops: r15 r14 r13 r12 rbx rbp, then its return address.
        let frame: [usize; 8] = [0, 0, 0, enter::<H> as *const () as usize, 0, 0, fiber_start as *const () as usize, 0];
        let sp = s.top() - size_of_val(&frame);
        // unsafe 5: the top 64 bytes of a mapped stack that no code runs on (new, or released).
        unsafe { std::ptr::copy_nonoverlapping(frame.as_ptr(), sp as *mut usize, frame.len()) };
        s.sp = sp;
        Some(s)
    }

    /// The stack pointer of the code suspended on it (0: none).
    pub fn suspended_at(&self) -> usize { self.sp }

    /// The end (the highest address) of the stack; 0 for the thread's own.
    pub fn top(&self) -> usize { if self.lo == 0 { 0 } else { self.lo + PAGE + STACK_BYTES } }
}

impl<H> Drop for Stack<H> {
    /// The code suspended on it (if any) is never continued; its Rust values are not dropped.
    fn drop(&mut self) {
        // The thread's own; or the one running, which cannot be released (it leaks).
        if self.lo == 0 || self.lo == RUNNING.get() {
            return;
        }
        let lo = self.lo;
        let kept = POOL.with_borrow_mut(|p| {
            let room = p.len() < POOL_MAX;
            if room {
                p.push(lo);
            }
            room
        });
        if kept {
            // unsafe 6: the pages of this unused stack below its warm top: they read as zero after.
            unsafe { madvise((lo + PAGE) as *mut u8, STACK_BYTES - WARM, MADV_DONTNEED) };
        } else {
            unmap(lo);
        }
    }
}

/// Unmaps the stack at `lo` (private: only `Stack::new` and its `drop` have such an address).
fn unmap(lo: usize) {
    // unsafe 4: the whole mapping, made by `Stack::new`; nothing runs on it or refers into it.
    unsafe { munmap(lo as *mut u8, PAGE + STACK_BYTES) };
}

// unsafe 7: the switch.  rdi: where to save rsp, rsi: the rsp to continue at, rdx: the host
// (what a new stack's `fiber_start` gets in rax).
#[unsafe(naked)]
unsafe extern "C" fn switch_stack(_save: *mut usize, _to: usize, _host: *mut u8) {
    std::arch::naked_asm!(
        "push rbp",
        "push rbx",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "mov [rdi], rsp",
        "mov rsp, rsi",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rbx",
        "pop rbp",
        "mov rax, rdx",
        "ret",
    );
}

// unsafe 8: where the first switch to a new stack returns to.  r12: `enter::<H>` (the frame
// `Stack::new` wrote), rax: the host.
#[unsafe(naked)]
extern "C" fn fiber_start() {
    std::arch::naked_asm!("mov rdi, rax", "and rsp, -16", "call r12", "ud2");
}

extern "C" fn enter<H: Host>(host: *mut u8) -> ! {
    // unsafe 9: the host `switch` was called with, which is suspended in that call (one stack
    // runs at a time).
    let host = unsafe { &mut *(host as *mut H) };
    host.fiber_main()
}

/// Suspends the code running, on the stack `from` of `host`, and continues what is suspended on
/// its stack `to` (or starts it).  It returns when something switches back to `from`.
pub fn switch<H: Host>(host: &mut H, from: usize, to: usize) {
    let me = host as *mut H as usize;
    let t = host.stack(to);
    assert!(t.sp != 0, "a switch to a stack that runs or has nothing on it");
    assert!(t.host == 0 || t.host == me, "a switch with another host");
    t.host = me;
    let (to_sp, to_lo) = (std::mem::take(&mut t.sp), t.lo);
    let f = host.stack(from);
    assert!(f.lo == RUNNING.get() && f.sp == 0, "a switch from a stack that does not run");
    f.host = me;
    let save = &raw mut f.sp;
    RUNNING.set(to_lo);
    // unsafe 10: `to_sp` was saved by this call on a stack that is still mapped (its `Stack` is
    // borrowed from the host), or written by `Stack::new`, and is used once (taken above);
    // `save` is in the `Stack` of the stack running, and is written before the switch.
    unsafe { switch_stack(save, to_sp, me as *mut u8) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two stacks (0: the thread's) that pass a counter back and forth.
    struct Ping {
        stacks: Vec<Stack<Ping>>,
        log: Vec<u32>,
    }

    impl Host for Ping {
        fn stack(&mut self, i: usize) -> &mut Stack<Self> { &mut self.stacks[i] }
        fn fiber_main(&mut self) -> ! {
            // Deep enough to touch pages below the first.
            fn deep(n: u32) -> u32 { if n == 0 { 0 } else { std::hint::black_box(deep(n - 1) + 1) } }
            for i in 0.. {
                self.log.push(100 + i + deep(1000) - 1000);
                switch(self, 1, 0);
            }
            unreachable!()
        }
    }

    #[test]
    fn switches() {
        let mut p = Ping { stacks: vec![Stack::thread(), Stack::new().unwrap()], log: Vec::new() };
        for i in 0..3 {
            p.log.push(i);
            switch(&mut p, 0, 1);
        }
        assert_eq!(p.log, [0, 100, 1, 101, 2, 102]);
        // The suspended stack is dropped with its host, and its mapping is used again.
        let lo = p.stacks[1].lo;
        drop(p);
        let s = Stack::<Ping>::new().unwrap();
        assert_eq!(s.lo, lo);
    }

    #[test]
    #[should_panic(expected = "does not run")]
    fn switch_from_a_stack_that_does_not_run() {
        let mut p = Ping { stacks: vec![Stack::thread(), Stack::new().unwrap(), Stack::new().unwrap()], log: Vec::new() };
        switch(&mut p, 2, 1);
    }

    #[test]
    #[should_panic(expected = "runs or has nothing")]
    fn switch_to_the_stack_running() {
        let mut p = Ping { stacks: vec![Stack::thread()], log: Vec::new() };
        switch(&mut p, 0, 0);
    }
}
