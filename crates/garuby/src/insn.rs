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
    Const(Value, V),
    // Binary operators: Fixnum operands are handled in the instruction, the rest is a send.
    Plus(Value, Value, Value),
    Minus(Value, Value, Value),
    Star(Value, Value, Value),
    Lt(Value, Value, Value),
    LtEq(Value, Value, Value),
    Gt(Value, Value, Value),
    GtEq(Value, Value, Value),
    EqEq(Value, Value, Value),
    /// `dst = recv.mid(args...)`; `cache` is the index of its inline cache.
    Send { dst: Value, recv: Value, mid: Sym, args: ArgList, cache: u32 },
    /// Defines `mid` on Object.
    DefineMethod { mid: Sym, func: FuncId },
}

impl Insn {
    /// The method a binary-operator instruction stands for.
    pub fn binop_sym(&self) -> Option<Sym> {
        Some(Sym(match self {
            Insn::Plus(..) => 0,
            Insn::Minus(..) => 1,
            Insn::Star(..) => 2,
            Insn::Lt(..) => 3,
            Insn::LtEq(..) => 4,
            Insn::Gt(..) => 5,
            Insn::GtEq(..) => 6,
            Insn::EqEq(..) => 7,
            _ => return None,
        }))
    }
}

use Insn::*;

impl Inst for Insn {
    fn def(&self) -> Option<Value> {
        match *self {
            Const(d, _) | Plus(d, ..) | Minus(d, ..) | Star(d, ..) | Lt(d, ..) | LtEq(d, ..) | Gt(d, ..) | GtEq(d, ..) | EqEq(d, ..) => Some(d),
            Send { dst, .. } => Some(dst),
            DefineMethod { .. } => None,
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            Const(d, _) | Plus(d, ..) | Minus(d, ..) | Star(d, ..) | Lt(d, ..) | LtEq(d, ..) | Gt(d, ..) | GtEq(d, ..) | EqEq(d, ..) => Some(d),
            Send { dst, .. } => Some(dst),
            DefineMethod { .. } => None,
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        match *self {
            Plus(_, a, b) | Minus(_, a, b) | Star(_, a, b) | Lt(_, a, b) | LtEq(_, a, b) | Gt(_, a, b) | GtEq(_, a, b) | EqEq(_, a, b) => {
                f(a);
                f(b);
            }
            Send { recv, .. } => f(recv),
            Const(..) | DefineMethod { .. } => {}
        }
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            Plus(_, a, b) | Minus(_, a, b) | Star(_, a, b) | Lt(_, a, b) | LtEq(_, a, b) | Gt(_, a, b) | GtEq(_, a, b) | EqEq(_, a, b) => {
                f(a);
                f(b);
            }
            Send { recv, .. } => f(recv),
            Const(..) | DefineMethod { .. } => {}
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
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Plus(..) => "plus",
            Minus(..) => "minus",
            Star(..) => "star",
            Lt(..) => "lt",
            LtEq(..) => "lteq",
            Gt(..) => "gt",
            GtEq(..) => "gteq",
            EqEq(..) => "eqeq",
            _ => "",
        };
        match *self {
            Const(d, v) => write!(f, "{d} = const {}", v.inspect()),
            Plus(d, a, b) | Minus(d, a, b) | Star(d, a, b) | Lt(d, a, b) | LtEq(d, a, b) | Gt(d, a, b) | GtEq(d, a, b) | EqEq(d, a, b) => {
                write!(f, "{d} = {name} {a}, {b}")
            }
            Send { dst, recv, mid, args, .. } => write!(f, "{dst} = send :{}, {recv}, {:?}", mid.name(), args.get(pool)),
            DefineMethod { mid, func } => write!(f, "define_method :{}, func{}", mid.name(), func.0),
        }
    }
}
