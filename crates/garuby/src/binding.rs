//! `Binding` (docs/eval.md 3.2).  `Kernel#binding` keeps the caller's frame: its environment,
//! self and function; the names come from the compiler's `ScopeInfo` of that function and the
//! ones around it.  A function with a call of `binding` (or `eval`, docs/eval.md 2.3) keeps all
//! its locals in its environment.  Another way to the builtin (`send(:binding)`,
//! `Kernel.binding`) may find some in registers: their names are listed, but reading or writing
//! them raises NotImplementedError (docs/eval.md 2.4).  `Kernel#eval` and `Binding#eval` compile
//! the code with those names around it and run it as a block of that frame (docs/eval.md 3.3, 3.4).

use crate::enc::{Enc, Str, Tag};
use crate::strings::{Own, own_arg};
use crate::builtins::{int_at, operand_name, str_bytes_at};
use crate::compile::{EvalOuter, Slot, compile_eval};
use crate::heap::{BindingData, Kind as HeapKind};
use crate::insn::{FuncId, Sym, intern};
use crate::prism::{self, ParseOpts};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Visibility, Vm, err, err_named};

/// Only `Kernel#binding` and `Kernel.binding` at boot (the class costs startup instructions):
/// the first call makes the rest.
pub fn define(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "binding", 0, kernel_binding);
    vm.def_private(ClassId::KERNEL, "eval", -1, kernel_eval);
    let meta = vm.classes[ClassId::KERNEL.0 as usize].meta.expect("Kernel's singleton class");
    vm.def(meta, "binding", 0, kernel_binding);
    vm.def(meta, "eval", -1, kernel_eval);
    vm.def(ClassId::PROC, "binding", 0, proc_binding);
    vm.def_private(ClassId::KERNEL, "local_variables", 0, kernel_local_variables);
}

/// Where the Binding of an `eval` is.
#[derive(Clone, Copy, PartialEq)]
enum Where {
    /// None: the caller's frame.
    Caller,
    Recv,
    Arg(usize),
}

/// `Kernel#eval(src [, binding [, file [, line]]])` (docs/eval.md 3.3, 3.4).
fn kernel_eval(vm: &mut Vm, a: Args) -> Result {
    if !(1..=4).contains(&a.argc) {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..4)", a.argc));
    }
    let src = own_arg(vm, &a, 0)?;
    let b = if a.argc > 1 { vm.arg(&a, 1) } else { Value::NIL };
    if b != Value::NIL && !is_binding(vm, b) {
        return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected binding)", operand_name(vm, b)));
    }
    eval(vm, &a, src, if b == Value::NIL { Where::Caller } else { Where::Arg(1) }, 2, None)
}

/// String `module_eval` / `class_eval` (`instance` false) and `instance_eval(src [, file [, line]])`
/// (docs/eval.md 4.2): the caller's locals, the receiver as self, and a lexical scope of the
/// module (`instance_eval`: of the receiver's singleton class) pushed on the caller's.
pub(crate) fn string_eval_under(vm: &mut Vm, a: &Args, instance: bool) -> Result {
    let src = own_arg(vm, a, 0)?;
    let lexical = vm.caller_binding().expect("eval is called from Ruby code").cref;
    let s = vm.recv(a);
    let nest = vm.class_of(s);
    let (c, no_def) = match s.kind() {
        Kind::Class(c) if !instance => (c, false),
        _ => match vm.singleton_class(s) {
            Ok(c) => (c, false),
            Err(_) => (nest, true),
        },
    };
    let nest = if instance { nest } else { c };
    let cref = vm.string_eval_scope(c, lexical, instance, nest, no_def);
    let v = eval(vm, a, src, Where::Caller, 1, Some(cref));
    vm.end_string_eval(cref);
    v
}

/// `Binding#eval(src [, file [, line]])`.
fn binding_eval(vm: &mut Vm, a: Args) -> Result {
    if !(1..=3).contains(&a.argc) {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..3)", a.argc));
    }
    let src = own_arg(vm, &a, 0)?;
    eval(vm, &a, src, Where::Recv, 1, None)
}

fn is_binding(vm: &Vm, v: Value) -> bool { vm.heap.is_a(v, HeapKind::Binding) }

