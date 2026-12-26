//! Method and UnboundMethod: `obj.method(:x)`, `call`, `unbind` / `bind`.
//!
//! A Method holds the receiver and the method entry found when it was made (heap/
//! `MethodData`); `call` calls that entry whatever its visibility, as CRuby.  A name only
//! `method_missing` answers (`respond_to_missing?` is true) gives a Method that calls it.

use crate::builtins::inspect;
use crate::heap::MethodData;
use crate::insn::intern;
use crate::insn::Sym;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Builtin, Method, Missing, NO_BLOCK, Result, Visibility, Vm, err, err_named};

pub fn define(vm: &mut Vm) {
    vm.def(ClassId::KERNEL, "method", 1, |vm, a| {
        let mid = vm.name_arg(&a, 0)?;
        vm.settle(vm.class_of(vm.recv(&a)), mid, a.top())?;
        if vm.lookup_entry(vm.class_of(vm.recv(&a)), mid).is_none() {
            vm.load_stubbed(vm.recv(&a), mid, a.top())?;
        }
        let (entry, owner) = match vm.lookup_entry(vm.class_of(vm.recv(&a)), mid) {
            Some((m, _, owner)) => (m, owner),
            None => {
                let rtm = vm.find_method(vm.recv(&a), intern("respond_to_missing?"))?;
                if !vm.call(rtm, vm.recv(&a), &[Value::symbol(mid), Value::TRUE], NO_BLOCK, a.top())?.truthy() {
                    return undefined(vm, vm.recv(&a), mid, false);
                }
                (Method::Missing(mid, Missing::NoEntry), vm.real_class(vm.class_of(vm.recv(&a))))
            }
        };
        let data = MethodData { recv: vm.recv(&a), entry, owner, mid, from: owner, at: vm.first_place(vm.class_of(vm.recv(&a)), owner) };
        Ok(vm.new_method(ClassId::METHOD, data))
    });

    const INSTANCE_METHOD: Builtin = |vm, a| {
        let mid = vm.name_arg(&a, 0)?;
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        vm.settle(c, mid, a.top())?;
        if vm.lookup_entry(c, mid).is_none() {
            vm.load_stubbed(vm.recv(&a), mid, a.top())?;
        }
        // (a refinement inherits the class it refines)
        let found = vm.lookup_entry(c, mid).or_else(|| vm.lookup_entry(vm.refined_class(c)?, mid));
        let Some((entry, _, owner)) = found else { return undefined(vm, Value::class(c), mid, true) };
        let data = MethodData { recv: Value::UNDEF, entry, owner, mid, from: c, at: vm.first_place(c, owner) };
        Ok(vm.new_method(ClassId::UNBOUND_METHOD, data))
    };
    vm.def(ClassId::MODULE, "instance_method", 1, INSTANCE_METHOD);
    vm.def(ClassId::MODULE, "public_instance_method", 1, |vm, a| {
        let mid = vm.name_arg_conv(&a, 0)?;
        vm.set_arg(&a, 0, Value::symbol(mid));
        let m = INSTANCE_METHOD(vm, a)?;
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let vis = match vm.lookup_entry(c, mid) {
            Some((_, Visibility::Private, _)) => "private",
            Some((_, Visibility::Protected, _)) => "protected",
            _ => return Ok(m),
        };
        let what = if vm.classes[c.0 as usize].is_module { "module" } else { "class" };
        err_named(ClassId::NAME_ERROR, format!("method '{}' for {what} '{}' is {vis}", mid.name(), vm.class_display(c)), mid, Value::class(c))
    });
    vm.def(ClassId::MODULE, "define_method", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let (mid, m) = method_body(vm, &a, c)?;
        vm.define_method_from_builtin(c, mid, m, a.top())?;
        Ok(Value::symbol(mid))
    });
    // main's (private): a public method of Object (main is not the class: no default visibility).
    let main_class = vm.singleton_class(vm.main).expect("main's singleton class");
    vm.def_private(main_class, "define_method", -1, |vm, a| {
        let (mid, m) = method_body(vm, &a, ClassId::OBJECT)?;
        vm.set_method(ClassId::OBJECT, mid, m, Visibility::Public);
        vm.method_added(ClassId::OBJECT, mid, a.top())?;
        Ok(Value::symbol(mid))
    });
    vm.def_private(main_class, "ruby2_keywords", -1, |vm, a| crate::builtins::ruby2_keywords(vm, &a, ClassId::OBJECT));
    // main's `public` / `private`: of Object's methods.
    vm.def_private(main_class, "public", -1, |vm, a| crate::builtins::visibility_in(vm, &a, ClassId::OBJECT, Visibility::Public));
    vm.def_private(main_class, "private", -1, |vm, a| crate::builtins::visibility_in(vm, &a, ClassId::OBJECT, Visibility::Private));
    vm.def(ClassId::KERNEL, "define_singleton_method", -1, |vm, a| {
        let c = vm.singleton_class(vm.recv(&a))?;
        vm.check_class_frozen(c)?;
        let (mid, m) = method_body(vm, &a, c)?;
        vm.set_method(c, mid, m, Visibility::Public);
        vm.method_added(c, mid, a.top())?;
        Ok(Value::symbol(mid))
    });
    vm.def_private(ClassId::KERNEL, "__method__", 0, |vm, _| Ok(vm.caller_method().map_or(Value::NIL, |(_, m)| Value::symbol(m))));
    // `super` without arguments outside of a `def` (compile.rs): only in a block, which a
    // `define_method` may have made a method of.
    vm.def_private(ClassId::KERNEL, "__zsuper_outside", 0, |vm, _| match vm.caller_method() {
        Some(_) => err(ClassId::RUNTIME_ERROR, "implicit argument passing of super from method defined by define_method() is not supported. Specify all arguments explicitly."),
        None => err(ClassId::NO_METHOD_ERROR, "super called outside of method"),
    });

    let class = ClassId::METHOD;
    let call: Builtin = |vm, a| {
        let d = data(vm, &a);
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        if vm.calls_at(&d) {
            return vm.call_method_at(d, d.recv, &args, &a);
        }
        vm.call_kw(d.entry, d.recv, &args, a.blk, a.kw, a.top())
    };
    for name in ["call", "[]", "==="] {
        vm.def(class, name, -1, call);
    }
    vm.def(class, "receiver", 0, |vm, a| Ok(data(vm, &a).recv));
    vm.def(class, "unbind", 0, |vm, a| {
        let d0 = data(vm, &a);
        let d = MethodData { recv: Value::UNDEF, from: vm.class_of(d0.recv), ..d0 };
        Ok(vm.new_method(ClassId::UNBOUND_METHOD, d))
    });
    let eq: Builtin = |vm, a| {
        let (x, y) = (data(vm, &a), vm.arg(&a, 0));
        Ok(Value::bool(match vm.heap.method(y) {
            Some(o) if vm.class_of(y) == ClassId::METHOD => x.recv == o.recv && x.owner == o.owner && same_entry(x.entry, o.entry),
            _ => false,
        }))
    };
    let unbound_eq: Builtin = |vm, a| {
        let (x, y) = (data(vm, &a), vm.arg(&a, 0));
        Ok(Value::bool(match vm.heap.method(y) {
            Some(o) if vm.class_of(y) == ClassId::UNBOUND_METHOD => x.owner == o.owner && same_entry(x.entry, o.entry),
            _ => false,
        }))
    };
    for name in ["==", "eql?"] {
        vm.def(class, name, 1, eq);
        vm.def(ClassId::UNBOUND_METHOD, name, 1, unbound_eq);
    }
    vm.def(ClassId::UNBOUND_METHOD, "bind", 1, |vm, a| {
        let d = data(vm, &a);
        check_bind(vm, d, vm.arg(&a, 0))?;
        let recv = vm.arg(&a, 0);
        Ok(vm.new_method(ClassId::METHOD, MethodData { recv, ..d }))
    });
    vm.def(ClassId::UNBOUND_METHOD, "bind_call", -1, |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
        }
        let d = data(vm, &a);
        let obj = vm.arg(&a, 0);
        check_bind(vm, d, obj)?;
        let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
        if vm.calls_at(&d) {
            return vm.call_method_at(d, obj, &args, &a);
        }
        vm.call_kw(d.entry, obj, &args, a.blk, a.kw, a.top())
    });
    for class in [ClassId::METHOD, ClassId::UNBOUND_METHOD] {
        vm.def(class, "name", 0, |vm, a| Ok(Value::symbol(data(vm, &a).mid)));
        vm.def(class, "hash", 0, |vm, a| {
            let d = data(vm, &a);
            let entry = match d.entry {
                Method::Func(f, ..) => f.0 as u64,
                Method::Builtin(f, ..) => f as usize as u64,
                Method::Proc(p, ..) => p as u64,
                Method::AttrReader(s) | Method::AttrWriter(s) | Method::Missing(s, _) => s.0 as u64,
                Method::Undef | Method::ZSuper | Method::Lazy(_) => 0,
            };
            let recv = if d.recv.is_object() { vm.heap.identity(d.recv) as u64 } else { d.recv.raw() };
            let h = crate::hash::mix(crate::hash::mix(recv ^ (d.owner.0 as u64) << 40) ^ entry);
            Ok(Value::fixnum(h as i64 >> 2).unwrap())
        });
        // The name the entry was defined under (an alias keeps it).
        vm.def(class, "original_name", 0, |vm, a| {
            let d = data(vm, &a);
            Ok(Value::symbol(match d.entry {
                Method::Func(_, _, n, _) | Method::Builtin(_, _, _, n) | Method::Proc(_, _, n) => n.plain(),
                _ => d.mid,
            }))
        });
        // [file, line] of a `def`; nil for a builtin (as in CRuby).
        vm.def(class, "source_location", 0, |vm, a| {
            let Method::Func(id, ..) = data(vm, &a).entry else { return Ok(Value::NIL) };
            let Some(&(_, line)) = vm.sigs.get(&id.0) else { return Ok(Value::NIL) };
            if line == 0 {
                return Ok(Value::NIL);
            }
            let path = vm.files[vm.infos[id.0 as usize].file as usize].clone();
            let s = vm.new_string(path.into_bytes());
            let r = vm.push_root(s);
            let arr = vm.new_array(vec![Value::NIL, Value::fixnum(line as i64).unwrap()]);
            let s = vm.root(r);
            vm.heap.array_mut(arr).unwrap()[0] = s;
            vm.pop_root();
            Ok(arr)
        });
        // The next definition of the name after the owner in the ancestors of the receiver's class (of the owner, for an UnboundMethod).
        vm.def(class, "super_method", 0, |vm, a| {
            let d = data(vm, &a);
            let unbound = d.recv == Value::UNDEF;
            let start = if unbound { d.from } else { vm.class_of(d.recv) };
            let class = if unbound { ClassId::UNBOUND_METHOD } else { ClassId::METHOD };
            if let Some((Method::Lazy(_), owner, mid, _)) = vm.super_method_refined(&d, start) {
                vm.settle_own(owner, mid, a.top())?;
            }
            // (read again: the load is a GC point)
            let d = data(vm, &a);
            Ok(match vm.super_method_refined(&d, start) {
                Some((entry, owner, mid, at)) => vm.new_method(class, MethodData { entry, owner, mid, at, ..d }),
                None => Value::NIL,
            })
        });
        vm.def(class, "owner", 0, |vm, a| {
            let d = data(vm, &a);
            if clone_of_class(vm, &d) {
                return Ok(Value::class(ClassId::CLASS));
            }
            Ok(Value::class(crate::vm::lazydefs::shown_owner(vm, d.owner, d.mid).unwrap_or(d.owner)))
        });
        vm.def(class, "arity", 0, |vm, a| {
            let d = data(vm, &a);
            if let Some(s) = sync_signature(vm, &d) {
                let l = parameter_list(s);
                let n = l.iter().filter(|p| p.0 == "req").count();
                return Ok(Value::fixnum(if n == l.len() { n as i64 } else { -1 - n as i64 }).unwrap());
            }
            let n = entry_arity(vm, d.entry);
            Ok(Value::fixnum(if n < 0 && shown_as_c(vm, &d) { -1 } else { n }).unwrap())
        });
        vm.def(class, "source_location", 0, |vm, a| {
            Ok(match data(vm, &a).entry {
                Method::Func(id, ..) => source_location(vm, id),
                Method::Proc(i, ..) => {
                    let func = vm.proc_data(vm.bmethods[i as usize]).unwrap().func;
                    source_location(vm, func)
                }
                Method::AttrReader(_) | Method::AttrWriter(_) => {
                    let d = data(vm, &a);
                    let Some(&(file, line)) = vm.attr_locs.get(&(d.owner, d.mid)) else { return Ok(Value::NIL) };
                    let path = vm.files[file as usize].clone();
                    let s = vm.new_string(path.into_bytes());
                    let r = vm.push_root(s);
                    let arr = vm.new_array(vec![Value::NIL, Value::fixnum(line as i64).unwrap()]);
                    let s = vm.root(r);
                    vm.heap.array_mut(arr).unwrap()[0] = s;
                    vm.pop_root();
                    arr
                }
                _ => Value::NIL,
            })
        });
        vm.def(class, "parameters", 0, |vm, a| {
            let d = data(vm, &a);
            let list: Vec<(&str, String)> = match d.entry {
                Method::Func(..) if shown_as_c(vm, &d) => match entry_arity(vm, d.entry) {
                    n if n >= 0 => (0..n).map(|_| ("req", String::new())).collect(),
                    _ => vec![("rest", String::new())],
                },
                Method::Func(id, ..) => parameter_list(vm.sigs.get(&id.0).map_or("", |s| &s.0)),
                Method::Proc(i, ..) => crate::proc::proc_parameter_list(vm, vm.proc_data(vm.bmethods[i as usize]).unwrap(), true),
                Method::Builtin(..) if sync_signature(vm, &d).is_some() => parameter_list(sync_signature(vm, &d).unwrap_or("")),
                Method::Builtin(_, n, ..) if n >= 0 => (0..n).map(|_| ("req", String::new())).collect(),
                Method::AttrWriter(_) => vec![("req", String::new())],
                Method::AttrReader(_) => Vec::new(),
                _ => vec![("rest", String::new())],
            };
            Ok(parameters_array(vm, list))
        });
        let inspect: Builtin = |vm, a| {
            let s = method_inspect(vm, &a)?;
            Ok(vm.new_formatted(s))
        };
        vm.def(class, "inspect", 0, inspect);
        vm.def(class, "to_s", 0, inspect);
    }
}

