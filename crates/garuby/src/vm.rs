//! The interpreter.  It runs the linear code of code.rs.  A frame is `nregs` slots of the
//! register stack, the slot of an SSA value being its id; a callee's frame starts where the
//! caller's ends.  One Ruby call is one call of `run` for now (no control frame stack).
//!
//! An exception is the `Err` of a `Result`.  It leaves `run` unless the op that raised has a
//! handler (`Code::handlers`): then the exception goes to the handler's register and control
//! to its target.
//!
//! A block given to a call is a `BlockRef` on `Vm::blocks` while the call runs (blocks do not
//! outlive the call yet: no Proc).  Its environment is in the frame that made it, which is below
//! on the register stack.  `break` and `return` out of a block are exceptions with a `Jump`:
//! the call the block was given to, or the method the block is in, turns it into its value.

use crate::code::Op;
use crate::compile::Program;
use crate::insn::{BinaryOp, FuncId, Sym, intern};
use crate::value::{BUILTIN_CLASSES, BUILTIN_MODULES, ClassId, Kind, Value};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Write;

/// An exception in flight.
#[derive(Debug)]
pub struct RubyError {
    pub class: ClassId,
    pub msg: String,
    /// Its entry in `Vm::exceptions`, once it has been a Ruby value.
    id: Option<u32>,
    jump: Option<Jump>,
    /// The frames it has been through, innermost first.
    backtrace: Vec<Place>,
}

/// A frame in a backtrace: its label, its line (a builtin's is its caller's, filled in when
/// the exception reaches the caller), and the base of the frame (`usize::MAX` for a builtin),
/// which tells whether the frame is in the list already.
#[derive(Clone, Debug)]
struct Place {
    label: String,
    line: Option<u32>,
    base: usize,
}

/// `break` / `return` out of a block, passing through the frames between.
#[derive(Clone, Copy, Debug)]
struct Jump {
    /// `break`: the handle of the block (its call returns `value`); `return`: the base of the
    /// method's frame (the method returns `value`).
    is_break: bool,
    tag: usize,
    value: Value,
}

type Result<T = Value> = std::result::Result<T, Box<RubyError>>;

fn err<T>(class: ClassId, msg: impl Into<String>) -> Result<T> { Err(Box::new(RubyError { class, msg: msg.into(), id: None, jump: None, backtrace: Vec::new() })) }

fn jump<T>(is_break: bool, tag: usize, value: Value) -> Result<T> {
    let msg = if is_break { "break from proc-closure" } else { "unexpected return" };
    Err(Box::new(RubyError { class: ClassId::JUMP, msg: msg.into(), id: None, jump: Some(Jump { is_break, tag, value }), backtrace: Vec::new() }))
}

/// The handle of a block on `Vm::blocks`.
type Blk = u32;
const NO_BLOCK: Blk = u32::MAX;

/// A block given to a call that is running.
#[derive(Clone, Copy)]
struct BlockRef {
    func: FuncId,
    self_v: Value,
    /// The register where the environment of the frame that made it starts.
    env: usize,
    /// The block of that frame's method: what `yield` in the block calls.
    outer: Blk,
    /// The base of that method's frame, which `return` in the block leaves.
    home: usize,
    /// That frame's method (for `super` in the block).
    method: Option<(ClassId, Sym)>,
}

/// What a running function knows about its context.
#[derive(Clone, Copy)]
struct Frame {
    /// The block of the method (for `yield`).
    blk: Blk,
    /// The base of the method's frame.
    home: usize,
    /// In a block: its own handle (`break` leaves the call it was given to).
    own: Blk,
    /// The method running (its owner and name, for `super`); `None` in a class body or the top level.
    method: Option<(ClassId, Sym)>,
}

type Builtin = fn(&mut Vm, Value, &[Value], Blk) -> Result;

#[derive(Clone, Copy)]
enum Method {
    /// (function, the class or module it is defined in, its name)
    Func(FuncId, ClassId, Sym),
    /// (function, arity (-1 takes any number), the class or module it is defined in, its name)
    Builtin(Builtin, i32, ClassId, Sym),
}

#[derive(Clone, Copy)]
struct Cache {
    /// `Vm::serial` when it was filled; 0 is empty.
    serial: u64,
    class: ClassId,
    method: Method,
}

struct Class {
    name: String,
    /// For a module: `None`.
    superclass: Option<ClassId>,
    /// The singleton class (every class and module has one; singleton classes have none).
    meta: Option<ClassId>,
    is_module: bool,
    is_singleton: bool,
    /// Included modules, the last included first in the method lookup.
    includes: Vec<ClassId>,
    /// For a singleton class: the class or module it belongs to.
    attached: Option<ClassId>,
}

/// An exception object, until there are heap objects.  Never freed.
struct Exception {
    class: ClassId,
    msg: String,
    jump: Option<Jump>,
    backtrace: Vec<Place>,
}

const MAX_DEPTH: usize = 10_000;

/// The owner of a function that is not a method (a class body).
const NO_CLASS: ClassId = ClassId(u32::MAX);

/// An exception that nothing rescued: its class, message and backtrace ("file:line:in 'label'").
pub struct Uncaught {
    pub class: String,
    pub msg: String,
    pub backtrace: Vec<String>,
}

pub struct Vm<'p> {
    prog: &'p Program,
    /// The name of the script, for backtraces.
    file: String,
    regs: Vec<Value>,
    classes: Vec<Class>,
    exceptions: Vec<Exception>,
    constants: HashMap<Sym, Value>,
    globals: HashMap<Sym, Value>,
    /// A method of Integer that an operator instruction handles itself was redefined: the
    /// instructions send instead.
    integer_redefined: bool,
    methods: HashMap<(ClassId, Sym), Method>,
    /// Incremented by every method definition: invalidates all inline caches.
    serial: u64,
    caches: Vec<Cache>,
    blocks: Vec<BlockRef>,
    depth: usize,
    raise_sym: Sym,
    /// While a builtin runs: the first free register, for the frames of what it calls.
    builtin_top: usize,
    scratch: Vec<Value>,
    out: Box<dyn Write>,
}

