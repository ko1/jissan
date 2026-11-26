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
    for (i, op) in BinaryOp::ALL.iter().enumerate() {
        t.ids.insert(op.method().to_string(), i as u32);
        t.names.push(op.method().to_string());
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

/// The binary operators with an instruction of their own.  The names are YARV's (`opt_plus`, ...):
/// the name of the symbol, since what it does depends on the receiver.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BinaryOp {
    Plus,
    Minus,
    Mult,
    Div,
    Mod,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Neq,
}

impl BinaryOp {
    pub const ALL: [BinaryOp; 11] =
        [BinaryOp::Plus, BinaryOp::Minus, BinaryOp::Mult, BinaryOp::Div, BinaryOp::Mod, BinaryOp::Lt, BinaryOp::Le, BinaryOp::Gt, BinaryOp::Ge, BinaryOp::Eq, BinaryOp::Neq];

    /// The instruction's name.
    pub fn name(self) -> &'static str {
        match self {
            BinaryOp::Plus => "plus",
            BinaryOp::Minus => "minus",
            BinaryOp::Mult => "mult",
            BinaryOp::Div => "div",
            BinaryOp::Mod => "mod",
            BinaryOp::Lt => "lt",
            BinaryOp::Le => "le",
            BinaryOp::Gt => "gt",
            BinaryOp::Ge => "ge",
            BinaryOp::Eq => "eq",
            BinaryOp::Neq => "neq",
        }
    }
    /// The method it calls.
    pub fn method(self) -> &'static str {
        match self {
            BinaryOp::Plus => "+",
            BinaryOp::Minus => "-",
            BinaryOp::Mult => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "%",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::Eq => "==",
            BinaryOp::Neq => "!=",
        }
    }
    /// The method's name: these are interned first, in the order of `ALL`.
    pub fn sym(self) -> Sym { Sym(self as u32) }
    pub fn from_sym(s: Sym) -> Option<BinaryOp> { Self::ALL.get(s.0 as usize).copied() }
}

#[derive(Clone, Debug)]
pub enum Insn {
    /// A literal: a value known at compile time.
    Lit(Value, V),
    /// `dst = a <op> b`.  Fixnum operands are handled in the instruction (unless Integer's
    /// operators were redefined), the rest is a send.
    Binary(BinaryOp, Value, Value, Value),
    /// `dst = !a`
    Not(Value, Value),
    /// `dst = recv.mid(args...) { block }`; `cache` is the index of its inline cache.  `vcall`:
    /// the source is a bare name, which could have been a local variable (a missing method is a
    /// NameError).  `block` is the function of a block literal.
    /// `splat`: the only argument is an Array whose elements are the arguments (`f(*a)`).
    /// `kw`: the last argument is the Hash of keyword arguments (`f(a, k: 1)`).
    Send { dst: Value, recv: Value, mid: Sym, args: ArgList, cache: u32, vcall: bool, block: Option<FuncId>, splat: bool, kw: bool },
    /// A new Array of the values in the list.
    NewArray(Value, ArgList),
    /// `*v` in a list: a new Array of the elements of `v` (an Array), `[]` for nil, else `[v]`.
    SplatArray(Value, Value),
    /// A new Array of the elements of two Arrays.
    ConcatArray(Value, Value, Value),
    /// The right side of a multiple assignment: `v` if it is an Array, else `[v]`.
    ToArray(Value, Value),
    /// `arr[i]` (nil past the end) of an Array, for a multiple assignment.
    ArrayElement(Value, Value, u32),
    /// `arr[i..]` (`[]` past the end) of an Array, for `*rest` in a multiple assignment.
    ArrayRest(Value, Value, u32),
    /// A new Hash of the keys and values in the list (`[k0, v0, k1, v1, ...]`).
    NewHash(Value, ArgList),
    /// `begin..end` (`exclusive`: `begin...end`).
    NewRange { dst: Value, begin: Value, end: Value, exclusive: bool },
    /// `dst = yield args...`: calls the block of the method.
    InvokeBlock(Value, ArgList),
    /// `dst = block_given?`
    BlockGiven(Value),
    /// The variable `index` of the environment `level` scopes out (0: this function's).  A
    /// local variable that a block uses lives in an environment instead of being an SSA value.
    GetLocal(Value, u32, u32),
    /// (level, index, value)
    SetLocal(u32, u32, Value),
    /// A new String with the bytes of literal `index` of the program.
    NewString(Value, u32),
    /// A new String of the Strings in the list (string interpolation).
    ConcatStrings(Value, ArgList),
    /// `v` if it is a String, else `v.to_s` (a String in any case): a part of an interpolation.
    ToS(Value, Value),
    /// `@name` of `self` (nil if it was never set).
    GetInstanceVariable(Value, Sym),
    /// `@name = v` on `self`.
    SetInstanceVariable(Sym, Value),
    /// `dst = v` is an optional argument that was not given (its default must be evaluated).
    ArgumentMissing(Value, Value),
    /// `break v` in a block: the call the block was given to returns `v`.
    Break(Value),
    /// `return v` in a block: the method the block is in returns `v`.
    NonlocalReturn(Value),
    /// Defines the method `mid` of the class `class`; `singleton`: of its singleton class
    /// (`def self.mid` in a class body).
    DefineMethod { class: Value, mid: Sym, func: FuncId, singleton: bool },
    /// Opens the class `name` (creating it under `superclass`, which is nil if none is given)
    /// and runs `body` with the class as `self`; the value is the body's.  `module`: a module.
    DefineClass { dst: Value, name: Sym, superclass: Value, body: FuncId, module: bool },
    /// `dst = super(args...) { block }`: the method of the same name after the current one's
    /// owner, on `self`.  Without a block literal it passes the method's block.  `cache` is the
    /// index of its call site, as for `Send`.
    Super { dst: Value, args: ArgList, cache: u32, block: Option<FuncId> },
    /// The value of the constant `name` (NameError if there is none).
    GetConstant(Value, Sym),
    SetConstant(Sym, Value),
    /// The value of the global variable `name` (nil if it was never set).
    GetGlobal(Value, Sym),
    SetGlobal(Sym, Value),
    /// Raises an exception object (or a new instance of an exception class).
    Raise(Value),
}