/// Is it Kernel#clone here, found for a Class?  CRuby's Class has a `clone` of its own, a C function.
fn clone_of_class(vm: &Vm, d: &MethodData) -> bool {
    matches!(d.entry, Method::Func(_, ClassId::KERNEL, mid, _) if &*mid.name() == "clone")
        && vm.subclass_of(if d.recv == Value::UNDEF { d.from } else { vm.class_of(d.recv) }, ClassId::CLASS)
}

/// A method of the core written in Ruby here is a C function in CRuby: it tells how many arguments it takes, not
/// their names.  But for those that are Ruby there too (docs/lazy-core.md 4).
fn shown_as_c(vm: &Vm, d: &MethodData) -> bool {
    let Method::Func(id, owner, mid, _) = d.entry else { return false };
    let ruby_there = match (owner, &*mid.name()) {
        (ClassId::KERNEL, "clone") => !clone_of_class(vm, d),
        (ClassId::STRING, "unpack" | "unpack1") => true,
        _ => false,
    };
    // (thread.rb has Monitor::ConditionVariable, which is Ruby there: monitor.rb)
    !ruby_there && vm.internal_func(id) && !(vm.func_file(id).ends_with(":thread>") && vm.class_name(owner).ends_with("Monitor::ConditionVariable"))
}

