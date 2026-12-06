//! `Binding` (docs/eval.md 3.2).  `Kernel#binding` keeps the caller's frame: its environment,
//! self and function; the names come from the compiler's `ScopeInfo` of that function and the
//! ones around it.  A function with a call of `binding` (or `eval`, docs/eval.md 2.3) keeps all
//! its locals in its environment.  Another way to the builtin (`send(:binding)`,
//! `Kernel.binding`) may find some in registers: their names are listed, but reading or writing
//! them raises NotImplementedError (docs/eval.md 2.4).

use crate::compile::Slot;
use crate::heap::{BindingData, Body, Object};
use crate::insn::{Sym, intern};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Visibility, Vm, err, err_named};

/// Only `Kernel#binding` and `Kernel.binding` at boot (the class costs startup instructions):
/// the first call makes the rest.
pub fn define(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "binding", 0, kernel_binding);
    let meta = vm.classes[ClassId::KERNEL.0 as usize].meta.expect("Kernel's singleton class");
    vm.def(meta, "binding", 0, kernel_binding);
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
            Some(Place::Extra(i)) => Ok(vm.array(extra(vm, b)).unwrap()[i + 1]),
            Some(Place::Reg) => in_register(name),
            None => err_named(ClassId::NAME_ERROR, format!("local variable '{}' is not defined for {}", name.name(), inspect(vm, b)), name, b),
        }
    });
    vm.def(b, "local_variable_defined?", 1, |vm, a| {
        let (b, name) = (vm.recv(&a), local_name(vm, &a)?);
        Ok(Value::bool(lookup(vm, b, name).is_some()))
    });
    vm.def(b, "local_variable_set", 2, |vm, a| {
        let (b, name, v) = (vm.recv(&a), local_name(vm, &a)?, vm.arg(&a, 1));
        match lookup(vm, b, name) {
            Some(Place::Env(e, i)) => match &mut vm.heap.get_mut(e).body {
                Body::Env { vars, .. } => vars[i] = v,
                _ => unreachable!("not an environment"),
            },
            Some(Place::Extra(i)) => {
                let x = extra(vm, b);
                vm.array_mut(x)[i + 1] = v;
            }
            Some(Place::Reg) => return in_register(name),
            None => {
                let mut x = extra(vm, b);
                if x == Value::NIL {
                    x = vm.new_array(Vec::new());
                    // `b` and `v` are in the arguments, which are roots; read again after the allocation.
                    let b = vm.recv(&a);
                    vm.set_ivar(b, intern("#extra"), x).expect("a Binding is not frozen");
                }
                let v = vm.arg(&a, 1);
                // The newest first, as `local_variables`.
                let list = vm.array_mut(x);
                list.insert(0, v);
                list.insert(0, Value::symbol(name));
            }
        }
        Ok(vm.arg(&a, 1))
    });
    vm.def(b, "local_variables", 0, |vm, a| {
        let b = vm.recv(&a);
        let mut names: Vec<Sym> = Vec::new();
        let x = extra(vm, b);
        if x != Value::NIL {
            for pair in vm.array(x).unwrap().chunks(2) {
                if let Kind::Symbol(s) = pair[0].kind() {
                    names.push(s);
                }
            }
        }
        let mut func = Some(data(vm, b).func);
        while let Some(info) = func.and_then(|f| vm.scope_info(f)) {
            for &(n, _) in &info.locals {
                if listed(&n.name()) && !names.contains(&n) {
                    names.push(n);
                }
            }
            func = info.parent;
        }
        let v = names.into_iter().map(Value::symbol).collect();
        Ok(vm.new_array(v))
    });
    vm.def(b, "receiver", 0, |vm, a| Ok(data(vm, vm.recv(&a)).self_v));
    vm.def(b, "source_location", 0, |vm, a| {
        let d = data(vm, vm.recv(&a));
        let path = vm.files[d.file as usize].clone();
        let s = vm.new_string(path.into_bytes());
        let r = vm.push_root(s);
        let arr = vm.new_array(vec![Value::NIL, Value::fixnum(d.line as i64).unwrap()]);
        let s = vm.root(r);
        vm.array_mut(arr)[0] = s;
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

fn inspect(vm: &Vm, b: Value) -> String { format!("#<Binding:0x{:016x}>", 0x1000 + 8 * vm.heap.get(b).id) }

/// `binding` (any receiver: Kernel's singleton too): the Ruby frame below this builtin.
fn kernel_binding(vm: &mut Vm, _a: Args) -> Result {
    if vm.binding_class == ClassId::OBJECT {
        define_class(vm);
    }
    // The frame's registers are roots: read them after the allocation.
    let obj = vm.alloc(Object::new(vm.binding_class, Body::Plain));
    let d = vm.caller_binding().expect("binding is called from Ruby code");
    vm.heap.get_mut(obj).body = Body::Binding(d);
    Ok(obj)
}

fn data(vm: &Vm, b: Value) -> BindingData {
    match &vm.heap.get(b).body {
        Body::Binding(d) => *d,
        _ => unreachable!("not a Binding"),
    }
}

/// The variable `name` of a Binding: the slot `index` of the environment `env`, a register of
/// the frame (gone: docs/eval.md 2.4), or the pair `index`, `index + 1` of its extra variables
/// (`local_variable_set` of a new name).
enum Place {
    Env(Value, usize),
    Reg,
    Extra(usize),
}

fn extra(vm: &Vm, b: Value) -> Value { vm.get_ivar(b, intern("#extra")) }

fn lookup(vm: &Vm, b: Value, name: Sym) -> Option<Place> {
    let x = extra(vm, b);
    if x != Value::NIL
        && let Some(i) = vm.array(x).unwrap().chunks(2).position(|p| p[0] == Value::symbol(name))
    {
        return Some(Place::Extra(i * 2));
    }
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
        if info.env_reg.is_some() {
            e = match &vm.heap.get(e).body {
                Body::Env { parent, .. } => *parent,
                _ => unreachable!("not an environment"),
            };
        }
        func = info.parent;
    }
    None
}

fn in_register<T>(name: Sym) -> Result<T> {
    err(ClassId::NOT_IMPLEMENTED_ERROR, format!("Binding cannot see local variable '{}': it is kept in a register (call binding directly, not through send or an alias)", name.name()))
}

/// What `local_variables` lists: not a numbered parameter.
fn listed(n: &str) -> bool { !matches!(n.as_bytes(), [b'_', b'1'..=b'9']) }

/// The name of argument 0, checked as a local variable's.
fn local_name(vm: &Vm, a: &Args) -> Result<Sym> {
    let name = vm.name_arg(a, 0)?;
    let s = name.name().to_string();
    let ok = s.chars().next().is_some_and(|c| c == '_' || c.is_lowercase() || !c.is_ascii()) && s.chars().all(|c| c == '_' || c.is_alphanumeric() || !c.is_ascii());
    if !ok {
        return err_named(ClassId::NAME_ERROR, format!("wrong local variable name '{s}' for {}", inspect(vm, vm.recv(a))), name, vm.recv(a));
    }
    Ok(name)
}
