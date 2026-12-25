//! The border to C of the layer for C extensions (docs/cext.md): all its `unsafe`, one operation
//! each, numbered as in docs/unsafe.md 7.  gcext.c calls the functions of `Api`; what they do is
//! in mod.rs (safe).

use super::{Word, api};
use crate::heap::Collector;
use crate::vm::Vm;
use std::cell::Cell;
use std::ffi::{CStr, c_char, c_void};

// unsafe 1: the functions of gcext.c, which build.rs compiles into the program.
unsafe extern "C" {
    fn gcx_init(api: *const api::Api, names: *const c_char) -> i32;
    fn gcx_enter(f: usize, arity: i32, argc: i32, argv: *mut Word, this: Word, out: *mut Word) -> i32;
    fn gcx_open(path: *const c_char, init: *const c_char, error: *mut *const c_char) -> usize;
    fn gcx_symbol(lib: usize, name: *const c_char) -> usize;
    fn gcx_mark(dmark: usize, p: usize);
    fn gcx_free(d: *const super::CData);
    fn gcx_swap(fiber: *mut FiberState);
}

/// What gcext.c has of a fiber in thread-local variables: the innermost setjmp, the calls of
/// `rb_exec_recursive` running, the copies of IOs (`rb_io_t`).
#[repr(C)]
#[derive(Default)]
pub(super) struct FiberState([usize; 3]);

thread_local! {
    /// The VM whose extension code ran last; null while a `dmark` or `dfree` runs.
    static VM: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) };
    /// The collection whose `dmark` runs.
    static TRACER: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) };
}

/// Gives gcext.c the table of functions; false: the two sides do not agree on it.
pub(super) fn init(api: &'static api::Api, names: &'static CStr) -> bool {
    // unsafe 2: gcext.c keeps the pointer; both live as long as the program.
    unsafe { gcx_init(api, names.as_ptr()) == 0 }
}

/// Calls the extension's function at `f`: its value, or None if it raised (`CextVm::pending`).
pub(super) fn enter(vm: &mut Vm, f: usize, arity: i32, argv: &mut [Word], this: Word) -> Option<Word> {
    let mut out = 0;
    // (not put back after: a fiber that ends its call would take it from another's that runs)
    VM.set((vm as *mut Vm).cast());
    // unsafe 3: `f` was given with its arity by the extension.  `vm` is not used here until C
    // returns; the functions C calls borrow it (`vm()`).  A longjmp ends in gcx_enter: no
    // Rust frame is skipped.
    let raised = unsafe { gcx_enter(f, arity, argv.len() as i32, argv.as_mut_ptr(), this, &mut out) };
    (raised == 0).then_some(out)
}

/// The VM, for the function that C calls.
#[inline(always)]
pub(super) fn vm<'a>() -> &'a mut Vm<'static> {
    let p = VM.get();
    if p.is_null() {
        no_vm();
    }
    // unsafe 4: `enter`'s argument, whose Rust frame waits for C to return: the only reference
    // to the VM in use is this one, until the function C called returns.
    unsafe { &mut *p.cast() }
}

#[cold]
#[inline(never)]
fn no_vm() -> ! {
    eprintln!("garuby: a function of the C API was called by a mark or free function, or in a thread of the extension's own");
    std::process::abort();
}

#[inline(always)]
pub(super) fn during_gc() -> bool { VM.get().is_null() }

/// What C passes as (pointer, length).
pub(super) fn words<'a>(p: *const Word, n: i64) -> &'a [Word] {
    if n <= 0 {
        return &[];
    }
    // unsafe 5: the caller's array of `n` VALUEs, read before the function returns.
    unsafe { std::slice::from_raw_parts(p, n as usize) }
}

pub(super) fn bytes<'a>(p: *const u8, n: i64) -> &'a [u8] {
    if n <= 0 || p.is_null() {
        return &[];
    }
    // unsafe 6: as `words`.
    unsafe { std::slice::from_raw_parts(p, n as usize) }
}