/// The parameters of a builtin that is Ruby in CRuby (thread_sync.rb), as `Vm::sigs` has them.
fn sync_signature(vm: &Vm, d: &MethodData) -> Option<&'static str> {
    let Method::Builtin(..) = d.entry else { return None };
    let class = vm.class_name(d.owner);
    Some(match (class.rsplit("::").next()?, &*d.mid.name()) {
        ("Queue" | "SizedQueue", "pop" | "shift" | "deq") => "non_block=..., timeout: ...",
        ("Queue", "push" | "enq" | "<<") => "object",
        ("SizedQueue", "push" | "enq" | "<<") => "object, non_block=..., timeout: ...",
        ("SizedQueue", "max=" | "initialize") => "vmax",
        ("Queue", "initialize") => "enumerable=...",
        ("Mutex", "sleep") => "timeout=...",
        ("ConditionVariable", "wait") => "mutex, timeout=...",
        ("Monitor", "wait_for_cond") => "cond, timeout",
        _ => return None,
    })
}

/// `Method#arity` of a method entry.
pub(crate) fn entry_arity(vm: &Vm, entry: Method) -> i64 {
    match entry {
        Method::Func(id, ..) => crate::proc::arity(vm, id, true),
        Method::Builtin(_, n, ..) => n as i64,
        Method::Proc(i, ..) => match vm.proc_data(vm.bmethods[i as usize]).unwrap() {
            p if p.sym.is_some() => -2,
            p => crate::proc::arity(vm, p.func, true),
        },
        Method::AttrReader(_) => 0,
        Method::AttrWriter(_) => 1,
        Method::Missing(..) | Method::Undef | Method::ZSuper | Method::Lazy(_) => -1,
    }
}

