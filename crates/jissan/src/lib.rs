//! JISSAN: the JIT backend (docs/jit.md 2.3–2.5).  It knows nothing of Ruby.
//!
//! ```text
//! lir::Func  --verify-->  --regalloc (linear scan)-->  --x64::emit-->  bytes  --mem-->  entry
//! ```
//!
//! The client builds a [`lir::Func`] and gets an entry address from [`Jit::compile`].  Above
//! `x64` nothing is specific to a machine; a second target is another emitter under the same
//! LIR and allocator.

#![deny(unsafe_code)]

pub mod lir;
pub mod live;
pub mod regalloc;
pub mod verify;
pub mod x64;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod jit;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[allow(unsafe_code)]
pub mod mem;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use jit::{Code, Error, Jit, PatchSite};
pub use x64::emit::Options;