/// The word at `at`: a variable that `rb_gc_register_address` named, or a word of a C stack.
#[inline(always)]
fn read(at: usize) -> Word {
    // unsafe 7: the extension promised the variable until it takes it back; the words of a
    // stack are between its pointer and the frame that entered the extension.
    unsafe { std::ptr::with_exposed_provenance::<Word>(at).read_volatile() }
}

pub(super) fn mark_address(c: &mut Collector, at: usize) { c.mark_word(read(at)) }

/// Marks what the words of a native stack from `lo` up to `hi` may name.
pub(super) fn mark_stack(c: &mut Collector, lo: usize, hi: usize) {
    for at in (lo.next_multiple_of(8)..hi).step_by(8) {
        c.mark_word(read(at));
    }
}

/// `mark_stack` of the stack running up to `hi`, and of the registers that a C function above may
/// have left values in (nobody below it has saved those it did not need).
#[inline(never)]
pub(super) fn mark_running_stack(c: &mut Collector, hi: usize) {
    let mut saved = [0 as Word; 6];
    let at = saved.as_mut_ptr();
    // unsafe 8: stores the callee-saved registers in `saved`.
    unsafe {
        std::arch::asm!("mov [{0}], rbx", "mov [{0} + 8], rbp", "mov [{0} + 16], r12", "mov [{0} + 24], r13", "mov [{0} + 32], r14", "mov [{0} + 40], r15", in(reg) at, options(nostack, preserves_flags));
    }
    saved.iter().for_each(|&w| c.mark_word(w));
    // (`saved` is in this frame: the frames of the callers are above it)
    mark_stack(c, at.expose_provenance(), hi);
}

/// Runs a `dmark` in the collection `c`.
pub(super) fn trace(c: &mut Collector, dmark: usize, data: usize) {
    let vm = VM.replace(std::ptr::null_mut());
    TRACER.set((c as *mut Collector).cast());
    // unsafe 10: both are of one `rb_data_type_t` of the extension.
    unsafe { gcx_mark(dmark, data) };
    TRACER.set(std::ptr::null_mut());
    VM.set(vm);
}

/// Frees the struct of `d`, whose object is dead, as its `dfree` says.
pub(super) fn free(d: &super::CData) {
    let vm = VM.replace(std::ptr::null_mut());
    // unsafe 15: `d` is dropped by this, once.
    unsafe { gcx_free(d) };
    VM.set(vm);
}

/// `dlopen` and the address of the function `init`, or what is wrong.
pub(super) fn open(path: &CStr, init: &CStr) -> Result<(usize, usize), String> {
    let mut error = std::ptr::null();
    // unsafe 11: loading a library runs its constructors; the file says it was built for us.
    let lib = unsafe { gcx_open(path.as_ptr(), init.as_ptr(), &mut error) };
    if lib == 0 {
        // unsafe 12: gcx_open's message, a string that lives until its next call.
        return Err(unsafe { CStr::from_ptr(error) }.to_string_lossy().into_owned());
    }
    Ok((lib, symbol(lib, init)))
}

pub(super) fn symbol(lib: usize, name: &CStr) -> usize {
    // unsafe 13: `lib` is from `open`, and is never closed.
    unsafe { gcx_symbol(lib, name.as_ptr()) }
}

/// Trades the fiber's part of gcext.c's state for `s`: before and after a switch of fibers.
pub(super) fn swap(s: &mut FiberState) {
    // unsafe 14: three variables of gcext.c; what they get is what this gave before, or zeros.
    unsafe { gcx_swap(s) }
}

/// The collector whose `dmark` runs.
pub(super) fn tracer<'a>() -> Option<&'a mut Collector> {
    let c = TRACER.get();
    // unsafe 9: `trace`'s argument, which waits for the `dmark` to return.
    (!c.is_null()).then(|| unsafe { &mut *c.cast::<Collector>() })
}

thread_local! {
    /// Variables that a `dfree` took back (`rb_gc_unregister_address`): the next collection
    /// takes them from the list, before it reads any.
    static TAKEN_BACK: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}
pub(super) fn take_back(at: usize) { TAKEN_BACK.with_borrow_mut(|l| l.push(at)) }
pub(super) fn taken_back() -> Vec<usize> { TAKEN_BACK.with_borrow_mut(std::mem::take) }