/// The Binding at `w`; with `under` (a String `module_eval` / `instance_eval`), the receiver is
/// self and `under` the scope.
fn binding_at(vm: &Vm, a: &Args, w: Where, under: Option<u32>) -> Option<BindingData> {
    let mut d = match w {
        Where::Caller => vm.caller_binding(),
        Where::Recv => Some(data(vm, vm.recv(a))),
        Where::Arg(i) => Some(data(vm, vm.arg(a, i))),
    }?;
    if let Some(cref) = under {
        d.self_v = vm.recv(a);
        d.cref = cref;
    }
    Some(d)
}

/// Compiles `src` in the scope of the Binding at `w` and runs it there; the file name and line
/// are the arguments `file_at`, `file_at + 1` if given.  New locals stay on an explicit Binding.
fn eval(vm: &mut Vm, a: &Args, src: Own, w: Where, file_at: usize, under: Option<u32>) -> Result {
    let file = if a.argc > file_at && vm.arg(a, file_at) != Value::NIL { Some(String::from_utf8_lossy(&str_bytes_at(vm, a, file_at)?).into_owned()) } else { None };
    let line = if a.argc > file_at + 1 { int_at(vm, a, file_at + 1)? } else { 1 };
    // From here to the allocation of the new environment nothing allocates: `d` holds.
    let mut d = binding_at(vm, a, w, under).expect("eval is called from Ruby code");
    // The default name is of the place of the eval, not of the Binding (CRuby's eval_default_path).
    let at = if w == Where::Caller { Some(d) } else { vm.caller_binding() };
    let path = file.unwrap_or_else(|| at.map_or_else(|| "(eval)".to_string(), |at| format!("(eval at {}:{})", vm.files[at.file as usize], at.line)));
    let (unit, size) = compile_in(vm, &d, src.str(), &path, line, Vec::new())?;
    if !unit.warnings.is_empty() {
        // (`Warning.warn` may be the program's: `d` is read again)
        vm.unit_warnings(unit, a.top())?;
        d = binding_at(vm, a, w, under).expect("eval is called from Ruby code");
    }
    if w != Where::Caller && !unit.refined.is_empty() {
        let b = if let Where::Arg(i) = w { vm.arg(a, i) } else { vm.recv(a) };
        vm.eval_unit_scope(d.cref, unit.main, Some(b));
        // (`d` is read again: nothing was allocated)
        let d = binding_at(vm, a, w, under).expect("eval is called from Ruby code");
        if size == 0 {
            return vm.run_eval(a, unit.main, &d, d.env, false);
        }
    }
    if size == 0 {
        return vm.run_eval(a, unit.main, &d, d.env, w == Where::Caller);
    }
    // The parent is an operand of the allocation; the frame and the arguments are roots.
    let env = vm.new_env(d.env, size as usize);
    let d = binding_at(vm, a, w, under).expect("eval is called from Ruby code");
    // An explicit Binding keeps the new locals (docs/eval.md 4.1): from before the code runs (an
    // eval in it with the same Binding sees them, and may add its own), and when it raises.
    let b = match w {
        Where::Caller => None,
        Where::Recv => Some(vm.recv(a)),
        Where::Arg(i) => Some(vm.arg(a, i)),
    };
    if let Some(d) = b.and_then(|b| vm.heap.binding_mut(b)) {
        d.env = env;
        d.func = unit.main;
    }
    vm.run_eval(a, unit.main, &d, env, w == Where::Caller)
}

/// The key of `Vm::eval_cache`: the source, its encoding, file name and line, the function of the Binding (the
/// names around: `ScopeInfo` does not change) and the names the top level has already.
pub(crate) type EvalKey = (Vec<u8>, Enc, String, i64, u32, Vec<Vec<u8>>, bool);

