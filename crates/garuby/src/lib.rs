//! garuby: Grand Ancestor Ruby.  Ruby source -> prism AST -> BASSAN -> interpreter.
#![deny(unsafe_code)]

pub mod array;
pub mod bigint;
pub mod bignum;
pub mod fdlibm;
pub mod binding;
pub mod builtins;
pub mod code;
pub mod compile;
pub mod fiber;
#[allow(unsafe_code)] // the native stacks of fibers and the switch (docs/unsafe.md)
pub mod fiber_os;
pub mod float;
pub mod hash;
pub mod math;
pub mod heap;
#[allow(unsafe_code)] // the heap over raw memory, not wired in yet (docs/heap2.md, docs/unsafe.md 4)
pub mod heap2;
pub mod insn;
pub mod jit;
pub mod method;
#[allow(unsafe_code)] // the FFI to prism (C)
pub mod prism;
pub mod proc;
pub mod random;
pub mod regexp_stub;
pub mod shape;
pub mod cvar;
pub mod env;
pub mod stdio;
pub mod strings;
pub mod structs;
pub mod require;
pub mod prism_ast;
pub mod prism_generic;
pub mod value;
pub mod vm;