/// `Method#parameters` from the signature text the compiler keeps (`a, b=..., *r, k:, o: ..., **kw, &blk`).
/// The Array of `[kind, name]` pairs of `Method#parameters` / `Proc#parameters`.
/// `[file, line]` of a function's definition (nil for the prelude and for blocks without one).
pub(crate) fn source_location(vm: &mut Vm, id: crate::insn::FuncId) -> Value {
    // A Symbol#to_proc function has no code (FuncId(u32::MAX)).
    if id.0 == u32::MAX {
        return Value::NIL;
    }
    let line = vm.sigs.get(&id.0).map_or(0, |s| s.1);
    let file = vm.files[vm.infos[id.0 as usize].file as usize].clone();
    if line == 0 || file.starts_with("<internal:") {
        return Value::NIL;
    }
    // The String is an allocation, which may move the result: it is rooted.
    let out = vm.new_array(Vec::new());
    let r = vm.push_root(out);
    let f = vm.new_string(file.into_bytes());
    vm.with_array(vm.root(r), |o| o.push(f));
    vm.with_array(vm.root(r), |o| o.push(Value::fixnum(line as i64).unwrap()));
    vm.pop_root()
}

pub(crate) fn parameters_array(vm: &mut Vm, list: Vec<(&str, String)>) -> Value {
    // Each pair is an allocation, which may move the result: it is rooted.
    let out = vm.new_array(Vec::new());
    let r = vm.push_root(out);
    for (kind, name) in list {
        let mut pair = vec![Value::symbol(intern(kind))];
        if !name.is_empty() {
            pair.push(Value::symbol(intern(&name)));
        }
        let p = vm.new_array(pair);
        vm.with_array(vm.root(r), |o| o.push(p));
    }
    vm.pop_root()
}

