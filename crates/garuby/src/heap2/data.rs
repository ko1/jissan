//! What the heap's objects hold besides slots, elements and bytes: the fields of a Proc, a
//! Binding and a Method, which are in line (`Inline`), and the Rust payloads of the `EXTERNAL`
//! kinds (`External`).
//!
//! `ProcData`, `BindingData` and `MethodData` are heap.rs's with the same field names, laid out
//! for raw memory (`repr(C)`, the `Value`s first: the collector traces those words and copies
//! the rest).  heap.rs's go with it at the switch (docs/heap2.md 6.7).

use super::object::{External, Kind};
use crate::bigint::BigInt;
use crate::hash::RHash;
use crate::heap::{ExceptionData, Place};
use crate::insn::{FuncId, Sym};
use crate::regexp_stub::{MatchDataData, RegexpData};
use crate::value::{ClassId, Value};
use std::mem::{align_of, offset_of, size_of};

/// A Proc: a block or lambda that outlived the call it was given to, or `&:name`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ProcData {
    pub self_v: Value,
    /// The environment it was made in (nil if none).
    pub env: Value,
    /// The block of the method it was made in, as a Proc (nil if none): what `yield` in it
    /// calls, also after the method returned (as CRuby's vm_block_handler_escape).
    pub outer: Value,
    /// The serial of the frame `return` in it leaves (0: none).
    pub home: u64,
    pub func: FuncId,
    /// The method it was made in (for `super`).
    pub method: Option<(ClassId, Sym)>,
    /// The lexical scope it was made in (`Vm::crefs`).
    pub cref: u32,
    /// The handle (`Vm::blocks`) of the block literal it was made of, for `break` in it while
    /// that call runs (`Vm::push_proc` checks the block there is still it); `NO_BLOCK` if none.
    pub brk: u32,
    /// `&:name`: calls `name` on its first argument.
    pub sym: Option<Sym>,
    pub lambda: bool,
}

/// A Binding (binding.rs): the frame it was made of, as far as it outlives the frame.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BindingData {
    /// The environment the frame saw (nil if none); its locals in registers are lost.
    pub env: Value,
    pub self_v: Value,
    /// The frame's block as a Proc (nil if none): what `yield` in `Binding#eval` calls.
    pub blk: Value,
    pub home: u64,
    /// The function of the frame: where its names start (`Vm::scope_info`).
    pub func: FuncId,
    pub cref: u32,
    pub method: Option<(ClassId, Sym)>,
    pub file: u32,
    pub line: u32,
}

/// A Method (`obj.method(:x)`) or, with `recv` UNDEF, an UnboundMethod: the entry found when it
/// was made, so a later redefinition does not change what it calls (as CRuby).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MethodData {
    pub recv: Value,
    pub entry: crate::vm::Method,
    /// Where in the ancestors of `from` (of the receiver's class for a Method) the entry was found; usize::MAX if unknown.  A module included twice has two places.
    pub at: usize,
    pub owner: ClassId,
    pub mid: Sym,
    /// The class an UnboundMethod was taken from (where `super_method` searches).
    pub from: ClassId,
}

impl std::fmt::Debug for MethodData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Method({:#x}, {:?}#{})", self.recv.raw(), self.owner, self.mid.name()) }
}

mod sealed {
    pub trait Sealed {}
}

/// The fields of an object of an in-line kind: a `repr(C)` struct right after the header.  One
/// type per kind, all here: an object of `KIND` is read as `Self` (docs/unsafe.md 4, #20).
pub trait Inline: Copy + sealed::Sealed + 'static {
    const KIND: Kind;
}

macro_rules! inline {
    ($t:ty, $kind:ident, [$($value:ident),*]) => {
        impl sealed::Sealed for $t {}
        impl Inline for $t {
            const KIND: Kind = Kind::$kind;
        }
        // The collector traces the first `inline_values` words: exactly the `Value`s.
        const _: () = {
            let offsets = [$(offset_of!($t, $value)),*];
            let mut i = 0;
            while i < offsets.len() {
                assert!(offsets[i] == 8 * i);
                i += 1;
            }
            assert!(matches!(Kind::$kind.inline_values(), Some(n) if n == offsets.len()));
            assert!(align_of::<$t>() == 8 && size_of::<$t>() % 8 == 0);
        };
    };
}
inline!(ProcData, Proc, [self_v, env, outer]);
inline!(BindingData, Binding, [env, self_v, blk]);
inline!(MethodData, Method, [recv]);

/// What of an object names classes besides its class (sclass_gc.rs marks them):
/// `Collector::class_refs`.
pub enum ClassRefs<'a> {
    None,
    Proc(&'a ProcData),
    Binding(&'a BindingData),
    Method(&'a MethodData),
    Exception(&'a ExceptionData),
}

impl External for RHash {
    const KIND: Kind = Kind::Hash;
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.each_value_mut(&mut |v| f(v)) }
    fn bytes(&self) -> usize { RHash::bytes(self) }
}

impl External for BigInt {
    const KIND: Kind = Kind::Bignum;
    const FROZEN: bool = true;
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
    fn bytes(&self) -> usize { self.mag.capacity() * size_of::<u32>() }
}

impl External for RegexpData {
    const KIND: Kind = Kind::Regexp;
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
    fn bytes(&self) -> usize { RegexpData::bytes(self) }
}

impl External for MatchDataData {
    const KIND: Kind = Kind::MatchData;
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
    fn bytes(&self) -> usize { MatchDataData::bytes(self) }
}

impl External for ExceptionData {
    const KIND: Kind = Kind::Exception;
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        if let Some(j) = &mut self.jump {
            f(&mut j.value);
        }
    }
    fn bytes(&self) -> usize { self.msg.capacity() + self.backtrace.capacity() * size_of::<Place>() }
}
