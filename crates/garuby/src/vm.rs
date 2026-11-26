//! The interpreter.  A frame is `num_values` slots of the register stack, the slot of an SSA
//! value being its id; a callee's frame starts where the caller's ends.  One Ruby call is one
//! call of `run` for now (no control frame stack).

use crate::compile::Program;
use crate::insn::{FuncId, Insn, Sym, intern};
use crate::value::{Class, Value};
use bassan::Term;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Write;

#[derive(Debug)]
pub struct RubyError {
    pub class: &'static str,
    pub msg: String,
}

type Result<T = Value> = std::result::Result<T, RubyError>;

fn err<T>(class: &'static str, msg: String) -> Result<T> { Err(RubyError { class, msg }) }

type Builtin = fn(&mut Vm, Value, &[Value]) -> Result;

#[derive(Clone, Copy)]
enum Method {
    Func(FuncId),
    /// (function, arity; -1 takes any number)
    Builtin(Builtin, i32),
}

#[derive(Clone, Copy)]
struct Cache {
    /// `Vm::serial` when it was filled; 0 is empty.
    serial: u64,
    class: Class,
    method: Method,
}

const MAX_DEPTH: usize = 10_000;

pub struct Vm<'p> {
    prog: &'p Program,
    regs: Vec<Value>,
    methods: HashMap<(Class, Sym), Method>,
    /// Incremented by every method definition: invalidates all inline caches.
    serial: u64,
    caches: Vec<Cache>,
    depth: usize,
    scratch: Vec<Value>,
    out: Box<dyn Write>,
}

impl<'p> Vm<'p> {
    pub fn new(prog: &'p Program, out: Box<dyn Write>) -> Self {
        let empty = Cache { serial: 0, class: Class::Object, method: Method::Func(FuncId(0)) };
        let mut vm = Vm { prog, regs: Vec::new(), methods: HashMap::new(), serial: 1, caches: vec![empty; prog.ncaches as usize], depth: 0, scratch: Vec::new(), out };
        vm.define_builtins();
        vm
    }

    /// Runs the top level.
    pub fn run_main(&mut self) -> Result {
        self.reserve(self.prog.funcs[0].num_values as usize);
        self.regs[0] = Value::MAIN;
        let r = self.run(FuncId(0), 0);
        self.out.flush().ok();
        r
    }

    fn reserve(&mut self, top: usize) {
        if self.regs.len() < top {
            self.regs.resize(top.next_power_of_two().max(1024), Value::NIL);
        }
    }

    fn find_method(&self, recv: Value, mid: Sym) -> Result<Method> {
        let class = recv.class();
        if let Some(&m) = self.methods.get(&(class, mid)).or_else(|| self.methods.get(&(Class::Object, mid))) {
            return Ok(m);
        }
        let whom = match recv {
            Value::NIL | Value::TRUE | Value::FALSE => recv.inspect(),
            Value::MAIN => "main:Object".into(),
            _ => format!("an instance of {}", class.name()),
        };
        err("NoMethodError", format!("undefined method '{}' for {whom}", mid.name()))
    }

    fn check_arity(given: usize, expected: usize) -> Result<()> {
        if given != expected {
            return err("ArgumentError", format!("wrong number of arguments (given {given}, expected {expected})"));
        }
        Ok(())
    }

    fn enter(&mut self) -> Result<()> {
        if self.depth >= MAX_DEPTH {
            return err("SystemStackError", "stack level too deep".into());
        }
        self.depth += 1;
        Ok(())
    }

    /// Calls `m` with arguments that are not in registers; `top` is the first free slot.
    fn call(&mut self, m: Method, recv: Value, args: &[Value], top: usize) -> Result {
        match m {
            Method::Func(id) => {
                let f = &self.prog.funcs[id.0 as usize];
                Self::check_arity(args.len(), f.blocks[0].params.len() - 1)?;
                self.reserve(top + f.num_values as usize);
                self.regs[top] = recv;
                self.regs[top + 1..top + 1 + args.len()].copy_from_slice(args);
                self.enter()?;
                let r = self.run(id, top);
                self.depth -= 1;
                r
            }
            Method::Builtin(f, arity) => {
                if arity >= 0 {
                    Self::check_arity(args.len(), arity as usize)?;
                }
                f(self, recv, args)
            }
        }
    }