pub(crate) fn parameter_list(sig: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for p in sig.split(", ").filter(|p| !p.is_empty()) {
        match p {
            "..." => out.extend([("rest", "*".to_string()), ("keyrest", "**".into()), ("block", "&".into())]),
            "\u{1}" => out.push(("req", String::new())),
            "**nil" => out.push(("nokey", String::new())),
            _ if p.starts_with("**") => out.push(("keyrest", if p == "**" { "**".into() } else { p[2..].to_string() })),
            _ if p.starts_with('*') => out.push(("rest", if p == "*" { "*".into() } else { p[1..].to_string() })),
            _ if p.starts_with('&') => out.push(("block", if p == "&" { "&".into() } else { p[1..].to_string() })),
            _ if p.ends_with(": ...") => out.push(("key", p[..p.len() - 5].to_string())),
            _ if p.ends_with(':') => out.push(("keyreq", p[..p.len() - 1].to_string())),
            _ if p.ends_with("=...") => out.push(("opt", p[..p.len() - 4].to_string())),
            _ => out.push(("req", p.to_string())),
        }
    }
    out
}

/// `bind` / `bind_call`: the object must be an instance of the method's owner (any object for a module's).
fn check_bind(vm: &Vm, d: MethodData, obj: Value) -> Result<()> {
    let owner = vm.refined_class(d.owner).unwrap_or(d.owner);
    if !vm.classes[owner.0 as usize].is_module && !vm.subclass_of(vm.class_of(obj), owner) {
        return err(ClassId::TYPE_ERROR, format!("bind argument must be an instance of {}", vm.class_display(owner)));
    }
    Ok(())
}

/// The Method or UnboundMethod that is the receiver.
fn data(vm: &Vm, a: &Args) -> MethodData {
    *vm.heap.method(vm.recv(a)).expect("a Method without its data")
}

fn same_entry(x: Method, y: Method) -> bool {
    match (x, y) {
        (Method::Func(a, ..), Method::Func(b, ..)) => a == b,
        (Method::Builtin(a, ..), Method::Builtin(b, ..)) => std::ptr::fn_addr_eq(a, b),
        (Method::Proc(a, ..), Method::Proc(b, ..)) => a == b,
        (Method::AttrReader(a), Method::AttrReader(b)) | (Method::AttrWriter(a), Method::AttrWriter(b)) => a == b,
        (Method::Missing(a, _), Method::Missing(b, _)) => a == b,
        _ => false,
    }
}

