//! Proc: `proc { }`, `lambda { }`, `-> { }`, `&b`, `&:name`, and calling them.

use crate::heap::{Body, Object, ProcData};
use crate::insn::{FuncId, intern};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Builtin, NO_BLOCK, Result, Vm, err};

/// As CRuby's rb_proc_arity (and a method's, as a lambda's): the fewest and most arguments (the
/// keywords count as one, required if one of them is); -(min + 1) for a lambda that takes more
/// than the fewest, and for a proc that takes any number.
pub(crate) fn arity(vm: &Vm, func: FuncId, lambda: bool) -> i64 {
    let code = &vm.codes[func.0 as usize];
    let kw_required = vm.infos[func.0 as usize].kw_required;
    let positional = code.nparams - code.kw as u32 - code.block_param as u32;
    let min = code.nrequired + kw_required as u32;
    // `**nil` has a hidden Hash parameter that is no argument.
    let nokey = code.kw && vm.sigs.get(&func.0).is_some_and(|s| s.0.ends_with("**nil") || s.0.contains("**nil, "));
    let max = (!code.rest).then_some(positional + (code.kw && !nokey) as u32);
    let fixed = if lambda { max == Some(min) } else { max.is_some() };
    let n = min as i64;
    if fixed { n } else { -(n + 1) }
}

/// `Proc#parameters`: the signature the compiler keeps, with `:req` read as `:opt` for a proc
/// (not a lambda).
pub(crate) fn proc_parameter_list(vm: &Vm, p: ProcData, lambda: bool) -> Vec<(&'static str, String)> {
    if p.sym.is_some() {
        return vec![(if lambda { "req" } else { "opt" }, String::new()), ("rest", String::new())];
    }
    let sig = vm.sigs.get(&p.func.0).map_or("", |s| &s.0);
    let mut list = crate::method::parameter_list(sig);
    if !lambda {
        for (kind, _) in list.iter_mut() {
            if *kind == "req" {
                *kind = "opt";
            }
        }
    }
    list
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
    for c in [class, ClassId::METHOD] {
        vm.def_private(c, "method_missing", -1, ext_stub);
    }

    vm.def(class, "lambda?", 0, |vm, a| Ok(Value::bool(vm.proc_data(vm.recv(&a)).unwrap().lambda)));
    vm.def(class, "source_location", 0, |vm, a| {
        let p = vm.proc_data(vm.recv(&a)).unwrap();
        if p.sym.is_some() {
            return Ok(Value::NIL);
        }
        let func = p.func;
        Ok(crate::method::source_location(vm, func))
    });
    vm.def(class, "arity", 0, |vm, a| {
        let p = vm.proc_data(vm.recv(&a)).unwrap();
        if p.sym.is_some() {
            return Ok(Value::fixnum(if p.lambda { -2 } else { -1 }).unwrap());
        }
        Ok(Value::fixnum(arity(vm, p.func, p.lambda)).unwrap())
    });
    vm.def(class, "parameters", -1, |vm, a| {
        let n = crate::builtins::keyword_args(vm, &a, &["lambda"])?;
        if n != 0 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {n}, expected 0)"));
        }
        let p = vm.proc_data(vm.recv(&a)).unwrap();
        let lambda = match crate::builtins::keyword_arg(vm, &a, "lambda") {
            Value::NIL => p.lambda,
            v => v != Value::FALSE,
        };
        let list = proc_parameter_list(vm, p, lambda);
        Ok(crate::method::parameters_array(vm, list))
    });
    // The same block, self and environment (CRuby's rb_proc_eq); a copy (`dup`) is equal to its source.
    let eq: Builtin = |vm, a| {
        let y = vm.arg(&a, 0);
        let (Some(p), Some(q)) = (vm.proc_data(vm.recv(&a)), vm.proc_data(y)) else { return Ok(Value::FALSE) };
        Ok(Value::bool(p.func == q.func && p.self_v == q.self_v && p.env == q.env && p.lambda == q.lambda && p.sym == q.sym && p.home == q.home && p.cref == q.cref))
    };
    vm.def(class, "==", 1, eq);
    vm.def(class, "eql?", 1, eq);
    // Equal Procs hash alike: made of what `==` compares (a heap object by its id, which never changes).
    vm.def(class, "hash", 0, |vm, a| {
        let p = vm.proc_data(vm.recv(&a)).unwrap();
        let key = |v: Value| if v.is_object() { vm.heap.get(v).id } else { v.raw() as u64 };
        let h = [p.func.0 as u64, key(p.self_v), key(p.env), p.home, p.lambda as u64, p.sym.map_or(0, |s| s.0 as u64 + 1)].iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x).wrapping_mul(0x100_0000_01b3));
        Ok(Value::fixnum((h >> 4) as i64).unwrap())
    });
    let inspect: Builtin = |vm, a| {
        let p = vm.proc_data(vm.recv(&a)).unwrap();
        // `#<Proc:0x... file:line (lambda)>` (`(&:sym)` for Symbol#to_proc), as CRuby's rb_block_to_s.
        let mut text = format!("#<Proc:0x{:016x}", 0x1000 + 8 * vm.heap.get(vm.recv(&a)).id);
        if let Some(s) = p.sym {
            text += &format!("(&{})", crate::builtins::inspect_plain(vm, Value::symbol(s)));
        } else if p.func.0 != u32::MAX {
            let line = vm.sigs.get(&p.func.0).map_or(0, |s| s.1);
            let file = &vm.files[vm.infos[p.func.0 as usize].file as usize];
            if line != 0 && !file.starts_with("<internal:") {
                text += &format!(" {file}:{line}");
            }
        }
        text += if p.lambda { " (lambda)>" } else { ">" };
        Ok(vm.new_string(text.into_bytes()))
    };
    vm.def(class, "inspect", 0, inspect);
    vm.def(class, "to_s", 0, inspect);

    vm.def(ClassId::SYMBOL, "to_proc", 0, |vm, a| {
        let Kind::Symbol(s) = vm.recv(&a).kind() else { unreachable!() };
        let data = ProcData { func: FuncId(u32::MAX), self_v: Value::NIL, env: Value::NIL, method: None, cref: 0, home: 0, lambda: true, sym: Some(s), outer: Value::NIL, brk: NO_BLOCK };
        Ok(vm.alloc(Object::new(ClassId::PROC, Body::Proc(data))))
    });
}

/// Proc#method_missing / Method#method_missing: the first call of `>>`, `<<` or `curry` (either class) loads
/// procext.rb, which defines them; the stubs remove themselves and the call is resent.
fn ext_stub(vm: &mut Vm, a: Args) -> Result {
    let Kind::Symbol(name) = vm.arg(&a, 0).kind() else { return err(ClassId::ARGUMENT_ERROR, "no method name given") };
    crate::require::load_source(vm, "<internal:procext>", include_bytes!("procext.rb"), a.top())?;
    for c in [ClassId::PROC, ClassId::METHOD] {
        vm.methods.remove(&(c, intern("method_missing")));
        vm.visibility.remove(&(c, intern("method_missing")));
    }
    // Read after the load (a GC point): the receiver and block stay rooted in the args.
    let recv = vm.recv(&a);
    let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(recv, name, &args, a.blk, a.kw, a.top())
}