/// Compiles `src` in the scope of `d` (`own`: names its top level has already, as
/// `local_variable_set`'s), once for each key (docs/eval.md 3.5); also returns the size of the
/// top level's environment.
fn compile_in(vm: &mut Vm, d: &BindingData, source: Str, path: &str, line: i64, own: Vec<Vec<u8>>) -> Result<(&'static crate::compile::Unit, u32)> {
    let refined = vm.scope_refined(d.cref);
    let (src, enc) = (source.b, source.enc());
    let key = (src.to_vec(), enc, path.to_string(), line, d.func.0, own.clone(), refined);
    if let Some(&hit) = vm.eval_cache.get(&key) {
        return Ok(hit);
    }
    let mut layers = Vec::new();
    let mut zsuper = None;
    let mut f = Some(d.func);
    while let Some(info) = f.and_then(|f| vm.scope_info(f)) {
        if !info.for_body {
            layers.push((info.locals.clone(), info.env_reg.is_some() || info.own_env));
        }
        zsuper = info.zsuper.clone();
        f = info.parent;
    }
    layers.reverse();
    // prism's innermost scope is the code's own (its new locals).
    // The anonymous `*` / `**` / `&` of a method are prism's forwarding flags (`prism_opts.rs`).
    let fwd = |n: &str| match n {
        "*" => b"__fwd_rest".to_vec(),
        "**" => b"__fwd_kw".to_vec(),
        "&" => b"__fwd_blk".to_vec(),
        "..." => b"__fwd_all".to_vec(),
        n => n.as_bytes().to_vec(),
    };
    let scopes = layers.iter().map(|(l, _)| l.iter().map(|(n, _)| fwd(&n.name())).collect()).chain([own]).collect();
    let opts = ParseOpts { filepath: path.as_bytes(), line: line as i32, scopes, main_script: false, frozen_string_literal: 0, encoding: if enc == Enc::UTF8 { b"" } else { enc.name().as_bytes() } };
    let Some(pr) = prism::parse_within(src, &opts, vm.native_floor(), !vm.compile.eager) else { return err(ClassId::SYSTEM_STACK_ERROR, "stack level too deep") };
    if !pr.errors.is_empty() {
        let (_, msg, _) = prism::format_errors_within(src, &opts, 1, vm.native_floor());
        return err(ClassId::SYNTAX_ERROR, String::from_utf8_lossy(&msg).into_owned());
    }
    let code = &vm.codes[d.func.0 as usize];
    let outer = EvalOuter { layers, parent: d.func, name: code.name.clone(), block_level: code.block_level as u32, label: vm.func_label(d.func, d.method), zsuper, refined };
    let file_index = vm.files.len() as u32;
    vm.compile.native_floor = vm.native_floor();
    let (unit, size) = match compile_eval(&mut vm.compile, pr, file_index, path, &outer) {
        Ok(u) => u,
        Err(e) if e.too_deep => return err(ClassId::SYSTEM_STACK_ERROR, e.msg),
        // (of CRuby's compiler, not of its parser)
        Err(e) if e.syntax && e.msg == "Invalid yield" => return err(ClassId::SYNTAX_ERROR, format!("{path}:{}: {}", e.line, e.msg)),
        Err(e) if e.syntax => return err(ClassId::SYNTAX_ERROR, format!("{path}:{}: syntax error found\n{}", e.line, e.msg)),
        // A local in a register (docs/eval.md 2.4): the message is all.
        Err(e) if e.line == 0 => return err(ClassId::NOT_IMPLEMENTED_ERROR, e.msg),
        Err(e) => return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("{path}:{}: {}", e.line, e.msg)),
    };
    // The code lives as long as the process, as a required file's (docs/require.md 1.6).
    let unit: &'static _ = Box::leak(Box::new(unit));
    vm.add_unit(unit);
    if !unit.once {
        vm.eval_cache.insert(key, (unit, size));
    }
    Ok((unit, size))
}

/// The first use of the class: a `binding`, or its name.
pub(crate) fn make_class(vm: &mut Vm) {
    define_class(vm);
    vm.consts_changed(Some(intern("Binding")), false);
}

