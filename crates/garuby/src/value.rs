//! Tagged VALUE: Fixnum (63 bits, low bit 1 as in CRuby), flonum (low bits 10, CRuby's encoding,
//! docs/float.md), nil, true, false, Symbol, a class (an index into the VM's class table, which
//! does not move), or a reference to a heap object (its index in the heap and the epoch of the
//! heap, see heap.rs).

use crate::insn::Sym;

// A register is one machine word, which JIT code reads and writes (docs/jit.md 4.1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(transparent)]
pub struct Value(u64);

impl Default for Value {
    fn default() -> Self { Value::NIL }
}

/// An index into the VM's class table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClassId(pub u32);

/// The classes that exist at boot: (name, superclass).  `ClassId(i)` is entry `i`.
pub const BUILTIN_CLASSES: [(&str, Option<ClassId>); 48] = [
    ("Object", Some(ClassId::BASIC_OBJECT)),
    ("Class", Some(ClassId::MODULE)),
    ("Integer", Some(ClassId::NUMERIC)),
    ("NilClass", Some(ClassId::OBJECT)),
    ("TrueClass", Some(ClassId::OBJECT)),
    ("FalseClass", Some(ClassId::OBJECT)),
    ("Exception", Some(ClassId::OBJECT)),
    ("ScriptError", Some(ClassId::EXCEPTION)),
    ("NotImplementedError", Some(ClassId::SCRIPT_ERROR)),
    ("SystemStackError", Some(ClassId::EXCEPTION)),
    ("StandardError", Some(ClassId::EXCEPTION)),
    ("ArgumentError", Some(ClassId::STANDARD_ERROR)),
    ("NameError", Some(ClassId::STANDARD_ERROR)),
    ("NoMethodError", Some(ClassId::NAME_ERROR)),
    ("RuntimeError", Some(ClassId::STANDARD_ERROR)),
    ("TypeError", Some(ClassId::STANDARD_ERROR)),
    ("ZeroDivisionError", Some(ClassId::STANDARD_ERROR)),
    ("LocalJumpError", Some(ClassId::STANDARD_ERROR)),
    // A `break` or `return` out of a block on its way (vm.rs `Jump`).  No `rescue` matches it.
    ("<jump>", None),
    ("Symbol", Some(ClassId::OBJECT)),
    ("Module", Some(ClassId::OBJECT)),
    ("Kernel", None),
    ("String", Some(ClassId::OBJECT)),
    ("FrozenError", Some(ClassId::RUNTIME_ERROR)),
    ("Array", Some(ClassId::OBJECT)),
    ("Range", Some(ClassId::OBJECT)),
    ("IndexError", Some(ClassId::STANDARD_ERROR)),
    ("RangeError", Some(ClassId::STANDARD_ERROR)),
    ("KeyError", Some(ClassId::INDEX_ERROR)),
    ("StopIteration", Some(ClassId::INDEX_ERROR)),
    ("Hash", Some(ClassId::OBJECT)),
    ("Proc", Some(ClassId::OBJECT)),
    ("NoMatchingPatternError", Some(ClassId::STANDARD_ERROR)),
    ("NoMatchingPatternKeyError", Some(ClassId::NO_MATCHING_PATTERN_ERROR)),
    ("<env>", None),
    ("Float", Some(ClassId::NUMERIC)),
    ("FloatDomainError", Some(ClassId::RANGE_ERROR)),
    ("Fiber", Some(ClassId::OBJECT)),
    ("FiberError", Some(ClassId::STANDARD_ERROR)),
    ("Method", Some(ClassId::OBJECT)),
    ("UnboundMethod", Some(ClassId::OBJECT)),
    ("Regexp", Some(ClassId::OBJECT)),
    ("MatchData", Some(ClassId::OBJECT)),
    ("RegexpError", Some(ClassId::STANDARD_ERROR)),
    ("LoadError", Some(ClassId::SCRIPT_ERROR)),
    ("SyntaxError", Some(ClassId::SCRIPT_ERROR)),
    ("BasicObject", None),
    ("Numeric", Some(ClassId::OBJECT)),
];

/// The entries of `BUILTIN_CLASSES` that are modules.
pub const BUILTIN_MODULES: [ClassId; 1] = [ClassId::KERNEL];

