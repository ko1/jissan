//! The heap of docs/heap2.md, not wired into the interpreter yet (step H1a): a reference is the
//! address of its object, objects are a 16-byte header and their slots in raw memory, and
//! Cheney's collector copies bytes.  H1b replaces heap.rs with it and renames it `heap`.
//!
//! * value.rs: the one-word value (the immediates of `crate::value`, a reference = an address).
//! * mem.rs: the spaces (`mmap`), the checking mode's ranges that fault, its fault handler.
//! * object.rs: the layout (`repr(C)`, `offset_of!`), bump allocation, the accessors.
//! * gc.rs: the collector.
//! * config.rs: `Config` from the environment, the stress banner and statistics line, `init_checks`.
//!
//! All of this module's `unsafe` is listed in docs/unsafe.md 4; the rule it rests on, which no
//! code checks in a release build: **a reference is used only while it is current** (it was
//! read from a root, or made, after the last GC point).

pub mod config;
mod gc;
mod mem;
mod object;
mod value;

pub use config::{init_checks, stats_line, stress_banner};
pub use gc::{Collector, Pos};
pub use mem::{Backing, PAGE, install_fault_handler};
pub use object::*;
pub use value::Value;

#[cfg(test)]
mod tests;