    /// A send without an inline cache (the slow path of the operator instructions).
    fn send(&mut self, recv: Value, mid: Sym, args: &[Value], top: usize) -> Result {
        let m = self.find_method(recv, mid)?;
        self.call(m, recv, args, top)
    }

    fn run(&mut self, id: FuncId, base: usize) -> Result {
        let prog = self.prog;
        let f = &prog.funcs[id.0 as usize];
        let top = base + f.num_values as usize;
        let mut blk = &f.blocks[0];
        macro_rules! reg {
            ($v:expr) => {
                self.regs[base + $v.index()]
            };
        }
        // A binary operator: `$fast` on two Fixnums (an Option), else the method.
        macro_rules! binop {
            ($inst:expr, $d:expr, $a:expr, $b:expr, |$x:ident, $y:ident| $fast:expr) => {{
                let ($x, $y) = (reg!($a), reg!($b));
                let fast = if $x.both_fixnum($y) { $fast } else { None };
                reg!($d) = match fast {
                    Some(v) => v,
                    None => self.send($x, $inst.binop_sym().unwrap(), &[$y], top)?,
                };
            }};
        }
        loop {
            for inst in &blk.insts {
                match *inst {
                    Insn::Const(d, v) => reg!(d) = v,
                    Insn::Plus(d, a, b) => binop!(inst, d, a, b, |x, y| x.fix_add(y)),
                    Insn::Minus(d, a, b) => binop!(inst, d, a, b, |x, y| x.fix_sub(y)),
                    Insn::Star(d, a, b) => binop!(inst, d, a, b, |x, y| x.fix_mul(y)),
                    Insn::Lt(d, a, b) => binop!(inst, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_lt()))),
                    Insn::LtEq(d, a, b) => binop!(inst, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_le()))),
                    Insn::Gt(d, a, b) => binop!(inst, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_gt()))),
                    Insn::GtEq(d, a, b) => binop!(inst, d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_ge()))),
                    Insn::EqEq(d, a, b) => binop!(inst, d, a, b, |x, y| Some(Value::bool(x == y))),
                    Insn::Send { dst, recv, mid, args, cache } => {
                        let r = reg!(recv);
                        let class = r.class();
                        let c = self.caches[cache as usize];
                        let m = if c.serial == self.serial && c.class == class {
                            c.method
                        } else {
                            let m = self.find_method(r, mid)?;
                            self.caches[cache as usize] = Cache { serial: self.serial, class, method: m };
                            m
                        };
                        let args = args.get(&f.pool);
                        reg!(dst) = match m {
                            Method::Func(callee) => {
                                // Copy the arguments from the caller's registers into the callee's frame.
                                let cf = &prog.funcs[callee.0 as usize];
                                Self::check_arity(args.len(), cf.blocks[0].params.len() - 1)?;
                                self.reserve(top + cf.num_values as usize);
                                self.regs[top] = r;
                                for (i, a) in args.iter().enumerate() {
                                    self.regs[top + 1 + i] = reg!(a);
                                }
                                self.enter()?;
                                let v = self.run(callee, top);
                                self.depth -= 1;
                                v?
                            }
                            Method::Builtin(..) => {
                                let mut argv = std::mem::take(&mut self.scratch);
                                argv.clear();
                                argv.extend(args.iter().map(|a| reg!(a)));
                                let v = self.call(m, r, &argv, top);
                                self.scratch = argv;
                                v?
                            }
                        };
                    }
                    Insn::DefineMethod { mid, func } => {
                        self.methods.insert((Class::Object, mid), Method::Func(func));
                        self.serial += 1;
                    }
                }
            }
            let edge = match &blk.term {
                Term::Return(v) => return Ok(reg!(v)),
                Term::Jump(e) => e,
                Term::Branch { cond, to } => &to[!reg!(cond).truthy() as usize],
            };
            // Block arguments are a parallel copy: read them all, then write the parameters.
            let target = &f.blocks[edge.block.index()];
            match edge.args.get(&f.pool) {
                [] => {}
                [a] => reg!(target.params[0]) = reg!(a),
                args => {
                    let mut tmp = std::mem::take(&mut self.scratch);
                    tmp.clear();
                    tmp.extend(args.iter().map(|a| reg!(a)));
                    for (p, &v) in target.params.iter().zip(&tmp) {
                        reg!(p) = v;
                    }
                    self.scratch = tmp;
                }
            }
            blk = target;
        }
    }

    fn define_builtins(&mut self) {
        let mut def = |class, name: &str, arity, f: Builtin| {
            self.methods.insert((class, intern(name)), Method::Builtin(f, arity));
        };
        def(Class::Object, "puts", -1, |vm, _, args| {
            if args.is_empty() {
                writeln!(vm.out).ok();
            }
            for a in args {
                // nil prints as an empty line
                writeln!(vm.out, "{}", if *a == Value::NIL { String::new() } else { a.inspect() }).ok();
            }
            Ok(Value::NIL)
        });
        def(Class::Object, "p", -1, |vm, _, args| {
            for a in args {
                writeln!(vm.out, "{}", a.inspect()).ok();
            }
            match args {
                [] => Ok(Value::NIL),
                [a] => Ok(*a),
                _ => err("NotImplementedError", "p with several arguments returns an Array, which is not implemented".into()),
            }
        });
        def(Class::Object, "==", 1, |_, s, a| Ok(Value::bool(s == a[0])));
        def(Class::Object, "!=", 1, |_, s, a| Ok(Value::bool(s != a[0])));
        def(Class::Object, "!", 0, |_, s, _| Ok(Value::bool(!s.truthy())));
        def(Class::Object, "nil?", 0, |_, s, _| Ok(Value::bool(s == Value::NIL)));

        def(Class::Integer, "+", 1, |_, s, a| int_arith(s, a[0], "+", i64::checked_add));
        def(Class::Integer, "-", 1, |_, s, a| int_arith(s, a[0], "-", i64::checked_sub));
        def(Class::Integer, "*", 1, |_, s, a| int_arith(s, a[0], "*", i64::checked_mul));
        def(Class::Integer, "/", 1, |_, s, a| int_arith(s, a[0], "/", |x, y| Some(floor_div(x, y))));
        def(Class::Integer, "%", 1, |_, s, a| int_arith(s, a[0], "%", |x, y| Some(x - floor_div(x, y) * y)));
        def(Class::Integer, "-@", 0, |_, s, _| int_result(s.as_fixnum().checked_neg()));
        def(Class::Integer, "<", 1, |_, s, a| int_cmp(s, a[0], Ordering::is_lt));
        def(Class::Integer, "<=", 1, |_, s, a| int_cmp(s, a[0], Ordering::is_le));
        def(Class::Integer, ">", 1, |_, s, a| int_cmp(s, a[0], Ordering::is_gt));
        def(Class::Integer, ">=", 1, |_, s, a| int_cmp(s, a[0], Ordering::is_ge));
    }
}

