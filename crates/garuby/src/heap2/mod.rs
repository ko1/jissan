//! The heap of docs/heap2.md, not wired into the interpreter yet (H1a and H1b's commit A): a
//! reference is the address of its object, objects are a 16-byte header and their slots in raw
//! memory, and Cheney's collector copies bytes.  H1b replaces heap.rs with it and renames it
//! `heap`.
//!
//! * `crate::value::Value` is the one-word value; its reference here is an address (`is_ref`).
//! * mem.rs: the spaces (`mmap`), the checking mode's ranges that fault, its fault handler.
//! * buf.rs: `ArrayBuf` / `StrBuf`, the view of an Array's or String's block that changes its length.
//! * data.rs: the fields of a Proc, a Binding, a Method; the payload types of the `EXTERNAL` kinds.
//! * object.rs: the layout (`repr(C)`, `offset_of!`), bump allocation, the accessors.
//! * gc.rs: the collector.
//! * config.rs: `Config` from the environment, the stress banner and statistics line, `init_checks`.
//!
//! All of this module's `unsafe` is listed in docs/unsafe.md 4; the rule it rests on, which no
//! code checks in a release build: **a reference is used only while it is current** (it was
//! read from a root, or made, after the last GC point).

mod buf;
pub mod config;
mod data;
mod gc;
mod mem;
mod object;

pub use buf::{ArrayBuf, Buf, Elem, StrBuf};
pub use config::{init_checks, stats_line, stress_banner};
pub use data::{BindingData, ClassRefs, ExceptionData, Inline, Jump, MethodData, Pending, Place, ProcData};
pub use gc::{Collector, Pos};
pub use mem::{Backing, PAGE, install_fault_handler};
pub use object::*;

#[cfg(test)]
mod tests;