fn define_class(vm: &mut Vm) {
    let b = vm.new_class(ClassId::OBJECT, intern("Binding"), Some(ClassId::OBJECT), false);
    vm.binding_class = b;
    let meta = vm.classes[b.0 as usize].meta.expect("Binding's singleton class");
    vm.set_method(meta, intern("new"), Method::Undef, Visibility::Public);
    vm.def(b, "local_variable_get", 1, |vm, a| {
        let (b, name) = (vm.recv(&a), local_name(vm, &a)?);
        match lookup(vm, b, name) {
            Some(Place::Env(e, i)) => Ok(vm.env_vars(e)[i]),
            Some(Place::Reg) => in_register(name),
            None => err_named(ClassId::NAME_ERROR, format!("local variable '{}' is not defined for {}", name.name(), inspect(vm, b)), name, b),
        }
    });
    vm.def(b, "local_variable_defined?", 1, |vm, a| {
        let (b, name) = (vm.recv(&a), local_name(vm, &a)?);
        Ok(Value::bool(lookup(vm, b, name).is_some()))
    });
    vm.def(b, "local_variable_set", 2, |vm, a| {
        let name = local_name(vm, &a)?;
        let place = match lookup(vm, vm.recv(&a), name) {
            Some(p) => p,
            None => {
                new_layer(vm, &a, name)?;
                lookup(vm, vm.recv(&a), name).expect("the new layer has it")
            }
        };
        let v = vm.arg(&a, 1);
        match place {
            Place::Env(e, i) => vm.heap.env_vars_mut(e)[i] = v,
            Place::Reg => return in_register(name),
        }
        Ok(v)
    });
    vm.def(b, "local_variables", 0, |vm, a| {
        let f = data(vm, vm.recv(&a)).func;
        Ok(local_variables(vm, f))
    });
    vm.def(b, "eval", -1, binding_eval);
    vm.def(b, "receiver", 0,|vm, a| Ok(data(vm, vm.recv(&a)).self_v));
    vm.def(b, "source_location", 0, |vm, a| {
        let d = data(vm, vm.recv(&a));
        let path = vm.files[d.file as usize].clone();
        let s = vm.new_string(path.into_bytes());
        let r = vm.push_root(s);
        let arr = vm.new_array(vec![Value::NIL, Value::fixnum(d.line as i64).unwrap()]);
        let s = vm.root(r);
        vm.heap.array_mut(arr).unwrap()[0] = s;
        vm.pop_root();
        Ok(arr)
    });
    vm.def(b, "inspect", 0, |vm, a| {
        let s = inspect(vm, vm.recv(&a));
        Ok(vm.new_string(s.into_bytes()))
    });
    vm.def(b, "to_s", 0, |vm, a| {
        let s = inspect(vm, vm.recv(&a));
        Ok(vm.new_string(s.into_bytes()))
    });
}

fn inspect(vm: &Vm, b: Value) -> String { format!("#<Binding:0x{:016x}>", 0x1000 + 8 * vm.heap.identity(b) as u64) }

/// A new Binding of `d` (it reads the heap values from roots, after `define_class`'s allocations).
fn new_binding(vm: &mut Vm, d: impl Fn(&Vm) -> BindingData) -> Value {
    if vm.binding_class == ClassId::OBJECT {
        make_class(vm);
    }
    let data = d(vm);
    vm.new_binding(vm.binding_class, data)
}

/// `binding` (any receiver: Kernel's singleton too): the Ruby frame below this builtin, and its
/// block as a Proc (`yield` in `Binding#eval`).
fn kernel_binding(vm: &mut Vm, _a: Args) -> Result {
    let blk = vm.block_to_proc(vm.caller_block());
    let r = vm.push_root(blk);
    // The frame's registers are roots: read them after the allocation.
    let obj = new_binding(vm, |vm| BindingData { blk: vm.root(r), ..vm.caller_binding().expect("binding is called from Ruby code") });
    vm.pop_root();
    Ok(obj)
}

/// `Proc#binding`: the scope the block was made in.  The locals the block does not use are in
/// that frame's registers (NotImplementedError, docs/eval.md 7 question 2 (b)).
fn proc_binding(vm: &mut Vm, a: Args) -> Result {
    let p = vm.proc_data(vm.recv(&a)).expect("a Proc");
    if p.sym.is_some() || p.func.0 == u32::MAX {
        return err(ClassId::ARGUMENT_ERROR, "Can't create Binding from C level Proc");
    }
    Ok(new_binding(vm, |vm| {
        let p = vm.proc_data(vm.recv(&a)).expect("a Proc");
        let code = &vm.codes[p.func.0 as usize];
        let func = vm.scope_info(p.func).and_then(|s| s.parent).unwrap_or(p.func);
        BindingData { env: p.env, self_v: p.self_v, blk: p.outer, func, cref: vm.proc_binding_scope(&p), method: p.method, home: p.home, file: code.file, line: code.lines.first().copied().unwrap_or(0) }
    }))
}

/// `TOPLEVEL_BINDING`, made at its first reference (`Vm::lazy_const`).
pub(crate) fn toplevel(vm: &mut Vm) -> Value { new_binding(vm, |vm| vm.toplevel_binding()) }