/// Division rounding toward negative infinity, as Ruby's Integer#/.  `y` is not 0.
fn floor_div(x: i64, y: i64) -> i64 {
    let q = x / y;
    if x % y != 0 && (x < 0) != (y < 0) { q - 1 } else { q }
}

fn int_result(r: Option<i64>) -> Result {
    match r.and_then(Value::fixnum) {
        Some(v) => Ok(v),
        None => err("NotImplementedError", "the result is not a Fixnum (Bignum is not implemented)".into()),
    }
}

fn int_arith(a: Value, b: Value, op: &str, f: fn(i64, i64) -> Option<i64>) -> Result {
    if !b.is_fixnum() {
        return err("TypeError", format!("{} can't be coerced into Integer", if b == Value::MAIN { "Object".into() } else { b.inspect() }));
    }
    if matches!(op, "/" | "%") && b.as_fixnum() == 0 {
        return err("ZeroDivisionError", "divided by 0".into());
    }
    int_result(f(a.as_fixnum(), b.as_fixnum()))
}

fn int_cmp(a: Value, b: Value, f: fn(Ordering) -> bool) -> Result {
    if !b.is_fixnum() {
        return err("ArgumentError", format!("comparison of Integer with {} failed", if b == Value::MAIN { "Object".into() } else { b.inspect() }));
    }
    Ok(Value::bool(f(a.fix_cmp(b))))
}