/// What `define_method(mid, body)` / `define_method(mid) { }` defines in `c`: a Proc's
/// `Method::Proc`, or the entry of a Method / UnboundMethod (as `alias_method`).
fn method_body(vm: &mut Vm, a: &Args, c: ClassId) -> Result<(Sym, Method)> {
    if !(1..=2).contains(&a.argc) {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
    }
    let mid = vm.name_arg(a, 0)?;
    if a.argc == 1 {
        if a.blk == NO_BLOCK {
            return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
        }
        let p = vm.block_to_proc(a.blk);
        not_refined(vm, p)?;
        return Ok((mid, vm.bmethod(p, c, mid)));
    }
    let body = vm.arg(a, 1);
    if vm.heap.proc(body).is_some() {
        not_refined(vm, body)?;
        return Ok((mid, vm.bmethod(body, c, mid)));
    }
    match vm.heap.method(body).copied() {
        Some(d) => {
            let owner = vm.refined_class(d.owner).unwrap_or(d.owner);
            let (into, c) = (c, vm.refined_class(c).unwrap_or(c));
            if !vm.classes[owner.0 as usize].is_module && !vm.subclass_of(c, owner) {
                let what = if vm.classes[d.owner.0 as usize].is_singleton { "can't bind singleton method to a different class".to_string() } else { format!("bind argument must be a subclass of {}", vm.class_name(d.owner)) };
                return err(ClassId::TYPE_ERROR, what);
            }
            // The method is `into`'s from now on: `super` in it goes on after that class (not of an
            // alias, which goes on calling the method it was made of).
            let m = match d.entry {
                Method::Func(id, owner, n, cref) if n == d.mid && owner != into => {
                    let label = vm.label_owners.get(&(id.0, owner)).copied().unwrap_or(owner);
                    vm.label_owners.insert((id.0, into), label);
                    Method::Func(id, into, n, cref)
                }
                // (`rb_call_super` of a C extension's)
                Method::Builtin(f, arity, _, n) if n.plain() == d.mid => Method::Builtin(f, arity, into, n),
                Method::Proc(i, owner, n) if n == d.mid && owner != into => {
                    let p = vm.bmethods[i as usize];
                    vm.bmethod(p, into, n)
                }
                m => m,
            };
            Ok((mid, m))
        }
        _ => err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Proc/Method/UnboundMethod)", crate::builtins::operand_name(vm, body))),
    }
}

fn not_refined(vm: &Vm, p: Value) -> Result<()> {
    if vm.heap.proc(p).is_some_and(|p| vm.is_refined_proc(p)) {
        return err(ClassId::ARGUMENT_ERROR, "can't define a method from a Proc with refinements");
    }
    Ok(())
}

/// The NameError of `method(:mid)` for a name `recv` has no method of (CRuby's form; `of_class`:
/// `instance_method`, where `recv` is the class itself).
#[cold]
fn undefined<T>(vm: &Vm, recv: Value, mid: crate::insn::Sym, of_class: bool) -> Result<T> {
    let c = match recv.kind() {
        Kind::Class(c) if of_class => c,
        _ => vm.real_class(vm.class_of(recv)),
    };
    let what = if vm.classes[c.0 as usize].is_module { "module" } else { "class" };
    err_named(ClassId::NAME_ERROR, format!("undefined method '{}' for {what} '{}'", mid.name(), vm.class_label(c)), mid, Value::class(c))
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
        s += &vm.class_label(klass);
        if klass != d.owner {
            s += &format!("({})", vm.class_label(d.owner));
        }
        s += "#";
    }
    s += &d.mid.name();
    let (params, place) = match d.entry {
        Method::Func(id, ..) => match vm.sigs.get(&id.0) {
            Some((params, line)) => (vm.written_params(id, params), format!(" {}:{line}", vm.files[vm.infos[id.0 as usize].file as usize])),
            None => (String::new(), String::new()),
        },
        Method::Builtin(_, n, ..) if n >= 0 => (vec!["_"; n as usize].join(", "), String::new()),
        Method::AttrWriter(_) | Method::AttrReader(_) => {
            let place = vm.attr_locs.get(&(d.owner, d.mid)).map_or(String::new(), |&(f, l)| format!(" {}:{l}", vm.files[f as usize]));
            (if matches!(d.entry, Method::AttrWriter(_)) { "_".into() } else { String::new() }, place)
        }
        _ => ("*".into(), String::new()),
    };
    Ok(format!("{s}({}){place}>", params.replace('\u{1}', "_")))
}