/// `local_variable_set` of a name the receiver does not have: a layer of its own, as
/// `Binding#eval` of a new local makes (CRuby's rb_binding_add_dynavars).
fn new_layer(vm: &mut Vm, a: &Args, name: Sym) -> Result<()> {
    let d = data(vm, vm.recv(a));
    let path = format!("(eval at {}:{})", vm.files[d.file as usize], d.line);
    let (unit, size) = compile_in(vm, &d, Str { b: b"", tag: Tag::UTF8 }, &path, 1, vec![name.name().as_bytes().to_vec()])?;
    debug_assert_eq!(size, 1);
    // The parent is an operand of the allocation; the receiver is a root.
    let env = vm.new_env(data(vm, vm.recv(a)).env, size as usize);
    let b = vm.recv(a);
    if let Some(d) = vm.heap.binding_mut(b) {
        d.env = env;
        d.func = unit.main;
    }
    Ok(())
}

fn data(vm: &Vm, b: Value) -> BindingData {
    *vm.heap.binding(b).expect("not a Binding")
}

/// The variable `name` of a Binding: the slot `index` of the environment `env`, or a register of
/// the frame (gone: docs/eval.md 2.4).
enum Place {
    Env(Value, usize),
    Reg,
}

fn lookup(vm: &Vm, b: Value, name: Sym) -> Option<Place> {
    let d = data(vm, b);
    let (mut e, mut func) = (d.env, Some(d.func));
    // Each function out to the method: only one with its own environment is a step of the chain.
    while let Some(info) = func.and_then(|f| vm.scope_info(f)) {
        if let Some(&(_, slot)) = info.locals.iter().find(|l| l.0 == name) {
            return Some(match slot {
                Slot::Env(i) => Place::Env(e, i as usize),
                Slot::Reg => Place::Reg,
            });
        }
        if info.env_reg.is_some() || info.own_env {
            e = vm.heap.env_parent(e);
        }
        func = info.parent;
    }
    None
}

fn in_register<T>(name: Sym) -> Result<T> {
    err(ClassId::NOT_IMPLEMENTED_ERROR, format!("Binding cannot see local variable '{}': it is kept in a register (only a function that calls binding or eval directly keeps all its locals where a Binding sees them: not send(:binding), Proc#binding of a block that does not use it, or TOPLEVEL_BINDING of a script that does not name it)", name.name()))
}

/// The names of the locals of `func` and the functions around it, innermost first (names only:
/// those in registers too).
fn local_variables(vm: &mut Vm, func: FuncId) -> Value {
    let mut names: Vec<Sym> = Vec::new();
    let mut func = Some(func);
    while let Some(info) = func.and_then(|f| vm.scope_info(f)) {
        for &(n, _) in &info.locals {
            if listed(&n.name()) && !names.contains(&n) {
                names.push(n);
            }
        }
        func = info.parent;
    }
    let v = names.into_iter().map(Value::symbol).collect();
    vm.new_array(v)
}

/// `Kernel#local_variables`: of the Ruby frame below this builtin.
fn kernel_local_variables(vm: &mut Vm, _a: Args) -> Result {
    let f = vm.caller_binding().expect("local_variables is called from Ruby code").func;
    Ok(local_variables(vm, f))
}

/// What `local_variables` lists: not a numbered parameter, nor the anonymous `*` / `**` / `&` / `...`.
fn listed(n: &str) -> bool { !matches!(n.as_bytes(), [b'_', b'1'..=b'9'] | [b'*', ..] | [b'&'] | [b'.', ..]) }

/// The name of argument 0, checked as a local variable's.
fn local_name(vm: &mut Vm, a: &Args) -> Result<Sym> {
    let name = vm.name_arg(a, 0)?;
    let s = name.name().to_string();
    let ok = s.chars().next().is_some_and(|c| c == '_' || c.is_lowercase() || !c.is_ascii()) && s.chars().all(|c| c == '_' || c.is_alphanumeric() || !c.is_ascii());
    if !ok {
        return err_named(ClassId::NAME_ERROR, format!("wrong local variable name '{s}' for {}", inspect(vm, vm.recv(a))), name, vm.recv(a));
    }
    if matches!(s.as_bytes(), [b'_', b'1'..=b'9']) {
        return err_named(ClassId::NAME_ERROR, format!("numbered parameter '{s}' is not a local variable"), name, vm.recv(a));
    }
    Ok(name)
}
