//! The AST-to-BASSAN compiler.  Local variables become SSA values through the builder's
//! variables; anything not supported yet is a `CompileError` naming the prism node.
//!
//! Exceptions need no run-time state: inside `begin ... rescue` every instruction that can raise
//! is emitted as a `Try` with an edge to the handler block.  `ensure` is compiled several times:
//! after the body, in a handler that raises again, and before each `return` / `break` / `next`
//! that leaves it.

use crate::code::{Code, SendSite, Tables, lower};
use crate::insn::{BinaryOp, FuncId, Insn, Sym, intern};
use crate::prism::{Cst, ParseResult};
use crate::prism_ast::{self as pa, Kind, Node};
use crate::value::{ClassId, Value as V};
use bassan::{Block, Builder, Func, Inst, Value, Var};
use std::collections::HashMap;

pub struct Program {
    /// `funcs[0]` is the top level.
    pub funcs: Vec<Func<Insn>>,
    /// `codes[i]` is the executable form of `funcs[i]`.
    pub codes: Vec<Code>,
    /// One per send; also the number of inline caches.
    pub sites: Vec<SendSite>,
    /// (name, body) of each `define_class`.
    pub class_defs: Vec<(Sym, FuncId)>,
}

impl std::fmt::Display for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, func) in self.funcs.iter().enumerate() {
            writeln!(f, "; func{i}: {} values\n{func}", func.num_values)?;
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct CompileError {
    pub line: u32,
    pub msg: String,
}

type Result<T> = std::result::Result<T, CompileError>;

pub fn compile(pr: &ParseResult) -> Result<Program> {
    let mut c = Compiler { pr, funcs: vec![None], ncaches: 0 };
    let Kind::ProgramNode { locals, statements } = &pr.root.kind else { panic!("the root is not a ProgramNode") };
    let main = c.function("<main>", Definee::Object, &[], locals, Some(statements))?;
    c.funcs[0] = Some(main);
    let funcs: Vec<Func<Insn>> = c.funcs.into_iter().map(Option::unwrap).collect();
    let mut tables = Tables { sites: vec![None; c.ncaches as usize], class_defs: Vec::new() };
    let codes = funcs.iter().map(|f| lower(f, &mut tables)).collect();
    // A send in code that nothing reaches was dropped by the builder: its site stays unused.
    let unused = SendSite { mid: Sym(0), args: Default::default(), vcall: false };
    Ok(Program { funcs, codes, sites: tables.sites.into_iter().map(|s| s.unwrap_or(unused)).collect(), class_defs: tables.class_defs })
}

struct Compiler<'a> {
    pr: &'a ParseResult,
    funcs: Vec<Option<Func<Insn>>>,
    ncaches: u32,
}

/// An `ensure` clause the code being compiled is inside of.
#[derive(Clone, Copy)]
struct Ensure<'a> {
    body: Option<&'a Node>,
    /// The lengths of `Cx::handlers` and `Cx::loops` outside of its `begin`.
    handlers: usize,
    loops: usize,
}

/// Where a `def` in the function defines its method.
#[derive(Clone, Copy, PartialEq)]
enum Definee {
    /// The top level: Object.
    Object,
    /// A class body: the class, which is `self`.
    SelfClass,
    /// A method body: not supported yet.
    Unknown,
}

/// The function being compiled.
struct Cx<'a> {
    b: Builder<Insn>,
    self_v: Value,
    definee: Definee,
    vars: HashMap<Cst, Var>,
    next_var: u32,
    /// Enclosing `while` loops: (target of `next`, target of `break`).
    loops: Vec<(Block, Block)>,
    /// Enclosing handler blocks; an instruction that can raise goes to the last one.
    handlers: Vec<Block>,
    ensures: Vec<Ensure<'a>>,
    /// In a `rescue` clause: (the start of its `begin` body, the length of `ensures` there).
    retry: Option<(Block, usize)>,
}