use Insn::*;

impl Inst for Insn {
    fn def(&self) -> Option<Value> {
        match *self {
            Lit(d, _) | Binary(_, d, ..) | Not(d, _) | Send { dst: d, .. } | DefineClass { dst: d, .. } | GetConstant(d, _) | GetGlobal(d, _) => Some(d),
            InvokeBlock(d, _) | BlockGiven(d) | GetLocal(d, ..) | ArgumentMissing(d, _) | Super { dst: d, .. } => Some(d),
            NewString(d, _) | ConcatStrings(d, _) | ToS(d, _) | GetInstanceVariable(d, _) => Some(d),
            NewArray(d, _) | SplatArray(d, _) | ConcatArray(d, ..) | ToArray(d, _) | ArrayElement(d, ..) | ArrayRest(d, ..) | NewRange { dst: d, .. } | NewHash(d, _) => Some(d),
            DefineMethod { .. } | SetConstant(..) | SetGlobal(..) | Raise(_) | SetLocal(..) | Break(_) | NonlocalReturn(_) | SetInstanceVariable(..) => None,
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            Lit(d, _) | Binary(_, d, ..) | Not(d, _) | Send { dst: d, .. } | DefineClass { dst: d, .. } | GetConstant(d, _) | GetGlobal(d, _) => Some(d),
            InvokeBlock(d, _) | BlockGiven(d) | GetLocal(d, ..) | ArgumentMissing(d, _) | Super { dst: d, .. } => Some(d),
            NewString(d, _) | ConcatStrings(d, _) | ToS(d, _) | GetInstanceVariable(d, _) => Some(d),
            NewArray(d, _) | SplatArray(d, _) | ConcatArray(d, ..) | ToArray(d, _) | ArrayElement(d, ..) | ArrayRest(d, ..) | NewRange { dst: d, .. } | NewHash(d, _) => Some(d),
            DefineMethod { .. } | SetConstant(..) | SetGlobal(..) | Raise(_) | SetLocal(..) | Break(_) | NonlocalReturn(_) | SetInstanceVariable(..) => None,
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        match *self {
            Binary(_, _, a, b) => {
                f(a);
                f(b);
            }
            Not(_, v) | Send { recv: v, .. } | DefineMethod { class: v, .. } | DefineClass { superclass: v, .. } | SetConstant(_, v) | SetGlobal(_, v) | Raise(v) => f(v),
            SetLocal(_, _, v) | Break(v) | NonlocalReturn(v) | ArgumentMissing(_, v) | ToS(_, v) | SetInstanceVariable(_, v) => f(v),
            SplatArray(_, v) | ToArray(_, v) | ArrayElement(_, v, _) | ArrayRest(_, v, _) => f(v),
            ConcatArray(_, a, b) | NewRange { begin: a, end: b, .. } => {
                f(a);
                f(b);
            }
            Lit(..) | GetConstant(..) | GetGlobal(..) | InvokeBlock(..) | BlockGiven(_) | GetLocal(..) | Super { .. } => {}
            NewString(..) | ConcatStrings(..) | GetInstanceVariable(..) | NewArray(..) | NewHash(..) => {}
        }
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            Binary(_, _, a, b) => {
                f(a);
                f(b);
            }
            Not(_, v) | Send { recv: v, .. } | DefineMethod { class: v, .. } | DefineClass { superclass: v, .. } | SetConstant(_, v) | SetGlobal(_, v) | Raise(v) => f(v),
            SetLocal(_, _, v) | Break(v) | NonlocalReturn(v) | ArgumentMissing(_, v) | ToS(_, v) | SetInstanceVariable(_, v) => f(v),
            SplatArray(_, v) | ToArray(_, v) | ArrayElement(_, v, _) | ArrayRest(_, v, _) => f(v),
            ConcatArray(_, a, b) | NewRange { begin: a, end: b, .. } => {
                f(a);
                f(b);
            }
            Lit(..) | GetConstant(..) | GetGlobal(..) | InvokeBlock(..) | BlockGiven(_) | GetLocal(..) | Super { .. } => {}
            NewString(..) | ConcatStrings(..) | GetInstanceVariable(..) | NewArray(..) | NewHash(..) => {}
        }
    }
    fn arg_list(&self) -> Option<ArgList> {
        match *self {
            Send { args, .. } | InvokeBlock(_, args) | Super { args, .. } | ConcatStrings(_, args) | NewArray(_, args) | NewHash(_, args) => Some(args),
            _ => None,
        }
    }
    fn arg_list_mut(&mut self) -> Option<&mut ArgList> {
        match self {
            Send { args, .. } | InvokeBlock(_, args) | Super { args, .. } | ConcatStrings(_, args) | NewArray(_, args) | NewHash(_, args) => Some(args),
            _ => None,
        }
    }
    fn can_raise(&self) -> bool { !matches!(self, Lit(..) | GetGlobal(..) | SetGlobal(..) | SetConstant(..) | BlockGiven(_) | GetLocal(..) | SetLocal(..) | ArgumentMissing(..) | NewString(..) | ConcatStrings(..) | GetInstanceVariable(..) | NewArray(..) | SplatArray(..) | ConcatArray(..) | ToArray(..) | ArrayElement(..) | ArrayRest(..)) }
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Lit(d, v) => write!(f, "{d} = lit {}", v.literal_inspect()),
            Binary(op, d, a, b) => write!(f, "{d} = {} {a}, {b}", op.name()),
            Not(d, a) => write!(f, "{d} = not {a}"),
            Send { dst, recv, mid, args, vcall, block, splat, kw, .. } => {
                write!(f, "{dst} = send :{}, {recv}, {}{:?}{}", mid.name(), if splat { "*" } else { "" }, args.get(pool), if kw { " keywords" } else { "" })?;
                if let Some(b) = block {
                    write!(f, " block func{}", b.0)?;
                }
                if vcall { f.write_str(" vcall") } else { Ok(()) }
            }
            InvokeBlock(d, args) => write!(f, "{d} = invoke_block {:?}", args.get(pool)),
            BlockGiven(d) => write!(f, "{d} = block_given"),
            GetLocal(d, level, index) => write!(f, "{d} = get_local {level}, {index}"),
            SetLocal(level, index, v) => write!(f, "set_local {level}, {index}, {v}"),
            ArgumentMissing(d, v) => write!(f, "{d} = argument_missing {v}"),
            NewString(d, i) => write!(f, "{d} = new_string string{i}"),
            NewArray(d, args) => write!(f, "{d} = new_array {:?}", args.get(pool)),
            NewHash(d, args) => write!(f, "{d} = new_hash {:?}", args.get(pool)),
            SplatArray(d, v) => write!(f, "{d} = splat_array {v}"),
            ConcatArray(d, a, b) => write!(f, "{d} = concat_array {a}, {b}"),
            ToArray(d, v) => write!(f, "{d} = to_array {v}"),
            ArrayElement(d, v, i) => write!(f, "{d} = array_element {v}, {i}"),
            ArrayRest(d, v, i) => write!(f, "{d} = array_rest {v}, {i}"),
            NewRange { dst, begin, end, exclusive } => write!(f, "{dst} = new_range {begin}, {end}{}", if exclusive { ", exclusive" } else { "" }),
            ConcatStrings(d, args) => write!(f, "{d} = concat_strings {:?}", args.get(pool)),
            ToS(d, v) => write!(f, "{d} = to_s {v}"),
            GetInstanceVariable(d, name) => write!(f, "{d} = get_instance_variable :{}", name.name()),
            SetInstanceVariable(name, v) => write!(f, "set_instance_variable :{}, {v}", name.name()),
            Break(v) => write!(f, "break {v}"),
            NonlocalReturn(v) => write!(f, "nonlocal_return {v}"),
            DefineMethod { class, mid, func, singleton } => {
                write!(f, "define_{}method {class}, :{}, func{}", if singleton { "singleton_" } else { "" }, mid.name(), func.0)
            }
            DefineClass { dst, name, superclass, body, module } => {
                write!(f, "{dst} = define_{} :{}, {superclass}, func{}", if module { "module" } else { "class" }, name.name(), body.0)
            }
            Super { dst, args, block, .. } => {
                write!(f, "{dst} = super {:?}", args.get(pool))?;
                if let Some(b) = block { write!(f, " block func{}", b.0) } else { Ok(()) }
            }
            GetConstant(d, name) => write!(f, "{d} = get_constant :{}", name.name()),
            SetConstant(name, v) => write!(f, "set_constant :{}, {v}", name.name()),
            GetGlobal(d, name) => write!(f, "{d} = get_global :{}", name.name()),
            SetGlobal(name, v) => write!(f, "set_global :{}, {v}", name.name()),
            Raise(v) => write!(f, "raise {v}"),
        }
    }
}
