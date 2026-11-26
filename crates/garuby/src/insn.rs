//! garuby's BASSAN instructions.  In every function v0 is `self` and v1.. are the arguments.

use crate::value::Value as V;
use bassan::{ArgList, Inst, Value};
use std::collections::HashMap;
use std::fmt;
use std::sync::{LazyLock, Mutex};

/// An interned name.  The table is process-wide.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Sym(pub u32);

#[derive(Default)]
struct Interner {
    ids: HashMap<String, u32>,
    names: Vec<String>,
}

static SYMS: LazyLock<Mutex<Interner>> = LazyLock::new(|| {
    let mut t = Interner::default();
    for (i, n) in BINOP_NAMES.iter().enumerate() {
        t.ids.insert(n.to_string(), i as u32);
        t.names.push(n.to_string());
    }
    Mutex::new(t)
});

pub fn intern(name: &str) -> Sym {
    let mut t = SYMS.lock().unwrap();
    if let Some(&i) = t.ids.get(name) {
        return Sym(i);
    }
    let i = t.names.len() as u32;
    t.ids.insert(name.to_string(), i);
    t.names.push(name.to_string());
    Sym(i)
}

impl Sym {
    pub fn name(self) -> String { SYMS.lock().unwrap().names[self.0 as usize].clone() }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FuncId(pub u32);

/// The operators with an instruction of their own; `Sym(i)` is `BINOP_NAMES[i]`.
pub const BINOP_NAMES: [&str; 8] = ["+", "-", "*", "<", "<=", ">", ">=", "=="];

#[derive(Clone, Debug)]
pub enum Insn {
    Lit(Value, V),
    // Binary operators: Fixnum operands are handled in the instruction, the rest is a send.
    Plus(Value, Value, Value),
    Minus(Value, Value, Value),
    Mult(Value, Value, Value),
    Lt(Value, Value, Value),
    Le(Value, Value, Value),
    Gt(Value, Value, Value),
    Ge(Value, Value, Value),
    Eq(Value, Value, Value),
    /// `dst = recv.mid(args...)`; `cache` is the index of its inline cache.  `vcall`: the source
    /// is a bare name, which could have been a local variable (a missing method is a NameError).
    Send { dst: Value, recv: Value, mid: Sym, args: ArgList, cache: u32, vcall: bool },
    /// Defines `mid` on Object.
    DefineMethod { mid: Sym, func: FuncId },
    /// The value of the constant `name` (NameError if there is none).
    GetConstant(Value, Sym),
    /// Raises an exception object (or a new instance of an exception class).
    Raise(Value),
}

impl Insn {
    /// The method a binary-operator instruction stands for.
    pub fn binop_sym(&self) -> Option<Sym> {
        Some(Sym(match self {
            Insn::Plus(..) => 0,
            Insn::Minus(..) => 1,
            Insn::Mult(..) => 2,
            Insn::Lt(..) => 3,
            Insn::Le(..) => 4,
            Insn::Gt(..) => 5,
            Insn::Ge(..) => 6,
            Insn::Eq(..) => 7,
            _ => return None,
        }))
    }
}

use Insn::*;

impl Inst for Insn {
    fn def(&self) -> Option<Value> {
        match *self {
            Lit(d, _) | Plus(d, ..) | Minus(d, ..) | Mult(d, ..) | Lt(d, ..) | Le(d, ..) | Gt(d, ..) | Ge(d, ..) | Eq(d, ..) => Some(d),
            Send { dst, .. } | GetConstant(dst, _) => Some(dst),
            DefineMethod { .. } | Raise(_) => None,
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            Lit(d, _) | Plus(d, ..) | Minus(d, ..) | Mult(d, ..) | Lt(d, ..) | Le(d, ..) | Gt(d, ..) | Ge(d, ..) | Eq(d, ..) => Some(d),
            Send { dst, .. } | GetConstant(dst, _) => Some(dst),
            DefineMethod { .. } | Raise(_) => None,
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        match *self {
            Plus(_, a, b) | Minus(_, a, b) | Mult(_, a, b) | Lt(_, a, b) | Le(_, a, b) | Gt(_, a, b) | Ge(_, a, b) | Eq(_, a, b) => {
                f(a);
                f(b);
            }
            Send { recv, .. } => f(recv),
            Raise(v) => f(v),
            Lit(..) | DefineMethod { .. } | GetConstant(..) => {}
        }
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            Plus(_, a, b) | Minus(_, a, b) | Mult(_, a, b) | Lt(_, a, b) | Le(_, a, b) | Gt(_, a, b) | Ge(_, a, b) | Eq(_, a, b) => {
                f(a);
                f(b);
            }
            Send { recv, .. } => f(recv),
            Raise(v) => f(v),
            Lit(..) | DefineMethod { .. } | GetConstant(..) => {}
        }
    }
    fn arg_list(&self) -> Option<ArgList> {
        match *self {
            Send { args, .. } => Some(args),
            _ => None,
        }
    }
    fn arg_list_mut(&mut self) -> Option<&mut ArgList> {
        match self {
            Send { args, .. } => Some(args),
            _ => None,
        }
    }
    fn can_raise(&self) -> bool { !matches!(self, Lit(..) | DefineMethod { .. }) }
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Plus(..) => "plus",
            Minus(..) => "minus",
            Mult(..) => "mult",
            Lt(..) => "lt",
            Le(..) => "le",
            Gt(..) => "gt",
            Ge(..) => "ge",
            Eq(..) => "eq",
            _ => "",
        };
        match *self {
            Lit(d, v) => write!(f, "{d} = lit {}", v.literal_inspect()),
            Plus(d, a, b) | Minus(d, a, b) | Mult(d, a, b) | Lt(d, a, b) | Le(d, a, b) | Gt(d, a, b) | Ge(d, a, b) | Eq(d, a, b) => {
                write!(f, "{d} = {name} {a}, {b}")
            }
            Send { dst, recv, mid, args, vcall, .. } => {
                write!(f, "{dst} = send :{}, {recv}, {:?}{}", mid.name(), args.get(pool), if vcall { " vcall" } else { "" })
            }
            DefineMethod { mid, func } => write!(f, "define_method :{}, func{}", mid.name(), func.0),
            GetConstant(d, name) => write!(f, "{d} = get_constant :{}", name.name()),
            Raise(v) => write!(f, "raise {v}"),
        }
    }
}