impl ClassId {
    pub const OBJECT: ClassId = ClassId(0);
    pub const CLASS: ClassId = ClassId(1);
    pub const INTEGER: ClassId = ClassId(2);
    pub const NIL_CLASS: ClassId = ClassId(3);
    pub const TRUE_CLASS: ClassId = ClassId(4);
    pub const FALSE_CLASS: ClassId = ClassId(5);
    pub const EXCEPTION: ClassId = ClassId(6);
    pub const SCRIPT_ERROR: ClassId = ClassId(7);
    pub const NOT_IMPLEMENTED_ERROR: ClassId = ClassId(8);
    pub const SYSTEM_STACK_ERROR: ClassId = ClassId(9);
    pub const STANDARD_ERROR: ClassId = ClassId(10);
    pub const ARGUMENT_ERROR: ClassId = ClassId(11);
    pub const NAME_ERROR: ClassId = ClassId(12);
    pub const NO_METHOD_ERROR: ClassId = ClassId(13);
    pub const RUNTIME_ERROR: ClassId = ClassId(14);
    pub const TYPE_ERROR: ClassId = ClassId(15);
    pub const ZERO_DIVISION_ERROR: ClassId = ClassId(16);
    pub const LOCAL_JUMP_ERROR: ClassId = ClassId(17);
    pub const JUMP: ClassId = ClassId(18);
    pub const SYMBOL: ClassId = ClassId(19);
    pub const MODULE: ClassId = ClassId(20);
    pub const KERNEL: ClassId = ClassId(21);
    pub const STRING: ClassId = ClassId(22);
    pub const FROZEN_ERROR: ClassId = ClassId(23);
    pub const ARRAY: ClassId = ClassId(24);
    pub const RANGE: ClassId = ClassId(25);
    pub const INDEX_ERROR: ClassId = ClassId(26);
    pub const RANGE_ERROR: ClassId = ClassId(27);
    pub const KEY_ERROR: ClassId = ClassId(28);
    pub const STOP_ITERATION: ClassId = ClassId(29);
    pub const HASH: ClassId = ClassId(30);
    pub const PROC: ClassId = ClassId(31);
    pub const NO_MATCHING_PATTERN_ERROR: ClassId = ClassId(32);
    pub const NO_MATCHING_PATTERN_KEY_ERROR: ClassId = ClassId(33);
    /// Environments are heap objects but not Ruby values; they have a class of their own.
    pub const ENV: ClassId = ClassId(34);
    pub const FLOAT: ClassId = ClassId(35);
    pub const FLOAT_DOMAIN_ERROR: ClassId = ClassId(36);
    pub const FIBER: ClassId = ClassId(37);
    pub const FIBER_ERROR: ClassId = ClassId(38);
    pub const METHOD: ClassId = ClassId(39);
    pub const UNBOUND_METHOD: ClassId = ClassId(40);
    pub const REGEXP: ClassId = ClassId(41);
    pub const MATCH_DATA: ClassId = ClassId(42);
    pub const REGEXP_ERROR: ClassId = ClassId(43);
    pub const LOAD_ERROR: ClassId = ClassId(44);
    pub const SYNTAX_ERROR: ClassId = ClassId(45);
    pub const BASIC_OBJECT: ClassId = ClassId(46);
    pub const NUMERIC: ClassId = ClassId(47);
}

pub enum Kind {
    Fixnum,
    /// A Float in the value itself (other Floats are heap objects).
    Flonum,
    Nil,
    True,
    False,
    Class(ClassId),
    /// A heap object: its index (valid in the current epoch only).
    Object(u32),
    Symbol(Sym),
    /// An optional argument that was not given (never a Ruby value).
    Undef,
}

const TAG_CLASS: u64 = 0x2c;
const TAG_OBJECT: u64 = 0x1c;
const TAG_SYMBOL: u64 = 0x0c;

impl Value {
    pub const FALSE: Value = Value(0x00);
    pub const NIL: Value = Value(0x04);
    pub const TRUE: Value = Value(0x14);
    /// What an optional parameter holds before its default is evaluated.
    pub const UNDEF: Value = Value(0x34);

    pub const FIXNUM_MAX: i64 = (1 << 62) - 1;
    pub const FIXNUM_MIN: i64 = -(1 << 62);