impl Cx<'_> {
    fn temp(&mut self) -> Var {
        self.next_var += 1;
        Var(self.next_var - 1)
    }
    fn lit(&mut self, v: V) -> Value { self.b.ins(|d| Insn::Lit(d, v)) }
    fn nil(&mut self) -> Value { self.lit(V::NIL) }
    /// Appends an instruction, as a `Try` if it can raise inside a handler's region.
    fn push(&mut self, inst: Insn) {
        match self.handlers.last() {
            Some(&h) if inst.can_raise() => self.b.try_push(h, inst),
            _ => self.b.push(inst),
        }
    }
    fn ins(&mut self, make: impl FnOnce(Value) -> Insn) -> Value {
        let v = self.b.new_value();
        self.push(make(v));
        v
    }
    /// After a jump out (`return`, `break`, `next`, `retry`) or an instruction that never
    /// returns: what follows is emitted into a block nothing reaches, which the builder drops.
    fn dead_block(&mut self) {
        let dead = self.b.new_block();
        self.b.seal(dead);
        self.b.switch_to(dead);
    }
    /// Raises `exc` again.
    fn reraise(&mut self, exc: Value) {
        self.push(Insn::Raise(exc));
        let nil = self.nil();
        self.b.ret(nil); // not reached: `raise` does not return
    }
}

impl<'a> Compiler<'a> {
    fn unsupported<T>(&self, n: &Node, what: &str) -> Result<T> {
        Err(CompileError { line: self.pr.line_of(n.loc.start), msg: format!("not supported yet: {what}") })
    }

    fn name(&self, c: Cst) -> &'a str { std::str::from_utf8(&self.pr.constants[c as usize]).expect("a name that is not UTF-8") }

    fn function(&mut self, name: &str, definee: Definee, params: &[Cst], locals: &[Cst], body: Option<&'a Node>) -> Result<Func<Insn>> {
        let b = Builder::new(name, 1 + params.len());
        let mut cx = Cx { self_v: b.param(0), definee, b, vars: HashMap::new(), next_var: 0, loops: Vec::new(), handlers: Vec::new(), ensures: Vec::new(), retry: None };
        let nil = cx.nil();
        for &l in locals {
            let var = cx.temp();
            cx.vars.insert(l, var);
            let v = match params.iter().position(|&p| p == l) {
                Some(i) => cx.b.param(1 + i),
                None => nil,
            };
            cx.b.def_var(var, v);
        }
        let v = self.opt(&mut cx, body)?;
        cx.b.ret(v);
        let f = cx.b.finish();
        if let Err(errs) = bassan::verify(&f) {
            panic!("compiler bug: invalid BASSAN\n{}\n{f}", errs.join("\n"));
        }
        Ok(f)
    }

    fn opt(&mut self, cx: &mut Cx<'a>, n: Option<&'a Node>) -> Result<Value> {
        match n {
            Some(n) => self.expr(cx, n),
            None => Ok(cx.nil()),
        }
    }

    fn var(&self, cx: &Cx, n: &Node, name: Cst, depth: u32) -> Result<Var> {
        if depth != 0 {
            return self.unsupported(n, "a variable of an outer scope");
        }
        Ok(cx.vars[&name])
    }

