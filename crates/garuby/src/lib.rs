//! garuby: Grand Ancestor Ruby.  Ruby source -> prism AST -> BASSAN -> interpreter.
#![deny(unsafe_code)]

/// `GARUBY_GC_STRESS_CALLS` (docs/gc.md "Validation"): `gc_point!(vm, x, y)` at the start of a
/// function that may collect only on some of its paths collects on every path, in a checking
/// build (debug, or the feature `gc_check`); `x`, `y`: its own references, bound again.
/// Nothing in another build.
#[cfg(any(debug_assertions, feature = "gc_check"))]
macro_rules! gc_point {
    ($vm:expr $(, $v:ident)*) => {
        let [$($v),*] = $vm.gc_point([$($v),*]);
    };
}
#[cfg(not(any(debug_assertions, feature = "gc_check")))]
macro_rules! gc_point {
    ($vm:expr $(, $v:ident)*) => {};
}

pub mod array;
pub mod bigint;
pub mod bignum;
pub mod fdlibm;
pub mod binding;
pub mod builtins;
pub mod cext;
pub mod code;
pub mod compile;
pub mod fiber;
#[allow(unsafe_code)] // the native stacks of fibers and the switch (docs/unsafe.md)
pub mod fiber_os;
pub mod float;
pub mod hash;
mod held;
pub mod locals;
pub mod math;
pub mod pack;
#[allow(unsafe_code)] // the heap over raw memory (docs/heap2.md, docs/unsafe.md 4)
pub mod heap;
pub mod insn;
pub mod interrupt;
pub mod jit;
pub mod method;
#[allow(unsafe_code)] // the FFI to prism (C)
pub mod prism;
pub mod proc;
pub mod random;
pub mod regexp;
pub mod shape;
#[allow(unsafe_code)] // signals (docs/unsafe.md 5)
pub mod signal_os;
pub mod cvar;
pub mod env;
pub mod stdio;
pub mod blop;
pub mod io;
pub mod dirglob;
#[allow(unsafe_code)] // the system calls of IO (docs/unsafe.md IO1..)
pub mod io_fd;
pub mod process;
pub mod enc;
mod vm_str;
pub mod encoding;
pub mod strings;
pub mod structs;
pub mod require;
pub mod prism_ast;
pub mod prism_generic;
pub mod value;
mod handover;
mod watch;
pub mod vm;