    pub fn fixnum(n: i64) -> Option<Value> {
        (Self::FIXNUM_MIN..=Self::FIXNUM_MAX).contains(&n).then_some(Value(((n as u64) << 1) | 1))
    }
    /// A Fixnum (every `i32` is one).
    #[inline]
    pub fn from_i32(n: i32) -> Value { Value(((n as i64 as u64) << 1) | 1) }
    pub fn bool(b: bool) -> Value { if b { Value::TRUE } else { Value::FALSE } }
    pub const fn class(id: ClassId) -> Value { Value((id.0 as u64) << 8 | TAG_CLASS) }
    /// A reference to heap object `index` in heap epoch `epoch`.
    pub fn object(index: u32, epoch: u16) -> Value { Value((index as u64) << 24 | (epoch as u64) << 8 | TAG_OBJECT) }
    /// (index, epoch) of a reference.
    #[inline]
    pub fn object_parts(self) -> Option<(u32, u16)> { (self.0 & 0xff == TAG_OBJECT).then_some(((self.0 >> 24) as u32, (self.0 >> 8) as u16)) }
    pub fn is_object(self) -> bool { self.0 & 0xff == TAG_OBJECT }
    /// The bits, for the hash of an immediate.
    pub fn raw(self) -> u64 { self.0 }
    /// The value of these bits (machine code's words, docs/jit.md 4.1).
    pub(crate) fn from_raw(bits: u64) -> Value { Value(bits) }
    pub fn symbol(s: Sym) -> Value { Value((s.0 as u64) << 8 | TAG_SYMBOL) }

    // The reference of the heap of docs/heap2.md (`heap2/`, not wired in yet): the object's
    // address, 8-byte aligned and never 0, so no immediate and no `Value::object` is one.
    #[inline]
    pub fn is_ref(self) -> bool { self.0 & 7 == 0 && self.0 != 0 }
    /// Only the heap makes a reference and reads its address (docs/unsafe.md 4.1).
    #[inline]
    pub(crate) fn from_addr(a: usize) -> Value { Value(a as u64) }
    #[inline]
    pub(crate) fn addr(self) -> usize { self.0 as usize }
    /// A length or a count as a tagged Fixnum (an Array's `len`).
    #[inline]
    pub(crate) fn from_len(n: usize) -> Value { Value((n as u64) << 1 | 1) }
    #[inline]
    pub(crate) fn as_len(self) -> usize { (self.0 >> 1) as usize }
    pub(crate) fn as_class(self) -> Option<ClassId> { (self.0 & 0xff == TAG_CLASS).then_some(ClassId((self.0 >> 8) as u32)) }

    pub fn is_fixnum(self) -> bool { self.0 & 1 == 1 }
    pub fn both_fixnum(self, o: Value) -> bool { self.0 & o.0 & 1 == 1 }
    pub fn as_fixnum(self) -> i64 { (self.0 as i64) >> 1 }
    /// Everything but nil and false.
    pub fn truthy(self) -> bool { self.0 & !0x04 != 0 }

    // Fixnum arithmetic on the tagged words; `None` on overflow.  Both must be Fixnums.
    pub fn fix_add(self, o: Value) -> Option<Value> { (self.0 as i64).checked_add(o.0 as i64 - 1).map(|r| Value(r as u64)) }
    /// `&` / `|` of two tagged Fixnums is the tagged result.
    pub fn fix_and(self, o: Value) -> Value { Value(self.0 & o.0) }
    pub fn fix_or(self, o: Value) -> Value { Value(self.0 | o.0) }
    /// `x << y` / `x >> y` as Integer#<< / #>> for `y >= 0`; `None` for `y < 0` or past a Fixnum.
    pub fn fix_shl(self, o: Value) -> Option<Value> {
        let (x, y) = (self.as_fixnum(), o.as_fixnum());
        if !(0..63).contains(&y) {
            return None;
        }
        let r = x << y;
        if r >> y != x {
            return None;
        }
        Value::fixnum(r)
    }
    pub fn fix_shr(self, o: Value) -> Option<Value> {
        let (x, y) = (self.as_fixnum(), o.as_fixnum());
        if y < 0 {
            return None;
        }
        Value::fixnum(x >> y.min(63))
    }
    /// Integer#[] with a Fixnum index: bit `i` of the two's complement (0 for `i < 0`).
    pub fn fix_aref(self, i: Value) -> Value {
        let (n, i) = (self.as_fixnum(), i.as_fixnum());
        Value(if i < 0 { 1 } else { ((n >> i.min(63)) & 1) as u64 * 2 + 1 })
    }
    pub fn fix_sub(self, o: Value) -> Option<Value> { (self.0 as i64).checked_sub(o.0 as i64 - 1).map(|r| Value(r as u64)) }
    pub fn fix_mul(self, o: Value) -> Option<Value> { self.as_fixnum().checked_mul(o.as_fixnum()).and_then(Value::fixnum) }
    /// Floor division and modulo as Integer#/ and Integer#%; `None` if the divisor is 0.
    pub fn fix_div(self, o: Value) -> Option<Value> {
        let (x, y) = (self.as_fixnum(), o.as_fixnum());
        if y == 0 {
            return None;
        }
        let q = x / y;
        Value::fixnum(if x % y != 0 && (x < 0) != (y < 0) { q - 1 } else { q })
    }
    pub fn fix_mod(self, o: Value) -> Option<Value> {
        let (x, y) = (self.as_fixnum(), o.as_fixnum());
        if y == 0 {
            return None;
        }
        let r = x % y;
        Value::fixnum(if r != 0 && (r < 0) != (y < 0) { r + y } else { r })
    }
    /// Signed order of two Fixnums (the tag does not change it).
    pub fn fix_cmp(self, o: Value) -> std::cmp::Ordering { (self.0 as i64).cmp(&(o.0 as i64)) }