impl<'p> Vm<'p> {
    pub fn new(prog: &'p Program, out: Box<dyn Write>) -> Self {
        let empty = Cache { serial: 0, class: ClassId::OBJECT, method: Method::Func(FuncId(0), ClassId::OBJECT, Sym(0)) };
        let mut vm = Vm {
            prog,
            file: String::new(),
            regs: Vec::new(),
            classes: Vec::new(),
            exceptions: Vec::new(),
            constants: HashMap::new(),
            globals: HashMap::new(),
            integer_redefined: false,
            methods: HashMap::new(),
            serial: 1,
            caches: vec![empty; prog.sites.len()],
            blocks: Vec::new(),
            depth: 0,
            raise_sym: intern("raise"),
            builtin_top: 0,
            scratch: Vec::new(),
            out,
        };
        for (i, &(name, superclass)) in BUILTIN_CLASSES.iter().enumerate() {
            let is_module = BUILTIN_MODULES.contains(&ClassId(i as u32));
            vm.classes.push(Class { name: name.to_string(), superclass, meta: None, is_module, is_singleton: false, includes: Vec::new(), attached: None });
            if !name.starts_with('<') {
                vm.constants.insert(intern(name), Value::class(ClassId(i as u32)));
            }
        }
        // The singleton classes: the superclass of a class's is its superclass's (some come later
        // in the table, so all are made first).
        for i in 0..BUILTIN_CLASSES.len() {
            vm.add_meta(ClassId(i as u32));
        }
        for i in 0..BUILTIN_CLASSES.len() {
            vm.link_meta(ClassId(i as u32));
        }
        vm.classes[ClassId::OBJECT.0 as usize].includes.push(ClassId::KERNEL);
        vm.define_builtins();
        vm
    }

    /// Runs the top level of the script `file`.
    pub fn run_main(&mut self, file: &str) -> std::result::Result<Value, Uncaught> {
        self.file = file.to_string();
        let code = &self.prog.codes[0];
        self.reserve((code.nregs + code.nenv) as usize);
        self.regs[0] = Value::MAIN;
        let r = self.run(FuncId(0), 0, Frame { blk: NO_BLOCK, home: 0, own: NO_BLOCK, method: None });
        self.out.flush().ok();
        r.map_err(|e| {
            let class = if e.jump.is_some() { "LocalJumpError".to_string() } else { self.classes[e.class.0 as usize].name.clone() };
            let backtrace = e.backtrace.iter().map(|p| format!("{}:{}:in '{}'", self.file, p.line.unwrap_or(0), p.label)).collect();
            Uncaught { class, msg: e.msg, backtrace }
        })
    }

    #[inline]
    fn reserve(&mut self, top: usize) {
        if self.regs.len() < top {
            self.grow(top);
        }
    }

    #[cold]
    #[inline(never)]
    fn grow(&mut self, top: usize) { self.regs.resize(top.next_power_of_two().max(1024), Value::NIL); }

    #[inline]
    fn class_of(&self, v: Value) -> ClassId {
        match v.kind() {
            Kind::Fixnum => ClassId::INTEGER,
            Kind::Nil => ClassId::NIL_CLASS,
            Kind::True => ClassId::TRUE_CLASS,
            Kind::False => ClassId::FALSE_CLASS,
            Kind::Main => ClassId::OBJECT,
            Kind::Class(c) => self.classes[c.0 as usize].meta.unwrap_or(ClassId::CLASS),
            Kind::Exception(i) => self.exceptions[i as usize].class,
            Kind::Symbol(_) => ClassId::SYMBOL,
            Kind::Undef => unreachable!("an unset optional argument escaped"),
        }
    }

    fn class_name(&self, c: ClassId) -> &str { &self.classes[c.0 as usize].name }

    /// `Owner#name`, or `Owner.name` for a singleton method.
    fn method_label(&self, owner: ClassId, mid: Sym) -> String {
        let k = &self.classes[owner.0 as usize];
        match k.attached {
            Some(a) => format!("{}.{}", self.class_name(a), mid.name()),
            None => format!("{}#{}", k.name, mid.name()),
        }
    }

    /// The label of a frame in a backtrace: `Object#foo`, `block in Object#foo`, `<main>`, ...
    fn frame_label(&self, id: FuncId, fr: Frame) -> String {
        let code = &self.prog.codes[id.0 as usize];
        let home = match fr.method {
            Some((owner, mid)) => self.method_label(owner, mid),
            None => code.name.clone(),
        };
        match code.block_level {
            0 => home,
            1 => format!("block in {home}"),
            n => format!("block ({n} levels) in {home}"),
        }
    }

    /// The class `c` is, past singleton classes (what `obj.class` returns).
    fn real_class(&self, mut c: ClassId) -> ClassId {
        while self.classes[c.0 as usize].is_singleton {
            c = self.classes[c.0 as usize].superclass.unwrap();
        }
        c
    }

    fn add_meta(&mut self, c: ClassId) {
        let m = ClassId(self.classes.len() as u32);
        let name = format!("#<Class:{}>", self.class_name(c));
        self.classes.push(Class { name, superclass: None, meta: None, is_module: false, is_singleton: true, includes: Vec::new(), attached: Some(c) });
        self.classes[c.0 as usize].meta = Some(m);
    }

