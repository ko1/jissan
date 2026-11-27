//! Proc: `proc { }`, `lambda { }`, `-> { }`, `&b`, `&:name`, and calling them.

use crate::heap::{Body, Object, ProcData};
use crate::insn::FuncId;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Builtin, NO_BLOCK, Vm, err};

/// As CRuby's rb_proc_arity (and a method's, as a lambda's): the fewest and most arguments (the
/// keywords count as one, required if one of them is); -(min + 1) for a lambda that takes more
/// than the fewest, and for a proc that takes any number.
pub(crate) fn arity(vm: &Vm, func: FuncId, lambda: bool) -> i64 {
    let code = &vm.codes[func.0 as usize];
    let kw_required = vm.infos[func.0 as usize].kw_required;
    let positional = code.nparams - code.kw as u32 - code.block_param as u32;
    let min = code.nrequired + kw_required as u32;
    let max = (!code.rest).then_some(positional + code.kw as u32);
    let fixed = if lambda { max == Some(min) } else { max.is_some() };
    let n = min as i64;
    if fixed { n } else { -(n + 1) }
}

pub fn define(vm: &mut Vm) {
    let kernel = ClassId::KERNEL;
    vm.def_private(kernel, "proc", 0, |vm, a| {
        if a.blk == NO_BLOCK {
            return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
        }
        Ok(vm.block_to_proc(a.blk))
    });
    vm.def_private(kernel, "lambda", 0, |vm, a| {
        if a.blk == NO_BLOCK {
            return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
        }
        let p = vm.block_to_proc(a.blk);
        if let Body::Proc(d) = &mut vm.heap.get_mut(p).body {
            d.lambda = true;
        }
        Ok(p)
    });
    let meta = vm.classes[ClassId::PROC.0 as usize].meta.unwrap();
    vm.def(meta, "new", 0, |vm, a| {
        if a.blk == NO_BLOCK {
            return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
        }
        Ok(vm.block_to_proc(a.blk))
    });

    let class = ClassId::PROC;
    let call: Builtin = |vm, a| {
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.call_proc_with(vm.recv(&a), &args, a.kw, a.blk, a.top())
    };
    for name in ["call", "()", "yield", "[]", "==="] {
        vm.def(class, name, -1, call);
    }
    vm.def(class, "to_proc", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(class, "lambda?", 0, |vm, a| Ok(Value::bool(vm.proc_data(vm.recv(&a)).unwrap().lambda)));
    vm.def(class, "arity", 0, |vm, a| {
        let p = vm.proc_data(vm.recv(&a)).unwrap();
        if p.sym.is_some() {
            return Ok(Value::fixnum(if p.lambda { -2 } else { -1 }).unwrap());
        }
        Ok(Value::fixnum(arity(vm, p.func, p.lambda)).unwrap())
    });
    let inspect: Builtin = |vm, a| {
        let p = vm.proc_data(vm.recv(&a)).unwrap();
        let text = if p.lambda { "#<Proc (lambda)>" } else { "#<Proc>" };
        Ok(vm.new_string(text.as_bytes().to_vec()))
    };
    vm.def(class, "inspect", 0, inspect);
    vm.def(class, "to_s", 0, inspect);

    vm.def(ClassId::SYMBOL, "to_proc", 0, |vm, a| {
        let Kind::Symbol(s) = vm.recv(&a).kind() else { unreachable!() };
        let data = ProcData { func: FuncId(u32::MAX), self_v: Value::NIL, env: Value::NIL, method: None, cref: 0, home: 0, lambda: true, sym: Some(s), outer: Value::NIL, brk: NO_BLOCK };
        Ok(vm.alloc(Object::new(ClassId::PROC, Body::Proc(data))))
    });
}