    /// The flonum of `d`, if it has one (CRuby's rb_float_new_inline).
    pub fn flonum(d: f64) -> Option<Value> {
        let b = d.to_bits();
        if b != 0x3000_0000_0000_0000 && (b >> 60 & 7).wrapping_sub(3) & !1 == 0 {
            Some(Value(b.rotate_left(3) & !1 | 2))
        } else if b == 0 {
            Some(Value(0x8000_0000_0000_0002))
        } else {
            None
        }
    }
    pub fn is_flonum(self) -> bool { self.0 & 3 == 2 }
    pub fn both_flonum(self, o: Value) -> bool { (self.0 ^ 2 | o.0 ^ 2) & 3 == 0 }
    /// The double of a flonum (CRuby's rb_float_flonum_value).
    pub fn as_flonum(self) -> f64 {
        if self.0 == 0x8000_0000_0000_0002 {
            return 0.0;
        }
        f64::from_bits((2 - (self.0 >> 63) | self.0 & !3).rotate_right(3))
    }

    pub fn kind(self) -> Kind {
        if self.is_fixnum() {
            return Kind::Fixnum;
        }
        match self.0 & 0xff {
            TAG_CLASS => Kind::Class(ClassId((self.0 >> 8) as u32)),
            TAG_OBJECT => Kind::Object((self.0 >> 24) as u32),
            TAG_SYMBOL => Kind::Symbol(Sym((self.0 >> 8) as u32)),
            // After the tags of objects, so that `class_of` of an object (each send) does not test it.
            _ if self.is_flonum() => Kind::Flonum,
            _ => match self {
                Value::NIL => Kind::Nil,
                Value::TRUE => Kind::True,
                Value::FALSE => Kind::False,
                Value::UNDEF => Kind::Undef,
                _ => unreachable!("a broken value {:#x}", self.0),
            },
        }
    }

    /// How a value that can be a `lit` operand prints in the disassembly.
    pub fn literal_inspect(self) -> String {
        match self.kind() {
            Kind::Fixnum => self.as_fixnum().to_string(),
            Kind::Flonum => crate::float::to_s(self.as_flonum()),
            Kind::Nil => "nil".into(),
            Kind::True => "true".into(),
            Kind::False => "false".into(),
            Kind::Class(c) => BUILTIN_CLASSES.get(c.0 as usize).map_or_else(|| format!("class#{}", c.0), |c| c.0.to_string()),
            Kind::Object(i) => format!("object#{i}"),
            Kind::Symbol(s) => symbol_inspect(&s.name()),
            Kind::Undef => "undef".into(),
        }
    }
}

/// `:name`, quoted when the name is not an identifier or an operator.
pub fn symbol_inspect(name: &str) -> String {
    const OPERATORS: [&str; 27] =
        ["+", "-", "*", "/", "%", "**", "==", "!=", "<", "<=", ">", ">=", "<=>", "===", "=~", "!~", "!", "~", "+@", "-@", "[]", "[]=", "<<", ">>", "&", "|", "^"];
    let ident = |s: &str| {
        let s = s.strip_prefix("@@").or_else(|| s.strip_prefix('@')).or_else(|| s.strip_prefix('$')).unwrap_or(s);
        let body = s.strip_suffix(['?', '!', '=']).unwrap_or(s);
        !body.is_empty() && !body.starts_with(|c: char| c.is_ascii_digit()) && body.chars().all(|c| c.is_alphanumeric() || c == '_')
    };
    if ident(name) || OPERATORS.contains(&name) { format!(":{name}") } else { format!(":{name:?}") }
}