    /// Sets the superclass of `c`'s singleton class.
    fn link_meta(&mut self, c: ClassId) {
        let k = &self.classes[c.0 as usize];
        let sup = match (k.is_module, k.superclass) {
            (true, _) => ClassId::MODULE,
            (false, Some(s)) => self.classes[s.0 as usize].meta.unwrap(),
            (false, None) => ClassId::CLASS,
        };
        let m = k.meta.unwrap();
        self.classes[m.0 as usize].superclass = Some(sup);
    }

    fn new_class(&mut self, name: Sym, superclass: Option<ClassId>, is_module: bool) -> ClassId {
        let c = ClassId(self.classes.len() as u32);
        self.classes.push(Class { name: name.name(), superclass, meta: None, is_module, is_singleton: false, includes: Vec::new(), attached: None });
        self.add_meta(c);
        self.link_meta(c);
        self.constants.insert(name, Value::class(c));
        c
    }

    /// The classes and modules a method is looked up in for an instance of `c`, in order.
    fn ancestors(&self, c: ClassId) -> Vec<ClassId> {
        let mut out = Vec::new();
        let mut class = Some(c);
        while let Some(c) = class {
            out.push(c);
            out.extend(self.classes[c.0 as usize].includes.iter().rev());
            class = self.classes[c.0 as usize].superclass;
        }
        out
    }

    /// Is `c` the class or module `of`, or does it inherit or include it?
    fn subclass_of(&self, c: ClassId, of: ClassId) -> bool {
        let mut class = Some(c);
        while let Some(c) = class {
            if c == of || self.classes[c.0 as usize].includes.contains(&of) {
                return true;
            }
            class = self.classes[c.0 as usize].superclass;
        }
        false
    }

    fn inspect(&self, v: Value) -> String {
        match v.kind() {
            Kind::Class(c) => self.class_name(c).to_string(),
            Kind::Exception(i) => {
                let e = &self.exceptions[i as usize];
                if e.msg.is_empty() {
                    return self.class_name(e.class).to_string();
                }
                format!("#<{}: {}>", self.class_name(e.class), e.msg)
            }
            _ => v.literal_inspect(),
        }
    }

    /// What `puts` prints.
    fn to_s(&self, v: Value) -> String {
        match v.kind() {
            Kind::Nil => String::new(),
            Kind::Exception(i) => self.exceptions[i as usize].msg.clone(),
            Kind::Symbol(s) => s.name(),
            _ => self.inspect(v),
        }
    }

    /// The exception as a Ruby value, for a handler.
    fn exception_value(&mut self, e: Box<RubyError>) -> Value {
        let id = e.id.unwrap_or_else(|| {
            self.exceptions.push(Exception { class: e.class, msg: e.msg, jump: e.jump, backtrace: e.backtrace });
            self.exceptions.len() as u32 - 1
        });
        Value::exception(id)
    }

    /// What `raise v` raises: `v` itself, or a new instance if `v` is an exception class.
    fn error_from(&self, v: Value) -> Box<RubyError> {
        let (class, msg, id, jump, backtrace) = match v.kind() {
            Kind::Exception(i) => {
                let e = &self.exceptions[i as usize];
                (e.class, e.msg.clone(), Some(i), e.jump, e.backtrace.clone())
            }
            Kind::Class(c) if self.subclass_of(c, ClassId::EXCEPTION) => (c, self.class_name(c).to_string(), None, None, Vec::new()),
            _ => (ClassId::TYPE_ERROR, "exception class/object expected".to_string(), None, None, Vec::new()),
        };
        Box::new(RubyError { class, msg, id, jump, backtrace })
    }

    /// `module name`: the module, new or existing.
    fn open_module(&mut self, name: Sym) -> Result<ClassId> {
        match self.constants.get(&name).map(|v| v.kind()) {
            Some(Kind::Class(c)) if self.classes[c.0 as usize].is_module => Ok(c),
            Some(_) => err(ClassId::TYPE_ERROR, format!("{} is not a module", name.name())),
            None => Ok(self.new_class(name, None, true)),
        }
    }

    /// `class name < superclass` (`superclass` is nil if none was written): the class, new or existing.
    fn open_class(&mut self, name: Sym, superclass: Value) -> Result<ClassId> {
        let sup = match superclass.kind() {
            Kind::Nil => None,
            Kind::Class(c) if !self.classes[c.0 as usize].is_module => Some(c),
            _ => {
                let given = self.class_name(self.real_class(self.class_of(superclass)));
                return err(ClassId::TYPE_ERROR, format!("superclass must be an instance of Class (given an instance of {given})"));
            }
        };
        match self.constants.get(&name).map(|v| v.kind()) {
            Some(Kind::Class(c)) if !self.classes[c.0 as usize].is_module => {
                if sup.is_some() && sup != self.classes[c.0 as usize].superclass {
                    return err(ClassId::TYPE_ERROR, format!("superclass mismatch for class {}", name.name()));
                }
                Ok(c)
            }
            Some(_) => err(ClassId::TYPE_ERROR, format!("{} is not a class", name.name())),
            None => Ok(self.new_class(name, Some(sup.unwrap_or(ClassId::OBJECT)), false)),
        }
    }