    fn expr(&mut self, cx: &mut Cx<'a>, n: &'a Node) -> Result<Value> {
        match &n.kind {
            Kind::StatementsNode { body } => {
                let mut v = None;
                for s in body {
                    v = Some(self.expr(cx, s)?);
                }
                Ok(v.unwrap_or_else(|| cx.nil()))
            }
            Kind::ParenthesesNode { body } => self.opt(cx, body.as_deref()),
            Kind::ElseNode { statements } => self.opt(cx, statements.as_deref()),
            Kind::NilNode => Ok(cx.nil()),
            Kind::TrueNode => Ok(cx.lit(V::TRUE)),
            Kind::FalseNode => Ok(cx.lit(V::FALSE)),
            Kind::SelfNode => Ok(cx.self_v),
            Kind::IntegerNode { value } => {
                let fix = match value.words[..] {
                    [] => Some(0),
                    [lo] => Some(lo as i64),
                    [lo, hi] => i64::try_from((hi as u64) << 32 | lo as u64).ok(),
                    _ => None,
                }
                .and_then(|m| V::fixnum(if value.neg { -m } else { m }));
                match fix {
                    Some(v) => Ok(cx.lit(v)),
                    None => self.unsupported(n, "an Integer literal that is not a Fixnum"),
                }
            }
            Kind::ConstantReadNode { name } => {
                let name = intern(self.name(*name));
                Ok(cx.ins(|d| Insn::GetConstant(d, name)))
            }
            Kind::ConstantWriteNode { name, value } => {
                let v = self.expr(cx, value)?;
                cx.push(Insn::SetConstant(intern(self.name(*name)), v));
                Ok(v)
            }
            Kind::GlobalVariableReadNode { name } => {
                let name = intern(self.name(*name));
                Ok(cx.ins(|d| Insn::GetGlobal(d, name)))
            }
            Kind::GlobalVariableWriteNode { name, value } => {
                let v = self.expr(cx, value)?;
                cx.push(Insn::SetGlobal(intern(self.name(*name)), v));
                Ok(v)
            }
            Kind::ClassNode { locals, constant_path, superclass, body, name } => {
                if !matches!(constant_path.kind, Kind::ConstantReadNode { .. }) {
                    return self.unsupported(constant_path, "class with a scoped name (A::B)");
                }
                let superclass = self.opt(cx, superclass.as_deref())?;
                let id = FuncId(self.funcs.len() as u32);
                self.funcs.push(None);
                let f = self.function(self.name(*name), Definee::SelfClass, &[], locals, body.as_deref())?;
                self.funcs[id.0 as usize] = Some(f);
                let name = intern(self.name(*name));
                Ok(cx.ins(|dst| Insn::DefineClass { dst, name, superclass, body: id }))
            }
            Kind::LocalVariableReadNode { name, depth } => {
                let var = self.var(cx, n, *name, *depth)?;
                Ok(cx.b.use_var(var))
            }
            Kind::LocalVariableWriteNode { name, depth, value } => {
                let var = self.var(cx, n, *name, *depth)?;
                let v = self.expr(cx, value)?;
                cx.b.def_var(var, v);
                Ok(v)
            }
            Kind::LocalVariableOperatorWriteNode { value, name, binary_operator, depth } => {
                let var = self.var(cx, n, *name, *depth)?;
                let lhs = cx.b.use_var(var);
                let rhs = self.expr(cx, value)?;
                let v = self.send(cx, lhs, intern(self.name(*binary_operator)), &[rhs], true, false);
                cx.b.def_var(var, v);
                Ok(v)
            }
            Kind::AndNode { left, right } => self.and_or(cx, left, right, true),
            Kind::OrNode { left, right } => self.and_or(cx, left, right, false),
            Kind::IfNode { predicate, statements, subsequent } => self.if_(cx, predicate, statements.as_deref(), subsequent.as_deref(), true),
            Kind::UnlessNode { predicate, statements, else_clause } => self.if_(cx, predicate, statements.as_deref(), else_clause.as_deref(), false),
            Kind::WhileNode { predicate, statements } => self.while_(cx, n, predicate, statements.as_deref(), true),
            Kind::UntilNode { predicate, statements } => self.while_(cx, n, predicate, statements.as_deref(), false),
            Kind::BeginNode { statements, rescue_clause, else_clause, ensure_clause } => {
                self.begin(cx, statements.as_deref(), rescue_clause.as_deref(), else_clause.as_deref(), ensure_clause.as_deref())
            }
            Kind::RescueModifierNode { expression, rescue_expression } => {
                let tmp = cx.temp();
                let (handler, exc) = cx.b.new_handler_block();
                cx.handlers.push(handler);
                let v = self.expr(cx, expression)?;
                cx.handlers.pop();
                cx.b.def_var(tmp, v);
                let (hit, miss, join) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
                cx.b.jump(join);
                cx.b.seal(handler);
                cx.b.switch_to(handler);
                let class = cx.lit(V::class(ClassId::STANDARD_ERROR));
                let m = self.send(cx, class, intern("==="), &[exc], false, false);
                cx.b.branch(m, hit, miss);
                cx.b.seal(hit);
                cx.b.seal(miss);
                cx.b.switch_to(miss);
                cx.reraise(exc);
                cx.b.switch_to(hit);
                let v = self.expr(cx, rescue_expression)?;
                cx.b.def_var(tmp, v);
                cx.b.jump(join);
                cx.b.seal(join);
                cx.b.switch_to(join);
                Ok(cx.b.use_var(tmp))
            }
            Kind::RetryNode => {
                let Some((body, ensures)) = cx.retry else { return self.unsupported(n, "retry outside of a rescue clause") };
                self.run_ensures(cx, ensures)?;
                cx.b.jump(body);
                cx.dead_block();
                Ok(cx.nil())
            }
            Kind::ReturnNode { arguments } => {
                let v = match arguments.as_deref() {
                    None => cx.nil(),
                    Some(Node { kind: Kind::ArgumentsNode { arguments }, .. }) if arguments.len() == 1 => self.expr(cx, &arguments[0])?,
                    Some(_) => return self.unsupported(n, "return with several values"),
                };
                self.run_ensures(cx, 0)?;
                cx.b.ret(v);
                cx.dead_block();
                Ok(cx.nil())
            }
            Kind::BreakNode { arguments } | Kind::NextNode { arguments } => {
                let Some(&(next, brk)) = cx.loops.last() else { return self.unsupported(n, "break / next outside of a while loop") };
                if arguments.is_some() {
                    return self.unsupported(n, "break / next with a value");
                }
                // The ensure clauses entered inside the loop run first.
                let keep = cx.ensures.iter().take_while(|e| e.loops < cx.loops.len()).count();
                self.run_ensures(cx, keep)?;
                cx.b.jump(if matches!(n.kind, Kind::BreakNode { .. }) { brk } else { next });
                cx.dead_block();
                Ok(cx.nil())
            }
            Kind::DefNode { name, receiver, parameters, body, locals } => {
                if receiver.is_some() {
                    return self.unsupported(n, "def with a receiver");
                }
                let mut params = Vec::new();
                if let Some(p) = parameters {
                    let Kind::ParametersNode { requireds, optionals, rest, posts, keywords, keyword_rest, block } = &p.kind else {
                        return self.unsupported(p, pa::kind_name(&p.kind));
                    };
                    if !optionals.is_empty() || rest.is_some() || !posts.is_empty() || !keywords.is_empty() || keyword_rest.is_some() || block.is_some() {
                        return self.unsupported(p, "parameters other than required ones");
                    }
                    for r in requireds {
                        let Kind::RequiredParameterNode { name } = &r.kind else { return self.unsupported(r, pa::kind_name(&r.kind)) };
                        params.push(*name);
                    }
                }
                let id = FuncId(self.funcs.len() as u32);
                self.funcs.push(None);
                let class = match cx.definee {
                    Definee::Object => cx.lit(V::class(ClassId::OBJECT)),
                    Definee::SelfClass => cx.self_v,
                    Definee::Unknown => return self.unsupported(n, "def inside a method"),
                };
                let f = self.function(self.name(*name), Definee::Unknown, &params, locals, body.as_deref())?;
                self.funcs[id.0 as usize] = Some(f);
                cx.push(Insn::DefineMethod { class, mid: intern(self.name(*name)), func: id });
                Ok(cx.nil()) // should be the Symbol of the name
            }
            Kind::CallNode { receiver, name, arguments, block, .. } => {
                if block.is_some() {
                    return self.unsupported(n, "a call with a block");
                }
                if n.flags & pa::CALL_NODE_FLAGS_SAFE_NAVIGATION != 0 {
                    return self.unsupported(n, "&.");
                }
                let recv = match receiver {
                    Some(r) => self.expr(cx, r)?,
                    None => cx.self_v,
                };
                let mut args = Vec::new();
                if let Some(a) = arguments {
                    let Kind::ArgumentsNode { arguments } = &a.kind else { return self.unsupported(a, pa::kind_name(&a.kind)) };
                    for a in arguments {
                        args.push(self.expr(cx, a)?);
                    }
                }
                if receiver.is_some() && args.is_empty() && self.name(*name) == "!" {
                    return Ok(cx.ins(|d| Insn::Not(d, recv)));
                }
                let vcall = n.flags & pa::CALL_NODE_FLAGS_VARIABLE_CALL != 0;
                Ok(self.send(cx, recv, intern(self.name(*name)), &args, receiver.is_some(), vcall))
            }
            k => self.unsupported(n, pa::kind_name(k)),
        }
    }

