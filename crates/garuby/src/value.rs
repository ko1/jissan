//! Tagged VALUE.  Only immediates exist so far: Fixnum (63 bits, low bit 1 as in CRuby), nil,
//! true, false and the main object.  Heap objects come with the GC.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Value(u64);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    Object,
    Integer,
    NilClass,
    TrueClass,
    FalseClass,
}

impl Class {
    pub fn name(self) -> &'static str {
        match self {
            Class::Object => "Object",
            Class::Integer => "Integer",
            Class::NilClass => "NilClass",
            Class::TrueClass => "TrueClass",
            Class::FalseClass => "FalseClass",
        }
    }
}

impl Value {
    pub const FALSE: Value = Value(0x00);
    pub const NIL: Value = Value(0x04);
    pub const TRUE: Value = Value(0x14);
    /// The top-level `self`, an immediate until there are heap objects.
    pub const MAIN: Value = Value(0x24);

    pub const FIXNUM_MAX: i64 = (1 << 62) - 1;
    pub const FIXNUM_MIN: i64 = -(1 << 62);

    pub fn fixnum(n: i64) -> Option<Value> {
        (Self::FIXNUM_MIN..=Self::FIXNUM_MAX).contains(&n).then_some(Value(((n as u64) << 1) | 1))
    }
    pub fn bool(b: bool) -> Value { if b { Value::TRUE } else { Value::FALSE } }

    pub fn is_fixnum(self) -> bool { self.0 & 1 == 1 }
    pub fn both_fixnum(self, o: Value) -> bool { self.0 & o.0 & 1 == 1 }
    pub fn as_fixnum(self) -> i64 { (self.0 as i64) >> 1 }
    /// Everything but nil and false.
    pub fn truthy(self) -> bool { self.0 & !0x04 != 0 }

    // Fixnum arithmetic on the tagged words; `None` on overflow.  Both must be Fixnums.
    pub fn fix_add(self, o: Value) -> Option<Value> { (self.0 as i64).checked_add(o.0 as i64 - 1).map(|r| Value(r as u64)) }
    pub fn fix_sub(self, o: Value) -> Option<Value> { (self.0 as i64).checked_sub(o.0 as i64 - 1).map(|r| Value(r as u64)) }
    pub fn fix_mul(self, o: Value) -> Option<Value> { self.as_fixnum().checked_mul(o.as_fixnum()).and_then(Value::fixnum) }
    /// Signed order of two Fixnums (the tag does not change it).
    pub fn fix_cmp(self, o: Value) -> std::cmp::Ordering { (self.0 as i64).cmp(&(o.0 as i64)) }

    pub fn class(self) -> Class {
        if self.is_fixnum() {
            return Class::Integer;
        }
        match self {
            Value::NIL => Class::NilClass,
            Value::TRUE => Class::TrueClass,
            Value::FALSE => Class::FalseClass,
            _ => Class::Object,
        }
    }

    pub fn inspect(self) -> String {
        if self.is_fixnum() {
            return self.as_fixnum().to_string();
        }
        match self {
            Value::NIL => "nil".into(),
            Value::TRUE => "true".into(),
            Value::FALSE => "false".into(),
            _ => "main".into(),
        }
    }
}