    /// `vcall`: the call is a bare name (see `Insn::Send`).
    fn find_method(&self, recv: Value, mid: Sym, vcall: bool) -> Result<Method> {
        let mut class = Some(self.class_of(recv));
        while let Some(c) = class {
            if let Some(&m) = self.methods.get(&(c, mid)) {
                return Ok(m);
            }
            for &i in self.classes[c.0 as usize].includes.iter().rev() {
                if let Some(&m) = self.methods.get(&(i, mid)) {
                    return Ok(m);
                }
            }
            class = self.classes[c.0 as usize].superclass;
        }
        let whom = match recv.kind() {
            Kind::Nil | Kind::True | Kind::False => self.inspect(recv),
            Kind::Main => "main".into(),
            Kind::Class(c) if self.classes[c.0 as usize].is_module => format!("module {}", self.class_name(c)),
            Kind::Class(c) => format!("class {}", self.class_name(c)),
            _ => format!("an instance of {}", self.class_name(self.real_class(self.class_of(recv)))),
        };
        if vcall {
            return err(ClassId::NAME_ERROR, format!("undefined local variable or method '{}' for {whom}", mid.name()));
        }
        err(ClassId::NO_METHOD_ERROR, format!("undefined method '{}' for {whom}", mid.name()))
    }

