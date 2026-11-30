//! `Binding` of a bare `binding` call.  The compiler captures every local of the scopes around
//! such a call in their environments and, just before the call, sets the globals below to the
//! innermost environment and the names of each one (`Compiler::binding_setup`); `Kernel#binding`
//! takes them.  Other ways to a Binding (`Proc#binding`, `Kernel.binding`, `send(:binding)`) are
//! not supported, and `eval` is not there.

use crate::heap::{Body, Object};
use crate::insn::intern;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Visibility, Vm, err, err_named};

/// Globals the compiled call sets (the `#` keeps them out of `global_variables`).
pub const ENV_GLOBAL: &str = "$#binding_env";
pub const NAMES_GLOBAL: &str = "$#binding_names";

/// Only `Kernel#binding` at boot (the class costs startup instructions): the first call makes the rest.
pub fn define(vm: &mut Vm) { vm.def_private(ClassId::KERNEL, "binding", 0, kernel_binding); }

fn define_class(vm: &mut Vm) {
    let b = vm.new_class(ClassId::OBJECT, intern("Binding"), Some(ClassId::OBJECT), false);
    vm.binding_class = b;
    let meta = vm.classes[b.0 as usize].meta.expect("Binding's singleton class");
    vm.set_method(meta, intern("new"), Method::Undef, Visibility::Public);
    vm.def(b, "local_variable_get", 1, |vm, a| {
        let (b, name) = (vm.recv(&a), local_name(vm, &a)?);
        match lookup(vm, b, &name) {
            Some(Place::Env(e, i)) => Ok(vm.env_vars(e)[i]),
            Some(Place::Extra(i)) => Ok(vm.array(extra(vm, b)).unwrap()[i + 1]),
            None => err_named(ClassId::NAME_ERROR, format!("local variable '{name}' is not defined for {}", inspect(vm, b)), intern(&name), b),
        }
    });
    vm.def(b, "local_variable_defined?", 1, |vm, a| {
        let (b, name) = (vm.recv(&a), local_name(vm, &a)?);
        Ok(Value::bool(lookup(vm, b, &name).is_some()))
    });
    vm.def(b, "local_variable_set", 2, |vm, a| {
        let (b, name, v) = (vm.recv(&a), local_name(vm, &a)?, vm.arg(&a, 1));
        match lookup(vm, b, &name) {
            Some(Place::Env(e, i)) => match &mut vm.heap.get_mut(e).body {
                Body::Env { vars, .. } => vars[i] = v,
                _ => unreachable!("not an environment"),
            },
            Some(Place::Extra(i)) => {
                let x = extra(vm, b);
                vm.array_mut(x)[i + 1] = v;
            }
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
                list.insert(0, Value::symbol(intern(&name)));
            }
        }
        Ok(vm.arg(&a, 1))
    });
    vm.def(b, "local_variables", 0, |vm, a| {
        let b = vm.recv(&a);
        let mut names: Vec<String> = Vec::new();
        let x = extra(vm, b);
        if x != Value::NIL {
            for pair in vm.array(x).unwrap().chunks(2) {
                if let Kind::Symbol(s) = pair[0].kind() {
                    names.push(s.name().to_string());
                }
            }
        }
        for level in levels(vm, b) {
            for n in level {
                if listed(&n) && !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        let v = names.iter().map(|n| Value::symbol(intern(n))).collect();
        Ok(vm.new_array(v))
    });
    vm.def(b, "receiver", 0, |vm, a| Ok(vm.get_ivar(vm.recv(&a), intern("#self"))));
    vm.def(b, "source_location", 0, |vm, a| {
        let b = vm.recv(&a);
        let (file, line) = (vm.get_ivar(b, intern("#file")), vm.get_ivar(b, intern("#line")));
        let path = vm.files[file.as_fixnum() as usize].clone();
        let s = vm.new_string(path.into_bytes());
        let r = vm.push_root(s);
        let arr = vm.new_array(vec![Value::NIL, line]);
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

/// `binding` without a receiver, compiled with the setup before it.
fn kernel_binding(vm: &mut Vm, _a: Args) -> Result {
    let (env_g, names_g) = (intern(ENV_GLOBAL), intern(NAMES_GLOBAL));
    let (env, names) = (vm.global(env_g), vm.global(names_g));
    // Used up: another way to the builtin (`send(:binding)`) finds nothing.
    vm.set_global(names_g, Value::NIL);
    vm.set_global(env_g, Value::NIL);
    if vm.string_bytes(names).is_none() {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, "binding is supported only as a call without a receiver");
    }
    if vm.binding_class == ClassId::OBJECT {
        define_class(vm);
    }
    let (self_v, file, line) = vm.caller_place().expect("binding is called from Ruby code");
    // Roots for the allocation; read again after it.
    let r = vm.push_root(env);
    vm.push_root(names);
    vm.push_root(self_v);
    let obj = vm.alloc(Object::new(vm.binding_class, Body::Plain));
    let (env, names, self_v) = (vm.root(r), vm.root(r + 1), vm.root(r + 2));
    for (name, v) in [("#env", env), ("#names", names), ("#self", self_v), ("#file", Value::fixnum(file as i64).unwrap()), ("#line", Value::fixnum(line as i64).unwrap())] {
        vm.set_ivar(obj, intern(name), v).expect("a new object is not frozen");
    }
    vm.pop_root();
    vm.pop_root();
    vm.pop_root();
    Ok(obj)
}

/// The variable `name` of a Binding: the slot `index` of the environment `env`, or the pair
/// `index`, `index + 1` of its extra variables (`local_variable_set` of a new name).
enum Place {
    Env(Value, usize),
    Extra(usize),
}

fn extra(vm: &Vm, b: Value) -> Value { vm.get_ivar(b, intern("#extra")) }

/// The names of each environment of the chain, innermost first, by index ("" for a hidden one).
fn levels(vm: &Vm, b: Value) -> Vec<Vec<String>> {
    let names = vm.get_ivar(b, intern("#names"));
    let s = String::from_utf8_lossy(vm.string_bytes(names).unwrap_or(b"")).into_owned();
    if s.is_empty() { Vec::new() } else { s.split('\n').map(|l| l.split(',').map(str::to_string).collect()).collect() }
}

fn lookup(vm: &Vm, b: Value, name: &str) -> Option<Place> {
    let x = extra(vm, b);
    if x != Value::NIL
        && let Some(i) = vm.array(x).unwrap().chunks(2).position(|p| matches!(p[0].kind(), Kind::Symbol(s) if s.name().as_str() == name))
    {
        return Some(Place::Extra(i * 2));
    }
    let mut e = vm.get_ivar(b, intern("#env"));
    for level in levels(vm, b) {
        if !e.is_object() {
            break;
        }
        if let Some(i) = level.iter().position(|n| n == name) {
            return Some(Place::Env(e, i));
        }
        e = match &vm.heap.get(e).body {
            Body::Env { parent, .. } => *parent,
            _ => unreachable!("not an environment"),
        };
    }
    None
}

/// What `local_variables` lists: not a hidden one, not a numbered parameter.
fn listed(n: &str) -> bool { !n.is_empty() && !matches!(n.as_bytes(), [b'_', b'1'..=b'9']) }

/// The name of argument 0, checked as a local variable's.
fn local_name(vm: &Vm, a: &Args) -> Result<String> {
    let name = vm.name_arg(a, 0)?;
    let s = name.name().to_string();
    let ok = s.chars().next().is_some_and(|c| c == '_' || c.is_lowercase() || !c.is_ascii()) && s.chars().all(|c| c == '_' || c.is_alphanumeric() || !c.is_ascii());
    if !ok {
        return err_named(ClassId::NAME_ERROR, format!("wrong local variable name '{s}' for {}", inspect(vm, vm.recv(a))), name, vm.recv(a));
    }
    Ok(s)
}
