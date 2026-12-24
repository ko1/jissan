//! `ENV`: a plain Object whose methods are Ruby (env.rb), loaded at the first call.  Only two stubs
//! exist at start.  The table is a copy of the process environment taken then; `ENV[]=` does not
//! change the process's own environment (std's `set_var` is `unsafe`: other threads may read it).  A child gets `table`.

use crate::insn::intern;
use crate::value::{ClassId, Kind, Value};
use crate::insn::Sym;
use crate::vm::{Args, Result, Vm, err};
use std::os::unix::ffi::OsStrExt;

pub fn define(vm: &mut Vm) {
    let env = vm.new_object(ClassId::OBJECT);
    vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern("ENV"), env);
    let sc = vm.singleton_class(env).expect("ENV's singleton class");
    vm.def_private(sc, "method_missing", -1, |vm, a| {
        let Kind::Symbol(name) = vm.arg(&a, 0).kind() else {
            return err(ClassId::ARGUMENT_ERROR, "no method name given");
        };
        again(vm, a, name, 1)
    });
    // Object has these: they would not reach method_missing.
    vm.def(sc, "to_s", 0, |vm, a| again(vm, a, intern("to_s"), 0));
    vm.def(sc, "inspect", 0, |vm, a| again(vm, a, intern("inspect"), 0));
    vm.def(sc, "freeze", 0, |vm, a| again(vm, a, intern("freeze"), 0));
    vm.def_private(sc, "respond_to_missing?", -1, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        load(vm, a.top())?;
        let sc = vm.singleton_class(vm.recv(&a))?;
        Ok(Value::bool(vm.lookup(sc, name).is_some()))
    });
}

/// Loads env.rb, then calls `name` again with the arguments from `skip` on.
fn again(vm: &mut Vm, a: Args, name: Sym, skip: usize) -> Result {
    load(vm, a.top())?;
    // Read after the load (a GC point): the receiver and block stay rooted in the args.
    let recv = vm.recv(&a);
    let args: Vec<Value> = (skip..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(recv, name, &args, a.blk, a.kw, a.top())
}

/// Removes the stubs, sets `@h` (a Hash of the process environment) and runs env.rb, which defines the methods.
fn load(vm: &mut Vm, top: usize) -> Result {
    let Some(env) = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("ENV")).copied() else {
        return err(ClassId::RUNTIME_ERROR, "ENV is gone");
    };
    let sc = vm.singleton_class(env)?;
    // `env` is not held across an allocation: read again below.
    for n in ["method_missing", "respond_to_missing?", "to_s", "inspect", "freeze"] {
        vm.methods.remove(&(sc, intern(n)));
        vm.visibility.remove(&(sc, intern(n)));
    }
    // The Hash, a name and a value are on the roots while the next String is allocated (docs/gc.md).
    let h = vm.new_hash();
    let rh = vm.push_root(h);
    for (k, v) in std::env::vars_os() {
        let k = vm.new_external_string(k.as_bytes().to_vec());
        let rk = vm.push_root(k);
        let v = vm.new_external_string(v.as_bytes().to_vec());
        vm.freeze(v);
        let rv = vm.push_root(v);
        vm.hash_set(vm.root(rh), vm.root(rk), vm.root(rv), top)?;
        vm.pop_root();
        vm.pop_root();
    }
    let h = vm.pop_root();
    let env = vm.classes[ClassId::OBJECT.0 as usize].constants[&intern("ENV")];
    vm.set_ivar(env, intern("@h"), h)?;
    crate::require::load_source(vm, "<internal:env>", include_bytes!("env.rb"), top)?;
    Ok(Value::NIL)
}

/// The environment as the program sees it: None: it is the process's own (`ENV` was not used).
pub(crate) fn table(vm: &Vm) -> Option<Vec<(Vec<u8>, Vec<u8>)>> {
    let env = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("ENV")).copied()?;
    let h = vm.hash(vm.get_ivar(env, intern("@h")))?;
    Some(h.pairs().filter_map(|(k, v)| Some((vm.string_bytes(k)?.to_vec(), vm.string_bytes(v)?.to_vec()))).collect())
}

pub(crate) fn var(vm: &Vm, name: &str) -> Option<Vec<u8>> {
    match table(vm) {
        Some(t) => t.into_iter().find(|(k, _)| k == name.as_bytes()).map(|(_, v)| v),
        None => std::env::var_os(name).map(|v| v.as_bytes().to_vec()),
    }
}