    /// `recv.mid(args)`; `binop`: an operator with its own instruction may use it.
    fn send(&mut self, cx: &mut Cx, recv: Value, mid: Sym, args: &[Value], binop: bool, vcall: bool) -> Value {
        if binop && args.len() == 1 && let Some(op) = BinaryOp::from_sym(mid) {
            let (a, b) = (recv, args[0]);
            return cx.ins(|d| Insn::Binary(op, d, a, b));
        }
        let args = cx.b.list(args);
        let cache = self.ncaches;
        self.ncaches += 1;
        cx.ins(|dst| Insn::Send { dst, recv, mid, args, cache, vcall })
    }

    fn and_or(&mut self, cx: &mut Cx<'a>, left: &'a Node, right: &'a Node, and: bool) -> Result<Value> {
        let tmp = cx.temp();
        let l = self.expr(cx, left)?;
        cx.b.def_var(tmp, l);
        let (rhs, join) = (cx.b.new_block(), cx.b.new_block());
        if and { cx.b.branch(l, rhs, join) } else { cx.b.branch(l, join, rhs) }
        cx.b.seal(rhs);
        cx.b.switch_to(rhs);
        let r = self.expr(cx, right)?;
        cx.b.def_var(tmp, r);
        cx.b.jump(join);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// `if` (`positive`) or `unless`.
    fn if_(&mut self, cx: &mut Cx<'a>, pred: &'a Node, then: Option<&'a Node>, els: Option<&'a Node>, positive: bool) -> Result<Value> {
        let tmp = cx.temp();
        let c = self.expr(cx, pred)?;
        let (then_b, else_b, join) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
        if positive { cx.b.branch(c, then_b, else_b) } else { cx.b.branch(c, else_b, then_b) }
        cx.b.seal(then_b);
        cx.b.seal(else_b);
        for (blk, body) in [(then_b, then), (else_b, els)] {
            cx.b.switch_to(blk);
            let v = self.opt(cx, body)?;
            cx.b.def_var(tmp, v);
            cx.b.jump(join);
        }
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }

    /// `while` (`positive`) or `until`.
    fn while_(&mut self, cx: &mut Cx<'a>, n: &Node, pred: &'a Node, body: Option<&'a Node>, positive: bool) -> Result<Value> {
        if n.flags & pa::LOOP_FLAGS_BEGIN_MODIFIER != 0 {
            return self.unsupported(n, "begin ... end while");
        }
        let (head, body_b, exit) = (cx.b.new_block(), cx.b.new_block(), cx.b.new_block());
        cx.b.jump(head);
        cx.b.switch_to(head);
        let c = self.expr(cx, pred)?;
        if positive { cx.b.branch(c, body_b, exit) } else { cx.b.branch(c, exit, body_b) }
        cx.b.seal(body_b);
        cx.b.switch_to(body_b);
        cx.loops.push((head, exit));
        self.opt(cx, body)?;
        cx.loops.pop();
        cx.b.jump(head);
        cx.b.seal(head);
        cx.b.seal(exit);
        cx.b.switch_to(exit);
        Ok(cx.nil())
    }

    /// Compiles the bodies of `ensures[keep..]`, innermost first, for a jump that leaves them.
    /// Each runs in the context outside of its `begin`.
    fn run_ensures(&mut self, cx: &mut Cx<'a>, keep: usize) -> Result<()> {
        let left = cx.ensures.split_off(keep);
        for (i, e) in left.iter().enumerate().rev() {
            cx.ensures.extend_from_slice(&left[..i]);
            let handlers = cx.handlers.split_off(e.handlers);
            let loops = cx.loops.split_off(e.loops);
            let r = self.opt(cx, e.body);
            cx.handlers.extend(handlers);
            cx.loops.extend(loops);
            cx.ensures.truncate(keep);
            r?;
        }
        cx.ensures.extend(left);
        Ok(())
    }

    /// `begin body rescue ... else ... ensure ... end`
    fn begin(&mut self, cx: &mut Cx<'a>, body: Option<&'a Node>, rescue: Option<&'a Node>, els: Option<&'a Node>, ensure: Option<&'a Node>) -> Result<Value> {
        let Some(ensure) = ensure else { return self.begin_rescue(cx, body, rescue, els) };
        let Kind::EnsureNode { statements } = &ensure.kind else { return self.unsupported(ensure, pa::kind_name(&ensure.kind)) };
        let ensure_body = statements.as_deref();
        let (handler, exc) = cx.b.new_handler_block();
        cx.ensures.push(Ensure { body: ensure_body, handlers: cx.handlers.len(), loops: cx.loops.len() });
        cx.handlers.push(handler);
        let v = self.begin_rescue(cx, body, rescue, els);
        cx.handlers.pop();
        cx.ensures.pop();
        let v = v?;
        // No exception: the clause, then on with the value of the body.
        self.opt(cx, ensure_body)?;
        let after = cx.b.current();
        // An exception: the clause, then the exception again.
        cx.b.seal(handler);
        cx.b.switch_to(handler);
        self.opt(cx, ensure_body)?;
        cx.reraise(exc);
        cx.b.switch_to(after);
        Ok(v)
    }

    fn begin_rescue(&mut self, cx: &mut Cx<'a>, body: Option<&'a Node>, rescue: Option<&'a Node>, els: Option<&'a Node>) -> Result<Value> {
        let Some(rescue) = rescue else { return self.opt(cx, body) };
        let tmp = cx.temp();
        // `retry` jumps here, so the block is sealed only after the clauses.
        let start = cx.b.new_block();
        cx.b.jump(start);
        cx.b.switch_to(start);
        let (handler, exc) = cx.b.new_handler_block();
        cx.handlers.push(handler);
        let v = self.opt(cx, body);
        cx.handlers.pop();
        let mut v = v?;
        if let Some(els) = els {
            v = self.expr(cx, els)?; // not protected by the rescue clauses
        }
        cx.b.def_var(tmp, v);
        let join = cx.b.new_block();
        cx.b.jump(join);

        cx.b.seal(handler);
        cx.b.switch_to(handler);
        let outer_retry = cx.retry.replace((start, cx.ensures.len()));
        let mut clause = Some(rescue);
        while let Some(c) = clause {
            let Kind::RescueNode { exceptions, reference, statements, subsequent } = &c.kind else { return self.unsupported(c, pa::kind_name(&c.kind)) };
            // The clause takes the exception if `class === exc` for one of its classes.
            let (hit, miss) = (cx.b.new_block(), cx.b.new_block());
            let eqq = intern("===");
            if exceptions.is_empty() {
                let class = cx.lit(V::class(ClassId::STANDARD_ERROR));
                let m = self.send(cx, class, eqq, &[exc], false, false);
                cx.b.branch(m, hit, miss);
            }
            for (i, e) in exceptions.iter().enumerate() {
                let class = self.expr(cx, e)?;
                let m = self.send(cx, class, eqq, &[exc], false, false);
                if i + 1 == exceptions.len() {
                    cx.b.branch(m, hit, miss);
                } else {
                    let next = cx.b.new_block();
                    cx.b.branch(m, hit, next);
                    cx.b.seal(next);
                    cx.b.switch_to(next);
                }
            }
            cx.b.seal(hit);
            cx.b.seal(miss);
            cx.b.switch_to(hit);
            match reference.as_deref() {
                None => {}
                Some(r @ Node { kind: Kind::LocalVariableTargetNode { name, depth }, .. }) => {
                    let var = self.var(cx, r, *name, *depth)?;
                    cx.b.def_var(var, exc);
                }
                Some(r) => return self.unsupported(r, "rescue => (something other than a local variable)"),
            }
            let v = self.opt(cx, statements.as_deref())?;
            cx.b.def_var(tmp, v);
            cx.b.jump(join);
            cx.b.switch_to(miss);
            clause = subsequent.as_deref();
        }
        cx.reraise(exc); // no clause took it
        cx.retry = outer_retry;
        cx.b.seal(start);
        cx.b.seal(join);
        cx.b.switch_to(join);
        Ok(cx.b.use_var(tmp))
    }
}
