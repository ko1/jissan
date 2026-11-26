//! The AST-to-BASSAN compiler.  Local variables become SSA values through the builder's
//! variables; anything not supported yet is a `CompileError` naming the prism node.

use crate::insn::{BINOP_NAMES, FuncId, Insn, Sym, intern};
use crate::prism::{Cst, ParseResult};
use crate::prism_ast::{self as pa, Kind, Node};
use crate::value::Value as V;
use bassan::{Block, Builder, Func, Value, Var};
use std::collections::HashMap;

pub struct Program {
    /// `funcs[0]` is the top level.
    pub funcs: Vec<Func<Insn>>,
    pub ncaches: u32,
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
    let main = c.function("<main>", &[], locals, Some(statements))?;
    c.funcs[0] = Some(main);
    Ok(Program { funcs: c.funcs.into_iter().map(Option::unwrap).collect(), ncaches: c.ncaches })
}

struct Compiler<'a> {
    pr: &'a ParseResult,
    funcs: Vec<Option<Func<Insn>>>,
    ncaches: u32,
}

/// The function being compiled.
struct Cx {
    b: Builder<Insn>,
    self_v: Value,
    vars: HashMap<Cst, Var>,
    next_var: u32,
    /// Enclosing `while` loops: (target of `next`, target of `break`).
    loops: Vec<(Block, Block)>,
}

impl Cx {
    fn temp(&mut self) -> Var {
        self.next_var += 1;
        Var(self.next_var - 1)
    }
    fn nil(&mut self) -> Value { self.b.ins(|d| Insn::Const(d, V::NIL)) }
    /// After a jump out (`return`, `break`, `next`): what follows is emitted into a block nothing
    /// reaches, which the builder drops.
    fn dead_block(&mut self) {
        let dead = self.b.new_block();
        self.b.seal(dead);
        self.b.switch_to(dead);
    }
}

impl Compiler<'_> {
    fn unsupported<T>(&self, n: &Node, what: &str) -> Result<T> {
        Err(CompileError { line: self.pr.line_of(n.loc.start), msg: format!("not supported yet: {what}") })
    }

    fn name(&self, c: Cst) -> &str { std::str::from_utf8(&self.pr.constants[c as usize]).expect("a name that is not UTF-8") }

    fn function(&mut self, name: &str, params: &[Cst], locals: &[Cst], body: Option<&Node>) -> Result<Func<Insn>> {
        let b = Builder::new(name, 1 + params.len());
        let mut cx = Cx { self_v: b.param(0), b, vars: HashMap::new(), next_var: 0, loops: Vec::new() };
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
        let v = match body {
            Some(n) => self.expr(&mut cx, n)?,
            None => nil,
        };
        cx.b.ret(v);
        let f = cx.b.finish();
        if let Err(errs) = bassan::verify(&f) {
            panic!("compiler bug: invalid BASSAN\n{}\n{f}", errs.join("\n"));
        }
        Ok(f)
    }

    fn opt(&mut self, cx: &mut Cx, n: &Option<Box<Node>>) -> Result<Value> {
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

    fn expr(&mut self, cx: &mut Cx, n: &Node) -> Result<Value> {
        match &n.kind {
            Kind::StatementsNode { body } => {
                let mut v = None;
                for s in body {
                    v = Some(self.expr(cx, s)?);
                }
                Ok(v.unwrap_or_else(|| cx.nil()))
            }
            Kind::ParenthesesNode { body } => self.opt(cx, body),
            Kind::ElseNode { statements } => self.opt(cx, statements),
            Kind::NilNode => Ok(cx.nil()),
            Kind::TrueNode => Ok(cx.b.ins(|d| Insn::Const(d, V::TRUE))),
            Kind::FalseNode => Ok(cx.b.ins(|d| Insn::Const(d, V::FALSE))),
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
                    Some(v) => Ok(cx.b.ins(|d| Insn::Const(d, v))),
                    None => self.unsupported(n, "an Integer literal that is not a Fixnum"),
                }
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
                let v = self.send(cx, lhs, intern(self.name(*binary_operator)), &[rhs], true);
                cx.b.def_var(var, v);
                Ok(v)
            }
            Kind::AndNode { left, right } => self.and_or(cx, left, right, true),
            Kind::OrNode { left, right } => self.and_or(cx, left, right, false),
            Kind::IfNode { predicate, statements, subsequent } => self.if_(cx, predicate, statements, subsequent, true),
            Kind::UnlessNode { predicate, statements, else_clause } => self.if_(cx, predicate, statements, else_clause, false),
            Kind::WhileNode { predicate, statements } => self.while_(cx, n, predicate, statements, true),
            Kind::UntilNode { predicate, statements } => self.while_(cx, n, predicate, statements, false),
            Kind::ReturnNode { arguments } => {
                let v = self.jump_value(cx, n, arguments)?.unwrap_or_else(|| cx.nil());
                cx.b.ret(v);
                cx.dead_block();
                Ok(cx.nil())
            }
            Kind::BreakNode { arguments } | Kind::NextNode { arguments } => {
                let Some(&(next, brk)) = cx.loops.last() else { return self.unsupported(n, "break / next outside of a while loop") };
                if arguments.is_some() {
                    return self.unsupported(n, "break / next with a value");
                }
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
                let fname = self.name(*name).to_string();
                let f = self.function(&fname, &params, locals, body.as_deref())?;
                self.funcs[id.0 as usize] = Some(f);
                cx.b.push(Insn::DefineMethod { mid: intern(&fname), func: id });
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
                Ok(self.send(cx, recv, intern(self.name(*name)), &args, receiver.is_some()))
            }
            k => self.unsupported(n, pa::kind_name(k)),
        }
    }

    /// `recv.mid(args)`; `binop`: an operator with its own instruction may use it.
    fn send(&mut self, cx: &mut Cx, recv: Value, mid: Sym, args: &[Value], binop: bool) -> Value {
        if binop && args.len() == 1 && (mid.0 as usize) < BINOP_NAMES.len() {
            let (a, b) = (recv, args[0]);
            return cx.b.ins(|d| match mid.0 {
                0 => Insn::Plus(d, a, b),
                1 => Insn::Minus(d, a, b),
                2 => Insn::Star(d, a, b),
                3 => Insn::Lt(d, a, b),
                4 => Insn::LtEq(d, a, b),
                5 => Insn::Gt(d, a, b),
                6 => Insn::GtEq(d, a, b),
                _ => Insn::EqEq(d, a, b),
            });
        }
        let args = cx.b.list(args);
        let cache = self.ncaches;
        self.ncaches += 1;
        cx.b.ins(|dst| Insn::Send { dst, recv, mid, args, cache })
    }

    /// The value of `return x` (`None` for a bare `return`).
    fn jump_value(&mut self, cx: &mut Cx, n: &Node, arguments: &Option<Box<Node>>) -> Result<Option<Value>> {
        let Some(a) = arguments else { return Ok(None) };
        match &a.kind {
            Kind::ArgumentsNode { arguments } if arguments.len() == 1 => Ok(Some(self.expr(cx, &arguments[0])?)),
            _ => self.unsupported(n, "return with several values"),
        }
    }

    fn and_or(&mut self, cx: &mut Cx, left: &Node, right: &Node, and: bool) -> Result<Value> {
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
    fn if_(&mut self, cx: &mut Cx, pred: &Node, then: &Option<Box<Node>>, els: &Option<Box<Node>>, positive: bool) -> Result<Value> {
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
    fn while_(&mut self, cx: &mut Cx, n: &Node, pred: &Node, body: &Option<Box<Node>>, positive: bool) -> Result<Value> {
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
}
