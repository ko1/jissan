//! The one-word value of the new heap (docs/heap2.md 4.1): the immediates of value.rs, and a
//! reference that is the address of its object.  H1b makes this and `crate::value::Value` one.

use crate::insn::Sym;
use crate::value::ClassId;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Value(u64);

const TAG_CLASS: u64 = 0x2c;
const TAG_SYMBOL: u64 = 0x0c;

impl Value {
    pub const FALSE: Value = Value(0x00);
    pub const NIL: Value = Value(0x04);
    pub const TRUE: Value = Value(0x14);
    pub const UNDEF: Value = Value(0x34);

    pub const FIXNUM_MAX: i64 = (1 << 62) - 1;
    pub const FIXNUM_MIN: i64 = -(1 << 62);

    pub fn fixnum(n: i64) -> Option<Value> { (Self::FIXNUM_MIN..=Self::FIXNUM_MAX).contains(&n).then_some(Value(((n as u64) << 1) | 1)) }
    #[inline]
    pub fn from_i32(n: i32) -> Value { Value(((n as i64 as u64) << 1) | 1) }
    pub const fn class(id: ClassId) -> Value { Value((id.0 as u64) << 8 | TAG_CLASS) }
    pub fn symbol(s: Sym) -> Value { Value((s.0 as u64) << 8 | TAG_SYMBOL) }
    /// A value of today's encoding that is not a reference: the bits are the same.
    pub fn from_immediate(v: crate::value::Value) -> Option<Value> { (!v.is_object()).then_some(Value(v.raw())) }

    #[inline]
    pub fn is_fixnum(self) -> bool { self.0 & 1 == 1 }
    #[inline]
    pub fn as_fixnum(self) -> i64 { (self.0 as i64) >> 1 }
    pub fn as_class(self) -> Option<ClassId> { (self.0 & 0xff == TAG_CLASS).then_some(ClassId((self.0 >> 8) as u32)) }
    pub fn truthy(self) -> bool { self.0 & !0x04 != 0 }
    pub fn raw(self) -> u64 { self.0 }

    /// A reference: an 8-byte aligned address, never 0 (`false`).  Every immediate has low bits
    /// 1, 10 or 100.
    #[inline]
    pub fn is_ref(self) -> bool { self.0 & 7 == 0 && self.0 != 0 }

    // Only the heap makes a reference, and only it reads the address.
    #[inline]
    pub(super) fn from_addr(a: usize) -> Value { Value(a as u64) }
    #[inline]
    pub(super) fn addr(self) -> usize { self.0 as usize }
    /// A length or a count as a tagged Fixnum (an Array's `len`).
    #[inline]
    pub(super) fn from_len(n: usize) -> Value { Value((n as u64) << 1 | 1) }
    #[inline]
    pub(super) fn as_len(self) -> usize { (self.0 >> 1) as usize }
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_fixnum() {
            write!(f, "{}", self.as_fixnum())
        } else if self.is_ref() {
            write!(f, "ref:{:#x}", self.0)
        } else {
            write!(f, "imm:{:#x}", self.0)
        }
    }
}