    #[inline]
    fn check_arity(given: usize, min: u32, max: u32) -> Result<()> {
        if given < min as usize || given > max as usize {
            return Self::arity_error(given, min, max);
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn arity_error(given: usize, min: u32, max: u32) -> Result<()> {
        let expected = if min == max { min.to_string() } else { format!("{min}..{max}") };
        err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {given}, expected {expected})"))
    }

    #[inline]
    fn enter(&mut self) -> Result<()> {
        if self.depth >= MAX_DEPTH {
            return Self::stack_too_deep();
        }
        self.depth += 1;
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn stack_too_deep() -> Result<()> { err(ClassId::SYSTEM_STACK_ERROR, "stack level too deep") }

    /// The method `super` in `method` (owner, name) calls on `recv`.
    fn find_super(&self, recv: Value, method: Option<(ClassId, Sym)>) -> Result<Method> {
        let Some((owner, mid)) = method else { return err(ClassId::RUNTIME_ERROR, "super called outside of method") };
        let ancestors = self.ancestors(self.class_of(recv));
        let after = ancestors.iter().position(|&c| c == owner).map_or(ancestors.len(), |i| i + 1);
        for &c in &ancestors[after..] {
            if let Some(&m) = self.methods.get(&(c, mid)) {
                return Ok(m);
            }
        }
        let whom = self.class_name(self.real_class(self.class_of(recv))).to_string();
        err(ClassId::NO_METHOD_ERROR, format!("super: no superclass method '{}' for an instance of {whom}", mid.name()))
    }

    /// Calls `m` with arguments that are not in registers; `top` is the first free slot.
    fn call(&mut self, m: Method, recv: Value, args: &[Value], blk: Blk, top: usize) -> Result {
        match m {
            Method::Func(id, owner, mid) => {
                let code = &self.prog.codes[id.0 as usize];
                Self::check_arity(args.len(), code.nrequired, code.nparams)?;
                self.reserve(top + (code.nregs + code.nenv) as usize);
                self.regs[top] = recv;
                self.regs[top + 1..top + 1 + args.len()].copy_from_slice(args);
                self.regs[top + 1 + args.len()..top + 1 + code.nparams as usize].fill(Value::UNDEF);
                self.enter()?;
                let r = self.run(id, top, Frame { blk, home: top, own: NO_BLOCK, method: (owner != NO_CLASS).then_some((owner, mid)) });
                self.depth -= 1;
                r
            }
            Method::Builtin(f, arity, owner, mid) => {
                let outer = std::mem::replace(&mut self.builtin_top, top);
                let r = if arity >= 0 { Self::check_arity(args.len(), arity as u32, arity as u32).and_then(|()| f(self, recv, args, blk)) } else { f(self, recv, args, blk) };
                self.builtin_top = outer;
                // A builtin is a frame of the backtrace too (`raise` is not).
                match r {
                    Err(mut e) if e.jump.is_none() && mid != self.raise_sym => {
                        e.backtrace.push(Place { label: self.method_label(owner, mid), line: None, base: usize::MAX });
                        Err(e)
                    }
                    r => r,
                }
            }
        }
    }

    /// A send without an inline cache (the slow path of the operator instructions).
    fn send(&mut self, recv: Value, mid: Sym, args: &[Value], top: usize) -> Result {
        let m = self.find_method(recv, mid, false)?;
        self.call(m, recv, args, NO_BLOCK, top)
    }

    /// Calls the block `h`: missing arguments are nil, extra ones are dropped.
    fn invoke_block(&mut self, h: Blk, args: &[Value], top: usize) -> Result {
        if h == NO_BLOCK {
            return err(ClassId::LOCAL_JUMP_ERROR, "no block given (yield)");
        }
        let br = self.blocks[h as usize];
        let code = &self.prog.codes[br.func.0 as usize];
        self.reserve(top + (code.nregs + code.nenv) as usize);
        self.regs[top] = br.self_v;
        for i in 0..code.nparams as usize {
            let missing = if i < code.nrequired as usize { Value::NIL } else { Value::UNDEF };
            self.regs[top + 1 + i] = args.get(i).copied().unwrap_or(missing);
        }
        self.regs[top + code.nregs as usize] = Value::fixnum(br.env as i64).unwrap();
        self.enter()?;
        let r = self.run(br.func, top, Frame { blk: br.outer, home: br.home, own: h, method: br.method });
        self.depth -= 1;
        r
    }

    /// `yield` from a builtin.
    fn yield_block(&mut self, blk: Blk, args: &[Value]) -> Result { self.invoke_block(blk, args, self.builtin_top) }

    /// A call from the frame at `base` (its environment at `env`, its first free slot `top`) of
    /// `m` on `recv`, with the arguments in the frame's registers `args`, and the block literal
    /// `block` or else the block `pass`.
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn call_site(&mut self, m: Method, recv: Value, args: &[bassan::Value], block: Option<FuncId>, pass: Blk, base: usize, env: usize, top: usize, fr: Frame) -> Result {
        let blk = match block {
            Some(func) => {
                self.blocks.push(BlockRef { func, self_v: self.regs[base], env, outer: fr.blk, home: fr.home, method: fr.method });
                self.blocks.len() as Blk - 1
            }
            None => pass,
        };
        let v = match m {
            Method::Func(callee, owner, mid) => 'call: {
                // Copy the arguments from the caller's registers into the callee's frame.
                let cc = &self.prog.codes[callee.0 as usize];
                if let Err(e) = Self::check_arity(args.len(), cc.nrequired, cc.nparams).and_then(|()| self.enter()) {
                    break 'call Err(e);
                }
                self.reserve(top + (cc.nregs + cc.nenv) as usize);
                self.regs[top] = recv;
                for (i, a) in args.iter().enumerate() {
                    self.regs[top + 1 + i] = self.regs[base + a.index()];
                }
                self.regs[top + 1 + args.len()..top + 1 + cc.nparams as usize].fill(Value::UNDEF);
                let v = self.run(callee, top, Frame { blk, home: top, own: NO_BLOCK, method: Some((owner, mid)) });
                self.depth -= 1;
                v
            }
            Method::Builtin(..) => {
                let mut argv = std::mem::take(&mut self.scratch);
                argv.clear();
                argv.extend(args.iter().map(|a| self.regs[base + a.index()]));
                let v = self.call(m, recv, &argv, blk, top);
                self.scratch = argv;
                v
            }
        };
        if block.is_none() {
            return v;
        }
        self.blocks.truncate(blk as usize);
        // `break` in the block: the value of this call.
        match v {
            Err(e) if e.jump.is_some_and(|j| j.is_break && j.tag == blk as usize) => Ok(e.jump.unwrap().value),
            v => v,
        }
    }

    fn run(&mut self, id: FuncId, base: usize, fr: Frame) -> Result {
        let code = &self.prog.codes[id.0 as usize];
        let ops = &code.ops[..];
        let env = base + code.nregs as usize;
        let top = env + code.nenv as usize;
        let mut pc = 0usize;
        macro_rules! reg {
            ($v:expr) => {
                self.regs[base + $v as usize]
            };
        }
        // A binary operator on two Fixnums; anything else goes to `slow_op`.
        macro_rules! binop {
            ($d:expr, $a:expr, $b:expr, |$x:ident, $y:ident| $fast:expr) => {{
                let ($x, $y) = (reg!($a), reg!($b));
                if $x.both_fixnum($y) && !self.integer_redefined && let Some(v) = $fast {
                    reg!($d) = v;
                    continue;
                }
            }};
        }
        // The ops that run often and cannot raise are here; the others are in `slow_op`, so that
        // this loop keeps its few variables in machine registers.
        loop {
            let op = ops[pc];
            pc += 1;
            match op {
                Op::Lit(d, v) => {
                    reg!(d) = v;
                    continue;
                }
                Op::Move(d, s) => {
                    reg!(d) = reg!(s);
                    continue;
                }
                Op::Jump(t) => {
                    pc = t as usize;
                    continue;
                }
                Op::Branch(c, t, f) => {
                    pc = if reg!(c).truthy() { t } else { f } as usize;
                    continue;
                }
                Op::Return(v) => return Ok(reg!(v)),
                Op::Plus(d, a, b) => binop!(d, a, b, |x, y| x.fix_add(y)),
                Op::Minus(d, a, b) => binop!(d, a, b, |x, y| x.fix_sub(y)),
                Op::Mult(d, a, b) => binop!(d, a, b, |x, y| x.fix_mul(y)),
                Op::Div(d, a, b) => binop!(d, a, b, |x, y| x.fix_div(y)),
                Op::Mod(d, a, b) => binop!(d, a, b, |x, y| x.fix_mod(y)),
                Op::Lt(d, a, b) => binop!(d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_lt()))),
                Op::Le(d, a, b) => binop!(d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_le()))),
                Op::Gt(d, a, b) => binop!(d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_gt()))),
                Op::Ge(d, a, b) => binop!(d, a, b, |x, y| Some(Value::bool(x.fix_cmp(y).is_ge()))),
                Op::Eq(d, a, b) => binop!(d, a, b, |x, y| Some(Value::bool(x == y))),
                Op::Neq(d, a, b) => binop!(d, a, b, |x, y| Some(Value::bool(x != y))),
                Op::GetLocal(d, level, index) => {
                    let mut e = env;
                    for _ in 0..level {
                        e = self.regs[e].as_fixnum() as usize;
                    }
                    reg!(d) = self.regs[e + index as usize];
                    continue;
                }
                Op::SetLocal(level, index, v) => {
                    let mut e = env;
                    for _ in 0..level {
                        e = self.regs[e].as_fixnum() as usize;
                    }
                    self.regs[e + index as usize] = reg!(v);
                    continue;
                }
                Op::ArgumentMissing(d, v) => {
                    reg!(d) = Value::bool(reg!(v) == Value::UNDEF);
                    continue;
                }
                _ => {}
            }
            if let Err(e) = self.slow_op(op, id, base, env, top, fr) {
                match self.catch(e, id, pc - 1, base, fr) {
                    Ok(handler) => pc = handler,
                    Err(r) => return r,
                }
            }
        }
    }

    /// An exception out of the op at `pc`: the pc of its handler (the exception is in the
    /// handler's register), or what the function returns.
    #[cold]
    #[inline(never)]
    fn catch(&mut self, mut e: Box<RubyError>, id: FuncId, pc: usize, base: usize, fr: Frame) -> std::result::Result<usize, Result> {
        let code = &self.prog.codes[id.0 as usize];
        if e.jump.is_none() {
            // The line of the builtins it came through, and this frame unless it is there from
            // before (an exception rescued here and raised again keeps its first line).
            let line = code.lines[pc];
            for p in e.backtrace.iter_mut().rev().take_while(|p| p.line.is_none()) {
                p.line = Some(line);
            }
            if !e.backtrace.iter().any(|p| p.base == base) {
                e.backtrace.push(Place { label: self.frame_label(id, fr), line: Some(line), base });
            }
        }
        match code.handler(pc) {
            Some(h) => {
                let exc = self.exception_value(e);
                self.regs[base + h.exc as usize] = exc;
                Ok(h.target as usize)
            }
            // `return` in a block of this method.
            None if fr.own == NO_BLOCK && e.jump.is_some_and(|j| !j.is_break && j.tag == base) => Err(Ok(e.jump.unwrap().value)),
            None => Err(Err(e)),
        }
    }

    /// The ops that `run` does not do itself: it writes the destination register.
    #[inline(never)]
    fn slow_op(&mut self, op: Op, id: FuncId, base: usize, env: usize, top: usize, fr: Frame) -> Result<()> {
        let prog = self.prog;
        let code = &prog.codes[id.0 as usize];
        let pool = &prog.funcs[id.0 as usize].pool;
        macro_rules! reg {
            ($v:expr) => {
                self.regs[base + $v as usize]
            };
        }
        let (d, v) = match op {
            Op::Plus(d, a, b) | Op::Minus(d, a, b) | Op::Mult(d, a, b) | Op::Div(d, a, b) | Op::Mod(d, a, b) => (d, self.binary(op, a, b, base, top)?),
            Op::Lt(d, a, b) | Op::Le(d, a, b) | Op::Gt(d, a, b) | Op::Ge(d, a, b) | Op::Eq(d, a, b) | Op::Neq(d, a, b) => (d, self.binary(op, a, b, base, top)?),
            Op::Not(d, a) => {
                let x = reg!(a);
                // Only an exception object can have a `!` of its own so far.
                if matches!(x.kind(), Kind::Exception(_)) { (d, self.send(x, intern("!"), &[], top)?) } else { (d, Value::bool(!x.truthy())) }
            }
            Op::Send(d, recv, site) => {
                let r = reg!(recv);
                let class = self.class_of(r);
                let s = prog.sites[site as usize];
                let c = self.caches[site as usize];
                let m = if c.serial == self.serial && c.class == class {
                    c.method
                } else {
                    let m = self.find_method(r, s.mid, s.vcall)?;
                    self.caches[site as usize] = Cache { serial: self.serial, class, method: m };
                    m
                };
                (d, self.call_site(m, r, s.args.get(pool), s.block, NO_BLOCK, base, env, top, fr)?)
            }
            Op::Super(d, site) => {
                let s = prog.sites[site as usize];
                let r = reg!(0);
                let m = self.find_super(r, fr.method)?;
                (d, self.call_site(m, r, s.args.get(pool), s.block, fr.blk, base, env, top, fr)?)
            }
            Op::InvokeBlock(d, start, len) => {
                let mut argv = std::mem::take(&mut self.scratch);
                argv.clear();
                argv.extend(pool[start as usize..(start + len) as usize].iter().map(|a| reg!(a.0)));
                let v = self.invoke_block(fr.blk, &argv, top);
                self.scratch = argv;
                (d, v?)
            }
            Op::BlockGiven(d) => (d, Value::bool(fr.blk != NO_BLOCK)),
            Op::Break(v) => return jump(true, fr.own as usize, reg!(v)),
            Op::NonlocalReturn(v) => return jump(false, fr.home, reg!(v)),
            Op::DefineMethod(class, mid, func) | Op::DefineSingletonMethod(class, mid, func) => {
                let Kind::Class(mut c) = reg!(class).kind() else { unreachable!("define_method on something that is not a class") };
                if matches!(op, Op::DefineSingletonMethod(..)) {
                    c = self.classes[c.0 as usize].meta.unwrap();
                }
                self.methods.insert((c, mid), Method::Func(func, c, mid));
                self.serial += 1;
                if c == ClassId::INTEGER && BinaryOp::from_sym(mid).is_some() {
                    self.integer_redefined = true;
                }
                return Ok(());
            }
            Op::DefineClass(d, superclass, def) => {
                let (name, body, module) = prog.class_defs[def as usize];
                let c = if module { self.open_module(name)? } else { self.open_class(name, reg!(superclass))? };
                (d, self.call(Method::Func(body, NO_CLASS, name), Value::class(c), &[], NO_BLOCK, top)?)
            }
            Op::GetConstant(d, name) => match self.constants.get(&name) {
                Some(&v) => (d, v),
                None => return err(ClassId::NAME_ERROR, format!("uninitialized constant {}", name.name())),
            },
            Op::SetConstant(name, v) => {
                self.constants.insert(name, reg!(v));
                return Ok(());
            }
            Op::GetGlobal(d, name) => (d, self.globals.get(&name).copied().unwrap_or(Value::NIL)),
            Op::SetGlobal(name, v) => {
                self.globals.insert(name, reg!(v));
                return Ok(());
            }
            Op::Raise(v) => return Err(self.error_from(reg!(v))),
            Op::Unreachable => unreachable!("{}: reached an unreachable op", code.name),
            Op::Lit(..) | Op::Move(..) | Op::Jump(_) | Op::Branch(..) | Op::Return(_) | Op::GetLocal(..) | Op::SetLocal(..) | Op::ArgumentMissing(..) => {
                unreachable!("{op:?} is done by run")
            }
        };
        reg!(d) = v;
        Ok(())
    }

    /// A binary operator the fast path of `run` did not take: Fixnums whose result is not a
    /// Fixnum, other receivers, or Integer's operators redefined.  The method is called.
    fn binary(&mut self, op: Op, a: u32, b: u32, base: usize, top: usize) -> Result {
        let sym = match op {
            Op::Plus(..) => BinaryOp::Plus,
            Op::Minus(..) => BinaryOp::Minus,
            Op::Mult(..) => BinaryOp::Mult,
            Op::Div(..) => BinaryOp::Div,
            Op::Mod(..) => BinaryOp::Mod,
            Op::Lt(..) => BinaryOp::Lt,
            Op::Le(..) => BinaryOp::Le,
            Op::Gt(..) => BinaryOp::Gt,
            Op::Ge(..) => BinaryOp::Ge,
            Op::Eq(..) => BinaryOp::Eq,
            _ => BinaryOp::Neq,
        }
        .sym();
        let (x, y) = (self.regs[base + a as usize], self.regs[base + b as usize]);
        self.send(x, sym, &[y], top)
    }

    fn define_builtins(&mut self) {
        let mut def = |class, name: &str, arity, f: Builtin| {
            self.methods.insert((class, intern(name)), Method::Builtin(f, arity, class, intern(name)));
        };
        let object = ClassId::OBJECT;
        let kernel = ClassId::KERNEL;
        def(kernel, "puts", -1, |vm, _, args, _| {
            if args.is_empty() {
                writeln!(vm.out).ok();
            }
            for &a in args {
                let s = vm.to_s(a);
                writeln!(vm.out, "{s}").ok();
            }
            Ok(Value::NIL)
        });
        def(kernel, "p", -1, |vm, _, args, _| {
            for &a in args {
                let s = vm.inspect(a);
                writeln!(vm.out, "{s}").ok();
            }
            match args {
                [] => Ok(Value::NIL),
                [a] => Ok(*a),
                _ => err(ClassId::NOT_IMPLEMENTED_ERROR, "p with several arguments returns an Array, which is not implemented"),
            }
        });
        def(kernel, "raise", -1, |vm, _, args, _| match args {
            [] => err(ClassId::RUNTIME_ERROR, ""),
            [e] => Err(vm.error_from(*e)),
            _ => err(ClassId::NOT_IMPLEMENTED_ERROR, "raise with a message needs String, which is not implemented"),
        });
        def(object, "==", 1, |_, s, a, _| Ok(Value::bool(s == a[0])));
        def(kernel, "===", 1, |_, s, a, _| Ok(Value::bool(s == a[0])));
        def(object, "!=", 1, |vm, s, a, _| {
            let eq = vm.send(s, BinaryOp::Eq.sym(), a, vm.builtin_top)?;
            Ok(Value::bool(!eq.truthy()))
        });
        def(object, "!", 0, |_, s, _, _| Ok(Value::bool(!s.truthy())));
        def(kernel, "nil?", 0, |_, s, _, _| Ok(Value::bool(s == Value::NIL)));
        def(kernel, "class", 0, |vm, s, _, _| Ok(Value::class(vm.real_class(vm.class_of(s)))));
        let is_a: Builtin = |vm, s, a, _| match a[0].kind() {
            Kind::Class(c) => Ok(Value::bool(vm.subclass_of(vm.class_of(s), c))),
            _ => err(ClassId::TYPE_ERROR, "class or module required"),
        };
        def(kernel, "is_a?", 1, is_a);
        def(kernel, "kind_of?", 1, is_a);

        let module = ClassId::MODULE;
        def(module, "include", -1, |vm, s, a, _| {
            let Kind::Class(c) = s.kind() else { unreachable!() };
            for &m in a {
                match m.kind() {
                    Kind::Class(m) if vm.classes[m.0 as usize].is_module => {
                        if !vm.subclass_of(c, m) {
                            vm.classes[c.0 as usize].includes.push(m);
                        }
                    }
                    _ => return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Module)", vm.operand_name(m))),
                }
            }
            vm.serial += 1;
            Ok(s)
        });
        def(module, "include?", 1, |vm, s, a, _| {
            let (Kind::Class(c), Kind::Class(m)) = (s.kind(), a[0].kind()) else { return Ok(Value::FALSE) };
            Ok(Value::bool(c != m && vm.classes[m.0 as usize].is_module && vm.subclass_of(c, m)))
        });
        def(module, "===", 1, |vm, s, a, _| {
            let Kind::Class(c) = s.kind() else { unreachable!() };
            Ok(Value::bool(vm.subclass_of(vm.class_of(a[0]), c)))
        });
        let class = ClassId::CLASS;
        def(class, "===", 1, |vm, s, a, _| {
            let Kind::Class(c) = s.kind() else { unreachable!() };
            Ok(Value::bool(vm.subclass_of(vm.class_of(a[0]), c)))
        });
        def(class, "superclass", 0, |vm, s, _, _| {
            let Kind::Class(c) = s.kind() else { unreachable!() };
            Ok(vm.classes[c.0 as usize].superclass.map_or(Value::NIL, Value::class))
        });
        def(class, "new", 0, |vm, s, _, _| {
            let Kind::Class(c) = s.kind() else { unreachable!() };
            if !vm.subclass_of(c, ClassId::EXCEPTION) {
                return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("{}.new: objects are not implemented", vm.class_name(c)));
            }
            let e = vm.error_from(s);
            Ok(vm.exception_value(e))
        });

        let int = ClassId::INTEGER;
        def(int, "+", 1, |vm, s, a, _| vm.int_arith(s, a[0], "+", i64::checked_add));
        def(int, "-", 1, |vm, s, a, _| vm.int_arith(s, a[0], "-", i64::checked_sub));
        def(int, "*", 1, |vm, s, a, _| vm.int_arith(s, a[0], "*", i64::checked_mul));
        def(int, "/", 1, |vm, s, a, _| vm.int_arith(s, a[0], "/", |x, y| Some(floor_div(x, y))));
        def(int, "%", 1, |vm, s, a, _| vm.int_arith(s, a[0], "%", |x, y| Some(x - floor_div(x, y) * y)));
        def(int, "-@", 0, |_, s, _, _| int_result(s.as_fixnum().checked_neg()));
        def(int, "<", 1, |vm, s, a, _| vm.int_cmp(s, a[0], Ordering::is_lt));
        def(int, "<=", 1, |vm, s, a, _| vm.int_cmp(s, a[0], Ordering::is_le));
        def(int, ">", 1, |vm, s, a, _| vm.int_cmp(s, a[0], Ordering::is_gt));
        def(int, ">=", 1, |vm, s, a, _| vm.int_cmp(s, a[0], Ordering::is_ge));
        def(int, "<=>", 1, |_, s, a, _| Ok(if a[0].is_fixnum() { Value::fixnum(s.fix_cmp(a[0]) as i64).unwrap() } else { Value::NIL }));
        def(int, "succ", 0, |_, s, _, _| int_result(s.as_fixnum().checked_add(1)));
        def(int, "pred", 0, |_, s, _, _| int_result(s.as_fixnum().checked_sub(1)));
        def(int, "abs", 0, |_, s, _, _| int_result(s.as_fixnum().checked_abs()));
        def(int, "even?", 0, |_, s, _, _| Ok(Value::bool(s.as_fixnum() % 2 == 0)));
        def(int, "odd?", 0, |_, s, _, _| Ok(Value::bool(s.as_fixnum() % 2 != 0)));
        def(int, "zero?", 0, |_, s, _, _| Ok(Value::bool(s.as_fixnum() == 0)));
        def(int, "to_i", 0, |_, s, _, _| Ok(s));
        def(int, "**", 1, |vm, s, a, _| {
            if !a[0].is_fixnum() || a[0].as_fixnum() < 0 {
                return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("Integer#** with {} (Float and Rational are not implemented)", vm.operand_name(a[0])));
            }
            int_result(u32::try_from(a[0].as_fixnum()).ok().and_then(|e| s.as_fixnum().checked_pow(e)))
        });
        def(ClassId::SYMBOL, "to_sym", 0, |_, s, _, _| Ok(s));
        def(int, "times", 0, |vm, s, _, blk| {
            need_block(blk, "times")?;
            let mut i = 0;
            while i < s.as_fixnum() {
                vm.yield_block(blk, &[Value::fixnum(i).unwrap()])?;
                i += 1;
            }
            Ok(s)
        });
        def(int, "upto", 1, |vm, s, a, blk| count(vm, s, a[0], blk, 1));
        def(int, "downto", 1, |vm, s, a, blk| count(vm, s, a[0], blk, -1));
        def(kernel, "loop", 0, |vm, _, _, blk| {
            need_block(blk, "loop")?;
            loop {
                vm.yield_block(blk, &[])?;
            }
        });
        let then: Builtin = |vm, s, _, blk| {
            need_block(blk, "then")?;
            vm.yield_block(blk, &[s])
        };
        def(kernel, "then", 0, then);
        def(kernel, "yield_self", 0, then);
        def(kernel, "tap", 0, |vm, s, _, blk| {
            need_block(blk, "tap")?;
            vm.yield_block(blk, &[s])?;
            Ok(s)
        });
    }

    /// How an operand of the wrong type is named in a TypeError / ArgumentError message.
    fn operand_name(&self, v: Value) -> String {
        match v.kind() {
            Kind::Nil | Kind::True | Kind::False => self.inspect(v),
            _ => self.class_name(self.real_class(self.class_of(v))).to_string(),
        }
    }

    fn int_arith(&self, a: Value, b: Value, op: &str, f: fn(i64, i64) -> Option<i64>) -> Result {
        if !b.is_fixnum() {
            return err(ClassId::TYPE_ERROR, format!("{} can't be coerced into Integer", self.operand_name(b)));
        }
        if matches!(op, "/" | "%") && b.as_fixnum() == 0 {
            return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
        }
        int_result(f(a.as_fixnum(), b.as_fixnum()))
    }

    fn int_cmp(&self, a: Value, b: Value, f: fn(Ordering) -> bool) -> Result {
        if !b.is_fixnum() {
            return err(ClassId::ARGUMENT_ERROR, format!("comparison of Integer with {} failed", self.operand_name(b)));
        }
        Ok(Value::bool(f(a.fix_cmp(b))))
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
        None => err(ClassId::NOT_IMPLEMENTED_ERROR, "the result is not a Fixnum (Bignum is not implemented)"),
    }
}

/// A builtin that returns an Enumerator when it is called without a block.
fn need_block(blk: Blk, name: &str) -> Result<()> {
    if blk == NO_BLOCK {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("{name} without a block returns an Enumerator, which is not implemented"));
    }
    Ok(())
}

/// Integer#upto (`step` 1) and #downto (-1).
fn count(vm: &mut Vm, from: Value, to: Value, blk: Blk, step: i64) -> Result {
    need_block(blk, if step > 0 { "upto" } else { "downto" })?;
    if !to.is_fixnum() {
        return err(ClassId::ARGUMENT_ERROR, format!("comparison of Integer with {} failed", vm.operand_name(to)));
    }
    let (mut i, to) = (from.as_fixnum(), to.as_fixnum());
    while (step > 0 && i <= to) || (step < 0 && i >= to) {
        vm.yield_block(blk, &[Value::fixnum(i).unwrap()])?;
        i += step;
    }
    Ok(from)
}
