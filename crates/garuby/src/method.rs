//! Method and UnboundMethod: `obj.method(:x)`, `call`, `unbind` / `bind`.
//!
//! A Method holds the receiver and the method entry found when it was made (heap.rs
//! `MethodData`); `call` calls that entry whatever its visibility, as CRuby.  A name only
//! `method_missing` answers (`respond_to_missing?` is true) gives a Method that calls it.

use crate::builtins::inspect;
use crate::heap::{Body, MethodData, Object};
use crate::insn::intern;
use crate::value::{ClassId, Value};
use crate::vm::{Args, Builtin, Method, Missing, NO_BLOCK, Result, Vm, err};

pub fn define(vm: &mut Vm) {
    vm.def(ClassId::KERNEL, "method", 1, |vm, a| {
        let mid = vm.name_arg(&a, 0)?;
        let (entry, owner) = match vm.lookup_entry(vm.class_of(vm.recv(&a)), mid) {
            Some((m, _, owner)) => (m, owner),
            None => {
                let rtm = vm.find_method(vm.recv(&a), intern("respond_to_missing?"))?;
                if !vm.call(rtm, vm.recv(&a), &[Value::symbol(mid), Value::TRUE], NO_BLOCK, a.top())?.truthy() {
                    return undefined(vm, vm.recv(&a), mid);
                }
                (Method::Missing(mid, Missing::NoEntry), vm.real_class(vm.class_of(vm.recv(&a))))
            }
        };
        let data = MethodData { recv: vm.recv(&a), entry, owner, mid };
        Ok(vm.alloc(Object::new(ClassId::METHOD, Body::Method(data))))
    });

    let class = ClassId::METHOD;
    let call: Builtin = |vm, a| {
        let d = data(vm, &a);
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.call_kw(d.entry, d.recv, &args, a.blk, a.kw, a.top())
    };
    for name in ["call", "[]", "==="] {
        vm.def(class, name, -1, call);
    }
    vm.def(class, "receiver", 0, |vm, a| Ok(data(vm, &a).recv));
    vm.def(class, "unbind", 0, |vm, a| {
        let d = MethodData { recv: Value::UNDEF, ..data(vm, &a) };
        Ok(vm.alloc(Object::new(ClassId::UNBOUND_METHOD, Body::Method(d))))
    });
    vm.def(class, "==", 1, |vm, a| {
        let (x, y) = (data(vm, &a), vm.arg(&a, 0));
        Ok(Value::bool(match vm.heap_body(y) {
            Some(Body::Method(o)) if vm.class_of(y) == ClassId::METHOD => x.recv == o.recv && x.owner == o.owner && x.mid == o.mid && same_entry(x.entry, o.entry),
            _ => false,
        }))
    });
    vm.def(ClassId::UNBOUND_METHOD, "bind", 1, |vm, a| {
        let d = data(vm, &a);
        let obj = vm.arg(&a, 0);
        if !vm.classes[d.owner.0 as usize].is_module && !vm.subclass_of(vm.class_of(obj), d.owner) {
            let name = vm.class_name(d.owner).to_string();
            return err(ClassId::TYPE_ERROR, format!("bind argument must be an instance of {name}"));
        }
        Ok(vm.alloc(Object::new(ClassId::METHOD, Body::Method(MethodData { recv: obj, ..d }))))
    });
    for class in [ClassId::METHOD, ClassId::UNBOUND_METHOD] {
        vm.def(class, "name", 0, |vm, a| Ok(Value::symbol(data(vm, &a).mid)));
        vm.def(class, "owner", 0, |vm, a| Ok(Value::class(data(vm, &a).owner)));
        vm.def(class, "arity", 0, |vm, a| {
            let n = match data(vm, &a).entry {
                Method::Func(id, ..) => crate::proc::arity(vm, id, true),
                Method::Builtin(_, n, ..) => n as i64,
                Method::AttrReader(_) => 0,
                Method::AttrWriter(_) => 1,
                Method::Missing(..) | Method::Undef | Method::ZSuper => -1,
            };
            Ok(Value::fixnum(n).unwrap())
        });
        let inspect: Builtin = |vm, a| {
            let s = method_inspect(vm, &a)?;
            Ok(vm.new_string(s.into_bytes()))
        };
        vm.def(class, "inspect", 0, inspect);
        vm.def(class, "to_s", 0, inspect);
    }
}

/// The Method or UnboundMethod that is the receiver.
fn data(vm: &Vm, a: &Args) -> MethodData {
    match vm.heap_body(vm.recv(a)) {
        Some(Body::Method(d)) => *d,
        _ => unreachable!("a Method without its data"),
    }
}

fn same_entry(x: Method, y: Method) -> bool {
    match (x, y) {
        (Method::Func(a, ..), Method::Func(b, ..)) => a == b,
        (Method::Builtin(a, ..), Method::Builtin(b, ..)) => std::ptr::fn_addr_eq(a, b),
        (Method::AttrReader(a), Method::AttrReader(b)) | (Method::AttrWriter(a), Method::AttrWriter(b)) => a == b,
        (Method::Missing(a, _), Method::Missing(b, _)) => a == b,
        _ => false,
    }
}

/// The NameError of `method(:mid)` for a name `recv` has no method of (CRuby's form).
#[cold]
fn undefined<T>(vm: &Vm, recv: Value, mid: crate::insn::Sym) -> Result<T> {
    let c = vm.real_class(vm.class_of(recv));
    let what = if vm.classes[c.0 as usize].is_module { "module" } else { "class" };
    err(ClassId::NAME_ERROR, format!("undefined method '{}' for {what} '{}'", mid.name(), vm.class_name(c)))
}

/// `#<Method: Klass(Owner)#name(params) file:line>`, `#<Method: recv.name(...)>` for a singleton
/// method, `#<UnboundMethod: Owner#name(...)>`.
fn method_inspect(vm: &mut Vm, a: &Args) -> Result<String> {
    let d = data(vm, a);
    let unbound = vm.class_of(vm.recv(a)) == ClassId::UNBOUND_METHOD;
    let mut s = format!("#<{}: ", if unbound { "UnboundMethod" } else { "Method" });
    if !unbound && vm.classes[d.owner.0 as usize].is_singleton {
        let r = inspect(vm, d.recv, a.top())?;
        s += &String::from_utf8_lossy(vm.string_bytes(r).unwrap());
        s += ".";
    } else {
        let klass = if unbound { d.owner } else { vm.real_class(vm.class_of(d.recv)) };
        s += vm.class_name(klass);
        if klass != d.owner {
            s += &format!("({})", vm.class_name(d.owner));
        }
        s += "#";
    }
    s += &d.mid.name();
    let (params, place) = match d.entry {
        Method::Func(id, ..) => match vm.prog.sigs.get(&id.0) {
            Some((params, line)) => (params.clone(), format!(" {}:{line}", vm.prog.files[vm.prog.infos[id.0 as usize].file as usize])),
            None => (String::new(), String::new()),
        },
        Method::Builtin(_, n, ..) if n >= 0 => (vec!["_"; n as usize].join(", "), String::new()),
        Method::AttrWriter(_) => ("_".into(), String::new()),
        Method::AttrReader(_) => (String::new(), String::new()),
        _ => ("*".into(), String::new()),
    };
    Ok(format!("{s}({params}){place}>"))
}
