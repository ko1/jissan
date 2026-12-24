//! Module#class_variable_get / class_variable_set / class_variable_defined? / class_variables /
//! remove_class_variable.  A singleton class looks in its own table first, then from the class it
//! is attached to (CRuby's cvar_front_klass).

use crate::insn::{Sym, intern};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Result, Vm, err, err_named};

pub fn define(vm: &mut Vm) {
    let m = ClassId::MODULE;
    vm.def(m, "class_variable_get", 1, |vm, a| {
        let (c, name) = recv_name(vm, &a)?;
        if let Some(v) = own(vm, c, name) {
            return Ok(v);
        }
        if vm.cvar_owner(front(vm, c), name).is_none() {
            return err_named(ClassId::NAME_ERROR, format!("uninitialized class variable {} in {}", name.name(), vm.class_name(c)), name, Value::class(c));
        }
        vm.get_cvar_in(front(vm, c), name)
    });
    vm.def(m, "class_variable_set", 2, |vm, a| {
        let (c, name) = recv_name(vm, &a)?;
        vm.recv_mut(&a)?;
        let v = vm.arg(&a, 1);
        if let Some(slot) = vm.classes[c.0 as usize].cvars.iter_mut().find(|(n, _)| *n == name) {
            slot.1 = v;
        } else if vm.cvar_owner(front(vm, c), name).is_some() {
            vm.set_cvar_in(front(vm, c), name, v)?;
        } else {
            vm.classes[c.0 as usize].cvars.push((name, v));
        }
        Ok(v)
    });
    vm.def(m, "class_variable_defined?", 1, |vm, a| {
        let (c, name) = recv_name(vm, &a)?;
        Ok(Value::bool(own(vm, c, name).is_some() || vm.cvar_owner(front(vm, c), name).is_some()))
    });
    vm.def(m, "class_variables", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let mut chain = vec![c];
        if a.argc == 0 || vm.arg(&a, 0).truthy() {
            chain.extend(vm.ancestors(front(vm, c)));
        }
        let mut names: Vec<Sym> = Vec::new();
        for k in chain {
            for &(n, _) in &vm.classes[k.0 as usize].cvars {
                if !names.contains(&n) {
                    names.push(n);
                }
            }
        }
        let v = names.into_iter().map(Value::symbol).collect();
        Ok(vm.new_array(v))
    });
    vm.def(m, "remove_class_variable", 1, |vm, a| {
        let (c, name) = recv_name(vm, &a)?;
        let cvars = &mut vm.classes[c.0 as usize].cvars;
        if let Some(i) = cvars.iter().position(|(n, _)| *n == name) {
            return Ok(cvars.remove(i).1);
        }
        let text = if vm.cvar_owner(front(vm, c), name).is_some() {
            format!("cannot remove {} for {}", name.name(), vm.class_name(c))
        } else {
            format!("class variable {} not defined for {}", name.name(), vm.class_name(c))
        };
        err_named(ClassId::NAME_ERROR, text, name, Value::class(c))
    });
}

/// Where a lookup from `c` continues after `c`'s own table.
fn front(vm: &Vm, c: ClassId) -> ClassId {
    let k = &vm.classes[c.0 as usize];
    match k.attached {
        Some(a) if k.is_singleton => a,
        _ => c,
    }
}

fn own(vm: &Vm, c: ClassId, name: Sym) -> Option<Value> {
    vm.classes[c.0 as usize].cvars.iter().find(|(n, _)| *n == name).map(|e| e.1)
}

/// The receiver class and argument 0 as a class variable name (`@@x`), else a NameError.
fn recv_name(vm: &mut Vm, a: &Args) -> Result<(ClassId, Sym)> {
    let Kind::Class(c) = vm.recv(a).kind() else { unreachable!() };
    let name = vm.name_arg(a, 0)?;
    let s = name.name();
    let ok = s.strip_prefix("@@").is_some_and(|r| {
        let mut cs = r.chars();
        cs.next().is_some_and(|x| x.is_alphabetic() || x == '_' || !x.is_ascii()) && cs.all(|x| x.is_alphanumeric() || x == '_')
    });
    if !ok {
        return err_named(ClassId::NAME_ERROR, format!("'{s}' is not allowed as a class variable name"), intern(&s), Value::class(c));
    }
    Ok((c, name))
}
