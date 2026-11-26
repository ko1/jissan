//! Tagged VALUE.  Only immediates exist so far: Fixnum (63 bits, low bit 1 as in CRuby), nil,
//! true, false and the main object.  Heap objects come with the runtime; until then a class and
//! an exception are an index into a table of the VM, tagged as an immediate.

use crate::insn::Sym;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Value(u64);

/// An index into the VM's class table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ClassId(pub u32);

/// The classes that exist at boot: (name, superclass).  `ClassId(i)` is entry `i`.
pub const BUILTIN_CLASSES: [(&str, Option<ClassId>); 22] = [
    ("Object", None),
    ("Class", Some(ClassId::MODULE)),
    ("Integer", Some(ClassId::OBJECT)),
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
}

pub enum Kind {
    Fixnum,
    Nil,
    True,
    False,
    Main,
    Class(ClassId),
    /// An index into the VM's exception table.
    Exception(u32),
    Symbol(Sym),
    /// An optional argument that was not given (never a Ruby value).
    Undef,
}

const TAG_CLASS: u64 = 0x2c;
const TAG_EXCEPTION: u64 = 0x3c;
const TAG_SYMBOL: u64 = 0x0c;

impl Value {
    pub const FALSE: Value = Value(0x00);
    pub const NIL: Value = Value(0x04);
    pub const TRUE: Value = Value(0x14);
    /// The top-level `self`, an immediate until there are heap objects.
    pub const MAIN: Value = Value(0x24);
    /// What an optional parameter holds before its default is evaluated.
    pub const UNDEF: Value = Value(0x34);

    pub const FIXNUM_MAX: i64 = (1 << 62) - 1;
    pub const FIXNUM_MIN: i64 = -(1 << 62);

    pub fn fixnum(n: i64) -> Option<Value> {
        (Self::FIXNUM_MIN..=Self::FIXNUM_MAX).contains(&n).then_some(Value(((n as u64) << 1) | 1))
    }
    pub fn bool(b: bool) -> Value { if b { Value::TRUE } else { Value::FALSE } }
    pub const fn class(id: ClassId) -> Value { Value((id.0 as u64) << 8 | TAG_CLASS) }
    pub fn exception(index: u32) -> Value { Value((index as u64) << 8 | TAG_EXCEPTION) }
    pub fn symbol(s: Sym) -> Value { Value((s.0 as u64) << 8 | TAG_SYMBOL) }

    pub fn is_fixnum(self) -> bool { self.0 & 1 == 1 }
    pub fn both_fixnum(self, o: Value) -> bool { self.0 & o.0 & 1 == 1 }
    pub fn as_fixnum(self) -> i64 { (self.0 as i64) >> 1 }
    /// Everything but nil and false.
    pub fn truthy(self) -> bool { self.0 & !0x04 != 0 }

    // Fixnum arithmetic on the tagged words; `None` on overflow.  Both must be Fixnums.
    pub fn fix_add(self, o: Value) -> Option<Value> { (self.0 as i64).checked_add(o.0 as i64 - 1).map(|r| Value(r as u64)) }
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

    pub fn kind(self) -> Kind {
        if self.is_fixnum() {
            return Kind::Fixnum;
        }
        match self.0 & 0xff {
            TAG_CLASS => Kind::Class(ClassId((self.0 >> 8) as u32)),
            TAG_EXCEPTION => Kind::Exception((self.0 >> 8) as u32),
            TAG_SYMBOL => Kind::Symbol(Sym((self.0 >> 8) as u32)),
            _ => match self {
                Value::NIL => Kind::Nil,
                Value::TRUE => Kind::True,
                Value::FALSE => Kind::False,
                Value::UNDEF => Kind::Undef,
                _ => Kind::Main,
            },
        }
    }

    /// How a value that can be a `lit` operand prints in the disassembly.
    pub fn literal_inspect(self) -> String {
        match self.kind() {
            Kind::Fixnum => self.as_fixnum().to_string(),
            Kind::Nil => "nil".into(),
            Kind::True => "true".into(),
            Kind::False => "false".into(),
            Kind::Class(c) => BUILTIN_CLASSES.get(c.0 as usize).map_or_else(|| format!("class#{}", c.0), |c| c.0.to_string()),
            Kind::Main => "main".into(),
            Kind::Exception(i) => format!("exception#{i}"),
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
