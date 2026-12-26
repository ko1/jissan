//! What the heap's objects hold besides slots, elements and bytes: the fields of a Proc, a
//! Binding and a Method, which are in line (`Inline`), and the Rust payloads of the `EXTERNAL`
//! kinds (`External`).
//!
//! `ProcData`, `BindingData` and `MethodData` are laid out for raw memory (`repr(C)`, the
//! `Value`s first: the collector traces those words and copies the rest).

use super::object::{External, Kind};
use crate::bigint::BigInt;
use crate::hash::RHash;
use crate::insn::{FuncId, Sym};
use crate::regexp::{MatchDataData, RegexpData};
use crate::value::{ClassId, Value};
use std::mem::{align_of, offset_of, size_of};

/// A frame in a backtrace, as the control frame stack had it when the exception was raised; the
/// label (`Object#foo`, `block in ...`) is made when it is shown.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// The function of a Ruby frame; `None` for a builtin.
    pub func: Option<crate::insn::FuncId>,
    /// The method (its owner and name); `None` in a class body or the top level.
    pub method: Option<(ClassId, Sym)>,
    /// (file, line); a builtin's is its caller's.
    pub at: (u32, u32),
}

/// Where a `Jump` goes, by its `tag`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JumpKind {
    /// `break`: the handle of the block (its call returns `value`).
    Break,
    /// `return` in a block: the serial of the method's frame (the method returns `value`).
    Return,
    /// `Kernel#throw`: the number of the `catch` (`Ctx::catches`), which returns `value`.
    Throw,
    /// `Thread#kill`: to the end of the Thread (thread.rs); `Fiber#kill` (the fiber's number): of the fiber.
    Kill,
}

/// `break` / `return` out of a block, or a `throw`, passing through the frames between.
#[derive(Clone, Copy, Debug)]
pub struct Jump {
    pub kind: JumpKind,
    pub tag: usize,
    pub value: Value,
}

#[derive(Debug)]
pub struct ExceptionData {
    /// The message as a text; `raw` has its bytes if they are not that text's.
    pub msg: String,
    /// Its encoding.
    pub enc: crate::enc::Enc,
    pub raw: Option<Box<[u8]>>,
    pub backtrace: Vec<Place>,
    pub jump: Option<Jump>,
}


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
    /// The serial of the frame `return` in it leaves (0: none); a lambda's: that of the method
    /// it was made in, whose `$~` it sees (`Vm::match_home`).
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
    pub sym: Option<crate::insn::SymKey>,
    pub lambda: bool,
    /// Which of the places its owner has in the ancestors `method` ran as when the Proc was made
    /// (`Vm::super_place`), for `super`.
    pub place: u32,
    /// The class of the method's self, if the Proc has another one (`instance_exec`); else `NO_CLASS`
    /// (`BlockRef::self_class`).
    pub self_class: ClassId,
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
    /// The place of `owner` in the ancestors that the entry was found at (as `ProcData::place`): a module
    /// may be there twice.
    pub at: u32,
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

/// What an allocation was handed, while the collection before it runs (docs/heap2.md 6.5.3
/// (2)): `Vm::collect` forwards its values with the roots, and the allocation reads them after.
pub trait Pending {
    /// Every reference it holds.
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value));
    /// What of it names classes besides its values (sclass_gc.rs).
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::None }
}

impl Pending for () {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

impl Pending for Value {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { f(self) }
}

impl<const N: usize> Pending for [Value; N] {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.iter_mut().for_each(f) }
}

impl Pending for Vec<Value> {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.iter_mut().for_each(f) }
}

/// Both of a pair (an exception's data and the values of its instance variables).
impl<A: Pending, B: Pending> Pending for (A, B) {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        self.0.trace(f);
        self.1.trace(f);
    }
    fn class_refs(&self) -> ClassRefs<'_> { self.0.class_refs() }
}

impl Pending for ProcData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        f(&mut self.self_v);
        f(&mut self.env);
        f(&mut self.outer);
    }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Proc(self) }
}

impl Pending for BindingData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        f(&mut self.env);
        f(&mut self.self_v);
        f(&mut self.blk);
    }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Binding(self) }
}

impl Pending for MethodData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { f(&mut self.recv) }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Method(self) }
}

impl Pending for RHash {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { self.each_value_mut(&mut |v| f(v)) }
}

impl Pending for ExceptionData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        if let Some(j) = &mut self.jump {
            f(&mut j.value);
        }
    }
    fn class_refs(&self) -> ClassRefs<'_> { ClassRefs::Exception(self) }
}

impl Pending for BigInt {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

impl Pending for RegexpData {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

impl Pending for MatchDataData {
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { MatchDataData::trace(self, f) }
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
    fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) { MatchDataData::trace(self, f) }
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

/// An IO (a File, a pipe, `STDIN`): its fd and buffers are Rust values the object owns; the fd is
/// closed when the object is not copied (`Drop` of `IoData`).  It holds no references.
impl External for crate::io::IoData {
    const KIND: Kind = Kind::Io;
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
    fn bytes(&self) -> usize { crate::io::IoData::bytes(self) }
}

impl Pending for crate::io::IoData {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}
