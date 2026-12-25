//! The methods written in Rust.  A builtin gets its receiver and arguments in registers
//! (`Args`); after anything that may run Ruby code (a call, `yield`) it reads them again, and it
//! keeps other heap values in `Vm::roots` across such calls (vm.rs, docs/gc.md).

use crate::enc::{CR_ASCII, CR_BROKEN, CR_UNKNOWN, CR_VALID, Enc, RAW, Str, Tag};
use crate::vm_str::Builder;
use crate::hash::RHash;
use crate::heap::{ExceptionData, Kind as HeapKind};
use crate::regexp::RegexpData;
use crate::insn::{APPEND_FEATURES, BinaryOp, EXTEND_OBJECT, METHOD_REMOVED, PREPEND_FEATURES, Sym, intern};
use crate::value::{ClassId, Kind, Value, symbol_inspect};
use crate::vm::{Args, Builtin, DefaultVisibility, Method, NO_BLOCK, NO_CLASS, Result, Visibility, Vm, err, err_named};
use std::cmp::Ordering;

pub fn define(vm: &mut Vm) {
    crate::array::define(vm);
    crate::random::define(vm);
    crate::hash::define(vm);
    crate::proc::define(vm);
    crate::fiber::define(vm);
    crate::method::define(vm);
    crate::vm::refine::define(vm);
    crate::structs::define(vm);
    crate::structs::define_data(vm);
    crate::structs::define_set(vm);
    crate::structs::define_yielder(vm);
    crate::strings::define(vm);
    crate::binding::define(vm);
    errno_classes(vm);
    crate::regexp::define(vm);
    crate::regexp::define_sub(vm);
    kernel(vm);
    classes(vm);
    integer(vm);
    rational_stubs(vm);
    complex_stubs(vm);
    encoding_stubs(vm);
    crate::structs::define_late(vm);
    string(vm);
    exception(vm);
    integer_bits(vm);
    crate::bignum::define(vm);
    string_more(vm);
    module_const_get(vm);
    module_const_defined(vm);
    file_helpers(vm);
    warning(vm);
    gc_module(vm);
    crate::stdio::define(vm);
    crate::env::define(vm);
    crate::cvar::define(vm);
    backtrace_location(vm);
    crate::float::define(vm);
    ruby_constants(vm);
}

/// `RUBY_DESCRIPTION` and the `-v` banner: CRuby's form, with garuby in the parentheses (as koruby's).
pub fn ruby_description() -> String {
    format!("ruby {} (garuby {}) [{}]", option_env!("GARUBY_RUBY_VERSION").unwrap_or("?"), env!("CARGO_PKG_VERSION"), option_env!("GARUBY_RUBY_PLATFORM").unwrap_or("?"))
}

/// `RUBY_VERSION` and the others: the oracle's at build time (build.rs; none without it).
/// `RUBY_ENGINE` is "ruby" and `RUBY_ENGINE_VERSION` is `RUBY_VERSION` (user 2026-12-24, as koruby);
/// `RUBY_DESCRIPTION` says garuby.
fn ruby_constants(vm: &mut Vm) {
    let platform = option_env!("GARUBY_RUBY_PLATFORM");
    let description = ruby_description();
    let strings = [
        ("RUBY_VERSION", option_env!("GARUBY_RUBY_VERSION").map(str::to_string)),
        ("RUBY_PLATFORM", platform.map(str::to_string)),
        ("RUBY_RELEASE_DATE", option_env!("GARUBY_RUBY_RELEASE_DATE").map(str::to_string)),
        ("RUBY_ENGINE", Some("ruby".to_string())),
        ("RUBY_ENGINE_VERSION", option_env!("GARUBY_RUBY_VERSION").map(str::to_string)),
        ("RUBY_DESCRIPTION", Some(description)),
    ];
    for (name, v) in strings {
        if let Some(v) = v {
            let s = vm.new_text(v);
            vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern(name), s);
        }
    }
    if let Some(n) = option_env!("GARUBY_RUBY_PATCHLEVEL").and_then(|s| s.parse().ok()) {
        vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern("RUBY_PATCHLEVEL"), Value::fixnum(n).unwrap());
    }
}

/// A copy of a class or module (CRuby's rb_mod_init_copy): an unnamed class with the same superclass,
/// modules, methods (and those of the singleton class), constants, class variables and instance variables.
fn dup_class(vm: &mut Vm, c: ClassId, initialize_copy: bool, top: usize) -> Result {
    // A core class whose Ruby part is not loaded (Time, File, Dir): the copy would have the
    // `method_missing` that loads it, for ever.
    let mm = intern("method_missing");
    if let Some(&m @ Method::Builtin(..)) = vm.classes[c.0 as usize].meta.and_then(|meta| vm.methods.get(&(meta, mm))) {
        vm.call(m, Value::class(c), &[Value::symbol(intern("class"))], NO_BLOCK, top)?;
    }
    let k = &vm.classes[c.0 as usize];
    if k.is_singleton {
        return err(ClassId::TYPE_ERROR, "can't copy singleton class");
    }
    let (sup, is_module) = (k.superclass, k.is_module);
    let n = if is_module { vm.new_module_of(vm.real_class(vm.class_of(Value::class(c)))) } else { vm.new_anon_class(sup.unwrap_or(ClassId::OBJECT)) };
    copy_class_contents(vm, c, n);
    let nk = &mut vm.classes[n.0 as usize];
    // Instances of the copy are made like those of `c` (a copy of String has String's body).
    if !is_module && !nk.ivars.iter().any(|(n, _)| *n == crate::insn::ALLOC_LIKE) {
        nk.ivars.push((crate::insn::ALLOC_LIKE, Value::class(c)));
    }
    copy_metaclasses(vm, c, n)?;
    vm.serial += 1;
    if vm.jit.has_deps() {
        vm.jit_methods_changed(None);
    }
    let copy = Value::class(n);
    if initialize_copy {
        vm.send(copy, intern("initialize_copy"), &[Value::class(c)], top)?;
    }
    Ok(copy)
}

fn copy_methods(vm: &mut Vm, from: ClassId, to: ClassId) {
    let copies: Vec<(Sym, Method)> = vm.methods.iter().filter(|((k, _), _)| *k == from).map(|((_, m), v)| (*m, *v)).collect();
    for (m, v) in copies {
        let v = match v {
            Method::Func(f, _, name, cref) => Method::Func(f, to, name, cref),
            Method::Builtin(f, arity, _, name) => Method::Builtin(f, arity, to, name),
            Method::Proc(i, _, name) => Method::Proc(i, to, name),
            v => v,
        };
        vm.methods.insert((to, m), v);
        if let Some(&vis) = vm.visibility.get(&(from, m)) {
            vm.visibility.insert((to, m), vis);
        }
        if let Some(&place) = vm.attr_locs.get(&(from, m)) {
            vm.attr_locs.insert((to, m), place);
        }
    }
}

fn copy_class_contents(vm: &mut Vm, from: ClassId, to: ClassId) {
    let s = &vm.classes[from.0 as usize];
    let (includes, prepends, ivars, cvars) = (s.includes.clone(), s.prepends.clone(), s.ivars.clone(), s.cvars.clone());
    let constants: Vec<_> = s.constants.names().iter().map(|&name| (name, s.constants.get(&name).copied())).collect();
    let private = s.constants.private_names().to_vec();
    let t = &mut vm.classes[to.0 as usize];
    (t.includes, t.prepends, t.ivars, t.cvars) = (includes, prepends, ivars, cvars);
    for (name, value) in constants {
        match value {
            Some(v) => {
                vm.classes[to.0 as usize].constants.insert(name, v);
            }
            None => vm.copy_pending(from, to, name),
        }
    }
    let t = &mut vm.classes[to.0 as usize];
    for name in private {
        t.constants.set_private(name, true);
    }
    vm.copy_const_places(from, to);
    copy_methods(vm, from, to);
}

fn copy_metaclasses(vm: &mut Vm, mut from: ClassId, mut to: ClassId) -> Result<()> {
    while let Some(meta) = vm.classes[from.0 as usize].meta {
        to = vm.singleton_class(Value::class(to))?;
        copy_class_contents(vm, meta, to);
        from = meta;
    }
    Ok(())
}

fn kernel(vm: &mut Vm) {
    let kernel = ClassId::KERNEL;
    vm.def_private(kernel, "block_given?", 0, |vm, _| Ok(Value::bool(vm.caller_block_given())));
    // Enumerable#minmax_by's pairing over the elements and their block values (CRuby's minmax_by_i).
    vm.def_private(kernel, "__minmax_by", 2, minmax_by);
    // `__clamp_range(r)`: Comparable#clamp's single argument as its begin (CRuby's cmp_clamp checks).
    vm.def_private(kernel, "__clamp_range", 1, |vm, a| {
        let r = vm.arg(&a, 0);
        let Some((b, e, excl)) = vm.heap.range(r) else {
            return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Range)", operand_name(vm, r)));
        };
        if excl && e != Value::NIL {
            return err(ClassId::ARGUMENT_ERROR, "cannot clamp with an exclusive range");
        }
        Ok(b)
    });
    // Implicit conversions for the Ruby-written builtins (CRuby's NUM2LONG / rb_convert_type).
    // `__conv(x, kind)`: kind 0..3 = x as an Integer with the size check of Enumerable#take / drop / each_slice / each_cons; 4 = x as a Hash;
    // 5 = x itself if an Array, else its to_ary or nil (rb_check_array_type, for flat_map).
    // One method: every Kernel method costs startup instructions.
    vm.def_private(kernel, "__conv", 2, |vm, a| {
        let kind = vm.arg(&a, 1).as_fixnum() as usize;
        if kind == 5 {
            let x = vm.arg(&a, 0);
            return Ok(if vm.array(x).is_some() { x } else { vm.check_array_type(x, a.top())?.unwrap_or(Value::NIL) });
        }
        if kind == 4 {
            return implicit(vm, &a, 0, "to_hash", "Hash");
        }
        let n = implicit(vm, &a, 0, "to_int", "Integer")?;
        // NUM2LONG: a Bignum within a long stays a Bignum (callers only compare it)
        let long = if n.is_fixnum() { Some(n.as_fixnum()) } else { vm.bignum_of(n).and_then(|b| b.to_i64()) };
        let Some(long) = long else {
            return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
        };
        let (min, msg) = [(0, "attempt to take negative size"), (0, "attempt to drop negative size"), (1, "invalid slice size"), (1, "invalid size")][kind & 3];
        if long < min {
            return err(ClassId::ARGUMENT_ERROR, msg);
        }
        Ok(n)
    });
    vm.def_private(kernel, "iterator?", 0, |vm, a| {
        vm.warn_deprecated("iterator? is deprecated; use block_given? instead".into(), a.top())?;
        Ok(Value::bool(vm.caller_block_given()))
    });
    // `alias $new $old` (compile.rs), YARV's core#set_variable_alias.
    vm.def_private(kernel, "__alias_global", 2, |vm, a| {
        // Only compile.rs passes Symbols; `send(:__alias_global, ...)` may not.
        let (Kind::Symbol(new), Kind::Symbol(old)) = (vm.arg(&a, 0).kind(), vm.arg(&a, 1).kind()) else {
            return err(ClassId::TYPE_ERROR, "__alias_global takes two Symbols");
        };
        vm.alias_global(new, old);
        Ok(Value::NIL)
    });
    // `alias :"a#{x}" b` (compile.rs): the names are known at run time only.
    vm.def_private(kernel, "__alias_method", 2, |vm, a| {
        let (Kind::Symbol(new), Kind::Symbol(old)) = (vm.arg(&a, 0).kind(), vm.arg(&a, 1).kind()) else {
            return err(ClassId::TYPE_ERROR, "__alias_method takes two Symbols");
        };
        let c = vm.caller_definee()?;
        vm.alias_method(c, new, old, a.top())?;
        Ok(Value::NIL)
    });
    vm.def_private(kernel, "global_variables", 0, |vm, _| {
        let names = vm.global_names().into_iter().map(Value::symbol).collect();
        Ok(vm.new_array(names))
    });
    // A global function, as CRuby's: `Kernel.block_given?` too.
    let block_given = crate::insn::BLOCK_GIVEN;
    let m = vm.lookup(kernel, block_given).expect("Kernel#block_given?");
    vm.module_function(kernel, block_given, m, 0).expect("no hook at boot");
    vm.def_private(kernel, "puts", -1, |vm, a| {
        if let Some(at) = plain_stdout(vm) {
            let r = crate::stdio::puts(vm, crate::io::At::Root(at), &a);
            vm.ec.roots.truncate(at);
            return r.map(|()| Value::NIL);
        }
        if let Some(o) = redirected(vm, "$stdout") {
            if o == vm.recv(&a) {
                return puts_to_obj(vm, o, &a).map(|()| Value::NIL);
            }
            let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
            return vm.send(o, intern("puts"), &args, a.top());
        }
        with_stdout(vm, |vm, io| crate::stdio::puts(vm, io, &a)).map(|()| Value::NIL)
    });
    vm.def_private(kernel, "print", -1, |vm, a| {
        if let Some(o) = redirected(vm, "$stdout") {
            if o == vm.recv(&a) {
                return print_to_obj(vm, o, &a, true).map(|()| Value::NIL);
            }
            let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
            return vm.send(o, intern("print"), &args, a.top());
        }
        with_stdout(vm, |vm, io| crate::stdio::print(vm, io, &a)).map(|()| Value::NIL)
    });
    vm.def_private(kernel, "p", -1, |vm, a| {
        let redirect = redirected(vm, "$stdout");
        for i in 0..a.argc {
            let s = inspect(vm, vm.arg(&a, i), a.top())?;
            if redirect.is_none() && let Some(at) = plain_stdout(vm) {
                let r = vm.io_write_line(crate::io::At::Root(at), s, true, a.top());
                vm.ec.roots.truncate(at);
                r?;
                continue;
            }
            if redirect.is_some() {
                vm.push_root(s);
                let nl = vm.new_string(b"\n".to_vec());
                vm.push_root(nl);
                let o = redirected(vm, "$stdout").unwrap_or(Value::NIL); // the GC moves objects: read again
                vm.push_root(o);
                let n = vm.ec.roots.len();
                let r = write_parts(vm, n - 1, n - 3, 2, a.top());
                vm.pop_root();
                vm.pop_root();
                vm.pop_root();
                r?;
                continue;
            }
            with_stdout(vm, |vm, io| crate::stdio::write_line(vm, io, s, true, a.top()))?;
        }
        // (as CRuby's: what `p` prints is out when it returns)
        if a.argc > 0 && let Some(at) = plain_stdout(vm) {
            let r = vm.io_flush(crate::io::At::Root(at), a.top());
            vm.ec.roots.truncate(at);
            r?;
        }
        match a.argc {
            0 => Ok(Value::NIL),
            1 => Ok(vm.arg(&a, 0)),
            n => {
                let all = (0..n).map(|i| vm.arg(&a, i)).collect();
                Ok(vm.new_array(all))
            }
        }
    });
    let send: Builtin = |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "no method name given");
        }
        if vm.has_refinements() {
            return crate::vm::refine::send(vm, a, true);
        }
        let name = vm.name_arg(&a, 0)?;
        let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_passing(vm.recv(&a), name, &args, &a)
    };
    vm.def(kernel, "send", -1, send);
    vm.def(ClassId::BASIC_OBJECT, "__send__", -1, send);
    vm.def(kernel, "public_send", -1, |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "no method name given");
        }
        let name = vm.name_arg(&a, 0)?;
        let recv = vm.recv(&a);
        let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
        match vm.lookup_entry(vm.class_of(recv), name) {
            Some((_, vis @ (Visibility::Private | Visibility::Protected), _)) => vm.method_missing(recv, name, &args, a.blk, a.kw, a.top(), Vm::missing_of(vis)),
            _ => vm.send_passing(recv, name, &args, &a),
        }
    });
    // The default (BasicObject's in CRuby): the error of the call that found no method.
    vm.def_private(ClassId::BASIC_OBJECT, "method_missing", -1, |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "no method name given");
        }
        let Kind::Symbol(name) = vm.arg(&a, 0).kind() else {
            return err(ClassId::ARGUMENT_ERROR, format!("method name must be a Symbol but {} is given", vm.class_name(vm.real_class(vm.class_of(vm.arg(&a, 0))))));
        };
        vm.missing_error_named(vm.recv(&a), name, vm.ec.missing_reason, a.top())
    });
    vm.def_private(kernel, "raise", -1, |vm, a| {
        let mut argc = a.argc;
        let mut has_cause = false;
        if a.kw && argc > 0 {
            let pairs: Vec<(Value, Value)> = vm.hash(vm.arg(&a, argc - 1)).map(|h| h.pairs().collect()).unwrap_or_default();
            if pairs.iter().any(|&(k, _)| k != Value::symbol(cause_sym())) {
                return err(ClassId::NOT_IMPLEMENTED_ERROR, "raise with keyword arguments other than cause:");
            }
            has_cause = !pairs.is_empty();
            argc -= 1;
        }
        if argc == 0 && has_cause {
            return raise_caused(vm, ClassId::ARGUMENT_ERROR, "only cause is given with no arguments", a.top());
        }
        let e = match argc {
            // `$!` again, or a RuntimeError ("unhandled exception", whose message CRuby leaves empty).
            0 if vm.errinfo() != Value::NIL => return Err(vm.error_from(vm.errinfo())),
            0 => return err(ClassId::RUNTIME_ERROR, ""),
            1 if vm.string_bytes(vm.arg(&a, 0)).is_some() => vm.send(Value::class(ClassId::RUNTIME_ERROR), intern("new"), &[vm.arg(&a, 0)], a.top())?,
            // What `exception` of the core does: `new` of a class, the object itself.
            1 | 2 if raises_by_new(vm, vm.arg(&a, 0)) => {
                let args: Vec<Value> = (1..argc).map(|i| vm.arg(&a, i)).collect();
                vm.send(vm.arg(&a, 0), intern("new"), &args, a.top())?
            }
            1 if vm.heap.is_a(vm.arg(&a, 0), HeapKind::Exception) && !vm.program_defines(vm.arg(&a, 0), intern("exception")) => vm.arg(&a, 0),
            1 | 2 => {
                vm.load_ext_for(intern("exception"), a.top())?;
                let e = if argc == 1 { check_funcall_arg(vm, &a, 0, "exception", |_| [])? } else { check_funcall_arg(vm, &a, 0, "exception", |vm| [vm.arg(&a, 1)])? };
                match e {
                    None => return raise_caused(vm, ClassId::TYPE_ERROR, "exception class/object expected", a.top()),
                    Some(e) if !vm.heap.is_a(e, HeapKind::Exception) => return raise_caused(vm, ClassId::TYPE_ERROR, "exception object expected", a.top()),
                    Some(e) => e,
                }
            }
            3 => {
                vm.load_ext_for(intern("exception"), a.top())?;
                let Some(e) = check_funcall_arg(vm, &a, 0, "exception", |vm| [vm.arg(&a, 1)])? else {
                    return raise_caused(vm, ClassId::TYPE_ERROR, "exception class/object expected", a.top());
                };
                if !vm.heap.is_a(e, HeapKind::Exception) {
                    return raise_caused(vm, ClassId::TYPE_ERROR, "exception object expected", a.top());
                }
                let bt = vm.arg(&a, 2);
                vm.push_root(e);
                let result = vm.send(e, intern("set_backtrace"), &[bt], a.top());
                let e = vm.pop_root();
                result?;
                if vm.arg(&a, 2) == Value::NIL && vm.get_ivar(e, backtrace_sym()) == Value::NIL {
                    // An explicit nil asks the raise to capture fresh frames.
                    vm.remove_ivar(e, backtrace_sym());
                    vm.remove_ivar(e, intern("__backtrace_locations"));
                    vm.heap.external_mut::<ExceptionData>(e).unwrap().backtrace.clear();
                }
                e
            }
            _ => return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..3)")),
        };
        if vm.heap.is_a(e, HeapKind::Exception) {
            // Read after the `new` above: a collection moves the objects.
            let cause = if has_cause { vm.hash(vm.arg(&a, argc)).and_then(|h| h.pairs().next()).map(|(_, v)| v) } else { None };
            if let Err((class, msg)) = set_cause(vm, e, cause) {
                return raise_caused(vm, class, msg, a.top());
            }
        }
        Err(vm.error_from(e))
    });
    // rb_equal: the same object, or `==`.
    let case_eq: Builtin = |vm, a| {
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        if s == o {
            return Ok(Value::TRUE);
        }
        Ok(Value::bool(vm.send(s, BinaryOp::Eq.sym(), &[o], a.top())?.truthy()))
    };
    for c in [kernel, ClassId::NIL_CLASS, ClassId::TRUE_CLASS, ClassId::FALSE_CLASS] {
        vm.def(c, "===", 1, case_eq);
    }
    vm.def(kernel, "extend", -1, |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
        }
        include_modules(vm, &a, vm.recv(&a), Mix::Extend)?;
        Ok(vm.recv(&a))
    });
    // self is the receiver; `def` defines in its singleton class (TypeError for an Integer, ...).
    vm.def(ClassId::BASIC_OBJECT, "instance_eval", -1, |vm, a| {
        if need_eval_block(&a)? {
            return crate::binding::string_eval_under(vm, &a, true);
        }
        let (s, c) = eval_target(vm, &a);
        vm.yield_under(&a, s, c, &[s])
    });
    vm.def(ClassId::BASIC_OBJECT, "instance_exec", -1, |vm, a| {
        need_exec_block(&a)?;
        let (s, c) = eval_target(vm, &a);
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.yield_under_kw(&a, s, c, &args, a.kw)
    });
    vm.def(kernel, "singleton_class", 0,|vm, a| Ok(Value::class(vm.singleton_class(vm.recv(&a))?)));
    vm.def(kernel, "singleton_methods", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        vm.load_ext_all(a.top())?;
        let all = a.argc == 0 || vm.arg(&a, 0).truthy();
        let names = singleton_methods(vm, vm.class_of(vm.recv(&a)), all);
        Ok(vm.new_array(names.into_iter().map(Value::symbol).collect()))
    });
    vm.def(kernel, "nil?", 0,|vm, a| Ok(Value::bool(vm.recv(&a) == Value::NIL)));
    vm.def(kernel, "class", 0, |vm, a| Ok(Value::class(vm.real_class(vm.class_of(vm.recv(&a))))));
    vm.def(kernel, "__cmpint", 2, |vm, a| {
        let c = vm.arg(&a, 0);
        if c == Value::NIL {
            return err(ClassId::ARGUMENT_ERROR, cmp_failed_msg(vm, vm.recv(&a), vm.arg(&a, 1)));
        }
        Ok(c)
    });
    let is_a: Builtin = |vm, a| match vm.arg(&a, 0).kind() {
        Kind::Class(c) => Ok(Value::bool(vm.subclass_of(vm.class_of(vm.recv(&a)), c))),
        _ => err(ClassId::TYPE_ERROR, "class or module required"),
    };
    vm.def(kernel, "is_a?", 1, is_a);
    vm.def(kernel, "kind_of?", 1, is_a);
    vm.def(kernel, "instance_of?", 1, |vm, a| match vm.arg(&a, 0).kind() {
        Kind::Class(c) => Ok(Value::bool(vm.real_class(vm.class_of(vm.recv(&a))) == c)),
        _ => err(ClassId::TYPE_ERROR, "class or module required"),
    });
    vm.def(kernel, "respond_to?", -1, |vm, a| {
        if !(1..=2).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        }
        let name = match vm.arg(&a, 0).kind() {
            Kind::Symbol(s) => s,
            _ => {
                vm.str_arg(&a, 0)?;
                vm.name_arg(&a, 0)?
            }
        };
        let all = a.argc == 2 && vm.arg(&a, 1).truthy();
        if vm.lookup_entry(vm.class_of(vm.recv(&a)), name).is_none() {
            vm.load_ext_for(name, a.top())?;
            vm.load_stubbed(vm.recv(&a), name, a.top())?;
        }
        if vm.lookup_entry(vm.class_of(vm.recv(&a)), name).is_some_and(|(m, vis, _)| (all || vis == Visibility::Public) && !vm.cext.is_unimplemented(m)) {
            return Ok(Value::TRUE);
        }
        // Not found or not visible: as CRuby's basic_obj_respond_to, ask respond_to_missing?.
        // A BasicObject subclass has none: false.
        let Some(m) = vm.lookup(vm.class_of(vm.recv(&a)), intern("respond_to_missing?")) else { return Ok(Value::FALSE) };
        let r = vm.call(m, vm.recv(&a), &[Value::symbol(name), Value::bool(all)], NO_BLOCK, a.top())?;
        Ok(Value::bool(r.truthy()))
    });
    vm.def_private(kernel, "respond_to_missing?", 2, |_, _| Ok(Value::FALSE));
    vm.def(kernel, "to_s", 0, |vm, a| {
        let s = vm.recv(&a);
        let text = if s == vm.main { "main".to_string() } else { addr_to_s(vm, s) };
        Ok(vm.new_formatted(text))
    });
    vm.def(kernel, "inspect", 0, |vm, a| {
        let s = vm.recv(&a);
        if s == vm.main {
            return Ok(vm.new_formatted("main".into()));
        }
        let text = object_inspect(vm, s, a.top())?;
        Ok(vm.new_formatted(text))
    });
    vm.def(kernel, "instance_variable_get", 1, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        Ok(vm.get_ivar(vm.recv(&a), name))
    });
    vm.def(kernel, "instance_variables", 0, |vm, a| {
        let names = vm.ivar_names(vm.recv(&a)).into_iter().map(Value::symbol).collect();
        Ok(vm.new_array(names))
    });
    vm.def(kernel, "instance_variable_defined?", 1, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        Ok(Value::bool(vm.ivar_names(vm.recv(&a)).contains(&name)))
    });
    vm.def(kernel, "instance_variable_set", 2, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        let v = vm.arg(&a, 1);
        vm.set_ivar(vm.recv(&a), name, v)?;
        Ok(v)
    });
    vm.def(kernel, "remove_instance_variable", 1, |vm, a| {
        let (recv, name) = (vm.recv(&a), vm.name_arg(&a, 0)?);
        vm.check_frozen(recv)?;
        match vm.remove_ivar(recv, name) {
            Some(v) => Ok(v),
            None => err_named(ClassId::NAME_ERROR, format!("instance variable {} not defined", name.name()), name, recv),
        }
    });
    vm.def(kernel, "freeze", 0, |vm, a| {
        let r = vm.recv(&a);
        vm.freeze(r);
        Ok(r)
    });
    vm.def(kernel, "frozen?", 0, |vm, a| Ok(Value::bool(vm.is_frozen(vm.recv(&a)))));
    // For the mutators written in Ruby: raises FrozenError (with the receiver) before they do anything.
    vm.def_private(kernel, "__check_frozen", 0, |vm, a| vm.recv_mut(&a));
    vm.def_private(kernel, "initialize_copy", 1, |vm, a| Ok(vm.recv(&a)));
    vm.def(kernel, "dup", 0, |vm, a| dup_with(vm, a, Some(crate::insn::INITIALIZE_DUP)));
    vm.def_private(kernel, "__copy0", 0, |vm, a| dup_with(vm, a, None));
    vm.def_private(kernel, "initialize_dup", 1, |vm, a| {
        let r = vm.recv(&a);
        vm.send(r, crate::insn::INITIALIZE_COPY, &[vm.arg(&a, 0)], a.top())?;
        Ok(vm.recv(&a))
    });
    vm.def(kernel, "clone", -1, |vm, a| crate::structs::late_load(vm, a, "Kernel", "clone"));
    vm.def(kernel, "hash", 0, |vm, a| {
        // Array#hash itself is not the recursion-checked walk: its elements are (CRuby's rb_ary_hash).
        let h = if vm.array(vm.recv(&a)).is_some() { vm.array_hash(vm.recv(&a), a.top())? } else { vm.key_hash(vm.recv(&a), a.top())? };
        Ok(Value::fixnum((h >> 2) as i64).unwrap())
    });
    let object_id: Builtin = |vm, a| {
        let s = vm.recv(&a);
        Ok(vm.new_integer_i128(match s.kind() {
            Kind::Fixnum => 2 * s.as_fixnum() as i128 + 1,
            Kind::Object => 8 * vm.heap.identity(s) as i128,
            _ => (s.raw() as i64 >> 1) as i128,
        }))
    };
    vm.def(kernel, "object_id", 0, object_id);
    vm.def(ClassId::BASIC_OBJECT, "__id__", 0, object_id);
    vm.def_private(kernel, "loop", 0, |vm, a| {
        if a.blk == NO_BLOCK {
            let inf = vm.new_float(f64::INFINITY);
            return enumerator(vm, &a, "loop", inf);
        }
        loop {
            match vm.yield_block(&a, &[]) {
                // StopIteration (an Enumerator's `next` at its end) ends it, `loop` returns its `result`.
                Err(e) if e.jump.is_none() && vm.subclass_of(e.class, ClassId::STOP_ITERATION) => {
                    // (as at the end of a `rescue`: docs/interrupts.md)
                    return vm.taken(e.exception_obj().map_or(Value::NIL, |x| vm.get_ivar(x, intern("@result"))));
                }
                r => r?,
            };
        }
    });
    vm.def(ClassId::STOP_ITERATION, "result", 0, |vm, a| Ok(vm.get_ivar(vm.recv(&a), intern("@result"))));
    let then: Builtin = |vm, a| {
        need_block(&a, "then")?;
        let s = vm.recv(&a);
        vm.yield_block(&a, &[s])
    };
    vm.def(kernel, "then", 0, then);
    vm.def(kernel, "yield_self", 0, then);
    vm.def(kernel, "tap", 0, |vm, a| {
        need_block(&a, "tap")?;
        let s = vm.recv(&a);
        vm.yield_block(&a, &[s])?;
        Ok(vm.recv(&a))
    });

    // BasicObject's (CRuby's): what an instance of `class X < BasicObject` has.
    let basic = ClassId::BASIC_OBJECT;
    vm.def_private(basic, "initialize", 0, |_, _| Ok(Value::NIL));
    vm.def(basic, "==", 1, |vm, a| equal(vm, &a));
    vm.def(basic, "equal?", 1, |vm, a| Ok(Value::bool(vm.recv(&a) == vm.arg(&a, 0))));
    vm.def(ClassId::KERNEL, "eql?", 1, |vm, a| Ok(Value::bool(vm.recv(&a) == vm.arg(&a, 0))));
    vm.def(basic, "!=", 1, |vm, a| {
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        let eq = vm.send(s, BinaryOp::Eq.sym(), &[o], a.top())?;
        Ok(Value::bool(!eq.truthy()))
    });
    vm.def(basic, "!", 0, |vm, a| Ok(Value::bool(!vm.recv(&a).truthy())));

    let nil = ClassId::NIL_CLASS;
    // Frozen as CRuby master's (a new String each time there; the same one in CRuby).
    vm.def(nil, "to_s", 0, |vm, _| {
        let s = vm.new_ascii(b"");
        vm.freeze(s);
        Ok(s)
    });
    vm.def(nil, "inspect", 0, |vm, _| Ok(vm.new_ascii(b"nil")));
    vm.def(nil, "to_i", 0, |_, _| Ok(Value::fixnum(0).unwrap()));
    vm.def(nil, "to_a", 0, |vm, _| Ok(vm.new_array(Vec::new())));
    vm.def(nil, "to_f", 0, |vm, _| Ok(vm.new_float(0.0)));
    // Kernel#<=> (rb_obj_cmp): 0 when the same object or `==`, else nil.  Met again for the same pair
    // (Comparable#== with no own <=>): nil, as CRuby's recursion guard in Comparable#== gives false
    vm.def(ClassId::KERNEL, "<=>", 1, |vm, a| {
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        if s == o {
            return Ok(Value::fixnum(0).unwrap());
        }
        if rec_enter(vm, Rec::ObjCmp, s, o) {
            return Ok(Value::NIL);
        }
        let eq = vm.send(s, intern("=="), &[o], a.top());
        rec_leave(vm);
        Ok(if eq?.truthy() { Value::fixnum(0).unwrap() } else { Value::NIL })
    });
    for (class, name) in [(ClassId::TRUE_CLASS, "true"), (ClassId::FALSE_CLASS, "false")] {
        // Frozen, as CRuby master's (to_s and inspect are the same method there).
        let f: Builtin = if name == "true" {
            |vm, _| {
                let s = vm.new_ascii(b"true");
                vm.freeze(s);
                Ok(s)
            }
        } else {
            |vm, _| {
                let s = vm.new_ascii(b"false");
                vm.freeze(s);
                Ok(s)
            }
        };
        vm.def(class, "to_s", 0, f);
        vm.def(class, "inspect", 0, f);
    }
    // `&` `|` `^` take any object, by truthiness
    vm.def(ClassId::TRUE_CLASS, "&", 1, |vm, a| Ok(Value::bool(vm.arg(&a, 0).truthy())));
    vm.def(ClassId::TRUE_CLASS, "|", 1, |_, _| Ok(Value::TRUE));
    vm.def(ClassId::TRUE_CLASS, "^", 1, |vm, a| Ok(Value::bool(!vm.arg(&a, 0).truthy())));
    for c in [ClassId::FALSE_CLASS, ClassId::NIL_CLASS] {
        vm.def(c, "&", 1, |_, _| Ok(Value::FALSE));
        vm.def(c, "|", 1, |vm, a| Ok(Value::bool(vm.arg(&a, 0).truthy())));
        vm.def(c, "^", 1, |vm, a| Ok(Value::bool(vm.arg(&a, 0).truthy())));
    }
    let symbol = ClassId::SYMBOL;
    // (its own: it does not ask a redefined `==`)
    vm.def(symbol, "===", 1, |vm, a| Ok(Value::bool(vm.recv(&a) == vm.arg(&a, 0))));
    vm.def(symbol, "to_sym", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(symbol, "to_s", 0, |vm, a| {
        let Kind::Symbol(s) = vm.recv(&a).kind() else { unreachable!() };
        let n = vm.symbol_string(s);
        vm.freeze(n);
        Ok(n)
    });
    // Frozen, but a new String each time (CRuby gives back the same one).
    vm.def(symbol, "name", 0, |vm, a| {
        let Kind::Symbol(s) = vm.recv(&a).kind() else { unreachable!() };
        let n = vm.symbol_string(s);
        vm.freeze(n);
        Ok(n)
    });
    vm.def(symbol, "inspect", 0, |vm, a| {
        let Kind::Symbol(s) = vm.recv(&a).kind() else { unreachable!() };
        if let Some((b, e)) = s.raw() {
            let r = vm.inspect_enc();
            return Ok(vm.new_text(format!(":{}", string_inspect(Str { b: &b, tag: Tag::new(e, CR_UNKNOWN) }, r))));
        }
        let text = symbol_inspect(&s.name());
        // (a quoted one is what String#inspect gives)
        if text.starts_with(":\"") {
            let e = vm.inspect_enc();
            return Ok(vm.new_str(text.into_bytes(), e));
        }
        Ok(vm.new_text(text))
    });
    // Their own `==` (identity), as CRuby: a module mixed into Object must not come before it
    for c in [symbol, ClassId::NIL_CLASS, ClassId::TRUE_CLASS, ClassId::FALSE_CLASS] {
        vm.def(c, "==", 1, |vm, a| Ok(Value::bool(vm.recv(&a) == vm.arg(&a, 0))));
    }
    vm.def(symbol, "<=>", 1, |vm, a| {
        let (Kind::Symbol(s), Kind::Symbol(o)) = (vm.recv(&a).kind(), vm.arg(&a, 0).kind()) else { return Ok(Value::NIL) };
        let (x, y) = (sym_own(s), sym_own(o));
        Ok(Value::fixnum(crate::enc::compare(x.str(), y.str()) as i64).unwrap())
    });
    vm.def(symbol, "size", 0, |vm, a| {
        let Kind::Symbol(s) = vm.recv(&a).kind() else { unreachable!() };
        Ok(Value::fixnum(sym_own(s).str().count() as i64).unwrap())
    });
}

/// A Symbol's name as a String's bytes.
pub(crate) fn sym_own(s: Sym) -> crate::strings::Own {
    match s.raw() {
        Some((b, e)) => crate::strings::Own { b, tag: Tag::new(e, CR_UNKNOWN) },
        None => { let n = s.name(); crate::strings::Own { tag: if n.is_ascii() { Tag::ASCII } else { Tag::new(Enc::UTF8, CR_VALID) }, b: n.into_bytes() } }
    }
}

fn classes(vm: &mut Vm) {
    // No instances by `new`, and `respond_to?(:new)` is false (json asks a `decimal_class`).
    for c in [ClassId::INTEGER, ClassId::FLOAT, ClassId::SYMBOL, ClassId::NIL_CLASS, ClassId::TRUE_CLASS, ClassId::FALSE_CLASS, ClassId::METHOD, ClassId::UNBOUND_METHOD, ClassId::MATCH_DATA] {
        let meta = vm.classes[c.0 as usize].meta.expect("a class's singleton class");
        vm.methods.insert((meta, crate::insn::NEW), Method::Undef);
    }
    let module = ClassId::MODULE;
    vm.def(module, "include", -1, |vm, a| {
        include_modules(vm, &a, vm.recv(&a), Mix::Include)?;
        Ok(vm.recv(&a))
    });
    // `class_eval` passes the module, `class_exec` its arguments; a String is binding.rs's.
    let class_eval: Builtin = |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        if need_eval_block(&a)? {
            return crate::binding::string_eval_under(vm, &a, false);
        }
        vm.yield_under(&a, Value::class(c), c, &[Value::class(c)])
    };
    let class_exec: Builtin = |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        need_exec_block(&a)?;
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.yield_under_kw(&a, Value::class(c), c, &args, a.kw)
    };
    for (name, f) in [("class_eval", class_eval), ("module_eval", class_eval), ("class_exec", class_exec), ("module_exec", class_exec)] {
        vm.def(module, name, -1, f);
    }
    vm.def(module, "prepend", -1, |vm, a| {
        include_modules(vm, &a, vm.recv(&a), Mix::Prepend)?;
        Ok(vm.recv(&a))
    });
    vm.def_private(module, "append_features", 1, APPEND);
    vm.def_private(module, "prepend_features", 1, PREPEND);
    vm.def_private(module, "extend_object", 1, EXTEND);
    for name in [APPEND_FEATURES, PREPEND_FEATURES, EXTEND_OBJECT] {
        vm.methods.insert((ClassId::CLASS, name), Method::Undef);
    }
    for name in ["included", "extended", "prepended", "method_added", "method_removed", "method_undefined", "const_added"] {
        vm.def_private(module, name, 1, crate::vm::nop_hook);
    }
    for name in ["singleton_method_added", "singleton_method_removed", "singleton_method_undefined"] {
        vm.def_private(ClassId::BASIC_OBJECT, name, 1, crate::vm::nop_hook);
    }
    vm.def_private(ClassId::CLASS, crate::vm::INHERITED, 1, crate::vm::nop_hook);
    vm.def(module, "ancestors", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let all = vm.ancestor_list(c).into_iter().map(Value::class).collect();
        Ok(vm.new_array(all))
    });
    vm.def(module, "included_modules", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let all = vm.ancestor_list(c).into_iter().filter(|m| vm.classes[m.0 as usize].is_module).map(Value::class).collect();
        Ok(vm.new_array(all))
    });
    vm.def(module, "<=>", 1, |vm, a| {
        let (Kind::Class(c), Kind::Class(o)) = (vm.recv(&a).kind(), vm.arg(&a, 0).kind()) else { return Ok(Value::NIL) };
        Ok(match mod_order(vm, c, o) { Some(n) => Value::fixnum(n).unwrap(), None => Value::NIL })
    });
    vm.def(module, "<", 1, |vm, a| mod_rel(vm, &a, false, false));
    vm.def(module, "<=", 1, |vm, a| mod_rel(vm, &a, true, false));
    vm.def(module, ">", 1, |vm, a| mod_rel(vm, &a, false, true));
    vm.def(module, ">=", 1, |vm, a| mod_rel(vm, &a, true, true));
    vm.def(module, "include?", 1, |vm, a| {
        let (Kind::Class(c), Kind::Class(m)) = (vm.recv(&a).kind(), vm.arg(&a, 0).kind()) else { return Ok(Value::FALSE) };
        Ok(Value::bool(c != m && vm.classes[m.0 as usize].is_module && vm.subclass_of(c, m)))
    });
    vm.def(module, "singleton_class?", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        Ok(Value::bool(vm.classes[c.0 as usize].is_singleton))
    });
    // (its own, whatever Kernel's becomes)
    vm.def(module, "==", 1, |vm, a| Ok(Value::bool(vm.recv(&a) == vm.arg(&a, 0))));
    vm.def(module, "===", 1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        Ok(Value::bool(vm.subclass_of(vm.class_of(vm.arg(&a, 0)), c)))
    });
    vm.def(module, "name", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        // (a singleton class has the name `inspect` shows, but Module#name is nil)
        if vm.classes[c.0 as usize].is_singleton {
            return Ok(Value::NIL);
        }
        if vm.class_name(c).is_empty() { Ok(Value::NIL) } else { Ok(vm.class_text(c)) }
    });
    // A class with no name yet (`Struct.new(...)` before `X = `) shows as `#<Class:0x...>`.
    let to_s: Builtin = |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        if let Some(s) = vm.refinement_inspect(c) {
            return Ok(vm.new_string(s.into_bytes()));
        }
        Ok(vm.class_text(c))
    };
    vm.def(module, "to_s", 0, to_s);
    vm.def(module, "inspect", 0, to_s);
    // `attr :a, true` (deprecated) is attr_accessor, `attr :a, false` attr_reader.
    vm.def(module, "attr", -1, |vm, mut a| {
        let writer = a.argc == 2 && matches!(vm.arg(&a, 1).kind(), Kind::True | Kind::False);
        if !writer {
            return attr(vm, &a, true, false);
        }
        vm.warn_deprecated("optional boolean argument is obsoleted".into(), a.top())?;
        let both = vm.arg(&a, 1).truthy();
        a.argc = 1;
        attr(vm, &a, true, both)
    });
    vm.def(module, "attr_reader", -1, |vm, a| attr(vm, &a, true, false));
    vm.def(module, "attr_writer", -1, |vm, a| attr(vm, &a, false, true));
    vm.def(module, "attr_accessor", -1, |vm, a| attr(vm, &a, true, true));
    vm.def(module, "undef_method", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        for i in 0..a.argc {
            let name = vm.name_arg(&a, i)?;
            vm.undef_method(c, name, a.top())?;
        }
        Ok(vm.recv(&a))
    });
    vm.def(module, "remove_method", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        vm.check_class_frozen(c)?;
        for i in 0..a.argc {
            let name = vm.name_arg(&a, i)?;
            vm.load_late_for(name, a.top())?;
            if !vm.methods.contains_key(&(c, name)) {
                vm.load_ext_for(name, a.top())?;
            }
            let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
            match vm.methods.get(&(c, name)) {
                Some(Method::Undef | Method::ZSuper) | None => return err(ClassId::NAME_ERROR, format!("method '{}' not defined in {}", name.name(), vm.class_label(c))),
                Some(_) => {
                    vm.methods.remove(&(c, name));
                    vm.visibility.remove(&(c, name));
                    if vm.classes[ClassId::KERNEL.0 as usize].meta == Some(c) {
                        vm.kernel_gone.push(name);
                    }
                    vm.methods_changed(Some(name));
                    vm.method_hook(c, name, METHOD_REMOVED, a.top())?;
                }
            }
        }
        Ok(vm.recv(&a))
    });
    vm.def(module, "method_defined?", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        if !(1..=3).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..3)", a.argc));
        }
        let name = vm.name_arg(&a, 0)?;
        if a.argc == 2 && !vm.arg(&a, 1).truthy() {
            if !matches!(vm.methods.get(&(c, name)), Some(m) if !matches!(m, Method::Undef)) {
                vm.load_ext_for(name, a.top())?;
            }
            let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
            let own = match vm.methods.get(&(c, name)) {
                None | Some(Method::Undef) => false,
                Some(_) => vm.visibility.get(&(c, name)).copied().unwrap_or(Visibility::Public) != Visibility::Private,
            };
            return Ok(Value::bool(own));
        }
        if vm.lookup_entry(c, name).is_none() {
            vm.load_ext_for(name, a.top())?;
        }
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        Ok(Value::bool(vm.lookup_entry(c, name).is_some_and(|(_, vis, _)| vis != Visibility::Private)))
    });
    // `inherit` false looks at the class's own method table only (CRuby's check_definition).
    fn defined_with(vm: &mut Vm, a: &Args, want: Visibility) -> Result<Value> {
        let Kind::Class(c) = vm.recv(a).kind() else { unreachable!() };
        if !(1..=2).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        }
        let name = vm.name_arg(a, 0)?;
        let inherit = a.argc < 2 || vm.arg(a, 1).truthy();
        if (inherit && vm.lookup_entry(c, name).is_none()) || (!inherit && !vm.methods.contains_key(&(c, name))) {
            vm.load_ext_for(name, a.top())?;
        }
        let Kind::Class(c) = vm.recv(a).kind() else { unreachable!() };
        let vis = if inherit {
            vm.lookup_entry(c, name).map(|(_, v, _)| v)
        } else {
            match vm.methods.get(&(c, name)) {
                None | Some(Method::Undef) => None,
                Some(_) => Some(vm.visibility.get(&(c, name)).copied().unwrap_or(Visibility::Public)),
            }
        };
        Ok(Value::bool(vis == Some(want)))
    }
    vm.def(module, "public_method_defined?", -1, |vm, a| defined_with(vm, &a, Visibility::Public));
    vm.def(module, "private_method_defined?", -1, |vm, a| defined_with(vm, &a, Visibility::Private));
    vm.def(module, "protected_method_defined?", -1, |vm, a| defined_with(vm, &a, Visibility::Protected));
    vm.def(module, "alias_method", 2, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let (new, old) = (vm.name_arg(&a, 0)?, vm.name_arg(&a, 1)?);
        vm.alias_method(c, new, old, a.top())?;
        Ok(Value::symbol(new))
    });
    vm.def_private(module, "public", -1, |vm, a| visibility(vm, &a, Visibility::Public));
    vm.def_private(module, "private", -1, |vm, a| visibility(vm, &a, Visibility::Private));
    vm.def_private(module, "protected", -1, |vm, a| visibility(vm, &a, Visibility::Protected));
    vm.def(module, "public_class_method", -1, |vm, a| class_method_visibility(vm, &a, Visibility::Public));
    vm.def(module, "private_class_method", -1, |vm, a| class_method_visibility(vm, &a, Visibility::Private));
    vm.def_private(module, "module_function", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        if a.argc == 0 {
            vm.set_default_visibility(vm.caller_home(), DefaultVisibility::ModuleFunction);
            return Ok(Value::NIL);
        }
        for name in visibility_names(vm, &a)? {
            let Some(m) = vm.lookup(c, name) else {
                return err(ClassId::NAME_ERROR, format!("undefined method '{}' for module '{}'", name.name(), vm.class_display(c)));
            };
            vm.module_function(c, name, m, a.top())?;
            vm.set_visibility(c, name, Visibility::Private, a.top())?;
        }
        Ok(visibility_result(vm, &a))
    });
    // A class has no `module_function`.
    vm.methods.insert((ClassId::CLASS, intern("module_function")), Method::Undef);

    let class = ClassId::CLASS;
    vm.def(class, "superclass", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        Ok(vm.classes[c.0 as usize].superclass.map_or(Value::NIL, Value::class))
    });
    vm.def(class, "subclasses", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        // In creation order (as CRuby master); singleton classes are not listed.
        let subs = (0..vm.classes.len()).filter(|&i| {
            let k = &vm.classes[i];
            k.superclass == Some(c) && !k.is_singleton && !k.is_module
        });
        let subs: Vec<Value> = subs.map(|i| Value::class(ClassId(i as u32))).collect();
        Ok(vm.new_array(subs))
    });
    vm.def(class, "new", -1, class_new);
    vm.def(class, "allocate", 0, class_allocate);
    let module_meta = vm.singleton_class(Value::class(module)).expect("Module's singleton class");
    vm.methods.insert((module_meta, intern("allocate")), Method::Undef);
    let class_meta = vm.singleton_class(Value::class(class)).expect("Class's singleton class");
    vm.def(class_meta, "allocate", 0, |vm, a| if vm.recv(&a) == Value::class(ClassId::CLASS) { err(ClassId::TYPE_ERROR, "allocator undefined for Class") } else { class_allocate(vm, a) });
    vm.def(class, "attached_object", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        if !vm.classes[c.0 as usize].is_singleton {
            return err(ClassId::TYPE_ERROR, format!("'{}' is not a singleton class", vm.class_display(c)));
        }
        match vm.attached_object(c) {
            Some(v) => Ok(v),
            // (CRuby's singleton class keeps its object)
            None => err(ClassId::NOT_IMPLEMENTED_ERROR, "attached_object of a singleton class whose object is gone"),
        }
    });
    vm.def_private(module, "initialize", 0, |vm, a| {
        if a.blk != NO_BLOCK
            && let Kind::Class(c) = vm.recv(&a).kind()
        {
            return vm.yield_under(&a, Value::class(c), c, &[Value::class(c)]);
        }
        Ok(Value::NIL)
    });
}

/// Kernel#singleton_methods of an object of class `c`: the public and protected methods of its
/// singleton class, and (`all`) of the modules it includes and of the singleton classes it
/// inherits (a class's superclasses' class methods), as CRuby's rb_obj_singleton_methods.  In
/// the order the names were first interned (CRuby: the method tables' order).
fn singleton_methods(vm: &Vm, mut c: ClassId, all: bool) -> Vec<Sym> {
    let mut owners = Vec::new();
    while vm.classes[c.0 as usize].is_singleton {
        owners.push(c);
        if !all {
            break;
        }
        owners.extend(vm.classes[c.0 as usize].includes.iter().chain(&vm.classes[c.0 as usize].prepends).copied());
        match vm.classes[c.0 as usize].superclass {
            Some(s) => c = s,
            None => break,
        }
    }
    let mut names: Vec<Sym> = vm
        .methods
        .iter()
        .filter(|&(&(k, mid), m)| owners.contains(&k) && !matches!(m, Method::Undef | Method::ZSuper) && vm.visibility.get(&(k, mid)) != Some(&Visibility::Private))
        .map(|(&(_, mid), _)| mid)
        .collect();
    names.sort_by_key(|s| s.0);
    names.dedup();
    names
}

/// `class_eval` / `instance_eval`: a block, or (true) a String with a file and a line.
fn need_eval_block(a: &Args) -> Result<bool> {
    match (a.argc, a.blk) {
        (0, NO_BLOCK) => err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1..3)"),
        (0, _) => Ok(false),
        (n, NO_BLOCK) if n <= 3 => Ok(true),
        (n, NO_BLOCK) => err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {n}, expected 1..3)")),
        (n, _) => err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {n}, expected 0)")),
    }
}

fn need_exec_block(a: &Args) -> Result<()> { if a.blk == NO_BLOCK { err(ClassId::LOCAL_JUMP_ERROR, "no block given") } else { Ok(()) } }

/// The self and the class `def` defines in of `instance_eval` / `instance_exec` (CRuby's
/// singleton_class_for_eval): the receiver's singleton class, or none for one that cannot have
/// one (`def` raises).
fn eval_target(vm: &mut Vm, a: &Args) -> (Value, ClassId) {
    let s = vm.recv(a);
    let c = vm.singleton_class(s).unwrap_or(NO_CLASS);
    (s, c)
}

#[derive(Clone, Copy, PartialEq)]
enum Mix {
    Include,
    /// `include` into a singleton class.
    Extend,
    Prepend,
}

/// `include` (`prepend`, `extend`) the modules that are the arguments into `c`, each followed by
/// its hook (`included(c)`, `prepended(c)`, `extended(obj)`) as CRuby's.
fn include_modules(vm: &mut Vm, a: &Args, to: Value, mix: Mix) -> Result<()> {
    if mix != Mix::Extend && matches!(to.kind(), Kind::Class(c) if vm.refined_class(c).is_some()) {
        return err(ClassId::TYPE_ERROR, format!("Refinement#{} has been removed", if mix == Mix::Prepend { "prepend" } else { "include" }));
    }
    if a.argc == 0 {
        return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
    }
    for i in 0..a.argc {
        let m = vm.arg(a, i);
        if !matches!(m.kind(), Kind::Class(k) if vm.classes[k.0 as usize].is_module) {
            return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Module)", operand_name(vm, m)));
        }
        if matches!(m.kind(), Kind::Class(k) if vm.refined_class(k).is_some()) {
            return err(ClassId::TYPE_ERROR, match mix {
                Mix::Include => "Cannot include refinement",
                Mix::Prepend => "Cannot prepend refinement",
                Mix::Extend => "Cannot extend object with refinement",
            });
        }
    }
    // The last first, so that the first comes first in the ancestors (as CRuby).
    for i in (0..a.argc).rev() {
        let Kind::Class(m) = vm.arg(a, i).kind() else { unreachable!() };
        let (through, own, hook) = match mix {
            Mix::Include => (APPEND_FEATURES, APPEND, "included"),
            Mix::Prepend => (PREPEND_FEATURES, PREPEND, "prepended"),
            Mix::Extend => (EXTEND_OBJECT, EXTEND, "extended"),
        };
        // (a program's `append_features` and the like is asked for once it has defined one somewhere)
        if vm.hooked(through) && !matches!(vm.lookup(vm.class_of(Value::class(m)), through), Some(Method::Builtin(f, ..)) if std::ptr::fn_addr_eq(f, own)) {
            vm.send(Value::class(m), through, &[vm.recv(a)], a.top())?;
        } else {
            mix_module(vm, m, vm.recv(a), mix)?;
        }
        vm.hook(Value::class(m), hook, vm.recv(a), a.top())?;
    }
    Ok(())
}

/// `Module#append_features`, `prepend_features` (into the class or module `to`), `extend_object`.
fn mix_module(vm: &mut Vm, m: ClassId, to: Value, mix: Mix) -> Result<()> {
    let c = match to.kind() {
        _ if mix == Mix::Extend => vm.singleton_class(to)?,
        Kind::Class(c) => c,
        _ => return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Class)", operand_name(vm, to))),
    };
    vm.check_class_frozen(c)?;
    vm.mix_in(c, m, mix == Mix::Prepend)
}

const APPEND: Builtin = |vm, a| mix_builtin(vm, a, Mix::Include);
const PREPEND: Builtin = |vm, a| mix_builtin(vm, a, Mix::Prepend);
const EXTEND: Builtin = |vm, a| mix_builtin(vm, a, Mix::Extend);

fn mix_builtin(vm: &mut Vm, a: Args, mix: Mix) -> Result {
    let Kind::Class(m) = vm.recv(&a).kind() else { unreachable!() };
    if !vm.classes[m.0 as usize].is_module {
        return err(ClassId::TYPE_ERROR, "wrong argument type Class (expected Module)");
    }
    mix_module(vm, m, vm.arg(&a, 0), mix)?;
    Ok(if mix == Mix::Extend { vm.arg(&a, 0) } else { vm.recv(&a) })
}

/// Class#new: an instance of the receiver, then `initialize`.
pub(crate) fn class_new(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
    if c == ClassId::CLASS || c == ClassId::MODULE {
        return new_class_object(vm, a, c == ClassId::MODULE);
    }
    if vm.classes[c.0 as usize].is_singleton {
        return err(ClassId::TYPE_ERROR, "can't create instance of singleton class");
    }
    let kind = match class_alloc_kind(vm, c) {
        Some(k) => k,
        None => return new_data(vm, c, a),
    };
    // A plain object in line, the other kinds a call (binary_trees: +0.5 % instructions with all in line).
    let obj = if kind == HeapKind::Plain { vm.new_object(c) } else { new_of_kind(vm, c, kind) };
    // The arguments, without a `Vec` for a few (a `malloc` and a `free` a `new`).
    let mut few = [Value::NIL; 6];
    let many: Vec<Value>;
    let args: &[Value] = if a.argc <= few.len() {
        for (i, x) in few[..a.argc].iter_mut().enumerate() {
            *x = vm.arg(&a, i);
        }
        &few[..a.argc]
    } else {
        many = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        &many
    };
    vm.push_root(obj);
    let r = vm.send_passing(obj, crate::insn::INITIALIZE, args, &a);
    let obj = vm.pop_root();
        r?;
        Ok(obj)
}

/// `alloc_kind` through `Class::alloc` (binary_trees: the walks were ≈1,080 instructions a `new`).
#[inline]
pub(crate) fn class_alloc_kind(vm: &mut Vm, c: ClassId) -> Option<HeapKind> {
    if let Some(k) = vm.classes[c.0 as usize].alloc {
        return k;
    }
    let k = alloc_kind(vm, c);
    vm.classes[c.0 as usize].alloc = Some(k);
    k
}

/// The class whose instances an instance of `c` is made like.  `String.dup` is not a subclass of String: `dup_class` left the class it copied in a hidden ivar.
pub(crate) fn alloc_base(vm: &Vm, c: ClassId) -> ClassId {
    let key = crate::insn::ALLOC_LIKE;
    let mut k = Some(c);
    while let Some(x) = k {
        if let Some((_, v)) = vm.classes[x.0 as usize].ivars.iter().find(|(n, _)| *n == key) {
            if let Kind::Class(b) = v.kind() {
                return b;
            }
        }
        k = vm.classes[x.0 as usize].superclass;
    }
    c
}

/// The kind of a new instance of `c` (`Class#new`, `Class#allocate`); `None` for the classes that have no instances to make,
/// and for those with a C extension's allocator (`cext::alloc_func`).
fn alloc_kind(vm: &Vm, c: ClassId) -> Option<HeapKind> {
    let b = alloc_base(vm, c);
    if crate::cext::alloc_func(vm, b).is_some() {
        return None;
    }
    Some(if vm.subclass_of(b, ClassId::EXCEPTION) {
        HeapKind::Exception
    } else if vm.subclass_of(b, ClassId::STRING) {
        HeapKind::String
    } else if vm.subclass_of(b, ClassId::ARRAY) {
        HeapKind::Array
    } else if vm.subclass_of(b, ClassId::HASH) {
        HeapKind::Hash
    } else if vm.subclass_of(b, crate::io::class_named(vm, "IO")) {
        HeapKind::Io
    } else if vm.subclass_of(b, ClassId::REGEXP) {
        HeapKind::Regexp
    } else if [ClassId::INTEGER, ClassId::FLOAT, ClassId::SYMBOL, ClassId::NIL_CLASS, ClassId::TRUE_CLASS, ClassId::FALSE_CLASS, ClassId::CLASS, ClassId::MODULE, ClassId::RANGE, ClassId::METHOD, ClassId::UNBOUND_METHOD, ClassId::MATCH_DATA, ClassId::PROC].iter().any(|&k| vm.subclass_of(b, k)) {
        return None;
    } else {
        HeapKind::Plain
    })
}

/// `Class#new` of a class with a C extension's allocator, or with no instances to make.
#[cold]
#[inline(never)]
fn new_data(vm: &mut Vm, c: ClassId, a: Args) -> Result {
    if vm.subclass_of(c, ClassId::MODULE) {
        return new_module_of(vm, a, c);
    }
    // (`Class.instance_method(:new)` bound to them: `Proc.new` and `Regexp.new` are others)
    if vm.subclass_of(c, ClassId::REGEXP) {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, "Class#new bound to Regexp is not implemented");
    }
    if vm.subclass_of(c, ClassId::PROC) {
        return err(ClassId::TYPE_ERROR, format!("allocator undefined for {}", vm.class_display(c)));
    }
    match crate::cext::alloc_func(vm, c) {
        None => return err(ClassId::NO_METHOD_ERROR, format!("undefined method 'new' for class {}", vm.class_display(c))),
        Some(0) => return err(ClassId::TYPE_ERROR, format!("allocator undefined for {}", vm.class_display(c))),
        Some(_) => {}
    }
    let obj = crate::cext::allocate(vm, c, a.top())?;
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.push_root(obj);
    let r = vm.send_passing(obj, crate::insn::INITIALIZE, &args, &a);
    let obj = vm.pop_root();
    r.map(|_| obj)
}

/// An empty instance of `c` of `kind` (from `alloc_kind`).
#[inline(never)]
fn new_of_kind(vm: &mut Vm, c: ClassId, kind: HeapKind) -> Value {
    match kind {
        HeapKind::Exception => {
            let data = ExceptionData { msg: vm.class_display(c), enc: Enc::US_ASCII, raw: None, backtrace: Vec::new(), jump: None };
            vm.new_exception(c, data, &[])
        }
        HeapKind::String => vm.new_string_tagged(c, b"", Tag::BINARY),
        HeapKind::Array => vm.new_array_of(c, Vec::new()),
        HeapKind::Hash => vm.new_external(c, RHash::default()),
        HeapKind::Io => vm.new_external(c, crate::io::IoData::default()),
        HeapKind::Regexp => crate::regexp::allocate(vm, c),
        HeapKind::Plain => vm.new_object(c),
        _ => unreachable!("alloc_kind gives no {kind:?}"),
    }
}

/// `Class#allocate`: an instance without `initialize`; the classes with no allocator are TypeErrors as CRuby's.
pub(crate) fn class_allocate(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
    if vm.classes[c.0 as usize].is_singleton {
        return err(ClassId::TYPE_ERROR, "can't create instance of singleton class");
    }
    if crate::cext::alloc_func(vm, c).is_some_and(|f| f != 0) {
        return crate::cext::allocate(vm, c, a.top());
    }
    // These have an allocator in CRuby, but need a payload that garuby does not make without arguments.
    if [ClassId::CLASS, ClassId::RANGE, ClassId::FIBER].iter().any(|&b| vm.subclass_of(c, b)) {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("{}.allocate is not implemented", vm.class_name(c)));
    }
    // Binding: `vm.binding_class` is OBJECT until its first `binding` call.
    let binding = vm.binding_class != ClassId::OBJECT && vm.subclass_of(c, vm.binding_class);
    let Some(kind) = class_alloc_kind(vm, c).filter(|_| !vm.subclass_of(c, ClassId::PROC) && !binding) else {
        return err(ClassId::TYPE_ERROR, format!("allocator undefined for {}", vm.class_name(c)));
    };
    Ok(new_of_kind(vm, c, kind))
}

/// `K.new` of a subclass K of Module.
#[cold]
#[inline(never)]
fn new_module_of(vm: &mut Vm, a: Args, k: ClassId) -> Result {
    let m = Value::class(vm.new_module_of(k));
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_passing(m, crate::insn::INITIALIZE, &args, &a)?;
    Ok(m)
}

/// `Class.new(superclass = Object) { |c| }` and `Module.new { |m| }`: a class or module with no
/// name until a constant gets it; the block runs with it as self and as where `def` defines.
fn new_class_object(vm: &mut Vm, a: Args, module: bool) -> Result {
    let max = if module { 0 } else { 1 };
    if a.argc > max {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected {})", a.argc, if module { "0" } else { "0..1" }));
    }
    let c = if module {
        vm.new_anon_module()
    } else {
        let sup = if a.argc == 1 { vm.arg(&a, 0) } else { Value::class(ClassId::OBJECT) };
        match sup.kind() {
            Kind::Class(s) if vm.classes[s.0 as usize].is_singleton => return err(ClassId::TYPE_ERROR, "can't make subclass of singleton class"),
            Kind::Class(ClassId::CLASS) => return err(ClassId::TYPE_ERROR, "can't make subclass of Class"),
            Kind::Class(s) if !vm.classes[s.0 as usize].is_module => {
                let c = vm.new_anon_class(s);
                vm.hook(sup, crate::vm::INHERITED, Value::class(c), a.top())?;
                c
            }
            _ => return err(ClassId::TYPE_ERROR, format!("superclass must be an instance of Class (given an instance of {})", vm.class_display(vm.real_class(vm.class_of(sup))))),
        }
    };
    if a.blk != NO_BLOCK {
        vm.yield_under(&a, Value::class(c), c, &[Value::class(c)])?;
    }
    Ok(Value::class(c))
}

/// attr_reader / attr_writer / attr_accessor: of the default visibility of the caller (as `def`).
fn attr(vm: &mut Vm, a: &Args, reader: bool, writer: bool) -> Result {
    let Kind::Class(c) = vm.recv(a).kind() else { unreachable!() };
    let vis = match vm.default_visibility(vm.caller_home()) {
        DefaultVisibility::Of(v) => v,
        DefaultVisibility::ModuleFunction => Visibility::Private,
    };
    let at = vm.frame_places(false).first().map_or((0, 0), |p| p.at);
    let mut defined = Vec::with_capacity(a.argc * (reader as usize + writer as usize));
    for i in 0..a.argc {
        let name = vm.name_arg(a, i)?.name();
        let ivar = intern(&format!("@{name}"));
        if reader {
            let mid = intern(&name);
            vm.attr_locs.insert((c, mid), at);
            vm.set_method(c, mid, Method::AttrReader(ivar), vis);
            vm.method_added(c, mid, a.top())?;
            defined.push(Value::symbol(mid));
        }
        if writer {
            let mid = intern(&format!("{name}="));
            vm.attr_locs.insert((c, mid), at);
            vm.set_method(c, mid, Method::AttrWriter(ivar), vis);
            vm.method_added(c, mid, a.top())?;
            defined.push(Value::symbol(mid));
        }
    }
    Ok(vm.new_array(defined))
}

/// The names `private` and the others are given: Symbols or Strings, or one Array of them.
fn visibility_names(vm: &mut Vm, a: &Args) -> Result<Vec<Sym>> {
    if a.argc == 1
        && let Some(names) = vm.array(vm.arg(a, 0))
    {
        return names.to_vec().into_iter().map(|n| name_of(vm, n)).collect();
    }
    (0..a.argc).map(|i| vm.name_arg(a, i)).collect()
}

fn name_of(vm: &mut Vm, v: Value) -> Result<Sym> {
    match v.kind() {
        Kind::Symbol(s) => Ok(s),
        _ if vm.str(v).is_some() => {
            // (looked up, not made: a broken US-ASCII one is no name)
            if vm.heap.coderange(v) == CR_BROKEN {
                return vm.broken_name(v);
            }
            vm.intern_string(v)
        }
        _ => err(ClassId::TYPE_ERROR, format!("{} is not a symbol nor a string", inspect_plain(vm, v))),
    }
}

/// What `private` and the others return: nil, the name, or an Array of the names.
fn visibility_result(vm: &mut Vm, a: &Args) -> Value {
    match a.argc {
        0 => Value::NIL,
        1 => vm.arg(a, 0),
        n => {
            let names = (0..n).map(|i| vm.arg(a, i)).collect();
            vm.new_array(names)
        }
    }
}

/// Module#public / private / protected: without arguments, the default visibility of the
/// caller's class body; with names, of those methods.
fn visibility(vm: &mut Vm, a: &Args, vis: Visibility) -> Result {
    let Kind::Class(c) = vm.recv(a).kind() else { unreachable!() };
    visibility_in(vm, a, c, vis)
}

/// `visibility` of the class `c` (also main's `public` / `private`: of Object).
pub(crate) fn visibility_in(vm: &mut Vm, a: &Args, c: ClassId, vis: Visibility) -> Result {
    if a.argc == 0 {
        vm.set_default_visibility(vm.caller_home(), DefaultVisibility::Of(vis));
        return Ok(Value::NIL);
    }
    for name in visibility_names(vm, a)? {
        vm.set_visibility(c, name, vis, a.top())?;
    }
    Ok(visibility_result(vm, a))
}

/// Module#public_class_method / private_class_method: the methods of the singleton class.
fn class_method_visibility(vm: &mut Vm, a: &Args, vis: Visibility) -> Result {
    let recv = vm.recv(a);
    let meta = vm.singleton_class(recv)?;
    for name in visibility_names(vm, a)? {
        vm.set_visibility(meta, name, vis, a.top())?;
    }
    Ok(vm.recv(a))
}

fn integer(vm: &mut Vm) {
    let int = ClassId::INTEGER;
    vm.def(int, "+", 1, |vm, a| int_arith(vm, &a, "+", i64::checked_add));
    vm.def(int, "-", 1, |vm, a| int_arith(vm, &a, "-", i64::checked_sub));
    vm.def(int, "*", 1, |vm, a| int_arith(vm, &a, "*", i64::checked_mul));
    vm.def(int, "/", 1, |vm, a| int_arith(vm, &a, "/", |x, y| Some(floor_div(x, y))));
    vm.def(int, "%", 1, |vm, a| int_arith(vm, &a, "%", |x, y| Some(x - floor_div(x, y) * y)));
    vm.def(int, "-@", 0, |vm, a| int_unary(vm, &a, "-@", |n| -n));
    vm.def(int, "<", 1, |vm, a| int_cmp(vm, &a, "<", Ordering::is_lt));
    vm.def(int, "<=", 1, |vm, a| int_cmp(vm, &a, "<=", Ordering::is_le));
    vm.def(int, ">", 1, |vm, a| int_cmp(vm, &a, ">", Ordering::is_gt));
    vm.def(int, ">=", 1, |vm, a| int_cmp(vm, &a, ">=", Ordering::is_ge));
    vm.def(int, "<=>", 1, |vm, a| {
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        Ok(if s.both_fixnum(o) {
            Value::fixnum(s.fix_cmp(o) as i64).unwrap()
        } else if vm.is_integer(o) {
            return crate::bignum::binop(vm, &a, "<=>");
        } else if let Some(f) = vm.float_of(o) {
            crate::float::cmp_any_int_float(vm, s, f).map_or(Value::NIL, |c| Value::fixnum(c as i64).unwrap())
        } else {
            return coerce_op(vm, &a, "<=>").unwrap_or(Ok(Value::NIL));
        })
    });
    vm.def(int, "succ", 0, |vm, a| int_unary(vm, &a, "succ", |n| n + 1));
    vm.def(int, "next", 0, |vm, a| int_unary(vm, &a, "next", |n| n + 1));
    vm.def(int, "pred", 0, |vm, a| int_unary(vm, &a, "pred", |n| n - 1));
    vm.def(int, "abs", 0, |vm, a| int_unary(vm, &a, "abs", i128::abs));
    vm.def(int, "even?", 0, |vm, a| int_pred(vm, &a, "even?", |n| n % 2 == 0));
    vm.def(int, "odd?", 0, |vm, a| int_pred(vm, &a, "odd?", |n| n % 2 != 0));
    vm.def(int, "zero?", 0, |vm, a| int_pred(vm, &a, "zero?", |n| n == 0));
    vm.def(int, "positive?", 0, |vm, a| int_pred(vm, &a, "positive?", |n| n > 0));
    vm.def(int, "negative?", 0, |vm, a| int_pred(vm, &a, "negative?", |n| n < 0));
    vm.def(int, "to_i", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(int, "to_int", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(ClassId::NUMERIC, "integer?", 0, |_, _| Ok(Value::FALSE));
    vm.def(int, "integer?", 0, |_, _| Ok(Value::TRUE));
    vm.def(int, "**", 1, |vm, a| {
        let (s, e) = (vm.recv(&a), vm.arg(&a, 0));
        if let Some(f) = vm.float_of(e) {
            return crate::float::arith(vm, "**", vm.num_of(s).unwrap(), f, a.top());
        }
        if (e.is_fixnum() && e.as_fixnum() < 0) || vm.bignum_of(e).is_some_and(|b| b.neg) {
            // A Rational, as CRuby's.
            let r = vm.send(s, intern("to_r"), &[], a.top())?;
            return vm.send(r, intern("**"), &[vm.arg(&a, 0)], a.top());
        }
        if !vm.is_integer(e) {
            if let Some(r) = coerce_op(vm, &a, "**") {
                return r;
            }
            return coerce_failed(vm, &a, "Integer");
        }
        if let Some(v) = (s.both_fixnum(e)).then(|| u32::try_from(e.as_fixnum()).ok().and_then(|e| s.as_fixnum().checked_pow(e))).flatten().and_then(Value::fixnum) {
            return Ok(v);
        }
        crate::bignum::binop(vm, &a, "**")
    });
    let to_s: Builtin = |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let base = if a.argc == 1 { num2int(vm, &a, 0)? } else { 10 };
        if !(2..=36).contains(&base) {
            return err(ClassId::ARGUMENT_ERROR, format!("invalid radix {base}"));
        }
        let n = vm.recv(&a);
        if base == 10 && n.is_fixnum() {
            return Ok(vm.new_decimal(n.as_fixnum()));
        }
        let text = if n.is_fixnum() { radix(n.as_fixnum(), base as u32) } else { crate::bignum::to_s(vm, n, base as u32) };
        Ok(vm.new_ascii(text))
    };
    vm.def(int, "chr", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let r = vm.recv(&a);
        let n = if r.is_fixnum() { u32::try_from(r.as_fixnum()).ok() } else { None };
        let Some(c) = n else {
            return err(ClassId::RANGE_ERROR, if r.is_fixnum() { format!("{} out of char range", r.as_fixnum()) } else { "bignum out of char range".into() });
        };
        if a.argc == 0 {
            if c < 0x80 {
                return Ok(vm.new_ascii([c as u8]));
            }
            if c < 0x100 {
                return Ok(vm.new_str(vec![c as u8], Enc::BINARY));
            }
            // (`Encoding.default_internal`, if there is one)
            let Some(e) = vm.default_internal else { return err(ClassId::RANGE_ERROR, format!("{c} out of char range")) };
            let b = crate::strings::chr(c, e)?;
            return Ok(vm.new_str(b, e));
        }
        let e = to_enc(vm, vm.arg(&a, 0), a.top())?;
        let b = crate::strings::chr(c, e)?;
        Ok(vm.new_str(b, e))
    });
    // autoload is not implemented, so nothing is ever registered.
    vm.def(ClassId::MODULE, "autoload?", -1, |_vm, _a| Ok(Value::NIL));
    vm.def_private(ClassId::KERNEL, "autoload?", -1, |_vm, _a| Ok(Value::NIL));
    vm.def(int, "to_s", -1, to_s);
    vm.def(int, "inspect", -1, to_s);
    vm.def(int, "times", 0, |vm, a| {
        let r = vm.recv(&a);
        // A Bignum receiver: the count never gets there (but a `break`).
        let n = if r.is_fixnum() { r.as_fixnum() } else if vm.bignum_of(r).unwrap().neg { 0 } else { i64::MAX };
        if a.blk == NO_BLOCK {
            let n = if r.is_fixnum() || n == 0 { Value::fixnum(n.max(0)).unwrap() } else { r };
            return enumerator(vm, &a, "times", n);
        }
        let mut i = 0;
        if let Some(mut c) = vm.block_call(&a) {
            while i < n {
                vm.block_yield(&mut c, &a, Value::fixnum(i).unwrap())?;
                i += 1;
            }
            return Ok(vm.recv(&a));
        }
        while i < n {
            vm.yield_block(&a, &[Value::fixnum(i).unwrap()])?;
            i += 1;
        }
        Ok(vm.recv(&a))
    });
    vm.def(int, "upto", 1, |vm, a| count(vm, &a, 1));
    vm.def(int, "downto", 1, |vm, a| count(vm, &a, -1));
}

/// `Kernel#dup` with the hook `initialize_dup`; `__copy0` (None) installs the singleton class before late.rb calls initialize_clone.
fn dup_with(vm: &mut Vm, a: Args, hook: Option<Sym>) -> Result {
    let r = vm.recv(&a);
    if !r.is_object() {
        return if let Kind::Class(c) = r.kind() { dup_class(vm, c, hook.is_some(), a.top()) } else { Ok(r) };
    }
    let class = vm.real_class(vm.heap.class(r));
    if crate::cext::alloc_func(vm, class) == Some(0) {
        return err(ClassId::TYPE_ERROR, format!("allocator undefined for {}", vm.class_display(class)));
    }
    // What a constructor is handed is a root of its allocation; `r` is read again after it.
    let copy = match vm.heap.kind(r) {
        HeapKind::Plain => vm.new_object(class),
        HeapKind::Array => {
            let elements = vm.array(r).unwrap().to_vec();
            vm.new_array_of(class, elements)
        }
        HeapKind::Hash => {
            let hash = vm.hash(r).unwrap().clone();
            vm.new_external(class, hash)
        }
        HeapKind::String => {
            let n = vm.heap.string(r).unwrap().len();
            vm.new_string_part(class, r, 0, n, true)
        }
        HeapKind::Range => {
            let (b, e, x) = vm.heap.range(r).unwrap();
            vm.new_range(class, b, e, x)
        }
        HeapKind::Float | HeapKind::Bignum => return Ok(r),
        HeapKind::Exception => {
            let d = vm.heap.external::<ExceptionData>(r).unwrap();
            let d = ExceptionData { msg: d.msg.clone(), enc: d.enc, raw: d.raw.clone(), backtrace: d.backtrace.clone(), jump: None };
            vm.new_exception(class, d, &[])
        }
        HeapKind::Proc => {
            let d = *vm.heap.proc(r).unwrap();
            let p = vm.new_proc(d);
            vm.heap.set_class(p, class);
            p
        }
        // The same environment: a new local of one (`local_variable_set`, eval) is a new layer of its own.
        HeapKind::Binding => {
            let d = *vm.heap.binding(r).unwrap();
            vm.new_binding(class, d)
        }
        HeapKind::Io => vm.new_external(class, crate::io::IoData::default()),
        HeapKind::Data if crate::cext::alloc_func(vm, class).is_some_and(|f| f != 0) => crate::cext::allocate(vm, class, a.top())?,
        _ => match crate::regexp::dup(vm, r, class) {
            Some(c) => c,
            None => return err(ClassId::TYPE_ERROR, format!("can't dup {}", vm.class_name(class))),
        },
    };
    vm.heap.copy_slots(vm.recv(&a), copy);
    let copy = match hook {
        // The builtins change nothing more: they are not called.
        Some(_) if vm.copies_plainly(class) => copy,
        Some(h) => {
            vm.push_root(copy);
            let r = vm.send(copy, h, &[vm.recv(&a)], a.top());
            let copy = vm.pop_root();
            r?;
            copy
        }
        None => {
            let from = vm.heap.class(vm.recv(&a));
            if vm.classes[from.0 as usize].is_singleton {
                let to = vm.singleton_class(copy)?;
                copy_class_contents(vm, from, to);
                copy_metaclasses(vm, from, to)?;
            }
            copy
        }
    };
    Ok(copy)
}

fn string(vm: &mut Vm) {
    let string = ClassId::STRING;
    // String.new(str = "", encoding: nil, capacity: nil); `alloc_body` made it empty and BINARY.
    vm.def(string, "initialize", -1, |vm, a| {
        let argc = keyword_args(vm, &a, &["encoding", "capacity"])?;
        if argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
        }
        if a.kw {
            let cap = keyword_arg(vm, &a, "capacity");
            if cap != Value::NIL && !vm.is_integer(cap) {
                return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", operand_name(vm, cap)));
            }
        }
        if argc == 1 {
            vm.recv_mut(&a)?;
            let o = crate::strings::own_arg(vm, &a, 0)?;
            let s = vm.recv_mut(&a)?;
            crate::strings::set(vm, s, o.b, o.tag);
        }
        let e = keyword_arg(vm, &a, "encoding");
        if a.kw && e != Value::NIL {
            let e = to_enc(vm, e, a.top())?;
            let s = vm.recv_mut(&a)?;
            vm.heap.set_tag(s, Tag::new(e, CR_UNKNOWN));
        }
        Ok(Value::NIL)
    });
    // One of the class itself without instance variables: no hook (rb_str_dup_m).
    vm.def(string, "dup", 0, |vm, a| {
        let r = vm.recv(&a);
        if vm.heap.class(r) == ClassId::STRING && !vm.heap.has_side(r) {
            let n = vm.string_bytes(r).unwrap().len();
            return Ok(vm.new_string_part(ClassId::STRING, r, 0, n, true));
        }
        dup_with(vm, a, Some(crate::insn::INITIALIZE_DUP))
    });
    // (the bytes of the other, as `replace`)
    vm.def_private(string, "initialize_copy", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let o = crate::strings::own_arg(vm, &a, 0)?;
        let r = vm.recv_mut(&a)?;
        crate::strings::set(vm, r, o.b, o.tag);
        Ok(r)
    });
    let itself: Builtin = |vm, a| Ok(vm.recv(&a));
    vm.def(string, "to_s", 0, itself);
    vm.def(string, "to_str", 0, itself);
    vm.def(string, "inspect", 0, |vm, a| {
        let e = vm.inspect_enc();
        let text = string_inspect(vm.recv_str(&a), e);
        let tag = if text.is_ascii() { CR_ASCII } else { CR_UNKNOWN };
        Ok(vm.new_string_tagged(ClassId::STRING, text.as_bytes(), Tag::new(e, tag)))
    });
    let to_sym: Builtin = |vm, a| Ok(Value::symbol(vm.intern_string(vm.recv(&a))?));
    vm.def(string, "to_sym", 0, to_sym);
    vm.def(string, "intern", 0, to_sym);
    // Kernel#Integer(str): decimal or 0x / 0b / 0o / 0 prefixed, `_` between digits; no Float, no base.
    vm.def_private(ClassId::KERNEL, "Integer", -1, |vm, a| {
        // A base, `exception:`, or a wrong argument count: kinteger.rb.
        if a.argc != 1 || a.kw {
            return integer_slow(vm, &a);
        }
        let x = vm.arg(&a, 0);
        if x.is_fixnum() {
            return Ok(x);
        }
        let Some(b) = vm.string_bytes(x) else {
            if x == Value::NIL {
                return err(ClassId::TYPE_ERROR, "can't convert nil into Integer");
            }
            // rb_Integer: `to_int`, then `to_i`
            for name in ["to_int", "to_i"] {
                if let Some(m) = vm.lookup(vm.class_of(x), intern(name)) {
                    return vm.call(m, x, &[], NO_BLOCK, a.top());
                }
            }
            return err(ClassId::TYPE_ERROR, format!("can't convert {} into Integer", operand_name(vm, x)));
        };
        let text = String::from_utf8_lossy(b).into_owned();
        crate::strings::must_ascii(vm, x, a.top())?;
        let t = text.trim_matches(|c: char| c.is_ascii_whitespace());
        let (neg, t) = match t.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, t.strip_prefix('+').unwrap_or(t)),
        };
        let lower = t.to_ascii_lowercase();
        let (radix, digits) = match lower.get(..2) {
            Some("0x") => (16, &lower[2..]),
            Some("0b") => (2, &lower[2..]),
            Some("0o") => (8, &lower[2..]),
            _ if lower.len() > 1 && lower.starts_with('0') => (8, &lower[1..]),
            _ => (10, &lower[..]),
        };
        if digits.is_empty() || digits.starts_with(['_', '-', '+']) || digits.ends_with('_') || digits.contains("__") {
            return integer_retry(vm, &a);
        }
        match crate::bigint::BigInt::parse(&digits.replace('_', ""), radix) {
            Some(n) => Ok(vm.new_integer(if neg { n.neg() } else { n })),
            None => integer_retry(vm, &a),
        }
    });
    // Kernel#String: `to_str`, then `to_s` (CRuby's rb_String).
    // Array(x): x itself, x.to_ary, x.to_a, or [x]; nil is [].
    vm.def_private(ClassId::KERNEL, "Array", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        if vm.array(x).is_some() {
            return Ok(x);
        }
        if x != Value::NIL {
            if let Some(r) = vm.check_array_type(x, a.top())? {
                return Ok(r);
            }
        }
        let v = if x == Value::NIL { Vec::new() } else { vm.splat_to_a(vm.arg(&a, 0), a.top())? };
        Ok(vm.new_array(v))
    });
    vm.def_private(ClassId::KERNEL, "String", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        if vm.string_bytes(x).is_some() {
            return Ok(x);
        }
        let c = vm.class_name(vm.real_class(vm.class_of(x))).to_string();
        for (name, nil_ok) in [("to_str", true), ("to_s", false)] {
            // read again: the to_str call before may have moved it
            let x = vm.arg(&a, 0);
            let Some(m) = vm.lookup(vm.class_of(x), intern(name)) else { continue };
            let r = vm.call(m, x, &[], NO_BLOCK, a.top())?;
            if vm.string_bytes(r).is_some() {
                return Ok(r);
            }
            if nil_ok && r == Value::NIL {
                continue;
            }
            return err(ClassId::TYPE_ERROR, format!("can't convert {c} into String ({c}#{name} gives {})", operand_name(vm, r)));
        }
        err(ClassId::TYPE_ERROR, format!("can't convert {c} into String"))
    });
    for name in ["Integer", "Array", "String"] {
        let m = vm.lookup(ClassId::KERNEL, intern(name)).expect("Kernel conversion function");
        vm.module_function(ClassId::KERNEL, intern(name), m, 0).expect("no hook at boot");
    }
    vm.def(string, "to_i", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let base = if a.argc == 1 { int_at(vm, &a, 0)? } else { 10 };
        if base != 0 && !(2..=36).contains(&base) {
            return err(ClassId::ARGUMENT_ERROR, format!("invalid radix {base}"));
        }
        crate::strings::must_ascii(vm, vm.recv(&a), a.top())?;
        let s = String::from_utf8_lossy(vm.string_bytes(vm.recv(&a)).unwrap()).into_owned();
        let t = s.trim_start();
        let (neg, t) = match t.as_bytes().first() {
            Some(b'-') => (true, &t[1..]),
            Some(b'+') => (false, &t[1..]),
            _ => (false, t),
        };
        // A prefix that matches the base is skipped (`"0x1f".to_i(16)`).
        let low = t.to_ascii_lowercase();
        // Base 0 takes the prefix's.
        let (base, t) = match (base, low.get(..2)) {
            (0 | 16, Some("0x")) => (16, &t[2..]),
            (0 | 2, Some("0b")) => (2, &t[2..]),
            (0 | 8, Some("0o")) => (8, &t[2..]),
            (0 | 10, Some("0d")) => (10, &t[2..]),
            (0, _) if low.starts_with('0') => (8, t),
            (0, _) => (10, t),
            _ => (base, t),
        };
        // (a single `_` may be between two digits)
        let mut digits = String::new();
        let digit = |c: &u8| (*c as char).to_digit(36).is_some_and(|d| (d as i64) < base);
        let b = t.as_bytes();
        for (i, c) in b.iter().enumerate() {
            if digit(c) {
                digits.push(*c as char);
            } else if *c != b'_' || i == 0 || b[i - 1] == b'_' || !b.get(i + 1).is_some_and(digit) {
                break;
            }
        }
        match crate::bigint::BigInt::parse(&digits, base as u32) {
            Some(n) => Ok(vm.new_integer(if neg { n.neg() } else { n })),
            None => Ok(Value::fixnum(0).unwrap()),
        }
    });
    let size: Builtin = |vm, a| Ok(Value::fixnum(vm.str_size(vm.recv(&a)) as i64).unwrap());
    vm.def(string, "size", 0, size);
    vm.def(string, "length", 0, size);
    vm.def(string, "bytesize", 0, |vm, a| Ok(Value::fixnum(vm.string_bytes(vm.recv(&a)).unwrap().len() as i64).unwrap()));
    vm.def(string, "getbyte", 1, |vm, a| {
        let i = vm.arg(&a, 0);
        if !i.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
        }
        let b = vm.string_bytes(vm.recv(&a)).unwrap();
        let i = i.as_fixnum();
        let i = if i < 0 { i + b.len() as i64 } else { i };
        Ok(usize::try_from(i).ok().and_then(|i| b.get(i)).map_or(Value::NIL, |&c| Value::fixnum(c as i64).unwrap()))
    });
    // byteslice(start, len) / byteslice(start) / byteslice(range); the pieces are not checked as characters.
    vm.def(string, "byteslice", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        // (a `to_int` may change the receiver: the length is read after it)
        let len_of = |vm: &Vm| vm.string_bytes(vm.recv(&a)).unwrap().len() as i64;
        let a0 = vm.arg(&a, 0);
        let (start, len) = if a.argc == 2 {
            (num2long(vm, &a, 0)?, num2long(vm, &a, 1)?)
        } else if a.argc == 1 && let Some((b, _, excl)) = vm.heap.range(a0) {
            let end = |vm: &mut Vm, v: Value| if v.is_fixnum() { Ok(v.as_fixnum()) } else { int_at_value(vm, v, a.top()) };
            let s = if b == Value::NIL { 0 } else { end(vm, b)? };
            let Some((_, e, _)) = vm.heap.range(vm.arg(&a, 0)) else { unreachable!() };
            let e = if e == Value::NIL { None } else { Some(end(vm, e)?) };
            let n = len_of(vm);
            let s = if s < 0 { s + n } else { s };
            if s < 0 {
                return Ok(Value::NIL);
            }
            let e = match e {
                None => n,
                Some(e) => { let e = if e < 0 { e + n } else { e }; if excl { e } else { e.saturating_add(1) } }
            };
            (s, e.saturating_sub(s).max(0))
        } else if a.argc == 1 {
            let s = num2long(vm, &a, 0)?;
            let n = len_of(vm);
            let s = if s < 0 { s + n } else { s };
            if s < 0 || s >= n {
                return Ok(Value::NIL);
            }
            (s, 1)
        } else {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        };
        let n = len_of(vm);
        let start = if start < 0 { start + n } else { start };
        if start < 0 || start > n || len < 0 {
            return Ok(Value::NIL);
        }
        let (start, end) = (start as usize, start.saturating_add(len).min(n) as usize);
        // (what is known of a UTF-8 text stays known if the cut is between characters: a scan by pieces)
        let s = vm.recv_str(&a);
        let head = |i: usize| s.b.get(i).is_none_or(|c| c & 0xc0 != 0x80);
        let chars = s.enc() == Enc::UTF8 && head(start) && head(end) || (start, end) == (0, s.b.len());
        Ok(vm.new_string_part(ClassId::STRING, vm.recv(&a), start, end, chars))
    });
    vm.def(string, "empty?", 0, |vm, a| Ok(Value::bool(vm.string_bytes(vm.recv(&a)).unwrap().is_empty())));
    fn eql(vm: &mut Vm, a: Args) -> Result {
        Ok(Value::bool(vm.str(vm.arg(&a, 0)).is_some_and(|o| crate::enc::equal(vm.recv_str(&a), o))))
    }
    // What is no String but has `to_str` is asked `==` itself (rb_str_equal).
    let eq: Builtin = |vm, a| {
        let x = vm.arg(&a, 0);
        if vm.string_bytes(x).is_none() && vm.responds_to(x, intern("to_str"), a.top())? {
            let v = vm.send(vm.arg(&a, 0), BinaryOp::Eq.sym(), &[vm.recv(&a)], a.top())?;
            return Ok(Value::bool(v.truthy()));
        }
        eql(vm, a)
    };
    vm.def(string, "==", 1, eq);
    vm.def(string, "===", 1, eq);
    vm.def(string, "eql?", 1, eql);
    vm.def(string, "<=>", 1, |vm, a| {
        let mut other = vm.arg(&a, 0);
        if vm.string_bytes(other).is_none() && vm.lookup(vm.class_of(other), intern("to_str")).is_some() {
            other = vm.send(other, intern("to_str"), &[], a.top())?;
        }
        let Some(o) = vm.str(other) else { return Ok(Value::NIL) };
        Ok(Value::fixnum(crate::enc::compare(vm.recv_str(&a), o) as i64).unwrap())
    });
    vm.def(string, "+", 1, |vm, a| {
        let o = str_value_at(vm, &a, 0)?;
        let r = vm.recv(&a);
        let e = vm.enc_check(r, o, a.top())?;
        let (x, y) = (vm.heap.tag(r), vm.heap.tag(o));
        let cr = if x.valid() && y.valid() { x.cr() & y.cr() } else { CR_UNKNOWN };
        Ok(vm.new_string_sum(r, o, Tag::new(e, cr)))
    });
    vm.def(string, "*", 1, |vm, a| {
        let n = num2long(vm, &a, 0)?;
        if n < 0 {
            return err(ClassId::ARGUMENT_ERROR, "negative argument");
        }
        // CRuby: "argument too big" when the length overflows a long; below that, a size garuby will not allocate
        let len = vm.string_bytes(vm.recv(&a)).unwrap().len() as i64;
        if len > 0 && n > i64::MAX / len {
            return err(ClassId::ARGUMENT_ERROR, "argument too big");
        }
        if len * n > crate::array::MAX_ALLOC_ELEMS {
            return err(ClassId::ARGUMENT_ERROR, "string size too big");
        }
        let total = (len * n) as usize;
        let s = vm.new_string_with_capacity(total);
        if total > 0 {
            let tag = vm.heap.tag(vm.recv(&a));
            vm.heap.string_append(s, vm.recv(&a), tag);
            vm.with_string(s, |b| {
                while b.len() < total {
                    b.repeat_front(b.len().min(total - b.len()));
                }
            });
        }
        let tag = vm.heap.tag(vm.recv(&a)).part();
        vm.heap.set_tag(s, tag);
        Ok(s)
    });
    // The codepoint `x` (an Integer) after the text `out` (rb_str_concat): a byte over 127 makes a US-ASCII one BINARY.
    fn push_code(out: &mut Builder, x: Value, broken: impl Fn() -> bool) -> Result<()> {
        if !x.is_fixnum() {
            return err(ClassId::RANGE_ERROR, "bignum out of char range");
        }
        let n = x.as_fixnum();
        let Some(c) = u32::try_from(n).ok() else { return err(ClassId::RANGE_ERROR, format!("{n} out of char range")) };
        let e = out.tag.enc();
        if e == Enc::BINARY || e == Enc::US_ASCII && c > 127 {
            let Ok(b) = u8::try_from(c) else { return err(ClassId::RANGE_ERROR, format!("{c} out of char range")) };
            out.b.push(b);
            out.tag = if c < 0x80 && out.tag.ascii() {
                Tag::new(e, CR_ASCII)
            } else if e == Enc::US_ASCII && broken() {
                // (a broken one stays as it is, as in CRuby)
                Tag::new(e, CR_BROKEN)
            } else {
                Tag::new(Enc::BINARY, CR_VALID)
            };
            return Ok(());
        }
        let b = crate::strings::chr(c, e)?;
        out.b.extend_from_slice(&b);
        // (known: it stays known, or a loop of them would count the whole text at each)
        let one = if c < 0x80 { CR_ASCII } else { e.scan(&b) };
        out.tag = Tag::new(e, if out.tag.valid() && one & CR_VALID != 0 && e.ascii_compat() { out.tag.cr() & one } else { CR_UNKNOWN });
        Ok(())
    }
    // `s << x`
    fn push_value(vm: &mut Vm, a: &Args, i: usize) -> Result {
        let x = vm.arg(a, i);
        if vm.is_integer(x) {
            let t = vm.heap.tag(vm.recv(a));
            let mut out = Builder { b: Vec::new(), tag: t };
            push_code(&mut out, x, || vm.heap.coderange(vm.recv(a)) == CR_BROKEN)?;
            let s = vm.recv_mut(a)?;
            vm.with_string(s, |bytes| bytes.extend_from_slice(&out.b));
            vm.heap.set_tag(s, out.tag);
            return Ok(s);
        }
        let x = str_value_at(vm, a, i)?;
        // (a `to_str` may have frozen it)
        let s = vm.recv_mut(a)?;
        vm.string_concat(s, x, a.top())?;
        Ok(vm.recv(a))
    }
    vm.def(string, "<<", 1, |vm, a| {
        vm.recv_mut(&a)?;
        push_value(vm, &a, 0)
    });
    vm.def(string, "concat", -1, |vm, a| {
        vm.recv_mut(&a)?;
        if a.argc == 1 {
            return push_value(vm, &a, 0);
        }
        // Each piece is appended after all are read (`s.concat(s, s)` appends the original twice).
        let mut all = Builder::new(vm.recv_str(&a).enc());
        for i in 0..a.argc {
            let x = vm.arg(&a, i);
            if vm.is_integer(x) {
                push_code(&mut all, x, || false)?;
            } else {
                let x = str_value_at(vm, &a, i)?;
                crate::strings::add(vm, &mut all, x, a.top())?;
            }
        }
        let s = vm.recv_mut(&a)?;
        match crate::enc::append_tag(vm.str(s).unwrap(), all.str()) {
            Some(tag) => {
                vm.with_string(s, |bytes| bytes.extend_from_slice(&all.b));
                vm.heap.set_tag(s, tag);
                Ok(s)
            }
            None => vm.incompatible(vm.heap.tag(s).enc(), all.tag.enc(), a.top()),
        }
    });
    // +s: s if it is not frozen, else an unfrozen copy.  -s: s if it is frozen, else a frozen copy
    // (CRuby gives an interned String; there is no table of them here).
    fn plus_minus(vm: &mut Vm, a: &Args, frozen: bool) -> Result {
        let s = vm.recv(a);
        if vm.is_frozen(s) == frozen {
            return Ok(s);
        }
        let c = vm.new_string_part(ClassId::STRING, s, 0, vm.string_bytes(s).unwrap().len(), true);
        if frozen {
            vm.freeze(c);
        }
        Ok(c)
    }
    vm.def(string, "+@", 0, |vm, a| plus_minus(vm, &a, false));
    vm.def(string, "-@", 0, |vm, a| plus_minus(vm, &a, true));
    vm.def(string, "dedup", 0, |vm, a| plus_minus(vm, &a, true));
    // upcase / downcase / capitalize / swapcase and their bang forms (nil when nothing changed).
    for (name, kind) in [("upcase", 0u8), ("downcase", 1), ("capitalize", 2), ("swapcase", 3)] {
        let f: Builtin = match kind {
            0 => |vm, a| case_map(vm, &a, 0),
            1 => |vm, a| case_map(vm, &a, 1),
            2 => |vm, a| case_map(vm, &a, 2),
            _ => |vm, a| case_map(vm, &a, 3),
        };
        let fb: Builtin = match kind {
            0 => |vm, a| case_bang(vm, &a, 0),
            1 => |vm, a| case_bang(vm, &a, 1),
            2 => |vm, a| case_bang(vm, &a, 2),
            _ => |vm, a| case_bang(vm, &a, 3),
        };
        vm.def(string, name, -1, f);
        vm.def(string, &format!("{name}!"), -1, fb);
    }
    vm.def(string, "[]", -1, string_aref);
    vm.def(string, "slice", -1, string_aref);
}

/// String#[] / slice: (index), (start, length), (range) or (substring) or (Regexp[, capture]).
fn string_aref(vm: &mut Vm, a: Args) -> Result {
    if a.argc == 0 || a.argc > 2 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
    }
    let i = vm.arg(&a, 0);
    let int = |vm: &Vm, v: Value| -> Result<i64> {
        if v.is_fixnum() {
            return Ok(v.as_fixnum());
        }
        if let Some(b) = vm.bignum_of(v) {
            // NUM2LONG
            return b.to_i64().map_or_else(|| err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'"), Ok);
        }
        err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", operand_name(vm, v)))
    };
    if vm.heap.external::<RegexpData>(i).is_some() {
        // Regexp#match sets `$~`; the capture is a number or a name, as MatchData#[].
        let m = vm.send(i, intern("__match"), &[vm.recv(&a)], a.top())?;
        if m == Value::NIL {
            return Ok(m);
        }
        let cap = if a.argc == 2 { vm.arg(&a, 1) } else { Value::fixnum(0).unwrap() };
        return vm.send(m, intern("[]"), &[cap], a.top());
    }
    // A `to_int` may run Ruby, which may change the receiver: the length is taken after it, but
    // for a Range (rb_range_beg_len is given it), whose characters are cut to what is there then.
    let len = |vm: &Vm| vm.str_size(vm.recv(&a)) as i64;
    let from_end = |k: i64, n: i64| if k < 0 { k + n } else { k };
    // The characters [start, start + len), or None (nil).
    let span: Option<(i64, i64)> = if a.argc == 2 {
        let (start, k) = (num2long(vm, &a, 0)?, num2long(vm, &a, 1)?);
        let n = len(vm);
        let start = from_end(start, n);
        (k >= 0 && (0..=n).contains(&start)).then(|| (start, k.min(n - start)))
    } else if let Some((b, _, excl)) = vm.heap.range(i) {
        let n = len(vm);
        // to_int may run Ruby (and GC): the ends are read from the Range again after each
        let start = if b == Value::NIL { 0 } else if vm.is_integer(b) { int(vm, b)? } else { int_at_value(vm, b, a.top())? };
        let Some((_, e, _)) = vm.heap.range(vm.arg(&a, 0)) else { unreachable!() };
        let end = if e == Value::NIL { None } else if vm.is_integer(e) { Some(int(vm, e)?) } else { Some(int_at_value(vm, e, a.top())?) };
        let start = from_end(start, n);
        let end = end.map_or(n, |e| from_end(e, n).saturating_add((!excl) as i64));
        let now = len(vm);
        (0..=n.min(now)).contains(&start).then(|| (start, (end.min(n).min(now) - start).max(0)))
    } else if let Some(o) = vm.string_bytes(i) {
        let k = o.len();
        if !crate::strings::includes(vm, vm.recv(&a), i, a.top())? {
            return Ok(Value::NIL);
        }
        return Ok(vm.new_string_part(ClassId::STRING, vm.arg(&a, 0), 0, k, true));
    } else {
        let k = if i.is_fixnum() { i.as_fixnum() } else { num2long(vm, &a, 0)? };
        let n = len(vm);
        let k = from_end(k, n);
        (0..n).contains(&k).then_some((k, 1))
    };
    let Some((start, k)) = span else { return Ok(Value::NIL) };
    let r = vm.recv(&a);
    let (from, to) = crate::strings::char_span(vm.str(r).unwrap(), start as usize, k as usize);
    Ok(vm.new_string_part(ClassId::STRING, r, from, to, true))
}

/// The message of exception `e` becomes the String `m`.
fn set_message(vm: &mut Vm, e: Value, m: Value) {
    let s = vm.str(m).unwrap();
    let (msg, enc) = (crate::vm_str::text(s), s.enc());
    let raw = (msg.as_bytes() != s.b).then(|| s.b.into());
    if let Some(d) = vm.heap.external_mut::<ExceptionData>(e) {
        (d.msg, d.enc, d.raw) = (msg, enc, raw);
    }
}

/// The message that exception `e` was made with, whatever its `to_s` is.
fn own_message(vm: &mut Vm, e: Value) -> Value {
    let Some(d) = vm.heap.external::<ExceptionData>(e) else { return vm.new_ascii(b"") };
    let (b, e) = (d.raw.as_ref().map_or_else(|| d.msg.as_bytes().to_vec(), |r| r.to_vec()), d.enc);
    vm.new_str(b, e)
}

fn exception(vm: &mut Vm) {
    let exc = ClassId::EXCEPTION;
    vm.def(exc, "initialize", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        if a.argc == 1 && vm.arg(&a, 0) != Value::NIL {
            let m = to_s(vm, vm.arg(&a, 0), a.top())?;
            set_message(vm, vm.recv(&a), m);
        }
        Ok(Value::NIL)
    });
    vm.def(exc, "message", 0, |vm, a| {
        let (e, name) = (vm.recv(&a), intern("to_s"));
        if vm.is_default(vm.class_of(e), name) { Ok(own_message(vm, e)) } else { vm.send(e, name, &[], a.top()) }
    });
    vm.def(exc, "to_s", 0, |vm, a| {
        let e = vm.recv(&a);
        Ok(own_message(vm, e))
    });
    vm.def(exc, "inspect", 0, |vm, a| {
        let s = vm.recv(&a);
        let class = vm.class_display(vm.real_class(vm.class_of(s)));
        let (mut msg, raw) = if vm.is_default(vm.class_of(s), intern("to_s")) {
            vm.heap.external::<ExceptionData>(s).map_or_else(Default::default, |d| (d.msg.clone(), d.raw.clone().map(|r| (r, d.enc))))
        } else {
            let m = to_s(vm, s, a.top())?;
            let m = vm.str(m).unwrap();
            let text = crate::vm_str::text(m);
            let raw = (text.as_bytes() != m.b).then(|| (m.b.into(), m.enc()));
            (text, raw)
        };
        if msg.is_empty() {
            return Ok(vm.new_text(class));
        }
        if let Some((r, e)) = raw {
            return Ok(vm.new_str([format!("#<{class}: ").as_bytes(), &r, b">"].concat(), e));
        }
        if msg.contains('\n') {
            let e = vm.inspect_enc();
            msg = format!("{}>", string_inspect(Str { b: msg.as_bytes(), tag: Tag::UTF8 }, e));
            return Ok(vm.new_formatted(format!("#<{class}:{msg}")));
        }
        Ok(vm.new_formatted(format!("#<{class}: {msg}>")))
    });
    // Exception#==: the same class, and what they were made with and `backtrace` ==.
    vm.def(exc, "==", 1, |vm, a| {
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        if s == o {
            return Ok(Value::TRUE);
        }
        let (rs, ro) = (vm.push_root(s), vm.push_root(o));
        let mut converted = false;
        // Another class's object is converted with its #exception (a delegator); an error there is false.
        if vm.real_class(vm.class_of(s)) != vm.real_class(vm.class_of(o)) {
            let resp = vm.send(vm.root(ro), intern("respond_to?"), &[Value::symbol(intern("exception"))], a.top()).is_ok_and(|r| r.truthy());
            let conv = if resp { vm.send(vm.root(ro), intern("exception"), &[], a.top()).ok() } else { None };
            let same = conv.is_some_and(|c| vm.real_class(vm.class_of(vm.root(rs))) == vm.real_class(vm.class_of(c)));
            let Some(conv) = conv.filter(|_| same) else {
                vm.ec.roots.truncate(rs);
                return Ok(Value::FALSE);
            };
            vm.ec.roots[ro] = conv;
            converted = true;
        }
        let mut result = Ok(true);
        for name in ["message", "backtrace"] {
            // (no `to_s` or `message` of the program is called, but that of a converted one)
            let own = name == "message";
            let x = if own { Ok(own_message(vm, vm.root(rs))) } else { vm.send(vm.root(rs), intern(name), &[], a.top()) };
            let x = match x {
                Ok(x) => vm.push_root(x),
                Err(e) => { result = Err(e); break; }
            };
            let y = if own && !converted { Ok(own_message(vm, vm.root(ro))) } else { vm.send(vm.root(ro), intern(name), &[], a.top()) };
            result = match y {
                Ok(y) => crate::array::equal(vm, vm.root(x), y, a.top()),
                Err(e) => Err(e),
            };
            if !matches!(result, Ok(true)) {
                break;
            }
        }
        vm.ec.roots.truncate(rs);
        result.map(Value::bool)
    });
    // nil until it is raised.  Made anew each call (CRuby keeps the Array), unless `set_backtrace` gave one.
    vm.def(exc, "backtrace", 0, |vm, a| Ok(exc_backtrace(vm, vm.recv(&a))));
    vm.def(exc, "backtrace_locations", 0, |vm, a| Ok(exc_backtrace_locations(vm, vm.recv(&a))));
    vm.def(exc, "cause", 0, |vm, a| Ok(vm.get_ivar(vm.recv(&a), cause_sym())));
    vm.def(exc, "set_backtrace", 1, |vm, a| exc_set_backtrace(vm, vm.recv(&a), vm.arg(&a, 0)));

    // `name` and `receiver` are hidden instance variables (no `@`), set where the error is made (`err_named`).
    let ne = ClassId::NAME_ERROR;
    vm.def(ne, "initialize", -1, |vm, a| {
        let argc = keyword_args(vm, &a, &["receiver"])?;
        if argc > 2 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..2)"));
        }
        if argc >= 1 && vm.arg(&a, 0) != Value::NIL {
            let m = to_s(vm, vm.arg(&a, 0), a.top())?;
            set_message(vm, vm.recv(&a), m);
        }
        if argc == 2 {
            let (r, n) = (vm.recv(&a), vm.arg(&a, 1));
            vm.set_ivar(r, intern("name"), n)?;
        }
        if a.kw {
            let want = Value::symbol(intern("receiver"));
            let given = vm.hash(vm.arg(&a, argc)).and_then(|h| h.pairs().find(|&(k, _)| k == want).map(|(_, v)| v));
            if let Some(r) = given {
                vm.set_ivar_unchecked(vm.recv(&a), intern("receiver"), r)?;
            }
        }
        Ok(Value::NIL)
    });
    vm.def(ne, "name", 0, |vm, a| Ok(vm.get_ivar(vm.recv(&a), intern("name"))));
    let receiver: Builtin = |vm, a| {
        let r = vm.recv(&a);
        if vm.has_ivar(r, intern("receiver")) {
            Ok(vm.get_ivar(r, intern("receiver")))
        } else {
            err(ClassId::ARGUMENT_ERROR, "no receiver is available")
        }
    };
    vm.def(ne, "receiver", 0, receiver);
    vm.def(ClassId::FROZEN_ERROR, "receiver", 0, receiver);
    // FrozenError.new(msg = nil, receiver: x)
    vm.def(ClassId::FROZEN_ERROR, "initialize", -1, |vm, a| {
        let argc = keyword_args(vm, &a, &["receiver"])?;
        if argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
        }
        if argc == 1 && vm.arg(&a, 0) != Value::NIL {
            let m = to_s(vm, vm.arg(&a, 0), a.top())?;
            set_message(vm, vm.recv(&a), m);
        }
        if a.kw {
            let want = Value::symbol(intern("receiver"));
            let given = vm.hash(vm.arg(&a, argc)).and_then(|h| h.pairs().find(|&(k, _)| k == want).map(|(_, v)| v));
            if let Some(r) = given {
                vm.set_ivar_unchecked(vm.recv(&a), intern("receiver"), r)?;
            }
        }
        Ok(Value::NIL)
    });
}

/// The hidden instance variable `set_backtrace` keeps its value in (no `@`: no program can reach it).
fn backtrace_sym() -> Sym { intern("__backtrace__") }

/// The hidden instance variable (no `@`) and keyword for `Exception#cause`.
pub(crate) fn cause_sym() -> Sym { intern("cause") }

/// What `raise` does with the cause: `given` (`cause:`; nil: none is set), else `$!` unless `e`
/// has one already.  Err: the class and message of the error to raise instead.
pub(crate) fn set_cause(vm: &mut Vm, e: Value, given: Option<Value>) -> std::result::Result<(), (ClassId, &'static str)> {
    let c = match given {
        Some(c) if c != Value::NIL && !vm.heap.is_a(c, HeapKind::Exception) => return Err((ClassId::TYPE_ERROR, "exception object expected")),
        Some(c) => c,
        None if !vm.has_ivar(e, cause_sym()) => vm.errinfo(),
        None => return Ok(()),
    };
    if c == Value::NIL || c == e || vm.is_frozen(e) {
        return Ok(());
    }
    let mut x = vm.get_ivar(c, cause_sym());
    while x != Value::NIL {
        if x == e {
            // (`$!`: `e` is raised again while it is handled)
            return if given.is_some() { Err((ClassId::ARGUMENT_ERROR, "circular causes")) } else { Ok(()) };
        }
        x = vm.get_ivar(x, cause_sym());
    }
    vm.set_ivar_unchecked(e, cause_sym(), c).expect("not frozen");
    Ok(())
}

/// `v` is an exception class whose `exception` the program did not define: `raise` calls `new`.
fn raises_by_new(vm: &Vm, v: Value) -> bool { matches!(v.kind(), Kind::Class(c) if vm.subclass_of(c, ClassId::EXCEPTION)) && !vm.program_defines(v, intern("exception")) }

/// Raises an error made by `raise` itself: it has `$!` as its cause too.
fn raise_caused(vm: &mut Vm, class: ClassId, msg: &str, top: usize) -> Result {
    let m = vm.new_string(msg.as_bytes().to_vec());
    let e = vm.send(Value::class(class), intern("new"), &[m], top)?;
    let _ = set_cause(vm, e, None);
    // `raise` is in its backtrace.
    let mut e = vm.error_from(e);
    vm.fill_backtrace(&mut e, false);
    Err(e)
}

/// `exc.backtrace`.
pub(crate) fn exc_backtrace(vm: &mut Vm, exc: Value) -> Value {
    if vm.has_ivar(exc, backtrace_sym()) {
        return vm.get_ivar(exc, backtrace_sym());
    }
    let lines: Vec<String> = match vm.heap.external::<ExceptionData>(exc) {
        Some(d) if !d.backtrace.is_empty() => d.backtrace.iter().map(|p| vm.place_string(p)).collect(),
        _ => return Value::NIL,
    };
    let arr = vm.new_array(Vec::with_capacity(lines.len()));
    let r = vm.push_root(arr);
    for l in lines {
        let s = vm.new_string(l.into_bytes());
        let arr = vm.root(r);
        vm.with_array(arr, |v| v.push(s));
    }
    vm.pop_root()
}

/// The hidden ivars (no `@`) of a `Thread::Backtrace::Location`, and of the Array an exception caches.
fn loc_syms() -> [Sym; 3] { [intern("__path"), intern("__lineno"), intern("__label")] }

/// `exc.backtrace_locations`: nil until raised, and nil when `set_backtrace` gave the Strings.
pub(crate) fn exc_backtrace_locations(vm: &mut Vm, exc: Value) -> Value {
    let cache = intern("__backtrace_locations");
    let cached = vm.get_ivar(exc, cache);
    if cached != Value::NIL {
        return cached;
    }
    if vm.has_ivar(exc, backtrace_sym()) {
        return Value::NIL;
    }
    let parts: Vec<(String, u32, String)> = match vm.heap.external::<ExceptionData>(exc) {
        Some(d) if !d.backtrace.is_empty() => d.backtrace.iter().map(|p| vm.place_parts(p)).collect(),
        _ => return Value::NIL,
    };
    vm.push_root(exc);
    let arr = new_locations(vm, parts);
    let exc = vm.pop_root();
    if arr != Value::NIL {
        let _ = vm.set_ivar_unchecked(exc, cache, arr);
    }
    arr
}

/// An Array of `Thread::Backtrace::Location` for (file, line, label).
fn new_locations(vm: &mut Vm, parts: Vec<(String, u32, String)>) -> Value {
    let find = |vm: &Vm, under: ClassId, n: &str| match vm.classes[under.0 as usize].constants.get(&intern(n)).map(|v| v.kind()) {
        Some(Kind::Class(c)) => Some(c),
        _ => None,
    };
    let Some(class) = find(vm, ClassId::OBJECT, "Thread").and_then(|t| find(vm, t, "Backtrace")).and_then(|b| find(vm, b, "Location")) else {
        return Value::NIL;
    };
    let [path_s, lineno_s, label_s] = loc_syms();
    let arr = vm.new_array(Vec::with_capacity(parts.len()));
    let ra = vm.push_root(arr);
    for (file, line, label) in parts {
        let obj = vm.new_object(class);
        let ro = vm.push_root(obj);
        for (sym, text) in [(path_s, file), (label_s, label)] {
            let s = vm.new_string(text.into_bytes());
            let obj = vm.root(ro);
            let _ = vm.set_ivar_unchecked(obj, sym, s);
        }
        let obj = vm.root(ro);
        let _ = vm.set_ivar_unchecked(obj, lineno_s, Value::fixnum(line as i64).unwrap());
        let obj = vm.pop_root();
        let arr = vm.root(ra);
        vm.with_array(arr, |v| v.push(obj));
    }
    vm.pop_root()
}

/// The (start, count) of `caller(start = 1, length = nil)` / `caller(range)` over `n` frames; None: nil.
fn caller_range(vm: &Vm, a: &Args, n: usize) -> std::result::Result<Option<(usize, usize)>, String> {
    let n = n as i64;
    let first = if a.argc > 0 { vm.arg(a, 0) } else { Value::fixnum(1).unwrap() };
    let (start, len) = if let Some((b, e, excl)) = vm.heap.range(first) {
        if a.argc > 1 {
            return Err("wrong number of arguments (given 2, expected 0..1)".into());
        }
        let b = if b == Value::NIL { 0 } else if b.is_fixnum() { b.as_fixnum() } else { return Err("no implicit conversion into Integer".into()) };
        if b < 0 {
            return Err(format!("negative level ({b})"));
        }
        let excl = excl && e != Value::NIL;
        let mut e = if e == Value::NIL { -1 } else if e.is_fixnum() { e.as_fixnum() } else { return Err("no implicit conversion into Integer".into()) };
        if e < 0 {
            e += n;
        }
        if excl {
            e -= 1;
        }
        (b, (e - b + 1).max(0))
    } else {
        if !first.is_fixnum() {
            return Err("no implicit conversion into Integer".into());
        }
        let s = first.as_fixnum();
        if s < 0 {
            return Err(format!("negative level ({s})"));
        }
        let l = if a.argc > 1 && vm.arg(a, 1) != Value::NIL {
            let l = vm.arg(a, 1);
            if !l.is_fixnum() {
                return Err("no implicit conversion into Integer".into());
            }
            if l.as_fixnum() < 0 {
                return Err(format!("negative size ({})", l.as_fixnum()));
            }
            l.as_fixnum()
        } else {
            i64::MAX
        };
        (s, l)
    };
    if start > n {
        return Ok(None);
    }
    Ok(Some((start as usize, len.min(n - start) as usize)))
}

/// `caller` / `caller_locations`: the frames of the calling code, `locations` or Strings.
fn caller(vm: &mut Vm, a: &Args, locations: bool) -> Result {
    let places = vm.frame_places(true);
    match caller_range(vm, a, places.len()) {
        Err(m) => err(ClassId::ARGUMENT_ERROR, m),
        Ok(None) => Ok(Value::NIL),
        Ok(Some((start, count))) => {
            let chosen = &places[start..start + count];
            if locations {
                let parts = chosen.iter().map(|p| vm.place_parts(p)).collect();
                return Ok(new_locations(vm, parts));
            }
            let lines: Vec<String> = chosen.iter().map(|p| vm.place_string(p)).collect();
            let arr = vm.new_array(Vec::with_capacity(lines.len()));
            let r = vm.push_root(arr);
            for l in lines {
                let s = vm.new_string(l.into_bytes());
                let arr = vm.root(r);
                vm.with_array(arr, |v| v.push(s));
            }
            Ok(vm.pop_root())
        }
    }
}

/// `label` without its `block in ` prefix and its class (`block in Object#foo` -> `foo`).
fn base_label(label: &str) -> &str {
    let mut s = label;
    while let Some(rest) = s.strip_prefix("block in ") {
        s = rest;
    }
    if let Some(rest) = s.strip_prefix("block (") {
        if let Some((_, rest)) = rest.split_once(" levels) in ") {
            s = rest;
        }
    }
    if s.starts_with('<') {
        return s;
    }
    // An anonymous class's name has a `#` in it: look past its `>`.
    let from = if s.starts_with("#<") { s.find('>').unwrap_or(0) } else { 0 };
    match s[from..].find(['#', '.']) {
        Some(i) => &s[from + i + 1..],
        None => s,
    }
}

thread_local! { static REPORT_ON_EXCEPTION: std::cell::Cell<bool> = const { std::cell::Cell::new(true) }; }

/// `Thread::Backtrace::Location`: made only by `backtrace_locations`.
fn backtrace_location(vm: &mut Vm) {
    let thread = vm.new_class(ClassId::OBJECT, intern("Thread"), Some(ClassId::OBJECT), false);
    // No threads here: only the setting is kept (a user-visible flag, as the default of new threads).
    let tsc = vm.classes[thread.0 as usize].meta.expect("Thread's singleton class");
    vm.def(tsc, "report_on_exception", 0, |_vm, _a| Ok(Value::bool(REPORT_ON_EXCEPTION.with(|c| c.get()))));
    vm.def(tsc, "report_on_exception=", 1, |vm, a| {
        let v = vm.arg(&a, 0);
        REPORT_ON_EXCEPTION.with(|c| c.set(v.truthy()));
        Ok(v)
    });
    for name in ["new", "start", "fork"] {
        vm.def(tsc, name, -1, |vm, a| {
            if a.blk == NO_BLOCK {
                let class = Value::class(const_class(vm, ClassId::OBJECT, "ThreadError").unwrap_or(ClassId::STANDARD_ERROR));
                let msg = vm.new_string(b"must be called with a block".to_vec());
                let e = vm.send(class, intern("new"), &[msg], a.top())?;
                return Err(vm.error_from(e));
            }
            err(ClassId::NOT_IMPLEMENTED_ERROR, "threads are not supported")
        });
    }
    // `Thread.current[:k]`: fiber-local storage of the one (main) thread, in a Hash kept in a global.
    vm.def(tsc, "current", 0, |vm, a| {
        let Kind::Class(thread) = vm.recv(&a).kind() else { unreachable!() };
        let cur = intern("$__thread_current");
        let t = vm.global(cur);
        if t != Value::NIL {
            return Ok(t);
        }
        let t = vm.new_object(thread);
        // Rooted (as a global) before the Hash is allocated.
        vm.set_global(cur, t);
        // The collector moves objects: `t` is read again from the global after the allocation.
        let h = vm.new_hash();
        let t = vm.global(cur);
        vm.set_ivar(t, intern("@__locals"), h)?;
        Ok(t)
    });
    vm.def(thread, "[]", 1, |vm, a| {
        let k = Value::symbol(vm.name_arg(&a, 0)?);
        let h = vm.get_ivar(vm.recv(&a), intern("@__locals"));
        Ok(vm.hash_get(h, k, a.top())?.unwrap_or(Value::NIL))
    });
    vm.def(thread, "[]=", 2, |vm, a| {
        let k = Value::symbol(vm.name_arg(&a, 0)?);
        let (v, h) = (vm.arg(&a, 1), vm.get_ivar(vm.recv(&a), intern("@__locals")));
        vm.hash_set(h, k, v, a.top())?;
        Ok(vm.arg(&a, 1))
    });
    let bt = vm.new_class(thread, intern("Backtrace"), Some(ClassId::OBJECT), false);
    let loc = vm.new_class(bt, intern("Location"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[loc.0 as usize].meta.expect("Location's singleton class");
    vm.set_method(meta, intern("new"), Method::Undef, Visibility::Public);
    vm.def_private(ClassId::KERNEL, "caller", -1, |vm, a| caller(vm, &a, false));
    vm.def_private(ClassId::KERNEL, "caller_locations", -1, |vm, a| caller(vm, &a, true));
    vm.def(loc, "path", 0, |vm, a| Ok(vm.get_ivar(vm.recv(&a), loc_syms()[0])));
    vm.def(loc, "lineno", 0, |vm, a| Ok(vm.get_ivar(vm.recv(&a), loc_syms()[1])));
    vm.def(loc, "label", 0, |vm, a| Ok(vm.get_ivar(vm.recv(&a), loc_syms()[2])));
    vm.def(loc, "base_label", 0, |vm, a| {
        let l = vm.string_bytes(vm.get_ivar(vm.recv(&a), loc_syms()[2])).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        Ok(vm.new_string(base_label(&l).as_bytes().to_vec()))
    });
    vm.def(loc, "absolute_path", 0, |vm, a| {
        let p = vm.string_bytes(vm.get_ivar(vm.recv(&a), loc_syms()[0])).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        match std::fs::canonicalize(&p) {
            Ok(r) => Ok(vm.new_string(r.to_string_lossy().into_owned().into_bytes())),
            Err(_) => Ok(Value::NIL),
        }
    });
    vm.def(loc, "to_s", 0, |vm, a| {
        let s = location_string(vm, vm.recv(&a));
        Ok(vm.new_string(s.into_bytes()))
    });
    vm.def(loc, "inspect", 0, |vm, a| {
        let s = vm.send(vm.recv(&a), intern("to_s"), &[], a.top())?;
        vm.send(s, intern("inspect"), &[], a.top())
    });
}

fn location_string(vm: &Vm, o: Value) -> String {
    let text = |v: Value| vm.string_bytes(v).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    let line = vm.get_ivar(o, loc_syms()[1]).as_fixnum();
    let at = if line == 0 { String::new() } else { format!("{line}:") };
    format!("{}:{at}in '{}'", text(vm.get_ivar(o, loc_syms()[0])), text(vm.get_ivar(o, loc_syms()[2])))
}

fn is_location(vm: &Vm, x: Value) -> bool {
    x.is_object() && vm.has_ivar(x, loc_syms()[1])
}

/// `exc.set_backtrace(v)`: nil, a String, an Array of Strings or an Array of Locations (then
/// `backtrace` is their Strings and `backtrace_locations` the Array itself).
pub(crate) fn exc_set_backtrace(vm: &mut Vm, exc: Value, v: Value) -> Result {
    let cache = intern("__backtrace_locations");
    if vm.array(v).is_some_and(|a| !a.is_empty() && a.iter().all(|&x| is_location(vm, x))) {
        let lines: Vec<String> = vm.array(v).unwrap().iter().map(|&x| location_string(vm, x)).collect();
        vm.push_root(exc);
        vm.push_root(v);
        let arr = vm.new_array(Vec::with_capacity(lines.len()));
        let ra = vm.push_root(arr);
        for l in lines {
            let s = vm.new_string(l.into_bytes());
            let arr = vm.root(ra);
            vm.with_array(arr, |v| v.push(s));
        }
        let arr = vm.pop_root();
        let v = vm.pop_root();
        let exc = vm.pop_root();
        vm.set_ivar(exc, cache, v)?;
        vm.set_ivar(exc, backtrace_sym(), arr)?;
        return Ok(arr);
    }
    let bt = if v == Value::NIL || vm.array(v).is_some_and(|a| a.iter().all(|&x| vm.string_bytes(x).is_some())) {
        v
    } else if vm.string_bytes(v).is_some() {
        // The new Array may move the objects: `exc` is rooted across it, and `v` is its element.
        vm.push_root(exc);
        let arr = vm.new_array(vec![v]);
        let exc = vm.pop_root();
        return vm.set_ivar(exc, backtrace_sym(), arr).map(|()| arr);
    } else {
        return err(ClassId::TYPE_ERROR, "backtrace must be an Array of String or an Array of Thread::Backtrace::Location");
    };
    vm.set_ivar(exc, backtrace_sym(), bt)?;
    Ok(bt)
}

// --- builtins Optcarrot needs (docs/optcarrot.md 4)

/// Integer's bit operations and #step.  Fixnums only: a result past them is a NotImplementedError.
fn integer_bits(vm: &mut Vm) {
    let int = ClassId::INTEGER;
    vm.def(int, "&", 1, |vm, a| int_bitop(vm, &a, "&", |x, y| x & y));
    vm.def(int, "|", 1, |vm, a| int_bitop(vm, &a, "|", |x, y| x | y));
    vm.def(int, "^", 1, |vm, a| int_bitop(vm, &a, "^", |x, y| x ^ y));
    vm.def(int, "~", 0, |vm, a| {
        let r = vm.recv(&a);
        if !r.is_fixnum() {
            return crate::bignum::unary(vm, &a, "~");
        }
        Ok(Value::fixnum(!r.as_fixnum()).unwrap())
    });
    vm.def(int, "<<", 1, |vm, a| int_shift(vm, &a, false));
    vm.def(int, ">>", 1, |vm, a| int_shift(vm, &a, true));
    vm.def(int, "[]", -1, |vm, a| {
        if a.argc != 1 {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("Integer#[] with {} arguments", a.argc));
        }
        if vm.heap.range(vm.arg(&a, 0)).is_some() {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, "Integer#[] with a Range");
        }
        // A Bignum takes a Float index as NUM2LONG does (a NaN: RangeError); a Fixnum's goes through `to_int`.
        if !vm.recv(&a).is_fixnum() && vm.float_of(vm.arg(&a, 0)).is_some() {
            let i = num2long_slow(vm, &a, 0)?;
            let n = vm.big_of(vm.recv(&a)).unwrap();
            return Ok(Value::fixnum((i >= 0 && n.bit(i as u64)) as i64).unwrap());
        }
        let i = to_int_arg(vm, &a, 0)?;
        let n = vm.recv(&a);
        // Two's complement, infinitely sign-extended.
        let bit = if n.both_fixnum(i) {
            let (n, i) = (n.as_fixnum(), i.as_fixnum());
            i >= 0 && (n >> i.min(63)) & 1 != 0
        } else {
            let (n, i) = (vm.big_of(n).unwrap(), vm.big_of(i).unwrap());
            !i.neg && i.to_i64().map_or(n.neg, |i| n.bit(i as u64))
        };
        Ok(Value::fixnum(bit as i64).unwrap())
    });
    vm.def(int, "step", -1, |vm, a| {
        // Everything but a Fixnum loop goes to Numeric#step (enumx.rb): keywords, no block (an ArithmeticSequence), Float and other numbers.
        if a.kw || a.blk == NO_BLOCK || a.argc > 2 || !vm.recv(&a).is_fixnum() || (0..a.argc).any(|i| !vm.arg(&a, i).is_fixnum()) {
            return nstep(vm, &a);
        }
        let limit = if a.argc > 0 { vm.arg(&a, 0) } else { Value::NIL };
        let step = if a.argc > 1 { vm.arg(&a, 1) } else { Value::fixnum(1).unwrap() };
        let step = step.as_fixnum();
        if step == 0 {
            return err(ClassId::ARGUMENT_ERROR, "step can't be 0");
        }
        let limit = if a.argc > 0 { Some(limit.as_fixnum()) } else { None };
        let mut i = vm.recv(&a).as_fixnum();
        let mut c = vm.block_call(&a);
        while limit.is_none_or(|l| if step > 0 { i <= l } else { i >= l }) {
            match &mut c {
                Some(c) => vm.block_yield(c, &a, Value::fixnum(i).unwrap())?,
                None => vm.yield_block(&a, &[Value::fixnum(i).unwrap()])?,
            };
            i = match i.checked_add(step).filter(|&n| Value::fixnum(n).is_some()) {
                Some(n) => n,
                None if limit.is_some() => break,
                // Past the Fixnums with no limit: Numeric#step goes on in Bignums.
                None => return nstep_from(vm, &a, i as i128 + step as i128),
            };
        }
        Ok(vm.recv(&a))
    });
}

/// `&` `|` `^` of two Fixnums (the result is one too).
fn int_bitop(vm: &mut Vm, a: &Args, op: &str, f: fn(i64, i64) -> i64) -> Result {
    let (x, y) = (vm.recv(a), vm.arg(a, 0));
    if !x.both_fixnum(y) && vm.is_integer(y) {
        return crate::bignum::binop(vm, a, op);
    }
    if !y.is_fixnum() {
        // rb_num_coerce_bit: y.coerce(x) must give two Integers.
        if vm.float_of(y).is_none() && vm.find_method(y, intern("coerce")).is_ok() {
            let pair = vm.send(y, intern("coerce"), &[x], a.top())?;
            let Some((p, q)) = vm.array(pair).and_then(|v| (v.len() == 2).then(|| (v[0], v[1]))) else {
                return err(ClassId::TYPE_ERROR, "coerce must return [x, y]");
            };
            if p.is_fixnum() && q.is_fixnum() {
                return vm.send(p, intern(op), &[q], a.top());
            }
            let y = vm.arg(a, 0);
            return err(ClassId::TYPE_ERROR, format!("{} can't be coerced into Integer", operand_name(vm, y)));
        }
        // CRuby's coerce_failed: special constants by inspect, other objects by class.
        let shown = match y.kind() {
            Kind::Symbol(s) => symbol_inspect(&s.name()),
            _ => match vm.float_of(y) {
                Some(d) => crate::float::to_s(d),
                None => operand_name(vm, y),
            },
        };
        return err(ClassId::TYPE_ERROR, format!("{shown} can't be coerced into Integer"));
    }
    Ok(Value::fixnum(f(x.as_fixnum(), y.as_fixnum())).unwrap())
}

/// Integer shifts accept a negative width to shift in the opposite direction.
fn int_shift(vm: &mut Vm, a: &Args, right: bool) -> Result {
    let s = to_int_arg(vm, a, 0)?;
    let n = vm.recv(a);
    if n.both_fixnum(s) {
        let (n, width) = (n.as_fixnum(), s.as_fixnum());
        let width = if right { -width } else { width };
        if width <= 0 {
            return Ok(Value::fixnum(n >> width.unsigned_abs().min(63)).unwrap());
        }
        if width < 64 && let Some(v) = i64::try_from((n as i128) << width).ok().and_then(Value::fixnum) {
            return Ok(v);
        }
    }
    let (n, s) = (vm.big_of(n).unwrap(), vm.big_of(s).unwrap());
    crate::bignum::shift(vm, &n, &s, right)
}

/// String#bytes and #sum.
fn string_more(vm: &mut Vm) {
    let string = ClassId::STRING;
    vm.def(string, "bytes", 0, |vm, a| {
        if a.blk != NO_BLOCK {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, "String#bytes with a block");
        }
        let v = vm.string_bytes(vm.recv(&a)).unwrap().iter().map(|&b| Value::fixnum(b as i64).unwrap()).collect();
        Ok(vm.new_array(v))
    });
    vm.def(string, "sum", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let bits = if a.argc > 0 { int_arg(vm, vm.arg(&a, 0))? } else { 16 };
        let total: u64 = vm.string_bytes(vm.recv(&a)).unwrap().iter().map(|&b| b as u64).sum();
        let r = if (1..63).contains(&bits) { total & ((1 << bits) - 1) } else { total };
        Ok(vm.new_integer(crate::bigint::BigInt::from_u64(r)))
    });
    let meta = vm.singleton_class(Value::class(string)).expect("String's singleton class");
    vm.def(meta, "try_convert", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        if vm.string_bytes(x).is_some() {
            return Ok(x);
        }
        if vm.lookup(vm.class_of(x), intern("to_str")).is_none() {
            return Ok(Value::NIL);
        }
        let r = vm.send(x, intern("to_str"), &[], a.top())?;
        if r != Value::NIL && vm.string_bytes(r).is_none() {
            // `to_str` may have collected: the argument is read again.
            let (from, got) = (operand_name(vm, vm.arg(&a, 0)), vm.class_name(vm.real_class(vm.class_of(r))).to_string());
            return err(ClassId::TYPE_ERROR, format!("can't convert {from} into String ({from}#to_str gives {got})"));
        }
        Ok(r)
    });
}

fn int_arg(vm: &Vm, v: Value) -> Result<i64> {
    if !v.is_fixnum() {
        return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", operand_name(vm, v)));
    }
    Ok(v.as_fixnum())
}

/// Module#const_defined?: as rb_mod_const_defined (a path stops with false at the first segment that is not defined).
fn module_const_defined(vm: &mut Vm) {
    vm.def(ClassId::MODULE, "const_defined?", -1, |vm, a| {
        vm.make_lazy_classes();
        if !(1..=2).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        }
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let inherit = a.argc < 2 || vm.arg(&a, 1).truthy();
        let wrong = |n: &str| err_named(ClassId::NAME_ERROR, format!("wrong constant name {n}"), intern(n), Value::class(c));
        if let Kind::Symbol(s) = vm.arg(&a, 0).kind() {
            let n = s.name();
            if !const_name_ok(&n) {
                return wrong(&n);
            }
            if vm.may_autoload(s) {
                return Ok(Value::bool(vm.const_entry_defined(c, s, inherit, false, false)));
            }
            return Ok(Value::bool(const_lookup(vm, c, s, inherit, true).is_some() || lazy_const_in(vm, c, s, inherit, true, a.top())?.is_some()));
        }
        let path = vm.str_arg(&a, 0)?;
        if path.is_empty() {
            return wrong(&path);
        }
        let (mut m, mut rest, mut first) = (vm.recv(&a), path.as_str(), true);
        if path.len() > 2 && path.starts_with("::") {
            (m, rest, first) = (Value::class(ClassId::OBJECT), &path[2..], false);
        }
        loop {
            let (part, tail) = match rest.find(':') {
                None => (rest, None),
                Some(i) => {
                    let after = &rest[i..];
                    if after.len() <= 2 || !after.starts_with("::") {
                        return wrong(&path);
                    }
                    (&rest[..i], Some(&after[2..]))
                }
            };
            if !const_name_ok(part) {
                return wrong(&path);
            }
            let Kind::Class(k) = m.kind() else { unreachable!() };
            let name = intern(part);
            if vm.may_autoload(name) {
                if !vm.const_entry_defined(k, name, inherit, !first, false) {
                    return Ok(Value::FALSE);
                }
                if tail.is_none() {
                    return Ok(Value::TRUE);
                }
                vm.autoload_search(k, name, inherit, !first, false, a.top())?;
            }
            let v = match const_lookup(vm, k, name, inherit, first) {
                Some(v) => v,
                None => match lazy_const_in(vm, k, intern(part), inherit, first, a.top())? {
                    Some(v) => v,
                    None => return Ok(Value::FALSE),
                },
            };
            let Some(t) = tail else { return Ok(Value::TRUE) };
            if !matches!(v.kind(), Kind::Class(_)) {
                return err(ClassId::TYPE_ERROR, format!("{path} does not refer to class/module"));
            }
            (m, rest, first) = (v, t, false);
        }
    });
    // Only the module's own constant (CRuby's rb_const_remove).
    vm.def_private(ClassId::MODULE, "remove_const", 1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let name = vm.name_arg(&a, 0)?;
        if !const_name_ok(&name.name()) {
            return err_named(ClassId::NAME_ERROR, format!("'{}' is not allowed as a constant variable name", name.name()), name, Value::class(c));
        }
        if vm.any_deprecated_consts && vm.has_const_entry(c, name) {
            vm.warn_deprecated_const(Some(c), name, false, a.top())?;
        }
        vm.check_class_frozen(c)?;
        if vm.forget_pending(c, name).is_some() {
            vm.forget_const_place(c, name);
            return Ok(Value::NIL);
        }
        let Some(v) = vm.classes[c.0 as usize].constants.remove(&name) else {
            return err_named(ClassId::NAME_ERROR, format!("constant {}::{} not defined", vm.class_display(c), name.name()), name, Value::class(c));
        };
        vm.consts_changed(Some(name), false);
        vm.forget_const_place(c, name);
        Ok(v)
    });
    let module_meta = vm.singleton_class(Value::class(ClassId::MODULE)).expect("Module's singleton class");
    vm.def(module_meta, "nesting", 0, |vm, _| {
        let v = vm.caller_nesting().into_iter().map(Value::class).collect();
        Ok(vm.new_array(v))
    });
    // The names of `c` (and, with `inherit`, of its ancestors but Object, as rb_mod_const_of), in definition order.
    vm.def(ClassId::MODULE, "constants", -1, |vm, a| {
        vm.make_lazy_classes();
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let inherit = a.argc == 0 || vm.arg(&a, 0).truthy();
        let chain = if inherit { vm.const_order(c, true) } else { vec![c] };
        let mut seen = std::collections::HashSet::new();
        let mut names = Vec::new();
        for k in chain {
            if k == ClassId::OBJECT && c != ClassId::OBJECT && inherit {
                break;
            }
            for &n in vm.classes[k.0 as usize].constants.names() {
                // (a private one hides the ones after it)
                if const_name_ok(&n.name()) && seen.insert(n) && !vm.classes[k.0 as usize].constants.is_private(n) {
                    names.push(Value::symbol(n));
                }
            }
        }
        Ok(vm.new_array(names))
    });
    // `private_constant` / `public_constant`: only `A::B` (and `defined?`, `constants`) see it; `const_get` does not.
    let private: Builtin = |vm, a| set_constant_visibility(vm, a, true);
    vm.def(ClassId::MODULE, "private_constant", -1, private);
    vm.def_private(ClassId::MODULE, "ruby2_keywords", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        ruby2_keywords(vm, &a, c)
    });
    // Reading a deprecated constant warns (Warning[:deprecated], off by default): the hooks are in vm.rs and const_get.
    vm.def(ClassId::MODULE, "deprecate_constant", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        for i in 0..a.argc {
            let name = vm.name_arg(&a, i)?;
            if !vm.has_const_entry(c, name) {
                return err_named(ClassId::NAME_ERROR, format!("constant {}::{} not defined", vm.class_display(c), name.name()), name, Value::class(c));
            }
            vm.flag_pending(c, name, None);
            vm.classes[c.0 as usize].constants.set_deprecated(name);
            vm.any_deprecated_consts = true;
            vm.consts_changed(Some(name), true);
        }
        Ok(vm.recv(&a))
    });
}

/// `Module#ruby2_keywords`, and main's: marks the methods' functions, or warns why not (rb_mod_ruby2_keywords).
pub(crate) fn ruby2_keywords(vm: &mut Vm, a: &Args, c: ClassId) -> Result {
    if a.argc == 0 {
        return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
    }
    vm.check_class_frozen(c)?;
    for i in 0..a.argc {
        let name = vm.name_arg_conv(a, i)?;
        let why = match vm.methods.get(&(c, name)).copied() {
            Some(Method::Undef) => return no_method_of(vm, c, name),
            None if vm.lookup_from(c, name).is_none() => return no_method_of(vm, c, name),
            None => "can only set in method defining module",
            Some(m) => {
                let func = match m {
                    // (a core method that is Ruby here is C there)
                    Method::Func(id, ..) => (vm.called_by_core() || !vm.internal_func(id)).then_some(id),
                    Method::Proc(i, ..) => vm.proc_data(vm.bmethods[i as usize]).filter(|p| p.sym.is_none()).map(|p| p.func),
                    _ => None,
                };
                match func {
                    None => "method not defined in Ruby",
                    Some(f) if vm.set_ruby2_keywords(f) => continue,
                    Some(_) => "method accepts keywords or post arguments or method does not accept argument splat",
                }
            }
        };
        vm.rb_warn(&format!("Skipping set of ruby2_keywords flag for {} ({why})", name.name()), a.top())?;
    }
    Ok(Value::NIL)
}

fn no_method_of(vm: &Vm, c: ClassId, name: Sym) -> Result {
    let what = if vm.classes[c.0 as usize].is_module { "module" } else { "class" };
    err_named(ClassId::NAME_ERROR, format!("undefined method '{}' for {what} '{}'", name.name(), vm.class_label(c)), name, Value::class(c))
}

/// `public_constant` is defined by the first `private_constant` (it is a no-op before; one more method costs startup).
fn set_constant_visibility(vm: &mut Vm, a: Args, private: bool) -> Result {
    if private && !vm.any_private_consts {
        vm.def(ClassId::MODULE, "public_constant", -1, |vm, a| set_constant_visibility(vm, a, false));
    }
    let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
    for i in 0..a.argc {
        let name = vm.name_arg(&a, i)?;
        if !vm.has_const_entry(c, name) {
            return err_named(ClassId::NAME_ERROR, format!("constant {}::{} not defined", vm.class_display(c), name.name()), name, Value::class(c));
        }
        vm.flag_pending(c, name, Some(private));
        vm.classes[c.0 as usize].constants.set_private(name, private);
        vm.any_private_consts |= private;
    }
    Ok(vm.recv(&a))
}

/// Module#const_get: a Symbol, or a String that may be a path (`A::B`, `::A`), as rb_mod_const_get.
fn module_const_get(vm: &mut Vm) {
    vm.def(ClassId::MODULE, "const_get", -1, |vm, a| {
        vm.make_lazy_classes();
        if !(1..=2).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        }
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let inherit = a.argc < 2 || vm.arg(&a, 1).truthy();
        let name = vm.arg(&a, 0);
        if let Kind::Symbol(s) = name.kind() {
            let n = s.name();
            if !const_name_ok(&n) {
                return err_named(ClassId::NAME_ERROR, format!("wrong constant name {n}"), s, Value::class(c));
            }
            return const_get_or_missing(vm, c, &n, inherit, true, a.top());
        }
        let path = vm.str_arg(&a, 0)?;
        if vm.str(vm.arg(&a, 0)).is_some_and(|s| s.enc() != Enc::UTF8 && !s.is_ascii()) {
            // (every constant that is not ASCII has a name in UTF-8)
            return err(ClassId::NAME_ERROR, format!("wrong constant name {path}"));
        }
        let wrong = || err(ClassId::NAME_ERROR, format!("wrong constant name {path}"));
        let (mut m, rest, mut first) = match path.strip_prefix("::") {
            Some(r) => (Value::class(ClassId::OBJECT), r, false),
            None => (vm.recv(&a), path.as_str(), true),
        };
        for seg in rest.split("::") {
            if seg.is_empty() {
                return wrong();
            }
            let Kind::Class(k) = m.kind() else {
                return err(ClassId::TYPE_ERROR, format!("{path} does not refer to class/module"));
            };
            if !const_name_ok(seg) {
                return err(ClassId::NAME_ERROR, format!("wrong constant name {seg}"));
            }
            m = const_get_or_missing(vm, k, seg, inherit, first, a.top())?;
            first = false;
        }
        Ok(m)
    });
    vm.def(ClassId::MODULE, "const_missing", 1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let name = vm.name_arg(&a, 0)?;
        let msg = if c == ClassId::OBJECT { format!("uninitialized constant {}", name.name()) } else { format!("uninitialized constant {}::{}", vm.class_display(c), name.name()) };
        err_named(ClassId::NAME_ERROR, msg, name, Value::class(c))
    });
    vm.def(ClassId::MODULE, "const_set", 2, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let name = vm.name_arg(&a, 0)?;
        if !const_name_ok(&name.name()) {
            return err_named(ClassId::NAME_ERROR, format!("wrong constant name {}", name.name()), name, Value::class(c));
        }
        let v = vm.arg(&a, 1);
        vm.set_constant(c, name, v, a.top())?;
        // Read again: the warning of a constant set twice calls `Warning.warn`.
        Ok(vm.arg(&a, 1))
    });
    vm.def(ClassId::MODULE, "const_source_location", -1, |vm, a| {
        if !(1..=2).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        }
        let Kind::Class(mut c) = vm.recv(&a).kind() else { unreachable!() };
        let orig = c;
        let inherit = a.argc < 2 || vm.arg(&a, 1).truthy();
        let path = match vm.arg(&a, 0).kind() {
            Kind::Symbol(s) => s.name(),
            _ => vm.str_arg(&a, 0)?,
        };
        let (mut segs, mut name) = (path.split("::").peekable(), path.as_str());
        if let Some(r) = path.strip_prefix("::") {
            (c, segs) = (ClassId::OBJECT, r.split("::").peekable());
        }
        while let Some(seg) = segs.next() {
            if !const_name_ok(seg) {
                return err_named(ClassId::NAME_ERROR, format!("wrong constant name {path}"), intern(&path), Value::class(orig));
            }
            name = seg;
            if segs.peek().is_some() {
                if vm.may_autoload(intern(seg)) {
                    vm.autoload_search(c, intern(seg), inherit, false, false, a.top())?;
                }
                match const_get_in(vm, c, seg, inherit, true)?.kind() {
                    Kind::Class(k) => c = k,
                    _ => return err(ClassId::TYPE_ERROR, format!("{path} does not refer to class/module")),
                }
            }
        }
        match vm.const_source_location(c, intern(name), inherit) {
            None => Ok(Value::NIL),
            Some(None) => Ok(vm.new_array(Vec::new())),
            Some(Some((file, line))) => {
                let file = vm.new_string(file.into_bytes());
                Ok(vm.new_array(vec![file, Value::fixnum(line as i64).unwrap()]))
            }
        }
    });
    let list: Builtin = |vm, a| instance_methods(vm, &a, &[Visibility::Public, Visibility::Protected]);
    vm.def(ClassId::MODULE, "instance_methods", -1, list);
    vm.def(ClassId::MODULE, "public_instance_methods", -1, |vm, a| instance_methods(vm, &a, &[Visibility::Public]));
    vm.def(ClassId::MODULE, "private_instance_methods", -1, |vm, a| instance_methods(vm, &a, &[Visibility::Private]));
    vm.def(ClassId::MODULE, "protected_instance_methods", -1, |vm, a| instance_methods(vm, &a, &[Visibility::Protected]));
    vm.def(ClassId::KERNEL, "methods", -1, |vm, a| {
        vm.load_ext_all(a.top())?;
        if a.argc == 1 && !vm.arg(&a, 0).truthy() {
            let names = singleton_methods(vm, vm.class_of(vm.recv(&a)), true);
            return Ok(vm.new_array(names.into_iter().map(Value::symbol).collect()));
        }
        object_methods(vm, &a, &[Visibility::Public, Visibility::Protected])
    });
    vm.def(ClassId::KERNEL, "public_methods", -1, |vm, a| object_methods(vm, &a, &[Visibility::Public]));
    vm.def(ClassId::KERNEL, "private_methods", -1, |vm, a| object_methods(vm, &a, &[Visibility::Private]));
    vm.def(ClassId::KERNEL, "protected_methods", -1, |vm, a| object_methods(vm, &a, &[Visibility::Protected]));
}

/// Module#instance_methods and the others (CRuby's class_instance_method_list): the names of
/// the visibilities `vis`, each as the first entry in the ancestors has it (an undef hides it),
/// of the module itself only if `inherit` is false.  By ancestor, then by name order of
/// interning (CRuby: its method tables' order).  garuby's hidden `__` helpers are left out.
fn instance_methods(vm: &mut Vm, a: &Args, vis: &[Visibility]) -> Result {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    vm.load_ext_all(a.top())?;
    let Kind::Class(c) = vm.recv(a).kind() else { unreachable!() };
    let inherit = a.argc == 0 || vm.arg(a, 0).truthy();
    let mut owners = if inherit { vm.ancestor_list(c) } else { vec![c] };
    // (a refinement's superclass is the class it refines)
    if inherit && let Some(k) = vm.refined_class(c) {
        owners.extend(vm.ancestor_list(k));
    }
    Ok(method_list(vm, &owners, vis))
}

/// Kernel#public_methods and friends: `all` false stops after the object's real class.
fn object_methods(vm: &mut Vm, a: &Args, vis: &[Visibility]) -> Result {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    vm.load_ext_all(a.top())?;
    let c = vm.class_of(vm.recv(a));
    let mut owners = vm.ancestor_list(c);
    if a.argc == 1 && !vm.arg(a, 0).truthy() {
        let real = vm.real_class(c);
        if let Some(i) = owners.iter().position(|&k| k == real) {
            owners.truncate(i + 1);
        }
    }
    Ok(method_list(vm, &owners, vis))
}

fn method_list(vm: &mut Vm, owners: &[ClassId], vis: &[Visibility]) -> Value {
    const REAL: [&str; 5] = ["__send__", "__id__", "__method__", "__dir__", "__callee__"];
    let mut seen: Vec<Sym> = Vec::new();
    let mut out = Vec::new();
    for &k in owners {
        let mut own: Vec<(Sym, Option<Visibility>)> = vm
            .methods
            .iter()
            .filter(|&(&(o, _), _)| o == k)
            .map(|(&(_, mid), m)| (mid, if matches!(m, Method::Undef) { None } else { Some(vm.visibility.get(&(k, mid)).copied().unwrap_or(Visibility::Public)) }))
            .collect();
        own.sort_by_key(|e| e.0.0);
        for (mid, v) in own {
            if seen.contains(&mid) {
                continue;
            }
            seen.push(mid);
            let n = mid.name();
            if v.is_some_and(|v| vis.contains(&v)) && (!n.starts_with("__") || REAL.contains(&n.as_str()) || vm.user_defined(k, mid)) {
                out.push(Value::symbol(mid));
            }
        }
    }
    vm.new_array(out)
}

// --- File.basename, extname, binread: the prelude's File calls these (prelude.rb)

fn file_helpers(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "__file_basename", 2, |vm, a| {
        let (path, e) = path_bytes(vm, &a)?;
        let suffix = if vm.arg(&a, 1) == Value::NIL { Vec::new() } else { vm.bytes_arg(&a, 1)? };
        Ok(vm.new_str(path_basename(&path, &suffix).to_vec(), e))
    });
    vm.def_private(ClassId::KERNEL, "__file_extname", 1, |vm, a| {
        let (path, e) = path_bytes(vm, &a)?;
        Ok(vm.new_str(path_extname(path_base(&path)).to_vec(), e))
    });
    // The contents, or [errno, message] if the file cannot be read.
    // The message of a SystemCallError: "<strerror> @ <func> - <message>" (errno nil: "unknown error").
    vm.def_private(ClassId::KERNEL, "__syscall_message", 3, |vm, a| {
        let n = vm.arg(&a, 0);
        let mut m = if n.is_fixnum() {
            let s = std::io::Error::from_raw_os_error(n.as_fixnum() as i32).to_string();
            s.split(" (os error").next().unwrap_or("").to_string()
        } else {
            "unknown error".to_string()
        };
        let (func, msg) = (vm.string_bytes(vm.arg(&a, 2)).map(|b| b.to_vec()), vm.string_bytes(vm.arg(&a, 1)).map(|b| b.to_vec()));
        if let Some(f) = func.filter(|_| n.is_fixnum()) {
            m += &format!(" @ {}", String::from_utf8_lossy(&f));
        }
        if let Some(s) = msg {
            m += &format!(" - {}", String::from_utf8_lossy(&s));
        }
        Ok(vm.new_string(m.into_bytes()))
    });
    vm.def_private(ClassId::KERNEL, "__file_binread", 1, |vm, a| {
        let (path, _) = path_bytes(vm, &a)?;
        use std::os::unix::ffi::OsStrExt;
        match std::fs::read(std::ffi::OsStr::from_bytes(&path)) {
            Ok(bytes) => Ok(vm.new_str(bytes, Enc::BINARY)),
            Err(e) => {
                let msg = e.to_string();
                let msg = msg.split(" (os error").next().unwrap_or("").as_bytes().to_vec();
                let errno = Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap();
                // The String is a root while the Array is allocated (a pending object's fields are).
                let msg = vm.new_string(msg);
                Ok(vm.new_array(vec![errno, msg]))
            }
        }
    });
}

/// `File.method_missing`, defined after the prelude made File (vm.rs `run_main`; in the prelude the
/// line costs ~40K startup instructions): loads fileext.rb, removes itself and calls the method again.
pub(crate) fn file_stub(vm: &mut Vm) {
    let file = vm.classes[ClassId::OBJECT.0 as usize].constants[&intern("File")];
    let sc = vm.singleton_class(file).expect("File has a singleton class");
    // Symbol includes Comparable (it is defined by the prelude).
    if let Some(Kind::Class(cmp)) = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Comparable")).map(|v| v.kind()) {
        vm.mix_in(ClassId::SYMBOL, cmp, false).expect("Symbol includes Comparable");
    }
    vm.def_private(sc, "method_missing", -1, |vm, a| {
        fileext_helpers(vm);
        lazy_load(vm, &a, "File", "<internal:fileext>", include_bytes!("fileext.rb"))
    });
}

/// fileext.rb, by a constant that it makes.
pub(crate) fn load_fileext(vm: &mut Vm, top: usize) -> Result<()> {
    let file = vm.classes[ClassId::OBJECT.0 as usize].constants[&intern("File")];
    // (what its `method_missing` does with a method that is there then)
    vm.send(file, intern("__loaded"), &[], top).map(|_| ())
}

fn time_now_def(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "__time_now", 0, |vm, _a| {
        let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Ok(vm.new_array(vec![Value::fixnum(d.as_secs() as i64).unwrap(), Value::fixnum(d.subsec_nanos() as i64).unwrap()]))
    });
}

/// `Time`, a class with no methods until the first call of one of its class methods (`Time.now` /
/// `Time.at`), which loads timeext.rb the way `File.method_missing` loads fileext.rb.
pub(crate) fn time_stub(vm: &mut Vm) {
    // Random: urandom (tmpdir's names) and random.rs.
    let random = vm.new_class(ClassId::OBJECT, intern("Random"), Some(ClassId::OBJECT), false);
    let rsc = vm.singleton_class(Value::class(random)).expect("Random has a singleton class");
    vm.def(rsc, "urandom", 1, |vm, a| {
        let n = vm.arg(&a, 0);
        if !n.is_fixnum() || !(0..=1 << 20).contains(&n.as_fixnum()) {
            return err(ClassId::ARGUMENT_ERROR, "urandom needs an Integer of 0..1048576");
        }
        let mut buf = vec![0u8; n.as_fixnum() as usize];
        let read = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf));
        if let Err(e) = read {
            return err(ClassId::RUNTIME_ERROR, e.to_string());
        }
        Ok(vm.new_str(buf, Enc::BINARY))
    });
    crate::random::define_class(vm, random);
    let dir = vm.new_class(ClassId::OBJECT, intern("Dir"), Some(ClassId::OBJECT), false);
    let dsc = vm.singleton_class(Value::class(dir)).expect("Dir has a singleton class");
    vm.def_private(dsc, "method_missing", -1, |vm, a| {
        if let Kind::Class(dir) = vm.classes[ClassId::OBJECT.0 as usize].constants[&intern("Dir")].kind() {
            let dsc = vm.singleton_class(Value::class(dir))?;
            vm.methods.remove(&(dsc, intern("new")));
            vm.visibility.remove(&(dsc, intern("new")));
        }
        crate::dirglob::define(vm);
        // nil, or the errno.
        vm.def_private(ClassId::KERNEL, "__dir_mkdir", 2, |vm, a| {
            use std::os::unix::{ffi::OsStrExt, fs::DirBuilderExt};
            let path = vm.bytes_arg(&a, 0)?;
            let mode = vm.arg(&a, 1);
            if !mode.is_fixnum() {
                return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
            }
            let mut b = std::fs::DirBuilder::new();
            b.mode(mode.as_fixnum() as u32);
            match b.create(std::ffi::OsStr::from_bytes(&path)) {
                Ok(()) => Ok(Value::NIL),
                Err(e) => Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
            }
        });
        // The names (no "." / ".."), or the errno.
        vm.def_private(ClassId::KERNEL, "__dir_children", 1, |vm, a| {
            use std::os::unix::ffi::OsStrExt;
            let path = vm.bytes_arg(&a, 0)?;
            let rd = match std::fs::read_dir(std::ffi::OsStr::from_bytes(&path)) {
                Ok(rd) => rd,
                Err(e) => return Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
            };
            let mut names = Vec::new();
            for ent in rd.flatten() {
                names.push(ent.file_name().as_bytes().to_vec());
            }
            let mark = vm.ec.roots.len();
            for n in names {
                let v = vm.new_external_string(n);
                vm.push_root(v);
            }
            let elems: Vec<Value> = vm.ec.roots[mark..].to_vec();
            let arr = vm.new_array(elems);
            vm.ec.roots.truncate(mark);
            Ok(arr)
        });
        vm.def_private(ClassId::KERNEL, "__dir_rmdir", 1, |vm, a| {
            use std::os::unix::ffi::OsStrExt;
            let path = vm.bytes_arg(&a, 0)?;
            match std::fs::remove_dir(std::ffi::OsStr::from_bytes(&path)) {
                Ok(()) => Ok(Value::NIL),
                Err(e) => Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
            }
        });
        vm.def_private(ClassId::KERNEL, "__dir_chdir", 1, |vm, a| {
            use std::os::unix::ffi::OsStrExt;
            let path = vm.bytes_arg(&a, 0)?;
            match std::env::set_current_dir(std::ffi::OsStr::from_bytes(&path)) {
                Ok(()) => Ok(Value::NIL),
                Err(e) => Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
            }
        });
        vm.def_private(ClassId::KERNEL, "__dir_pwd", 0, |vm, _a| {
            use std::os::unix::ffi::OsStrExt;
            match std::env::current_dir() {
                Ok(p) => Ok(vm.new_external_string(p.as_os_str().as_bytes().to_vec())),
                Err(e) => Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
            }
        });
        lazy_load(vm, &a, "Dir", "<internal:dirext>", include_bytes!("dirext.rb"))
    });
    // (Class#new, once dirext.rb has `initialize`)
    vm.def(dsc, "new", -1, |vm, a| {
        let recv = vm.recv(&a);
        let args: Vec<Value> = std::iter::once(Value::symbol(intern("new"))).chain((0..a.argc).map(|i| vm.arg(&a, i))).collect();
        vm.send_kw(recv, intern("method_missing"), &args, a.blk, a.kw, a.top())
    });
    let time = vm.new_class(ClassId::OBJECT, intern("Time"), Some(ClassId::OBJECT), false);
    let sc = vm.singleton_class(Value::class(time)).expect("Time has a singleton class");
    vm.def_private(sc, "method_missing", -1, |vm, a| {
        time_now_def(vm);
        lazy_load(vm, &a, "Time", "<internal:timeext>", include_bytes!("timeext.rb"))
    });
    // `Time.new` is Class#new until timeext.rb loads (its own `Time.new` replaces this one).
    vm.def(sc, "new", -1, |vm, a| {
        time_now_def(vm);
        crate::require::load_source(vm, "<internal:timeext>", include_bytes!("timeext.rb"), a.top())?;
        let class = vm.classes[ClassId::OBJECT.0 as usize].constants[&intern("Time")];
        let sc = vm.singleton_class(class)?;
        vm.methods.remove(&(sc, intern("method_missing")));
        vm.visibility.remove(&(sc, intern("method_missing")));
        let recv = vm.recv(&a);
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_kw(recv, intern("new"), &args, a.blk, a.kw, a.top())
    });
    // Empty until the first Rational loads rational.rb (`rational_stubs`).
    vm.new_class(ClassId::OBJECT, intern("Rational"), Some(ClassId::NUMERIC), false);
    // Likewise Complex (`complex_stubs`): its class methods and constants load complex.rb.
    let cx = vm.new_class(ClassId::OBJECT, intern("Complex"), Some(ClassId::NUMERIC), false);
    let sc = vm.singleton_class(Value::class(cx)).expect("Complex has a singleton class");
    vm.def(sc, "rect", -1, |vm, a| complex_load(vm, &a, "rect"));
    vm.def(sc, "rectangular", -1, |vm, a| complex_load(vm, &a, "rectangular"));
    vm.def(sc, "polar", -1, |vm, a| complex_load(vm, &a, "polar"));
    vm.def_private(sc, "const_missing", 1, |vm, a| complex_load(vm, &a, "const_get"));
    // Encoding (encoding.rb) loads at the first class method or constant, or `String#encoding` (`encoding_stubs`).
    vm.new_class(ClassId::OBJECT, intern("EncodingError"), Some(ClassId::STANDARD_ERROR), false);
    let enc = vm.new_class(ClassId::OBJECT, intern("Encoding"), Some(ClassId::OBJECT), false);
    vm.encoding = Some(enc);
    let sc = vm.singleton_class(Value::class(enc)).expect("Encoding has a singleton class");
    vm.def_private(sc, "method_missing", -1, |vm, a| {
        let Kind::Symbol(name) = vm.arg(&a, 0).kind() else { return err(ClassId::ARGUMENT_ERROR, "no method name given") };
        encoding_load(vm, &a, name, 1)
    });
    vm.def_private(sc, "const_missing", 1, |vm, a| encoding_load(vm, &a, intern("const_get"), 0));
}

/// The String methods that need an Encoding: each loads encoding.rb (which redefines them all) and calls itself again.
fn encoding_stubs(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "__encoding", 1, |vm, a| encoding_load(vm, &a, intern("__encoding"), 0));
    macro_rules! stubs {
        ($($n:literal),*) => { $( vm.def(ClassId::STRING, $n, -1, |vm, a| encoding_load(vm, &a, intern($n), 0)); )* };
    }
    stubs!("encoding", "force_encoding", "encode", "encode!", "scrub", "scrub!");
    vm.def(ClassId::SYMBOL, "encoding", 0, |vm, a| encoding_load(vm, &a, intern("encoding"), 0));
    vm.def(ClassId::REGEXP, "encoding", 0, |vm, a| encoding_load(vm, &a, intern("encoding"), 0));
}

/// Loads encoding.rb and sends `name` (the arguments from `skip`) to the receiver again.
#[cold]
#[inline(never)]
fn encoding_load(vm: &mut Vm, a: &Args, name: Sym, skip: usize) -> Result {
    load_encoding(vm, a.top())?;
    // Read after the load (a GC point): the receiver and block stay rooted in the args.
    let recv = vm.recv(a);
    let args: Vec<Value> = (skip..a.argc).map(|i| vm.arg(a, i)).collect();
    vm.send_kw(recv, name, &args, a.blk, a.kw, a.top())
}

/// Loads encoding.rb, if it is not yet.
#[cold]
#[inline(never)]
pub(crate) fn load_encoding(vm: &mut Vm, top: usize) -> Result<()> {
    vm.make_lazy_classes();
    let class = Value::class(vm.encoding.expect("made by make_lazy_classes"));
    let sc = vm.singleton_class(class)?;
    if !vm.methods.contains_key(&(sc, intern("const_missing"))) {
        return Ok(());
    }
    for m in ["method_missing", "const_missing"] {
        vm.methods.remove(&(sc, intern(m)));
        vm.visibility.remove(&(sc, intern(m)));
    }
    crate::encoding::natives(vm);
    crate::require::load_source(vm, "<internal:encoding>", include_bytes!("encoding.rb"), top)?;
    Ok(())
}

/// An argument that names an encoding: an Encoding or a String (`rb_to_encoding`).
pub(crate) fn to_enc(vm: &mut Vm, v: Value, top: usize) -> Result<Enc> {
    if let Some(s) = vm.str(v) {
        if let Some(e) = s.enc().ascii_compat().then(|| Enc::find(s.b)).flatten() {
            return Ok(e);
        }
    }
    vm.push_root(v);
    let loaded = load_encoding(vm, top);
    let v = vm.pop_root();
    loaded?;
    let class = Value::class(vm.encoding.expect("made by make_lazy_classes"));
    let i = vm.send(class, intern("__index"), &[v], top)?;
    Ok(Enc::at(i.as_fixnum() as usize).expect("an encoding's number"))
}

/// The methods that make the first Complex: each loads complex.rb (which redefines them all) and calls itself again.
fn complex_stubs(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "Complex", -1, |vm, a| complex_load(vm, &a, "Complex"));
    // A `2i` literal (compile.rs).
    vm.def_private(ClassId::KERNEL, "__imaginary", 1, |vm, a| complex_load(vm, &a, "__imaginary"));
    vm.def(ClassId::STRING, "to_c", 0, |vm, a| complex_load(vm, &a, "to_c"));
    macro_rules! stubs {
        ($($n:literal),*) => { $( vm.def(ClassId::NUMERIC, $n, 0, |vm, a| complex_load(vm, &a, $n)); )* };
    }
    stubs!("real", "imaginary", "imag", "real?", "conj", "conjugate", "abs2", "arg", "angle", "phase", "polar", "rect", "rectangular", "i", "to_c");
}

/// `__tally_up(h, k)`: Enumerable#tally's count of `k` in the Hash `h` (rb_enum_tally_up).
fn tally_up(vm: &mut Vm, a: Args) -> Result {
    let (h, k) = (vm.arg(&a, 0), vm.arg(&a, 1));
    let count = match vm.hash_get(h, k, a.top())? {
        None => Value::fixnum(1).unwrap(),
        Some(n) if n.is_fixnum() && n.as_fixnum() < Value::FIXNUM_MAX => Value::fixnum(n.as_fixnum() + 1).unwrap(),
        Some(n) => {
            let Some(b) = vm.bignum_of(n) else {
                return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Integer)", operand_name(vm, n)));
            };
            let b = b.add(&crate::bigint::BigInt::from_i64(1));
            vm.new_integer(b)
        }
    };
    let (h, k) = (vm.arg(&a, 0), vm.arg(&a, 1));
    vm.hash_set(h, k, count, a.top())?;
    Ok(Value::NIL)
}

/// The natives of ext.rb: byte-wise substring search (`__bindex(sub, from)` first at or after `from`,
/// `__brindex(sub, from)` last starting at or before `from`) and the codepoint of the first character.
pub(crate) fn ext_natives(vm: &mut Vm) {
    // rb_eql_opt: the same object (a NaN too) is not asked
    vm.def_private(ClassId::KERNEL, "__eql_opt", 2, |vm, a| {
        let (x, y) = (vm.arg(&a, 0), vm.arg(&a, 1));
        if x == y { Ok(Value::TRUE) } else { vm.send(x, intern("eql?"), &[y], a.top()) }
    });
    // rb_check_array_type
    vm.def_private(ClassId::KERNEL, "__check_array_type", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        if vm.array(x).is_some() {
            return Ok(x);
        }
        Ok(vm.check_array_type(x, a.top())?.unwrap_or(Value::NIL))
    });
    let e = const_class(vm, ClassId::OBJECT, "Enumerable").unwrap();
    vm.def_private(e, "__tally_up", 2, tally_up);
    // Integer#pow(e, m) (not by the operators: the program may redefine them).
    vm.def_private(ClassId::INTEGER, "__powmod", 2, |vm, a| {
        let (Some(b), Some(e), Some(m)) = (vm.big_of(vm.recv(&a)), vm.big_of(vm.arg(&a, 0)), vm.big_of(vm.arg(&a, 1))) else {
            let what = if vm.is_integer(vm.arg(&a, 0)) { "all arguments are integers" } else { "a 1st argument is integer" };
            return err(ClassId::TYPE_ERROR, format!("Integer#pow() 2nd argument not allowed unless {what}"));
        };
        if e.cmp(&crate::bigint::BigInt::from_i64(0)).is_lt() {
            return err(ClassId::RANGE_ERROR, "Integer#pow() 1st argument cannot be negative when 2nd argument specified");
        }
        if m.is_zero() {
            return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
        }
        let mut b = b.divmod_floor(&m).1;
        let mut r = crate::bigint::BigInt::from_i64(1).divmod_floor(&m).1;
        for i in 0..e.bits() {
            if e.bit(i) {
                r = r.mul(&b).divmod_floor(&m).1;
            }
            if i + 1 < e.bits() {
                b = b.mul(&b).divmod_floor(&m).1;
            }
        }
        Ok(vm.new_integer(r))
    });
    vm.def_private_late(ClassId::KERNEL, "catch", -1, |vm, a| {
        Vm::check_args(&a, 0, 1)?;
        if a.blk == NO_BLOCK {
            return err(ClassId::LOCAL_JUMP_ERROR, "no block given");
        }
        let tag = if a.argc == 1 { vm.arg(&a, 0) } else { vm.new_object(ClassId::OBJECT) };
        vm.catch_tag(&a, tag)
    });
    vm.def_private_late(ClassId::KERNEL, "throw", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let value = |vm: &Vm| if a.argc == 2 { vm.arg(&a, 1) } else { Value::NIL };
        if let Some(r) = vm.throw_tag(vm.arg(&a, 0), value(vm)) {
            return r;
        }
        let shown = vm.send(vm.arg(&a, 0), intern("inspect"), &[], a.top())?;
        let msg = [b"uncaught throw ", vm.string_bytes(shown).unwrap_or_default()].concat();
        let msg = vm.new_string(msg);
        let class = const_class(vm, ClassId::OBJECT, "UncaughtThrowError").expect("ext.rb");
        let e = vm.send(Value::class(class), intern("new"), &[vm.arg(&a, 0), value(vm), msg], a.top())?;
        let _ = set_cause(vm, e, None);
        Err(vm.error_from(e))
    });
    vm.def_private(ClassId::FLOAT, "__next_float", 1, |vm, a| {
        let x = vm.float_of(vm.recv(&a)).unwrap_or(0.0);
        let r = if vm.arg(&a, 0).as_fixnum() > 0 { x.next_up() } else { x.next_down() };
        Ok(vm.new_float(r))
    });
    vm.def_private(ClassId::HASH, "__default_proc", 0, |vm, a| Ok(vm.hash(vm.recv(&a)).unwrap().default_proc));
    vm.def_private(ClassId::HASH, "__set_default_proc", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let p = vm.arg(&a, 0);
        let h = vm.hash_mut(vm.recv(&a));
        h.default_proc = p;
        h.default = Value::NIL;
        Ok(p)
    });
    // setbyte(index, byte) with the index checked in ext.rb.
    vm.def_private(ClassId::STRING, "__setbyte", 2, |vm, a| {
        let (i, b) = (vm.arg(&a, 0).as_fixnum() as usize, vm.arg(&a, 1).as_fixnum() as u8);
        let s = vm.recv(&a);
        let t = vm.heap.tag(s);
        let Some(x) = vm.heap.string_mut(s).expect("not a String").get_mut(i) else {
            return err(ClassId::INDEX_ERROR, format!("index {i} out of string"));
        };
        *x = b;
        // (an ASCII text stays one: a loop of them does not count it again at each)
        if t.ascii() && b < 0x80 {
            vm.heap.set_tag(s, t);
        }
        Ok(Value::NIL)
    });
    // exit!: no at_exit, no ensure.
    vm.def_private(ClassId::KERNEL, "__exit_now", 1, |vm, a| {
        let code = vm.arg(&a, 0).as_fixnum() as i32;
        std::process::exit(code)
    });
    crate::vm::signals::define(vm);
}

#[cold]
#[inline(never)]
fn complex_load(vm: &mut Vm, a: &Args, name: &str) -> Result {
    // Math.hypot / atan2 / cos / sin / sqrt / exp / log on Floats, for complex.rb (there is no Math module).
    vm.def_private(ClassId::KERNEL, "__fmath", 3, |vm, a| {
        let (op, x, y) = (vm.arg(&a, 0).as_fixnum(), vm.float_of(vm.arg(&a, 1)).unwrap_or(0.0), vm.float_of(vm.arg(&a, 2)).unwrap_or(0.0));
        let r = match op {
            0 => x.hypot(y),
            1 => x.atan2(y),
            2 => x.cos(),
            3 => x.sin(),
            4 => x.sqrt(),
            5 => x.exp(),
            _ => x.ln(),
        };
        Ok(vm.new_float(r))
    });
    crate::require::load_source(vm, "<internal:complex>", include_bytes!("complex.rb"), a.top())?;
    let class = const_class(vm, ClassId::OBJECT, "Complex").unwrap();
    let meta = vm.classes[class.0 as usize].meta.unwrap();
    def_lazy(vm, meta, "__sign_neg?", 1, |vm, a| Ok(Value::bool(complex_negative(vm, vm.arg(&a, 0), a.top())?)));
    def_lazy(vm, class, "__fmt", 1, complex_format);
    def_lazy(vm, class, "-@", 0, |vm, a| complex_negate(vm, &a, true));
    def_lazy(vm, class, "conjugate", 0, |vm, a| complex_negate(vm, &a, false));
    def_lazy(vm, class, "conj", 0, |vm, a| complex_negate(vm, &a, false));
    def_lazy(vm, class, "<=>", 1, complex_compare);
    def_lazy(vm, class, "==", 1, complex_equal);
    let recv = vm.recv(a);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(a, i)).collect();
    vm.send_kw(recv, intern(name), &args, a.blk, a.kw, a.top())
}

/// `Vm::def` for a class whose Ruby source was just loaded: a method the program defined before stays (`Vm::set_method`).
pub(crate) fn def_lazy(vm: &mut Vm, class: ClassId, name: &str, arity: i32, f: Builtin) {
    let mid = intern(name);
    vm.internal_load += 1;
    vm.set_method(class, mid, Method::Builtin(f, arity, class, mid), Visibility::Public);
    vm.internal_load -= 1;
}

fn complex_negative(vm: &mut Vm, x: Value, top: usize) -> Result<bool> {
    if let Some(f) = vm.float_of(x) {
        return Ok(!f.is_nan() && f.is_sign_negative());
    }
    if vm.is_integer(x) {
        return Ok(crate::bignum::integer_sign(vm, x).is_lt());
    }
    if const_class(vm, ClassId::OBJECT, "Rational") == Some(vm.real_class(vm.class_of(x))) {
        let n = crate::bignum::rational_parts(vm, x).0;
        return Ok(crate::bignum::integer_sign(vm, n).is_lt());
    }
    Ok(vm.send(x, intern("<"), &[Value::fixnum(0).unwrap()], top)?.truthy())
}

fn complex_zero(vm: &mut Vm, x: Value, top: usize) -> Result<bool> {
    let zero = Value::fixnum(0).unwrap();
    if vm.is_integer(x) {
        return Ok(x == zero);
    }
    if let Some(f) = vm.float_of(x) {
        return Ok(f == 0.0);
    }
    if const_class(vm, ClassId::OBJECT, "Rational") == Some(vm.real_class(vm.class_of(x))) {
        return Ok(crate::bignum::rational_parts(vm, x).0 == zero);
    }
    Ok(vm.send(x, intern("=="), &[zero], top)?.truthy())
}

fn complex_compare(vm: &mut Vm, a: Args) -> Result {
    let other = vm.arg(&a, 0);
    if !vm.subclass_of(vm.class_of(other), ClassId::NUMERIC) {
        return coerce_op(vm, &a, "<=>").unwrap_or(Ok(Value::NIL));
    }
    let (real, imag) = (intern("@real"), intern("@image"));
    if !complex_zero(vm, vm.get_ivar(vm.recv(&a), imag), a.top())? {
        return Ok(Value::NIL);
    }
    let other = vm.arg(&a, 0);
    let other = if vm.real_class(vm.class_of(other)) == vm.real_class(vm.class_of(vm.recv(&a))) {
        if !complex_zero(vm, vm.get_ivar(other, imag), a.top())? {
            return Ok(Value::NIL);
        }
        vm.get_ivar(vm.arg(&a, 0), real)
    } else {
        other
    };
    vm.send(vm.get_ivar(vm.recv(&a), real), intern("<=>"), &[other], a.top())
}

fn complex_equal(vm: &mut Vm, a: Args) -> Result {
    let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
    let (real, imag) = (intern("@real"), intern("@image"));
    let same_class = vm.real_class(vm.class_of(s)) == vm.real_class(vm.class_of(o));
    if same_class {
        if !complex_part_equal(vm, vm.get_ivar(s, real), vm.get_ivar(o, real), a.top())? {
            return Ok(Value::FALSE);
        }
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        return Ok(Value::bool(complex_part_equal(vm, vm.get_ivar(s, imag), vm.get_ivar(o, imag), a.top())?));
    }
    if vm.subclass_of(vm.class_of(o), ClassId::NUMERIC) && numeric_real(vm, o, a.top())? {
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        if !complex_part_equal(vm, vm.get_ivar(s, real), o, a.top())? {
            return Ok(Value::FALSE);
        }
        return Ok(Value::bool(complex_zero(vm, vm.get_ivar(vm.recv(&a), imag), a.top())?));
    }
    Ok(Value::bool(complex_part_equal(vm, vm.arg(&a, 0), vm.recv(&a), a.top())?))
}

fn numeric_real(vm: &mut Vm, x: Value, top: usize) -> Result<bool> {
    if vm.is_integer(x) || vm.float_of(x).is_some()
        || const_class(vm, ClassId::OBJECT, "Rational") == Some(vm.real_class(vm.class_of(x)))
    {
        return Ok(true);
    }
    Ok(vm.send(x, intern("real?"), &[], top)?.truthy())
}

fn complex_part_equal(vm: &mut Vm, x: Value, y: Value, top: usize) -> Result<bool> {
    if vm.float_of(x).is_some() || vm.float_of(y).is_some() {
        // NUM2DBL of both (f_eqeq_p of complex.c)
        let rational = const_class(vm, ClassId::OBJECT, "Rational");
        let num = |v: Value| {
            vm.num_of(v).or_else(|| (rational == Some(vm.real_class(vm.class_of(v)))).then(|| crate::bignum::rational_f64(vm, v))?)
        };
        if let (Some(x), Some(y)) = (num(x), num(y)) {
            return Ok(x == y);
        }
    } else if x == y || x.both_fixnum(y) {
        return Ok(x == y);
    }
    Ok(vm.send(x, intern("=="), &[y], top)?.truthy())
}

fn complex_negate(vm: &mut Vm, a: &Args, both: bool) -> Result {
    let r = vm.get_ivar(vm.recv(a), intern("@real"));
    let r = if both { complex_negate_part(vm, r, a.top())? } else { r };
    vm.push_root(r);
    let i = vm.get_ivar(vm.recv(a), intern("@image"));
    let i = complex_negate_part(vm, i, a.top());
    let r = vm.pop_root();
    let c = vm.real_class(vm.class_of(vm.recv(a)));
    vm.send(Value::class(c), intern("__new"), &[r, i?], a.top())
}

fn complex_negate_part(vm: &mut Vm, x: Value, top: usize) -> Result {
    if x.is_fixnum() {
        return Ok(vm.new_integer_i128(-(x.as_fixnum() as i128)));
    }
    if let Some(b) = vm.bignum_of(x) {
        let b = b.neg();
        return Ok(vm.new_integer(b));
    }
    if let Some(f) = vm.float_of(x) {
        return Ok(vm.new_float(-f));
    }
    if let Some(class) = const_class(vm, ClassId::OBJECT, "Rational")
        && class == vm.real_class(vm.class_of(x))
    {
        let (n, d) = crate::bignum::rational_parts(vm, x);
        let Some(n) = vm.big_of(n) else {
            return err(ClassId::TYPE_ERROR, "not an integer");
        };
        vm.push_root(d);
        let n = vm.new_integer(n.neg());
        let d = vm.pop_root();
        return vm.send(Value::class(class), intern("__new"), &[n, d], top);
    }
    vm.send(x, intern("-@"), &[], top)
}

fn complex_format(vm: &mut Vm, a: Args) -> Result {
    let show = if vm.arg(&a, 0) == Value::symbol(intern("inspect")) { inspect } else { to_s };
    let imag = intern("@image");
    let negative = complex_negative(vm, vm.get_ivar(vm.recv(&a), imag), a.top())?;
    let r = vm.get_ivar(vm.recv(&a), intern("@real"));
    let r = show(vm, r, a.top())?;
    let mut bytes = vm.string_bytes(r).unwrap().to_vec();
    bytes.push(if negative { b'-' } else { b'+' });

    let i = vm.get_ivar(vm.recv(&a), imag);
    let magnitude = if i.is_fixnum() {
        vm.new_integer_i128((i.as_fixnum() as i128).abs())
    } else if let Some(n) = vm.bignum_of(i) {
        let n = n.abs();
        vm.new_integer(n)
    } else if let Some(f) = vm.float_of(i) {
        vm.new_float(f.abs())
    } else if let Some(class) = const_class(vm, ClassId::OBJECT, "Rational")
        && class == vm.real_class(vm.class_of(i))
    {
        let (n, d) = crate::bignum::rational_parts(vm, i);
        if negative {
            let Some(n) = vm.big_of(n) else {
                return err(ClassId::TYPE_ERROR, "not an integer");
            };
            vm.push_root(d);
            let n = vm.new_integer(n.abs());
            let d = vm.pop_root();
            vm.send(Value::class(class), intern("__new"), &[n, d], a.top())?
        } else {
            i
        }
    } else {
        vm.send(i, intern("abs"), &[], a.top())?
    };
    let s = show(vm, magnitude, a.top())?;
    let s = vm.string_bytes(s).unwrap();
    bytes.extend_from_slice(s);
    if !s.last().is_some_and(u8::is_ascii_digit) {
        bytes.push(b'*');
    }
    bytes.push(b'i');
    Ok(vm.new_string(bytes))
}

/// Kernel#Integer beyond the plain one-argument case (and its errors): kinteger.rb's `__integer_slow`.
#[cold]
#[inline(never)]
fn integer_slow(vm: &mut Vm, a: &Args) -> Result {
    integer_send(vm, a, "__integer_slow")
}

/// A string the fast path refused (`0d19`, `0_8`, ...): kinteger.rb's `__integer_try` gives nil when it is not
/// an Integer either, and the error is raised here (so the backtrace has `Integer` only).
#[cold]
#[inline(never)]
fn integer_retry(vm: &mut Vm, a: &Args) -> Result {
    // (only ASCII is a number: a broken String is not looked at further)
    if vm.str(vm.arg(a, 0)).is_some_and(|s| s.is_ascii()) {
        let r = integer_send(vm, a, "__integer_try")?;
        if r != Value::NIL {
            return Ok(r);
        }
    }
    let e = vm.inspect_enc();
    let text = string_inspect(vm.str(vm.arg(a, 0)).unwrap(), e);
    err(ClassId::ARGUMENT_ERROR, format!("invalid value for Integer(): {text}"))
}

fn integer_send(vm: &mut Vm, a: &Args, name: &str) -> Result {
    let slow = intern(name);
    if vm.lookup(ClassId::KERNEL, intern("__integer_slow")).is_none() {
        crate::require::load_source(vm, "<internal:kinteger>", include_bytes!("kinteger.rb"), a.top())?;
    }
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(a, i)).collect();
    let recv = vm.recv(a);
    vm.send_kw(recv, slow, &args, a.blk, a.kw, a.top())
}

/// The methods that make the first Rational: each loads rational.rb (which redefines them all) and calls itself again.
fn rational_stubs(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "Rational", -1, |vm, a| rational_load(vm, &a, "Rational"));
    // Kernel#Float: kfloat.rb redefines it.
    vm.def(ClassId::KERNEL, "Float", -1, |vm, a| {
        crate::require::load_source(vm, "<internal:kfloat>", include_bytes!("kfloat.rb"), a.top())?;
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        let recv = vm.recv(&a);
        vm.send_kw(recv, intern("Float"), &args, a.blk, a.kw, a.top())
    });
    // A `3r` literal (compile.rs); not `Rational`, which a program may redefine.
    vm.def_private(ClassId::KERNEL, "__rational", 2, |vm, a| rational_load(vm, &a, "__rational"));
    vm.def(ClassId::INTEGER, "to_r", 0, |vm, a| rational_load(vm, &a, "to_r"));
    vm.def(ClassId::INTEGER, "rationalize", -1, |vm, a| rational_load(vm, &a, "rationalize"));
    vm.def(ClassId::INTEGER, "quo", 1, |vm, a| rational_load(vm, &a, "quo"));
    vm.def(ClassId::FLOAT, "to_r", 0, |vm, a| rational_load(vm, &a, "to_r"));
    vm.def(ClassId::FLOAT, "numerator", 0, |vm, a| rational_load(vm, &a, "numerator"));
    vm.def(ClassId::FLOAT, "denominator", 0, |vm, a| rational_load(vm, &a, "denominator"));
    vm.def(ClassId::FLOAT, "rationalize", -1, |vm, a| rational_load(vm, &a, "rationalize"));
    vm.def(ClassId::STRING, "to_r", 0, |vm, a| rational_load(vm, &a, "to_r"));
}

#[cold]
#[inline(never)]
fn rational_load(vm: &mut Vm, a: &Args, name: &str) -> Result {
    crate::require::load_source(vm, "<internal:rational>", include_bytes!("rational.rb"), a.top())?;
    let class = const_class(vm, ClassId::OBJECT, "Rational").unwrap();
    crate::bignum::rational_natives(vm, class);
    // Read after the load (a GC point): the receiver and block stay rooted in the args.
    let recv = vm.recv(a);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(a, i)).collect();
    vm.send_kw(recv, intern(name), &args, a.blk, a.kw, a.top())
}

/// `rb_check_funcall` on an argument. Read the call's values again after the response checks.
pub(crate) fn check_funcall_arg<const N: usize>(vm: &mut Vm, a: &Args, i: usize, name: &str, argv: impl Fn(&Vm) -> [Value; N]) -> Result<Option<Value>> {
    check_funcall(vm, |vm| vm.arg(a, i), name, argv, a.top())
}

/// `rb_check_funcall` on what `recv` reads (a root: it is read again after each call).
pub(crate) fn check_funcall<const N: usize>(vm: &mut Vm, recv: impl Fn(&Vm) -> Value, name: &str, argv: impl Fn(&Vm) -> [Value; N], top: usize) -> Result<Option<Value>> {
    check_funcall_id(vm, recv, intern(name), argv, top)
}

/// `check_funcall` of any number of arguments.
pub(crate) fn check_funcall_id<A>(vm: &mut Vm, recv: impl Fn(&Vm) -> Value, mid: Sym, argv: impl Fn(&Vm) -> A, top: usize) -> Result<Option<Value>>
where
    A: AsRef<[Value]>,
{
    gc_point!(vm);
    let call = |vm: &mut Vm| vm.send(recv(vm), mid, argv(vm).as_ref(), top);
    let class = vm.class_of(recv(vm));
    let respond_to = intern("respond_to?");
    let mut responds = false;
    if let Some(m) = vm.lookup(class, respond_to)
        && !matches!(m, Method::Builtin(_, _, ClassId::KERNEL, n) if n == respond_to)
    {
        let argc = match crate::method::entry_arity(vm, m) {
            1 => 1,
            n if n > 2 => return err(ClassId::ARGUMENT_ERROR, format!("respond_to? must accept 1 or 2 arguments (requires {n})")),
            _ => 2,
        };
        let args = [Value::symbol(mid), Value::TRUE];
        responds = vm.call(m, recv(vm), &args[..argc], NO_BLOCK, top)?.truthy();
        if !responds {
            return Ok(None);
        }
    }
    if vm.lookup(vm.class_of(recv(vm)), mid).is_some() {
        return call(vm).map(Some);
    }
    let respond_missing = intern("respond_to_missing?");
    let class = vm.class_of(recv(vm));
    if let Some(m) = vm.lookup(class, respond_missing)
        && !matches!(m, Method::Builtin(_, _, ClassId::KERNEL, n) if n == respond_missing)
    {
        if !vm.call(m, recv(vm), &[Value::symbol(mid), Value::TRUE], NO_BLOCK, top)?.truthy() {
            return Ok(None);
        }
        responds = true;
    }
    let missing = intern("method_missing");
    if vm.lookup(vm.class_of(recv(vm)), missing).is_none_or(|m| {
        matches!(m, Method::Builtin(_, _, ClassId::BASIC_OBJECT, n) if n == missing)
    }) {
        return Ok(None);
    }
    match call(vm) {
        Err(e) if !responds && vm.subclass_of(e.class, ClassId::NO_METHOD_ERROR)
            && vm.lookup(vm.class_of(recv(vm)), mid).is_none() => Ok(None),
        r => r.map(Some),
    }
}

/// rb_num_coerce_bin / relop for an Integer or Float `x op y` whose `y` is neither: `y.coerce(x)` gives
/// [x', y'], then `x' op y'`. None when `y` has no `coerce` (the caller raises its own error).
#[cold]
#[inline(never)]
pub(crate) fn coerce_op(vm: &mut Vm, a: &Args, op: &str) -> Option<Result> {
    let relop = matches!(op, "<" | "<=" | ">" | ">=");
    let pair = match check_funcall_arg(vm, a, 0, "coerce", |vm| [vm.recv(a)]) {
        Ok(Some(Value::NIL)) if relop || op == "<=>" => return None,
        Ok(pair) => pair?,
        Err(e) => return Some(Err(e)),
    };
    let r = (|| {
        let Some((p, q)) = vm.array(pair).and_then(|v| (v.len() == 2).then(|| (v[0], v[1]))) else {
            return err(ClassId::TYPE_ERROR, "coerce must return [x, y]");
        };
        let r = vm.send(p, intern(op), &[q], a.top())?;
        if r == Value::NIL && relop {
            // Read again after the calls (GC points).
            let (x, y) = (vm.recv(a), vm.arg(a, 0));
            return err(ClassId::ARGUMENT_ERROR, format!("{}: comparator returned nil", cmp_failed_head(vm, x, y)));
        }
        Ok(r)
    })();
    Some(r)
}

/// Integer#== / Float#== with a `y` of another class that has `coerce` (a Rational): `y == x`, as num_equal.
#[cold]
#[inline(never)]
pub(crate) fn coerce_eq(vm: &mut Vm, a: &Args) -> Result {
    let (x, y) = (vm.recv(a), vm.arg(a, 0));
    // Integer == Integer reaches here only without the opt_eq path (GARUBY_NO_OPT).  Else `y == x` decides, as CRuby's num_equal.
    if y.is_fixnum() || !y.is_object() && vm.is_plain_eq(y) {
        return Ok(Value::bool(x == y));
    }
    let r = vm.send(y, intern("=="), &[x], a.top())?;
    Ok(Value::bool(r.truthy()))
}

/// Loads `src`, removes the calling `method_missing` of the class `cname` and calls the method again.
fn lazy_load(vm: &mut Vm, a: &Args, cname: &str, path: &str, src: &[u8]) -> Result {
    let Kind::Symbol(name) = vm.arg(a, 0).kind() else { return err(ClassId::ARGUMENT_ERROR, "no method name given") };
    crate::require::load_source(vm, path, src, a.top())?;
    let class = vm.classes[ClassId::OBJECT.0 as usize].constants[&intern(cname)];
    let sc = vm.singleton_class(class)?;
    vm.methods.remove(&(sc, intern("method_missing")));
    vm.visibility.remove(&(sc, intern("method_missing")));
    // Read after the load (a GC point): the receiver and block stay rooted in the args.
    let recv = vm.recv(a);
    let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(a, i)).collect();
    vm.send_kw(recv, name, &args, a.blk, a.kw, a.top())
}

/// `[mode, size, uid, gid, mtime, mtime_ns, atime, atime_ns, ctime, ctime_ns, ino, dev, nlink, blksize, blocks, rdev, birth, birth_ns]`.
pub(crate) fn stat_array(vm: &mut Vm, m: &std::fs::Metadata) -> Result {
    let born = m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    use std::os::unix::fs::MetadataExt;
    let f = |n: i64| Value::fixnum(n).unwrap();
    Ok(vm.new_array(vec![
        f(m.mode() as i64), f(m.size() as i64), f(m.uid() as i64), f(m.gid() as i64), f(m.mtime()), f(m.mtime_nsec()), f(m.atime()), f(m.atime_nsec()), f(m.ctime()), f(m.ctime_nsec()),
        f(m.ino() as i64), f(m.dev() as i64), f(m.nlink() as i64), f(m.blksize() as i64), f(m.blocks() as i64), f(m.rdev() as i64),
        born.map_or(Value::NIL, |d| f(d.as_secs() as i64)), born.map_or(Value::NIL, |d| f(d.subsec_nanos() as i64)),
    ]))
}

/// The helpers of fileext.rb; defined when it is loaded (not at start, for the startup cost).
fn fileext_helpers(vm: &mut Vm) {
    crate::io::define_path_helpers(vm);
    // [mode, size, uid, gid], or the errno.
    fn stat_result(vm: &mut Vm, r: std::io::Result<std::fs::Metadata>) -> Result {
        match r {
            Ok(m) => stat_array(vm, &m),
            Err(e) => Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
        }
    }
    vm.def_private(ClassId::KERNEL, "__file_stat", 1, |vm, a| {
        use std::os::unix::ffi::OsStrExt;
        let path = vm.bytes_arg(&a, 0)?;
        stat_result(vm, std::fs::metadata(std::ffi::OsStr::from_bytes(&path)))
    });
    // Like __file_stat, without following a symbolic link.
    vm.def_private(ClassId::KERNEL, "__file_lstat", 1, |vm, a| {
        use std::os::unix::ffi::OsStrExt;
        let path = vm.bytes_arg(&a, 0)?;
        stat_result(vm, std::fs::symlink_metadata(std::ffi::OsStr::from_bytes(&path)))
    });
    // nil, or the errno.
    vm.def_private(ClassId::KERNEL, "__file_unlink", 1, |vm, a| {
        use std::os::unix::ffi::OsStrExt;
        let path = vm.bytes_arg(&a, 0)?;
        match std::fs::remove_file(std::ffi::OsStr::from_bytes(&path)) {
            Ok(()) => Ok(Value::NIL),
            Err(e) => Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
        }
    });
    // nil, or the errno.  `append` opens with O_APPEND; the file is created (0666 & ~umask) when it is missing.
    vm.def_private(ClassId::KERNEL, "__file_write", 3, |vm, a| {
        use std::io::Write;
        use std::os::unix::ffi::OsStrExt;
        let path = vm.bytes_arg(&a, 0)?;
        let Some(data) = vm.string_bytes(vm.arg(&a, 1)).map(|b| b.to_vec()) else { return err(ClassId::TYPE_ERROR, "no implicit conversion into String") };
        let append = vm.arg(&a, 2).truthy();
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true);
        if append { o.append(true); } else { o.truncate(true); }
        match o.open(std::ffi::OsStr::from_bytes(&path)).and_then(|mut f| f.write_all(&data)) {
            Ok(()) => Ok(Value::NIL),
            Err(e) => Ok(Value::fixnum(e.raw_os_error().unwrap_or(0) as i64).unwrap()),
        }
    });
    // [uid, gid, effective uid, gid, [groups]] of the process.
    vm.def_private(ClassId::KERNEL, "__file_ids", 0, |vm, _a| {
        let st = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let line = |k: &str| st.lines().find_map(|l| l.strip_prefix(k)).map_or(Vec::new(), |l| l.split_whitespace().filter_map(|n| n.parse::<i64>().ok()).collect::<Vec<_>>());
        let (u, g) = (line("Uid:"), line("Gid:"));
        if u.len() < 2 || g.len() < 2 {
            return err(ClassId::RUNTIME_ERROR, "/proc/self/status has no ids");
        }
        let f = |n: i64| Value::fixnum(n).unwrap();
        let groups = line("Groups:").into_iter().map(f).collect();
        let groups = vm.new_array(groups);
        Ok(vm.new_array(vec![f(u[0]), f(g[0]), f(u[1]), f(g[1]), groups]))
    });
    vm.def_private(ClassId::KERNEL, "__file_dirname", 2, |vm, a| {
        let path = vm.bytes_arg(&a, 0)?;
        let e = vm.str(vm.arg(&a, 0)).expect("a String").enc();
        Ok(vm.new_str(path_dirname(&path, usize::try_from(vm.arg(&a, 1).as_fixnum()).unwrap_or(0)).to_vec(), e))
    });
    // __file_join(an Array of Strings), as CRuby's rb_file_join.
    vm.def_private(ClassId::KERNEL, "__file_join", 1, |vm, a| {
        let n = vm.array(vm.arg(&a, 0)).map_or(0, |x| x.len());
        let mut out = crate::vm_str::Builder::new(crate::enc::Enc::US_ASCII);
        for i in 0..n {
            let x = vm.array(vm.arg(&a, 0)).expect("an Array")[i];
            let Some(s) = vm.str(x) else { return err(ClassId::TYPE_ERROR, "no implicit conversion into String") };
            if s.b.contains(&0) {
                return err(ClassId::ARGUMENT_ERROR, "string contains null byte");
            }
            if i == 0 {
                out = crate::vm_str::Builder::new(s.enc());
            } else if s.b.first() == Some(&b'/') {
                while out.b.last() == Some(&b'/') {
                    out.b.pop();
                }
            } else if out.b.last() != Some(&b'/') {
                out.ascii("/");
            }
            if let Err((x, y)) = out.push(s) {
                return vm.incompatible(x, y, a.top());
            }
        }
        Ok(out.finish(vm))
    });
    vm.def_private(ClassId::KERNEL, "__file_expand_path", 3, |vm, a| {
        let path = vm.bytes_arg(&a, 0)?;
        let dir = if vm.arg(&a, 1) == Value::NIL { None } else { Some(vm.bytes_arg(&a, 1)?) };
        // (an ASCII path takes the encoding of what it is under)
        let p = vm.str(vm.arg(&a, 0)).expect("a String");
        let below = !matches!(p.b.first(), Some(b'/')) && !(vm.arg(&a, 2).truthy() && p.b.first() == Some(&b'~'));
        let e = match vm.str(vm.arg(&a, 1)) {
            _ if !p.is_ascii() => p.enc(),
            Some(d) if below => d.enc(),
            None if below || p.enc() == crate::enc::Enc::US_ASCII => vm.default_external(),
            _ => p.enc(),
        };
        match expand_path(vm, &path, dir.as_deref(), vm.arg(&a, 2).truthy()) {
            Ok(r) => Ok(vm.new_str(r, e)),
            // (the directory is gone)
            Err(m) if m == "getcwd" => crate::io::errno_error(vm, 2, None, Some(b"getcwd")),
            Err(m) => err(ClassId::ARGUMENT_ERROR, m),
        }
    });
}

// --- Warning and Kernel#warn

const WARN_CATEGORIES: [&str; 4] = ["deprecated", "experimental", "performance", "strict_unused_block"];
const WARN_DEFAULTS: [bool; 4] = [false, true, false, false];
/// The index of `:deprecated` in the categories.
pub(crate) const DEPRECATED: usize = 0;

fn warn_category(vm: &Vm, c: Value) -> Result<usize> {
    let Kind::Symbol(s) = c.kind() else {
        return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Symbol)", operand_name(vm, c)));
    };
    let n = s.name();
    match WARN_CATEGORIES.iter().position(|&k| k == n) {
        Some(i) => Ok(i),
        None => err(ClassId::ARGUMENT_ERROR, format!("unknown category: {n}")),
    }
}

/// The number of positional arguments; the keyword arguments (the last one) must be in `known`.
pub(crate) fn keyword_args(vm: &Vm, a: &Args, known: &[&str]) -> Result<usize> {
    if !a.kw || a.argc == 0 {
        return Ok(a.argc);
    }
    let argc = a.argc - 1;
    let unknown: Vec<String> = vm.hash(vm.arg(a, argc)).map(|h| h.pairs().filter(|&(k, _)| !matches!(k.kind(), Kind::Symbol(s) if known.contains(&s.name().as_str()))).map(|(k, _)| inspect_plain(vm, k)).collect()).unwrap_or_default();
    if !unknown.is_empty() {
        let s = if unknown.len() > 1 { "s" } else { "" };
        return err(ClassId::ARGUMENT_ERROR, format!("unknown keyword{s}: {}", unknown.join(", ")));
    }
    Ok(argc)
}

/// The keyword argument `name` (nil if not given), read from the argument registers.
pub(crate) fn keyword_arg(vm: &Vm, a: &Args, name: &str) -> Value {
    if !a.kw || a.argc == 0 {
        return Value::NIL;
    }
    let want = Value::symbol(intern(name));
    vm.hash(vm.arg(a, a.argc - 1)).and_then(|h| h.pairs().find(|&(k, _)| k == want).map(|(_, v)| v)).unwrap_or(Value::NIL)
}

/// `puts`'s text of `x` appended to `out`.
fn puts_text(vm: &mut Vm, x: Value, top: usize, out: &mut Vec<u8>) -> Result<()> {
    puts_cut(vm, x, top, out, &mut None)
}

/// `puts_text`, and with `cuts` the (end of each line's text, whether `\n` was added) for `puts_to_obj`.
fn puts_cut(vm: &mut Vm, x: Value, top: usize, out: &mut Vec<u8>, cuts: &mut Option<Vec<(usize, bool)>>) -> Result<()> {
    if vm.array(x).is_some() {
        if rec_enter(vm, Rec::Puts, x, Value::NIL) {
            out.extend_from_slice(b"[...]");
            if let Some(c) = cuts {
                c.push((out.len(), true));
            }
            out.push(b'\n');
            return Ok(());
        }
        vm.push_root(x);
        let mut i = 0;
        let r = loop {
            let arr = vm.ec.roots[vm.ec.roots.len() - 1];
            let Some(&e) = vm.array(arr).unwrap().get(i) else { break Ok(()) };
            if let Err(e) = puts_cut(vm, e, top, out, cuts) {
                break Err(e);
            }
            i += 1;
        };
        vm.pop_root();
        rec_leave(vm);
        return r;
    }
    let s = to_s(vm, x, top)?;
    let bytes = vm.string_bytes(s).unwrap();
    out.extend_from_slice(bytes);
    // An empty line is written as the newline alone.
    let added = !bytes.ends_with(b"\n") && !bytes.is_empty();
    if bytes.is_empty() {
        out.push(b'\n');
    }
    if let Some(c) = cuts {
        c.push((out.len(), added));
    }
    if added {
        out.push(b'\n');
    }
    Ok(())
}

/// `roots[oi].write(*roots[base..base + n])` (rb_io_writev): one call per part if `write` takes one argument.
/// The values stay in the root stack, which the GC updates.
fn write_parts(vm: &mut Vm, oi: usize, base: usize, n: usize, top: usize) -> Result<()> {
    let o = vm.ec.roots[oi];
    let one = vm.lookup(vm.class_of(o), intern("write")).is_some_and(|m| crate::method::entry_arity(vm, m) == 1);
    if one {
        for k in 0..n {
            let (o, p) = (vm.ec.roots[oi], vm.ec.roots[base + k]);
            vm.send(o, intern("write"), &[p], top)?;
        }
    } else {
        let parts = vm.ec.roots[base..base + n].to_vec();
        vm.send(o, intern("write"), &parts, top)?;
    }
    Ok(())
}

/// `print` of an object that is `$stdout` and not an IO (rb_io_print): `write(arg)` per argument (the object itself),
/// `$,` between and `$\` after (`seps`); no argument prints `$_`.
pub(crate) fn print_to_obj(vm: &mut Vm, o: Value, a: &Args, seps: bool) -> Result<()> {
    let (fs, rs) = (intern("$,"), intern("$\\"));
    let top = a.top();
    vm.push_root(o);
    let oi = vm.ec.roots.len() - 1;
    let mut r = Ok(());
    for i in 0..a.argc.max(1) {
        for sep in [true, false] {
            let x = match (sep, i) {
                (true, 0) => continue,
                (true, _) => vm.global(fs),
                (false, _) if a.argc == 0 => vm.last_line(),
                (false, _) => vm.arg(a, i),
            };
            if sep && (x == Value::NIL || !seps) {
                continue;
            }
            vm.push_root(x);
            r = write_parts(vm, oi, vm.ec.roots.len() - 1, 1, top);
            vm.pop_root();
            if r.is_err() {
                break;
            }
        }
        if r.is_err() {
            break;
        }
    }
    if r.is_ok() {
        let x = vm.global(rs);
        if seps && x != Value::NIL {
            vm.push_root(x);
            r = write_parts(vm, oi, vm.ec.roots.len() - 1, 1, top);
            vm.pop_root();
        }
    }
    vm.pop_root();
    r
}

/// `puts` of an object that is `$stdout` and not an IO (rb_io_puts): `write(line, "\n")` per line.
pub(crate) fn puts_to_obj(vm: &mut Vm, o: Value, a: &Args) -> Result<()> {
    let top = a.top();
    let mut out = Vec::new();
    let mut cuts = Some(Vec::new());
    if a.argc == 0 {
        out.push(b'\n');
        cuts.as_mut().unwrap().push((1, false));
    }
    vm.push_root(o);
    let oi = vm.ec.roots.len() - 1;
    for i in 0..a.argc {
        let x = vm.arg(a, i);
        if let Err(e) = puts_cut(vm, x, top, &mut out, &mut cuts) {
            vm.pop_root();
            return Err(e);
        }
    }
    let mut start = 0;
    let mut r = Ok(());
    for (end, added) in cuts.unwrap() {
        let s = vm.new_string(out[start..end].to_vec());
        vm.push_root(s);
        let mut parts = 1;
        if added {
            let nl = vm.new_string(b"\n".to_vec());
            vm.push_root(nl);
            parts = 2;
        }
        let base = vm.ec.roots.len() - parts;
        r = write_parts(vm, oi, base, parts, top);
        for _ in 0..parts {
            vm.pop_root();
        }
        if r.is_err() {
            break;
        }
        start = end + added as usize;
    }
    vm.pop_root();
    r
}

/// The object `$stdout` / `$stderr` was set to, if it is not an IO with the builtin `write`:
/// `Kernel#puts` and friends then call its methods, as `$stdout = StringIO.new` capture needs.
fn redirected(vm: &mut Vm, name: &str) -> Option<Value> {
    let v = vm.global(intern(name));
    if v == Value::NIL || crate::stdio::plain_io(vm, v) {
        return None;
    }
    crate::stdio::make_methods(vm, v);
    Some(v)
}

/// `$stdout`, if it is a plain IO, on the roots.
#[inline]
fn plain_stdout(vm: &mut Vm) -> Option<usize> {
    let v = vm.global(vm.stdout_sym);
    crate::stdio::plain_io(vm, v).then(|| vm.push_root(v))
}

/// `f` with the IO that `$stdout` is (`redirected` said None) in the roots.
fn with_stdout<R>(vm: &mut Vm, f: impl FnOnce(&mut Vm, crate::io::At) -> Result<R>) -> Result<R> {
    let v = vm.global(intern("$stdout"));
    let at = vm.push_root(if v == Value::NIL { vm.std_streams[1] } else { v });
    let r = f(vm, crate::io::At::Root(at));
    vm.ec.roots.truncate(at);
    r
}

fn root_top(vm: &Vm) -> Value { vm.ec.roots[vm.ec.roots.len() - 1] }

/// `Warning.warn(text)` (with `category:` if that is on and the program's `warn` takes it).
pub(crate) fn warning_cat_warn(vm: &mut Vm, text: Vec<u8>, cat: Option<usize>, top: usize) -> Result<()> {
    if cat.is_some_and(|i| !vm.warn_cats[i]) {
        return Ok(());
    }
    let warn = intern("warn");
    let w = Value::class(vm.warning);
    let s = vm.new_string(text);
    vm.push_root(s);
    // As CRuby: a redefined `Warning.warn` whose arity is not 1 gets `category:`.
    let takes_cat = cat.is_some() && vm.lookup(vm.class_of(w), warn).is_some_and(|m| crate::method::entry_arity(vm, m) != 1);
    let r = match cat {
        Some(i) if takes_cat => {
            let h = vm.new_hash();
            vm.push_root(h);
            let k = Value::symbol(intern("category"));
            let r = vm.hash_set(h, k, Value::symbol(intern(WARN_CATEGORIES[i])), top).and_then(|()| {
                let (s, h) = (vm.ec.roots[vm.ec.roots.len() - 2], root_top(vm));
                vm.send_kw(w, warn, &[s, h], NO_BLOCK, true, top)
            });
            vm.pop_root();
            r.map(drop)
        }
        _ => vm.send(w, warn, &[s], top).map(drop),
    };
    vm.pop_root();
    r
}

fn gc_module(vm: &mut Vm) {
    let gc = vm.new_class(ClassId::OBJECT, intern("GC"), None, true);
    let meta = vm.classes[gc.0 as usize].meta.expect("GC's singleton class");
    vm.def(meta, "start", -1, |vm, _| {
        vm.start_collection();
        Ok(Value::NIL)
    });
    vm.def(meta, "count", 0, |vm, _| Ok(Value::fixnum(vm.heap.stats().collections as i64).unwrap()));
    // [collections, bytes allocated, bytes the last collection kept]: GC.stat (ext.rb) names them
    vm.def_private(ClassId::KERNEL, "__gc_stats", 0, |vm, _| {
        let s = vm.heap.stats();
        let v = [s.collections as i64, s.total_bytes as i64, s.live_bytes as i64].map(|n| Value::fixnum(n).unwrap());
        Ok(vm.new_array(v.to_vec()))
    });
    // every class and module (singleton classes too), for ObjectSpace.each_object (objspace.rb)
    vm.def_private(ClassId::KERNEL, "__all_classes", 0, |vm, _| {
        let all: Vec<Value> = (0..vm.classes.len()).filter(|&i| !vm.classes[i].is_free()).map(|i| Value::class(ClassId(i as u32))).collect();
        Ok(vm.new_array(all))
    });
}

fn warning(vm: &mut Vm) {
    let w = vm.new_class(ClassId::OBJECT, intern("Warning"), None, true);
    vm.warning = w;
    vm.warn_cats = WARN_DEFAULTS;
    let meta = vm.classes[w.0 as usize].meta.expect("Warning's singleton class");
    vm.mix_in(meta, w, false).expect("Warning extends itself");
    vm.def(meta, "categories", 0, |vm, _| {
        let v = WARN_CATEGORIES.iter().map(|n| Value::symbol(intern(n))).collect();
        Ok(vm.new_array(v))
    });
    vm.def(meta, "[]", 1, |vm, a| {
        let i = warn_category(vm, vm.arg(&a, 0))?;
        Ok(Value::bool(vm.warn_cats[i]))
    });
    vm.def(meta, "[]=", 2, |vm, a| {
        let i = warn_category(vm, vm.arg(&a, 0))?;
        let v = vm.arg(&a, 1);
        vm.warn_cats[i] = v.truthy();
        Ok(v)
    });
    // The default: the message to the process's stderr.
    vm.def(w, "warn", -1, |vm, a| {
        let argc = keyword_args(vm, &a, &["category"])?;
        if argc != 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 1)"));
        }
        let msg = vm.arg(&a, 0);
        let Some(bytes) = vm.string_bytes(msg) else {
            return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected String)", operand_name(vm, msg)));
        };
        let bytes = bytes.to_vec();
        let cat = keyword_arg(vm, &a, "category");
        if cat.truthy() && !vm.warn_cats[warn_category(vm, cat)?] {
            return Ok(Value::NIL);
        }
        if redirected(vm, "$stderr").is_some() {
            let s = vm.new_string(bytes);
            vm.push_root(s);
            let o = redirected(vm, "$stderr").unwrap_or(Value::NIL); // the GC moves objects: read again
            let r = vm.send(o, intern("write"), &[s], a.top());
            vm.pop_root();
            r?;
            return Ok(Value::NIL);
        }
        let v = vm.global(intern("$stderr"));
        let at = vm.push_root(if v == Value::NIL { vm.std_streams[2] } else { v });
        // (closed: the process's own, as CRuby)
        let r = if vm.heap.external::<crate::io::IoData>(vm.root(at)).is_some_and(|d| d.is(crate::io::CLOSED)) { _ = crate::io_fd::write(2, &bytes); Ok(()) } else { vm.io_write(crate::io::At::Root(at), &bytes, a.top()) };
        vm.ec.roots.truncate(at);
        r.map(|()| Value::NIL)
    });
    let kernel = ClassId::KERNEL;
    vm.def_private(kernel, "warn", -1, |vm, a| {
        let argc = keyword_args(vm, &a, &["uplevel", "category"])?;
        if argc == 0 || vm.global(intern("$VERBOSE")) == Value::NIL {
            return Ok(Value::NIL);
        }
        let mut out = Vec::new();
        let mut uplevel = keyword_arg(vm, &a, "uplevel");
        if uplevel.truthy() {
            if vm.float_of(uplevel).is_some() {
                uplevel = vm.send(uplevel, intern("to_i"), &[], a.top())?;
            }
            if uplevel.is_fixnum() && uplevel.as_fixnum() < 0 {
                return err(ClassId::ARGUMENT_ERROR, format!("negative level ({})", uplevel.as_fixnum()));
            }
            let n = int_arg(vm, uplevel)?;
            match usize::try_from(n).ok().and_then(|n| vm.user_place(n)) {
                Some(p) => out.extend_from_slice(format!("{p}: warning: ").as_bytes()),
                None => out.extend_from_slice(b"warning: "),
            }
        }
        for i in 0..argc {
            puts_text(vm, vm.arg(&a, i), a.top(), &mut out)?;
        }
        let mut cat = None;
        let c = keyword_arg(vm, &a, "category");
        if c.truthy() {
            let c = match vm.string_bytes(c) {
                Some(_) => Value::symbol(vm.intern_string(c)?),
                None => c,
            };
            if !matches!(c.kind(), Kind::Symbol(_)) {
                return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Symbol", operand_name(vm, c)));
            }
            cat = Some(warn_category(vm, c)?);
        }
        warning_cat_warn(vm, out, cat, a.top())?;
        Ok(Value::NIL)
    });
    let m = vm.lookup(kernel, intern("warn")).expect("Kernel#warn");
    vm.module_function(kernel, intern("warn"), m, 0).expect("no hook at boot");
}

/// The last component of a path without its trailing slashes ("/" for a path of slashes).
/// Argument 0 of a path function: a String without a NUL, or what `IO.__path` makes of it.
fn path_bytes(vm: &mut Vm, a: &Args) -> Result<(Vec<u8>, crate::enc::Enc)> {
    if let Some(s) = vm.str(vm.arg(a, 0))
        && !s.b.contains(&0)
    {
        return Ok((s.b.to_vec(), s.enc()));
    }
    crate::stdio::load_io(vm, a.top())?;
    let io = vm.classes[ClassId::OBJECT.0 as usize].constants[&intern("IO")];
    let s = vm.send(io, intern("__path"), &[vm.arg(a, 0)], a.top())?;
    let s = vm.str(s).expect("a String");
    Ok((s.b.to_vec(), s.enc()))
}

fn path_base(p: &[u8]) -> &[u8] {
    if p.is_empty() {
        return p;
    }
    let t = &p[..p.iter().rposition(|&c| c != b'/').map_or(0, |i| i + 1)];
    if t.is_empty() {
        return b"/";
    }
    &t[t.iter().rposition(|&c| c == b'/').map_or(0, |i| i + 1)..]
}

/// The extension of a base name: from its last dot, leaving out the dots it starts with.
/// The home that /etc/passwd has for the user that runs this.
fn own_home() -> Option<Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/proc/self").ok()?.uid().to_string();
    let file = std::fs::read("/etc/passwd").ok()?;
    file.split(|&c| c == b'\n').map(|l| l.split(|&c| c == b':').collect::<Vec<_>>()).find(|f| f.len() > 5 && f[2] == uid.as_bytes()).map(|f| f[5].to_vec())
}

/// File.expand_path (`tilde`: `~` is HOME, `~user` that user's); a relative `path` is under `dir` (default: the cwd).
/// As CRuby's: the slashes that it starts with stay, until a `..` goes back over them.
fn expand_path(vm: &Vm, path: &[u8], dir: Option<&[u8]>, tilde: bool) -> std::result::Result<Vec<u8>, String> {
    use std::os::unix::ffi::OsStrExt;
    let mut out: Vec<u8>;
    let mut rest = path;
    if tilde && path.first() == Some(&b'~') {
        let end = path.iter().position(|&c| c == b'/').unwrap_or(path.len());
        rest = &path[end..];
        if end > 1 {
            // (the file, not every source that the system has: getpwnam)
            let file = std::fs::read("/etc/passwd").unwrap_or_default();
            let home = file.split(|&c| c == b'\n').map(|l| l.split(|&c| c == b':').collect::<Vec<_>>()).find(|f| f.len() > 5 && f[0] == &path[1..end]).map(|f| f[5].to_vec());
            out = home.ok_or_else(|| format!("user {} doesn't exist", String::from_utf8_lossy(&path[1..end])))?;
        } else {
            out = crate::env::var(vm, "HOME").or_else(own_home).ok_or("couldn't find HOME environment -- expanding '~'")?;
        }
        if out.first() != Some(&b'/') {
            return Err(if end > 1 { format!("non-absolute home of {}", String::from_utf8_lossy(&path[1..end])) } else { "non-absolute home".to_string() });
        }
        while out.len() > 1 && out.last() == Some(&b'/') {
            out.pop();
        }
    } else if path.first() == Some(&b'/') {
        let n = path.iter().take_while(|&&c| c == b'/').count();
        out = path[..n].to_vec();
        rest = &path[n..];
    } else {
        out = match dir {
            Some(d) => expand_path(vm, d, None, tilde)?,
            None => std::env::current_dir().map(|p| p.as_os_str().as_bytes().to_vec()).map_err(|_| "getcwd")?,
        };
    }
    for c in rest.split(|&c| c == b'/') {
        match c {
            b"" | b"." => {}
            b".." if out.iter().all(|&c| c == b'/') => {}
            b".." => {
                let to = out.iter().rposition(|&c| c == b'/').unwrap_or(0);
                out.truncate(to);
                while out.last() == Some(&b'/') {
                    out.pop();
                }
                if out.is_empty() {
                    out.push(b'/');
                }
            }
            _ => {
                if out.last() != Some(&b'/') {
                    out.push(b'/');
                }
                out.extend_from_slice(c);
            }
        }
    }
    Ok(out)
}

/// File.dirname, as CRuby's rb_file_dirname_n: `n` parts less.
fn path_dirname(path: &[u8], n: usize) -> &[u8] {
    let root = path.iter().take_while(|&&c| c == b'/').count();
    // (of the slashes at the start one stays)
    let from = root.saturating_sub(1);
    let mut seps = Vec::new();
    let mut i = root;
    while i < path.len() {
        if path[i] == b'/' {
            let at = i;
            while i < path.len() && path[i] == b'/' {
                i += 1;
            }
            if i < path.len() {
                seps.push(at);
            }
        } else {
            i += 1;
        }
    }
    let end = if n == 0 { path.len() } else { seps.len().checked_sub(n).map_or(root, |k| seps[k]) };
    if end == from && root == 0 { b"." } else { &path[from..end] }
}

fn path_extname(base: &[u8]) -> &[u8] {
    let s = &base[base.iter().position(|&c| c != b'.').unwrap_or(base.len())..];
    s.iter().rposition(|&c| c == b'.').map_or(&[][..], |i| &s[i..])
}

fn path_basename<'a>(p: &'a [u8], suffix: &[u8]) -> &'a [u8] {
    let base = path_base(p);
    if base == b"/" {
        return base;
    }
    let cut = if suffix == b".*" {
        path_extname(base).len()
    } else if !suffix.is_empty() && base.len() > suffix.len() && base.ends_with(suffix) {
        suffix.len()
    } else {
        0
    };
    &base[..base.len() - cut]
}

pub(crate) fn const_name_ok(s: &str) -> bool {
    let mut cs = s.chars();
    cs.next().is_some_and(char::is_uppercase) && cs.all(|x| x.is_alphanumeric() || x == '_')
}

/// The constant `name` of `c`: with `inherit`, of its ancestors too; `first` (rb_const_get) also
/// Object's for a module, else (rb_const_get_from) not past Object unless `c` is Object.
fn const_lookup(vm: &Vm, c: ClassId, sym: Sym, inherit: bool, first: bool) -> Option<Value> {
    if let Some(v) = vm.own_const(c, sym) {
        // (most are the class's own)
        return Some(v);
    }
    if !inherit {
        return None;
    }
    let o = vm.const_owner_from(c, sym, !first)?;
    vm.own_const(o, sym)
}

/// The warning of a deprecated constant read by `const_get` (it calls into Ruby: the caller reads the value after it).
fn warn_deprecated_get(vm: &mut Vm, c: ClassId, name: &str, inherit: bool, first: bool, top: usize) -> Result<()> {
    if !vm.any_deprecated_consts {
        return Ok(());
    }
    let sym = intern(name);
    let owner = if inherit { vm.const_owner_from(c, sym, !first) } else { Some(c) };
    vm.warn_deprecated_const(owner, sym, false, top)
}

/// const_get_in, then the deprecation warning; a missing name goes to `const_missing`.
fn const_get_or_missing(vm: &mut Vm, c: ClassId, name: &str, inherit: bool, first: bool, top: usize) -> Result {
    if vm.may_autoload(intern(name)) {
        vm.autoload_search(c, intern(name), inherit, !first, false, top)?;
    }
    match const_get_in(vm, c, name, inherit, first) {
        Ok(v) => {
            // `Warning.warn` may collect: `v` is a root across it.
            vm.push_root(v);
            let w = warn_deprecated_get(vm, c, name, inherit, first, top);
            let v = vm.pop_root();
            w.map(|()| v)
        }
        Err(e) => match lazy_const_in(vm, c, intern(name), inherit, first, top)? {
            Some(v) => Ok(v),
            None => vm.const_missing(c, intern(name), e, top),
        },
    }
}

/// `const_lookup` of a name that is not there: a constant made at its first reference (vm.rs `lazy_object_const`).
#[cold]
fn lazy_const_in(vm: &mut Vm, c: ClassId, name: Sym, inherit: bool, first: bool, top: usize) -> Result<Option<Value>> {
    if let Some(v) = vm.lazy_file_const(c, name, top)? {
        return Ok(Some(v));
    }
    let made = (c == ClassId::OBJECT || inherit && first || vm.class_name(c) == "Thread") && vm.lazy_object_const(name, top)?;
    Ok(if made { const_lookup(vm, c, name, inherit, first) } else { None })
}

fn const_get_in(vm: &Vm, c: ClassId, name: &str, inherit: bool, first: bool) -> Result {
    match const_lookup(vm, c, intern(name), inherit, first) {
        Some(v) => Ok(v),
        None if c == ClassId::OBJECT => err_named(ClassId::NAME_ERROR, format!("uninitialized constant {name}"), intern(name), Value::class(c)),
        None => err_named(ClassId::NAME_ERROR, format!("uninitialized constant {}::{name}", vm.class_display(c)), intern(name), Value::class(c)),
    }
}

// --- helpers

impl Vm<'_> {
    /// Defines the constant ARGV: the script's arguments as Strings.
    pub fn set_argv(&mut self, args: &[Vec<u8>]) {
        // The Array is a root (a constant) before the first String is allocated.
        let argv = self.new_array(Vec::new());
        self.classes[ClassId::OBJECT.0 as usize].constants.insert(intern("ARGV"), argv);
        for a in args {
            let s = self.new_external_string(a.clone());
            let argv = self.classes[ClassId::OBJECT.0 as usize].constants[&intern("ARGV")];
            self.with_array(argv, |v| v.push(s));
        }
    }

    /// Argument `i` as a Rust string; a TypeError if it is not a String.
    pub(crate) fn str_arg(&self, a: &Args, i: usize) -> Result<String> {
        let v = self.arg(a, i);
        match self.string_bytes(v) {
            Some(b) => Ok(String::from_utf8_lossy(b).into_owned()),
            None => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into String", operand_name(self, v))),
        }
    }

    /// The bytes of argument `i`, a String (a TypeError otherwise).
    pub(crate) fn bytes_arg(&self, a: &Args, i: usize) -> Result<Vec<u8>> {
        self.str_arg(a, i)?;
        Ok(self.string_bytes(self.arg(a, i)).unwrap().to_vec())
    }

    /// `name_arg`, of what has `to_str` too.
    pub(crate) fn name_arg_conv(&mut self, a: &Args, i: usize) -> Result<Sym> {
        let v = self.arg(a, i);
        if !matches!(v.kind(), Kind::Symbol(_)) && self.str(v).is_none() && self.lookup(self.class_of(v), intern("to_str")).is_some() {
            let s = self.send(v, intern("to_str"), &[], a.top())?;
            if self.str(s).is_some() {
                self.set_arg(a, i, s);
            }
        }
        self.name_arg(a, i)
    }

    /// Argument `i` as a name: a Symbol or a String.
    pub(crate) fn name_arg(&mut self, a: &Args, i: usize) -> Result<Sym> { name_of(self, self.arg(a, i)) }
}

/// SystemCallError and the Errno classes File.binread can give (Linux values); made here because each
/// one in the prelude cost about 35K startup instructions.  Their methods are in the prelude.
fn errno_classes(vm: &mut Vm) {
    const ERRNOS: [(&str, i64); 9] = [("EPERM", 1), ("ENOENT", 2), ("EACCES", 13), ("EEXIST", 17), ("ENOTDIR", 20), ("EISDIR", 21), ("EINVAL", 22), ("ENAMETOOLONG", 36), ("ELOOP", 40)];
    let sce = vm.new_class(ClassId::OBJECT, intern("SystemCallError"), Some(ClassId::STANDARD_ERROR), false);
    let errno = vm.new_class(ClassId::OBJECT, intern("Errno"), None, true);
    for (name, n) in ERRNOS {
        let c = vm.new_class(errno, intern(name), Some(sce), false);
        vm.classes[c.0 as usize].constants.insert(intern("Errno"), Value::fixnum(n).unwrap());
    }
    // Errno::X for the others (Linux names) is made when an errno asks for it.
    let esc = vm.singleton_class(Value::class(sce)).expect("SystemCallError's singleton class");
    vm.def(esc, "new", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        // new(errno) or new(msg, errno [, func]) on SystemCallError itself gives the Errno class of the number.
        let msg_at = if a.argc == 1 { None } else { Some(0) };
        if a.argc == 0 || c != const_class(vm, ClassId::OBJECT, "SystemCallError").unwrap() || !vm.arg(&a, a.argc.min(2) - 1).is_fixnum() {
            return class_new(vm, a);
        }
        let n = vm.arg(&a, a.argc.min(2) - 1);
        let n = n.as_fixnum();
        let k = errno_class_of(vm, n).unwrap_or(c);
        let data = ExceptionData { msg: vm.class_name(k).to_string(), enc: Enc::US_ASCII, raw: None, backtrace: Vec::new(), jump: None };
        let obj = vm.new_exception(k, data, &[]);
        vm.push_root(obj);
        // Values are read after the allocations: a collection moves them.
        let r = (|| {
            if k == c {
                vm.set_ivar(obj, intern("@errno"), Value::fixnum(n).unwrap())?;
            }
            let msg = msg_at.map_or(Value::NIL, |i| vm.arg(&a, i));
            let func = if a.argc > 2 { vm.arg(&a, 2) } else { Value::NIL };
            vm.send_passing(obj, intern("initialize"), &[msg, func], &a)
        })();
        let obj = vm.pop_root();
        r?;
        Ok(obj)
    });
    let emeta = vm.singleton_class(Value::class(errno)).expect("Errno's singleton class");
    vm.def(emeta, "__class_of", 1, |vm, a| {
        let n = vm.arg(&a, 0);
        Ok(if n.is_fixnum() { errno_class_of(vm, n.as_fixnum()).map_or(Value::NIL, Value::class) } else { Value::NIL })
    });
}

/// The class or module in constant `name` of `owner`, if any.
pub(crate) fn const_class(vm: &Vm, owner: ClassId, name: &str) -> Option<ClassId> {
    match vm.classes[owner.0 as usize].constants.get(&intern(name))?.kind() {
        Kind::Class(c) => Some(c),
        _ => None,
    }
}

const ERRNO_TABLE: &[(&str, i64)] = &[
    ("EPERM", 1), ("ENOENT", 2), ("ESRCH", 3), ("EINTR", 4), ("EIO", 5), ("ENXIO", 6), ("E2BIG", 7), ("ENOEXEC", 8), ("EBADF", 9), ("ECHILD", 10), ("EAGAIN", 11), ("ENOMEM", 12), ("EACCES", 13), ("EFAULT", 14), ("ENOTBLK", 15), ("EBUSY", 16),
    ("EEXIST", 17), ("EXDEV", 18), ("ENODEV", 19), ("ENOTDIR", 20), ("EISDIR", 21), ("EINVAL", 22), ("ENFILE", 23), ("EMFILE", 24), ("ENOTTY", 25), ("ETXTBSY", 26), ("EFBIG", 27), ("ENOSPC", 28), ("ESPIPE", 29), ("EROFS", 30), ("EMLINK", 31),
    ("EPIPE", 32), ("EDOM", 33), ("ERANGE", 34), ("EDEADLK", 35), ("ENAMETOOLONG", 36), ("ENOLCK", 37), ("ENOSYS", 38), ("ENOTEMPTY", 39), ("ELOOP", 40), ("ENOMSG", 42), ("EIDRM", 43), ("ECHRNG", 44), ("EL2NSYNC", 45), ("EL3HLT", 46),
    ("EL3RST", 47), ("ELNRNG", 48), ("EUNATCH", 49), ("ENOCSI", 50), ("EL2HLT", 51), ("EBADE", 52), ("EBADR", 53), ("EXFULL", 54), ("ENOANO", 55), ("EBADRQC", 56), ("EBADSLT", 57), ("EBFONT", 59), ("ENOSTR", 60), ("ENODATA", 61), ("ETIME", 62),
    ("ENOSR", 63), ("ENONET", 64), ("ENOPKG", 65), ("EREMOTE", 66), ("ENOLINK", 67), ("EADV", 68), ("ESRMNT", 69), ("ECOMM", 70), ("EPROTO", 71), ("EMULTIHOP", 72), ("EDOTDOT", 73), ("EBADMSG", 74), ("EOVERFLOW", 75), ("ENOTUNIQ", 76),
    ("EBADFD", 77), ("EREMCHG", 78), ("ELIBACC", 79), ("ELIBBAD", 80), ("ELIBSCN", 81), ("ELIBMAX", 82), ("ELIBEXEC", 83), ("EILSEQ", 84), ("ERESTART", 85), ("ESTRPIPE", 86), ("EUSERS", 87), ("ENOTSOCK", 88), ("EDESTADDRREQ", 89),
    ("EMSGSIZE", 90), ("EPROTOTYPE", 91), ("ENOPROTOOPT", 92), ("EPROTONOSUPPORT", 93), ("ESOCKTNOSUPPORT", 94), ("ENOTSUP", 95), ("EPFNOSUPPORT", 96), ("EAFNOSUPPORT", 97), ("EADDRINUSE", 98), ("EADDRNOTAVAIL", 99), ("ENETDOWN", 100),
    ("ENETUNREACH", 101), ("ENETRESET", 102), ("ECONNABORTED", 103), ("ECONNRESET", 104), ("ENOBUFS", 105), ("EISCONN", 106), ("ENOTCONN", 107), ("ESHUTDOWN", 108), ("ETOOMANYREFS", 109), ("ETIMEDOUT", 110), ("ECONNREFUSED", 111),
    ("EHOSTDOWN", 112), ("EHOSTUNREACH", 113), ("EALREADY", 114), ("EINPROGRESS", 115), ("ESTALE", 116), ("EUCLEAN", 117), ("ENOTNAM", 118), ("ENAVAIL", 119), ("EISNAM", 120), ("EREMOTEIO", 121), ("EDQUOT", 122), ("ENOMEDIUM", 123),
    ("EMEDIUMTYPE", 124), ("ECANCELED", 125), ("ENOKEY", 126), ("EKEYEXPIRED", 127), ("EKEYREVOKED", 128), ("EKEYREJECTED", 129), ("EOWNERDEAD", 130), ("ENOTRECOVERABLE", 131), ("ERFKILL", 132), ("EHWPOISON", 133),
];

/// The Errno class with `Errno::<name> == n` (made if it is in the table and not yet there).
pub(crate) fn errno_class_of(vm: &mut Vm, n: i64) -> Option<ClassId> {
    let name = ERRNO_TABLE.iter().find(|e| e.1 == n)?.0;
    errno_class_named(vm, name)
}

/// `Errno::name`, made at its first use (also the aliases `EWOULDBLOCK`, `EDEADLOCK`, `ENOTSUP` and `NOERROR`).
pub(crate) fn errno_class_named(vm: &mut Vm, name: &str) -> Option<ClassId> {
    let orig = name;
    let (name, n) = match name {
        "EWOULDBLOCK" => ("EAGAIN", 11),
        "EDEADLOCK" => ("EDEADLK", 35),
        "EOPNOTSUPP" => ("ENOTSUP", 95),
        "NOERROR" => ("NOERROR", 0),
        _ => *ERRNO_TABLE.iter().find(|e| e.0 == name)?,
    };
    let errno = const_class(vm, ClassId::OBJECT, "Errno")?;
    let k = match const_class(vm, errno, name) {
        Some(k) => k,
        None => {
            let sce = const_class(vm, ClassId::OBJECT, "SystemCallError")?;
            let k = vm.new_class(errno, intern(name), Some(sce), false);
            vm.classes[k.0 as usize].constants.insert(intern("Errno"), Value::fixnum(n).unwrap());
            k
        }
    };
    if orig != name {
        vm.classes[errno.0 as usize].constants.insert(intern(orig), Value::class(k));
    }
    Some(k)
}

/// `c <=> o` of Modules: 0 if the same, -1 if `c` inherits `o`, 1 if `o` inherits `c`, else nil.
fn mod_order(vm: &Vm, c: ClassId, o: ClassId) -> Option<i64> {
    if c == o { Some(0) } else if vm.subclass_of(c, o) { Some(-1) } else if vm.subclass_of(o, c) { Some(1) } else { None }
}

/// Module#< (`or_eq`: <=; `flip`: > and >=).
fn mod_rel(vm: &Vm, a: &Args, or_eq: bool, flip: bool) -> Result {
    let Kind::Class(c) = vm.recv(a).kind() else { unreachable!() };
    let Kind::Class(o) = vm.arg(a, 0).kind() else { return err(ClassId::TYPE_ERROR, "compared with non class/module") };
    Ok(match mod_order(vm, c, o) {
        None => Value::NIL,
        Some(0) => Value::bool(or_eq),
        Some(n) => Value::bool((n < 0) != flip),
    })
}

/// rb_cmperr's message: x by class, y by inspect when immediate or Float, else by class.
pub(crate) fn cmp_failed_msg(vm: &Vm, x: Value, y: Value) -> String { format!("{}: comparator returned nil", cmp_failed_head(vm, x, y)) }

/// `comparison of X with Y failed` (no reason).
pub(crate) fn cmp_failed_head(vm: &Vm, x: Value, y: Value) -> String {
    let by_class = matches!(y.kind(), Kind::Object | Kind::Class(_)) && vm.float_of(y).is_none();
    let ys = if by_class { vm.class_name(vm.real_class(vm.class_of(y))).to_string() } else { inspect_plain(vm, y) };
    format!("comparison of {} with {ys} failed", vm.class_name(vm.real_class(vm.class_of(x))))
}

/// `ks[i] <=> ks[j]` as OPTIMIZED_CMP; the error is rb_cmperr's (y by inspect when immediate or Float, else by class).
fn key_cmp(vm: &mut Vm, a: &Args, i: usize, j: usize) -> Result<i64> {
    let key = |vm: &Vm, i| vm.array(vm.arg(a, 1)).unwrap()[i];
    let (x, y) = (key(vm, i), key(vm, j));
    let c = vm.send(x, intern("<=>"), &[y], a.top())?;
    if c.is_fixnum() {
        return Ok(c.as_fixnum().signum());
    }
    let (x, y) = (key(vm, i), key(vm, j));
    err(ClassId::ARGUMENT_ERROR, cmp_failed_msg(vm, x, y))
}

/// `rb_to_int` for an argument, including Float's `to_int`.
pub(crate) fn to_int_arg(vm: &mut Vm, a: &Args, i: usize) -> Result {
    gc_point!(vm);
    let v = vm.arg(a, i);
    if vm.is_integer(v) {
        return Ok(v);
    }
    let r = check_funcall_arg(vm, a, i, "to_int", |_| [])?;
    let from = || operand_name(vm, vm.arg(a, i));
    match r {
        Some(r) if vm.is_integer(r) => Ok(r),
        Some(r) => {
            let from = from();
            let got = operand_name(vm, r);
            err(ClassId::TYPE_ERROR, format!("can't convert {from} into Integer ({from}#to_int gives {got})"))
        }
        _ => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", from())),
    }
}

/// `NUM2LONG` converts a Float directly and calls `to_int` for other non-Integers.
#[inline]
pub(crate) fn num2long(vm: &mut Vm, a: &Args, i: usize) -> Result<i64> {
    gc_point!(vm);
    let v = vm.arg(a, i);
    if v.is_fixnum() {
        return Ok(v.as_fixnum());
    }
    num2long_slow(vm, a, i)
}

fn num2long_slow(vm: &mut Vm, a: &Args, i: usize) -> Result<i64> {
    if let Some(d) = vm.float_of(vm.arg(a, i)) {
        if (i64::MIN as f64..-(i64::MIN as f64)).contains(&d) {
            return Ok(d as i64);
        }
        let s = if d.is_nan() {
            "NaN".to_string()
        } else if d.is_infinite() {
            (if d < 0.0 { "-Inf" } else { "Inf" }).to_string()
        } else {
            format!("{}{}", if d < 0.0 { "-" } else { "" }, crate::float::fmt_g(d.abs(), 10, false))
        };
        return err(ClassId::RANGE_ERROR, format!("float {s} out of range of integer"));
    }
    let n = to_int_arg(vm, a, i)?;
    if n.is_fixnum() {
        return Ok(n.as_fixnum());
    }
    match vm.bignum_of(n).unwrap().to_i64() {
        Some(n) => Ok(n),
        None => err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'"),
    }
}

/// `NUM2INT` checks the range of a C `int` after `NUM2LONG`.
pub(crate) fn num2int(vm: &mut Vm, a: &Args, i: usize) -> Result<i32> {
    let n = num2long(vm, a, i)?;
    match i32::try_from(n) {
        Ok(n) => Ok(n),
        Err(_) => err(ClassId::RANGE_ERROR, format!("integer {n} too {} to convert to 'int'", if n < 0 { "small" } else { "big" })),
    }
}

/// An Integer argument as a fixnum, with `to_int` (CRuby's NUM2LONG).  A conversion can call Ruby: read the receiver and other arguments again afterwards.
pub(crate) fn int_at(vm: &mut Vm, a: &Args, i: usize) -> Result<i64> {
    gc_point!(vm);
    let x = vm.arg(a, i);
    if x.is_fixnum() {
        return Ok(x.as_fixnum());
    }
    // NUM2LONG takes a Float itself: a NaN or an Infinity is a RangeError, not `to_int`'s FloatDomainError.
    if vm.float_of(x).is_some() {
        return num2long_slow(vm, a, i);
    }
    let r = implicit(vm, a, i, "to_int", "Integer")?;
    if !r.is_fixnum() {
        // (a Bignum within a long reaches allocators here: only index conversions take it, see `int` in array.rs)
        return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
    }
    Ok(r.as_fixnum())
}

/// NUM2LONG of `x` through `to_int` (the caller read `x` from a rooted place).
fn int_at_value(vm: &mut Vm, x: Value, top: usize) -> Result<i64> {
    let Some(m) = vm.lookup(vm.class_of(x), intern("to_int")) else {
        return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", operand_name(vm, x)));
    };
    // `to_int` may collect: `x` is read again for the message.
    vm.push_root(x);
    let r = vm.call(m, x, &[], NO_BLOCK, top);
    let x = vm.pop_root();
    let r = r?;
    if r.is_fixnum() {
        return Ok(r.as_fixnum());
    }
    match vm.bignum_of(r) {
        Some(b) => b.to_i64().map_or_else(|| err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'"), Ok),
        None => {
            let (from, got) = (operand_name(vm, x), operand_name(vm, r));
            err(ClassId::TYPE_ERROR, format!("can't convert {from} into Integer ({from}#to_int gives {got})"))
        }
    }
}

/// `dup` of an Array / Hash: `copy` (a plain Array / Hash with the elements) becomes an instance of the receiver's class
/// with its instance variables, and `initialize_dup` runs, when the receiver is of a subclass.
pub(crate) fn subclass_dup(vm: &mut Vm, a: &Args, copy: Value) -> Result {
    let r = vm.recv(a);
    let class = vm.real_class(vm.class_of(r));
    if class == vm.heap.class(copy) {
        return Ok(copy);
    }
    vm.heap.set_class(copy, class);
    vm.heap.copy_slots(r, copy);
    vm.push_root(copy);
    let res = vm.send(copy, intern("initialize_dup"), &[vm.recv(a)], a.top());
    let copy = vm.pop_root();
    res?;
    Ok(copy)
}

/// The bytes of argument `i`, a String or what has `to_str` (a TypeError otherwise).
pub(crate) fn str_bytes_at(vm: &mut Vm, a: &Args, i: usize) -> Result<Vec<u8>> {
    let x = str_value_at(vm, a, i)?;
    Ok(vm.string_bytes(x).unwrap().to_vec())
}

/// Argument `i`, a String, or what its `to_str` gives (a TypeError otherwise).  In no root.
pub(crate) fn str_value_at(vm: &mut Vm, a: &Args, i: usize) -> Result {
    gc_point!(vm);
    let x = vm.arg(a, i);
    if vm.string_bytes(x).is_some() { Ok(x) } else { implicit(vm, a, i, "to_str", "String") }
}

pub(crate) fn check_string_arg(vm: &mut Vm, a: &Args, i: usize) -> Result<Option<Value>> {
    let x = vm.arg(a, i);
    if vm.string_bytes(x).is_some() {
        return Ok(Some(x));
    }
    match check_funcall_arg(vm, a, i, "to_str", |_| [])? {
        None | Some(Value::NIL) => Ok(None),
        Some(s) if vm.string_bytes(s).is_some() => Ok(Some(s)),
        Some(s) => {
            let from = operand_name(vm, vm.arg(a, i));
            let got = operand_name(vm, s);
            err(ClassId::TYPE_ERROR, format!("can't convert {from} into String ({from}#to_str gives {got})"))
        }
    }
}

pub(crate) fn implicit(vm: &mut Vm, a: &Args, i: usize, name: &str, target: &str) -> Result {
    gc_point!(vm);
    let x = vm.arg(a, i);
    let is = |vm: &Vm, v: Value| match target {
        "Integer" => vm.is_integer(v),
        "Hash" => vm.hash(v).is_some(),
        "Array" => vm.array(v).is_some(),
        _ => vm.string_bytes(v).is_some(),
    };
    if is(vm, x) {
        return Ok(x);
    }
    if target == "Integer" {
        if let Some(v) = vm.float_of(x).filter(|f| f.abs() < 1e15).and_then(|f| Value::fixnum(f as i64)) {
            return Ok(v);
        }
    }
    let from = operand_name(vm, x);
    // (rb_check_funcall: `method_missing` and a `respond_to?` of the program too)
    let Some(r) = check_funcall_arg(vm, a, i, name, |_| [])? else {
        return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {from} into {target}"));
    };
    if is(vm, r) {
        return Ok(r);
    }
    err(ClassId::TYPE_ERROR, format!("can't convert {from} into {target} ({from}#{name} gives {})", operand_name(vm, r)))
}

/// `__minmax_by(xs, ks)`: [min, max] of `xs` by `ks`, in CRuby's pair order (an equal pair gives its earlier element for both).
fn minmax_by(vm: &mut Vm, a: Args) -> Result {
    let n = vm.array(vm.arg(&a, 0)).unwrap().len();
    // Indices only: the arrays are arguments (roots), re-read after every call.
    let (mut mn, mut mx, mut have, mut last) = (0, 0, false, None);
    for i in 0..n {
        let Some(j) = last.take() else {
            last = Some(i);
            continue;
        };
        let c = key_cmp(vm, &a, j, i)?;
        let (lo, hi) = if c == 0 { (j, j) } else if c < 0 { (j, i) } else { (i, j) };
        if !have {
            (mn, mx, have) = (lo, hi, true);
            continue;
        }
        if key_cmp(vm, &a, lo, mn)? < 0 {
            mn = lo;
        }
        if key_cmp(vm, &a, hi, mx)? > 0 {
            mx = hi;
        }
    }
    if let Some(l) = last {
        if !have {
            (mn, mx) = (l, l);
        } else {
            if key_cmp(vm, &a, l, mn)? < 0 {
                mn = l;
            }
            if key_cmp(vm, &a, l, mx)? > 0 {
                mx = l;
            }
        }
    }
    let xs = vm.array(vm.arg(&a, 0)).unwrap();
    let pair = if n == 0 { vec![Value::NIL; 2] } else { vec![xs[mn], xs[mx]] };
    Ok(vm.new_array(pair))
}

/// The titlecase of `c`: only the digraphs (DŽ, LJ, NJ, DZ) and ß differ from the uppercase (no titlecase table in Rust).
fn title_case(c: char) -> Box<dyn Iterator<Item = char>> {
    let (a, b) = match c {
        '\u{1C4}'..='\u{1C6}' => ('\u{1C5}', None),
        '\u{1C7}'..='\u{1C9}' => ('\u{1C8}', None),
        '\u{1CA}'..='\u{1CC}' => ('\u{1CB}', None),
        '\u{1F1}'..='\u{1F3}' => ('\u{1F2}', None),
        'ß' => ('S', Some('s')),
        _ => return Box::new(c.to_uppercase()),
    };
    Box::new(std::iter::once(a).chain(b))
}

/// The new bytes of `upcase` (0) / `downcase` (1) / `capitalize` (2) / `swapcase` (3) of the
/// receiver.  Outside Unicode's encodings only ASCII letters have a case here.
fn case_conv(vm: &Vm, a: &Args, kind: u8) -> Result<Vec<u8>> {
    let ascii = case_ascii(vm, a, kind == 1)?;
    let st = vm.recv_str(a);
    let e = st.enc();
    let swap = |c: u8| if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() };
    if ascii || st.is_ascii() || !e.unicode() {
        let mut out = Vec::with_capacity(st.b.len());
        for (i, p) in e.pieces(st.b).enumerate() {
            match p {
                [c] => out.push(match kind {
                    0 => c.to_ascii_uppercase(),
                    1 => c.to_ascii_lowercase(),
                    2 => if i == 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() },
                    _ => swap(*c),
                }),
                _ => out.extend_from_slice(p),
            }
        }
        return Ok(out);
    }
    if st.is_broken() {
        return err(ClassId::ARGUMENT_ERROR, "input string invalid");
    }
    let s: String = if e == Enc::UTF8 { std::str::from_utf8(st.b).map_err(|_| ()).or_else(|()| err(ClassId::ARGUMENT_ERROR, "input string invalid"))?.to_owned() } else { e.chars(st.b).filter_map(|c| char::from_u32(c as u32)).collect() };
    let out: String = match kind {
        0 => s.to_uppercase(),
        1 => s.to_lowercase(),
        2 => {
            let mut c = s.chars();
            c.next().map_or(String::new(), |f| title_case(f).chain(c.flat_map(char::to_lowercase)).collect())
        }
        _ => s.chars().flat_map(|c| if c.is_lowercase() { c.to_uppercase().collect::<Vec<_>>() } else { c.to_lowercase().collect() }).collect(),
    };
    if e == Enc::UTF8 {
        return Ok(out.into_bytes());
    }
    let mut b = Vec::new();
    out.chars().for_each(|c| e.put(c as u64, &mut b));
    Ok(b)
}

/// The tag of the receiver's text in another case.
fn case_tag(vm: &Vm, a: &Args) -> Tag { vm.recv_str(a).tag.byte_part() }

fn case_map(vm: &mut Vm, a: &Args, kind: u8) -> Result {
    let b = case_conv(vm, a, kind)?;
    let tag = case_tag(vm, a);
    Ok(vm.new_string_tagged(ClassId::STRING, &b, tag))
}

fn case_bang(vm: &mut Vm, a: &Args, kind: u8) -> Result {
    vm.recv_mut(a)?;
    let b = case_conv(vm, a, kind)?;
    let s = vm.recv(a);
    if vm.string_bytes(s).unwrap() == b.as_slice() {
        return Ok(Value::NIL);
    }
    let tag = case_tag(vm, a);
    crate::strings::set(vm, s, b, tag);
    Ok(s)
}

/// The options of `upcase` / `downcase` / `capitalize` (CRuby's `rb_str_check_case_options`): true for
/// `:ascii`.  `:turkic`, `:lithuanian` and `:fold` are accepted and give the default mapping.
fn case_ascii(vm: &Vm, a: &Args, downcase: bool) -> Result<bool> {
    let sym = |i| match vm.arg(a, i).kind() {
        Kind::Symbol(s) => Some(s),
        _ => None,
    };
    let (ascii, turkic, lithuanian, fold) = (intern("ascii"), intern("turkic"), intern("lithuanian"), intern("fold"));
    match a.argc {
        0 => Ok(false),
        1 => match sym(0) {
            Some(s) if s == ascii => Ok(true),
            Some(s) if s == turkic || s == lithuanian => Ok(false),
            Some(s) if s == fold && downcase => Ok(false),
            Some(s) if s == fold => err(ClassId::ARGUMENT_ERROR, "option :fold only allowed for downcasing"),
            _ => err(ClassId::ARGUMENT_ERROR, "invalid option"),
        },
        2 => match (sym(0), sym(1)) {
            (Some(x), Some(y)) if (x == turkic && y == lithuanian) || (x == lithuanian && y == turkic) => Ok(false),
            (Some(x), _) if x == turkic || x == lithuanian => err(ClassId::ARGUMENT_ERROR, "invalid second option"),
            _ => err(ClassId::ARGUMENT_ERROR, "too many options"),
        },
        _ => err(ClassId::ARGUMENT_ERROR, "too many options"),
    }
}

/// `v.to_s` as a String object (`#<Foo:0x...>` if `to_s` does not give a String).
pub(crate) fn to_s(vm: &mut Vm, v: Value, top: usize) -> Result {
    gc_point!(vm, v);
    if vm.string_bytes(v).is_some() {
        return Ok(v);
    }
    let at = vm.push_root(v);
    let s = vm.send(v, intern("to_s"), &[], top);
    let v = vm.root(at);
    vm.pop_root();
    let s = s?;
    if vm.string_bytes(s).is_some() { Ok(s) } else { Ok(vm.new_string(addr_to_s(vm, v).into_bytes())) }
}

/// `v.inspect` as a String object.
pub(crate) fn inspect(vm: &mut Vm, v: Value, top: usize) -> Result {
    let s = vm.send(v, intern("inspect"), &[], top)?;
    if vm.string_bytes(s).is_some() { Ok(s) } else { to_s(vm, s, top) }
}

/// `inspect`, and what is in another encoding than its is escaped (`rb_inspect`).
pub(crate) fn rb_inspect(vm: &mut Vm, v: Value, top: usize) -> Result {
    let s = inspect(vm, v, top)?;
    let res = vm.inspect_enc();
    match vm.str(s).and_then(|s| escaped(s, res)) {
        Some(t) => Ok(vm.new_text(t)),
        None => Ok(s),
    }
}

/// `s` escaped (`rb_str_escape`: what `inspect` escapes, but for the quotes), if it is not ASCII and not of `res`.
pub(crate) fn escaped(s: Str, res: Enc) -> Option<String> {
    if s.enc() == res || s.is_ascii() {
        return None;
    }
    let t = string_inspect(s, res);
    Some(t[1..t.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\"))
}

/// `#<Foo:0x000...>`: the address-like part is made of the object's id (CRuby shows the address, 16 hex digits).
pub(crate) fn addr_to_s(vm: &Vm, v: Value) -> String {
    if !v.is_object() {
        return vm.any_to_s(v);
    }
    let class = vm.class_display(vm.real_class(vm.class_of(v)));
    format!("#<{class}:0x{:016x}>", 8 * vm.heap.identity(v) as u64)
}

/// Kernel#inspect: `#<Foo:0x...>`, or `#<Foo:0x... @a=1, @b=2>` with its instance variables.
fn object_inspect(vm: &mut Vm, v: Value, top: usize) -> Result<String> {
    let names: Vec<Sym> = match v.kind() {
        Kind::Object => vm.all_ivar_names(v),
        _ => Vec::new(),
    };
    if names.is_empty() {
        return Ok(addr_to_s(vm, v));
    }
    let head = addr_to_s(vm, v);
    let head = &head[..head.len() - 1];
    if rec_enter(vm, Rec::Inspect, v, Value::NIL) {
        return Ok(format!("{head} ...>"));
    }
    vm.push_root(v);
    let mut parts = Vec::new();
    for n in names {
        let x = vm.get_ivar(vm.ec.roots[vm.ec.roots.len() - 1], n);
        let s = match rb_inspect(vm, x, top) {
            Ok(s) => s,
            Err(e) => {
                vm.pop_root();
                rec_leave(vm);
                return Err(e);
            }
        };
        parts.push(format!("{}={}", n.name(), String::from_utf8_lossy(vm.string_bytes(s).unwrap())));
    }
    vm.pop_root();
    rec_leave(vm);
    Ok(format!("{head} {}>", parts.join(", ")))
}

/// How a value is shown in an error message without calling Ruby code.
pub(crate) fn inspect_plain(vm: &Vm, v: Value) -> String {
    match v.kind() {
        Kind::Object => match (vm.string_bytes(v), vm.float_of(v)) {
            (Some(_), _) => string_inspect(vm.str(v).unwrap(), vm.default_external.unwrap_or(Enc::UTF8)),
            (_, Some(d)) => crate::float::to_s(d),
            _ if vm.bignum_of(v).is_some() => crate::bignum::to_s(vm, v, 10),
            _ => vm.any_to_s(v),
        },
        Kind::Class(c) => vm.class_display(c),
        _ => v.literal_inspect(),
    }
}

/// String#inspect in the encoding `res` (`rb_str_inspect`).  What has to be shown of another
/// encoding, or is not printable, is an escape.
pub fn string_inspect(s: Str, res: Enc) -> String {
    use std::fmt::Write;
    let e = s.enc();
    let mut out = String::with_capacity(s.b.len() + 2);
    out.push('"');
    let (unicode, ascii) = (e.unicode(), e.ascii_compat());
    let mut i = 0;
    while let Some((c, n)) = e.char_at(&s.b[i..]) {
        if c & RAW != 0 {
            for b in &s.b[i..(i + e.min_len()).min(s.b.len())] {
                write!(out, "\\x{b:02X}").unwrap();
            }
            i = (i + e.min_len()).min(s.b.len());
            continue;
        }
        i += n;
        if c < 0x80 && (ascii || unicode) {
            match c as u8 {
                b'"' => out.push_str("\\\""),
                b'\\' => out.push_str("\\\\"),
                b'#' if e.char_at(s.b.get(i..).unwrap_or(&[])).is_some_and(|x| matches!(x.0, 0x7b | 0x24 | 0x40)) => out.push_str("\\#"),
                b'\n' => out.push_str("\\n"),
                b'\t' => out.push_str("\\t"),
                b'\r' => out.push_str("\\r"),
                0x1b => out.push_str("\\e"),
                0x07 => out.push_str("\\a"),
                0x08 => out.push_str("\\b"),
                0x0c => out.push_str("\\f"),
                0x0b => out.push_str("\\v"),
                0x20..=0x7e => out.push(c as u8 as char),
                _ if unicode => write!(out, "\\u{c:04X}").unwrap(),
                _ => write!(out, "\\x{c:02X}").unwrap(),
            }
        } else if e == res && e == Enc::UTF8 && crate::enc::uni::print(c as u32) {
            out.push(char::from_u32(c as u32).unwrap_or('?'));
        } else {
            match (unicode, c) {
                (true, 0..=0xffff) => write!(out, "\\u{c:04X}"),
                (true, _) => write!(out, "\\u{{{c:X}}}"),
                (_, 0..=0xff) => write!(out, "\\x{c:02X}"),
                _ => write!(out, "\\x{{{c:X}}}"),
            }
            .unwrap();
        }
    }
    out.push('"');
    out
}

/// The receiver and the argument are the same object.
fn equal(vm: &mut Vm, a: &Args) -> Result { Ok(Value::bool(vm.recv(a) == vm.arg(a, 0))) }

/// A builtin that returns an Enumerator when it is called without a block.
/// What an iterator called without a block returns: an Enumerator of the same call
/// (`recv.__enum(:name, size, *args)`, prelude.rb).  `size`: an Integer, nil, or `:size` (the
/// receiver's `size` when asked).
#[cold]
#[inline(never)]
pub(crate) fn enumerator(vm: &mut Vm, a: &Args, name: &str, size: Value) -> Result {
    let mut args = vec![Value::symbol(intern(name)), size];
    args.extend((0..a.argc).map(|i| vm.arg(a, i)));
    vm.send(vm.recv(a), intern("__enum"), &args, a.top())
}

fn need_block(a: &Args, name: &str) -> Result<()> {
    if a.blk == NO_BLOCK {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("{name} without a block returns an Enumerator, which is not implemented"));
    }
    Ok(())
}

/// `Integer#step` outside its Fixnum loop: Numeric#step (enumx.rb) with the same arguments, block and keywords.
/// Integer#step with no limit past the Fixnums: Numeric#step on from `next`.
fn nstep_from(vm: &mut Vm, a: &Args, next: i128) -> Result {
    let from = vm.new_integer_i128(next);
    let step = if a.argc > 1 { vm.arg(a, 1) } else { Value::fixnum(1).unwrap() };
    vm.send_kw(from, intern("__nstep"), &[Value::NIL, step], a.blk, false, a.top())
}

fn nstep(vm: &mut Vm, a: &Args) -> Result {
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(a, i)).collect();
    vm.send_kw(vm.recv(a), intern("__nstep"), &args, a.blk, a.kw, a.top())
}

/// What `Integer#step` / `Range#step` without a block return: an ArithmeticSequence for numbers (enumx.rb), else an Enumerator.
pub(crate) fn aseq(vm: &mut Vm, a: &Args, name: &str) -> Result {
    let mut args = vec![Value::symbol(intern(name))];
    args.extend((0..a.argc).map(|i| vm.arg(a, i)));
    vm.send_kw(vm.recv(a), intern("__aseq"), &args, NO_BLOCK, a.kw, a.top())
}

/// Integer#upto (`step` 1) and #downto (-1).
fn count(vm: &mut Vm, a: &Args, step: i64) -> Result {
    let (from, to) = (vm.recv(a), vm.arg(a, 0));
    if !from.is_fixnum() || vm.bignum_of(to).is_some() {
        if !vm.is_integer(to) && vm.float_of(to).is_none() && a.blk != NO_BLOCK {
            return count_other(vm, a, step);
        }
        return crate::bignum::count(vm, a, step);
    }
    // A Float limit comes to a Fixnum bound (floor for upto, ceil for downto); NaN yields nothing.
    let bound = match vm.float_of(to) {
        Some(f) if f.is_nan() => None,
        Some(f) => Some((if step > 0 { f.floor() } else { f.ceil() }).clamp(-4.0e18, 4.0e18) as i64),
        None if to.is_fixnum() => Some(to.as_fixnum()),
        None if a.blk == NO_BLOCK => None,
        None => return count_other(vm, a, step),
    };
    if a.blk == NO_BLOCK {
        let n = match bound {
            Some(b) => Value::fixnum(((b - from.as_fixnum()) * step + 1).max(0)).unwrap_or(Value::NIL),
            None => Value::NIL,
        };
        return enumerator(vm, a, if step > 0 { "upto" } else { "downto" }, n);
    }
    let Some(to) = bound else { return Ok(vm.recv(a)) };
    let mut i = from.as_fixnum();
    while (step > 0 && i <= to) || (step < 0 && i >= to) {
        vm.yield_block(a, &[Value::fixnum(i).unwrap()])?;
        i += step;
    }
    Ok(vm.recv(a))
}

#[cold]
fn count_other(vm: &mut Vm, a: &Args, step: i64) -> Result {
    let (cmp, op) = if step > 0 { (">", "+") } else { ("<", "-") };
    let (cmp, op) = (intern(cmp), intern(op));
    let one = Value::fixnum(1).unwrap();
    let r = vm.push_root(vm.recv(a));
    let result = (|| {
        loop {
            let end = vm.send(vm.root(r), cmp, &[vm.arg(a, 0)], a.top())?;
            if end.truthy() {
                return Ok(vm.recv(a));
            }
            if end == Value::NIL {
                return err(ClassId::ARGUMENT_ERROR, cmp_failed_msg(vm, vm.root(r), vm.arg(a, 0)));
            }
            vm.yield_block(a, &[vm.root(r)])?;
            vm.ec.roots[r] = vm.send(vm.root(r), op, &[one], a.top())?;
        }
    })();
    vm.pop_root();
    result
}

/// How an operand of the wrong type is named in a TypeError / ArgumentError message.
pub fn operand_name(vm: &Vm, v: Value) -> String {
    match v.kind() {
        Kind::Nil => "nil".into(),
        Kind::True => "true".into(),
        Kind::False => "false".into(),
        _ => vm.class_name(vm.real_class(vm.class_of(v))).to_string(),
    }
}

pub(crate) fn coerce_failed(vm: &Vm, a: &Args, target: &str) -> Result {
    let y = vm.arg(a, 0);
    let shown = if matches!(y.kind(), Kind::Symbol(_)) || vm.float_of(y).is_some() {
        inspect_plain(vm, y)
    } else {
        operand_name(vm, y)
    };
    err(ClassId::TYPE_ERROR, format!("{shown} can't be coerced into {target}"))
}

fn int_arith(vm: &mut Vm, a: &Args, op: &str, f: fn(i64, i64) -> Option<i64>) -> Result {
    let (x, y) = (vm.recv(a), vm.arg(a, 0));
    if x.both_fixnum(y) {
        if matches!(op, "/" | "%") && y.as_fixnum() == 0 {
            return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
        }
        return match f(x.as_fixnum(), y.as_fixnum()).and_then(Value::fixnum) {
            Some(v) => Ok(v),
            None => crate::bignum::binop(vm, a, op),
        };
    }
    if let Some(f) = vm.float_of(y) {
        return crate::float::arith(vm, op, vm.num_of(x).unwrap(), f, a.top());
    }
    if vm.is_integer(y) {
        return crate::bignum::binop(vm, a, op);
    }
    if let Some(r) = coerce_op(vm, a, op) {
        return r;
    }
    coerce_failed(vm, a, "Integer")
}

fn int_cmp(vm: &mut Vm, a: &Args, op: &str, f: fn(Ordering) -> bool) -> Result {
    let (x, y) = (vm.recv(a), vm.arg(a, 0));
    if let Some(d) = vm.float_of(y) {
        return Ok(Value::bool(crate::float::cmp_any_int_float(vm, x, d).is_some_and(f)));
    }
    if !x.both_fixnum(y) && vm.is_integer(y) {
        return Ok(Value::bool(f(vm.big_of(x).unwrap().cmp(&vm.big_of(y).unwrap()))));
    }
    if !y.is_fixnum() {
        if let Some(r) = coerce_op(vm, a, op) {
            return r;
        }
        return err(ClassId::ARGUMENT_ERROR, format!("{}: coercion was not possible", cmp_failed_head(vm, vm.recv(a), vm.arg(a, 0))));
    }
    Ok(Value::bool(f(x.fix_cmp(y))))
}

/// Division rounding toward negative infinity, as Ruby's Integer#/.  `y` is not 0.
fn floor_div(x: i64, y: i64) -> i64 {
    let q = x / y;
    if x % y != 0 && (x < 0) != (y < 0) { q - 1 } else { q }
}

/// A unary Integer method: `f` on a Fixnum (in i128, it cannot overflow), else the Bignum's.
fn int_unary(vm: &mut Vm, a: &Args, name: &str, f: fn(i128) -> i128) -> Result {
    let r = vm.recv(a);
    if !r.is_fixnum() {
        return crate::bignum::unary(vm, a, name);
    }
    Ok(vm.new_integer_i128(f(r.as_fixnum() as i128)))
}

/// A predicate of an Integer: `f` on a Fixnum, else the Bignum's.
fn int_pred(vm: &mut Vm, a: &Args, name: &str, f: fn(i64) -> bool) -> Result {
    let r = vm.recv(a);
    if !r.is_fixnum() {
        return crate::bignum::unary(vm, a, name);
    }
    Ok(Value::bool(f(r.as_fixnum())))
}

fn radix(n: i64, base: u32) -> String {
    if base == 10 {
        return n.to_string();
    }
    // From the end: 64 binary digits and the sign at most.
    let (mut buf, mut i, mut m) = ([0u8; 65], 65, n.unsigned_abs());
    loop {
        i -= 1;
        buf[i] = b"0123456789abcdefghijklmnopqrstuvwxyz"[(m % base as u64) as usize];
        m /= base as u64;
        if m == 0 {
            break;
        }
    }
    if n < 0 {
        i -= 1;
        buf[i] = b'-';
    }
    String::from_utf8_lossy(&buf[i..]).into_owned()
}

/// What `rb_exec_recursive` is per operation: the objects (and, for `==`, the pair) being walked.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Rec {
    Inspect,
    Join,
    Puts,
    Eq,
    Eql,
    Cmp,
    ObjCmp,
    Hash,
}

// The walks are in the execution context (`Ctx::walking`: a fiber has its own, as its Rust
// frames are on its own native stack), by object id (heap/: ids do not change when objects
// move), not by Value.

fn oid(vm: &Vm, v: Value) -> u64 { if v.is_object() { vm.heap.identity(v) as u64 } else { 0 } }

/// True if `op` is already walking `x` (with `y`); else records it, and the caller calls `rec_leave`.
pub(crate) fn rec_enter(vm: &Vm, op: Rec, x: Value, y: Value) -> bool {
    let key = (op, oid(vm, x), oid(vm, y));
    let mut w = vm.ec.walking.borrow_mut();
    if w.contains(&key) {
        return true;
    }
    w.push(key);
    false
}

pub(crate) fn rec_leave(vm: &Vm) { vm.ec.walking.borrow_mut().pop(); }

/// The hash of an Array as in CRuby's `rb_exec_recursive_outer`: the outermost call gives a
/// fixed value if the structure is recursive anywhere.
pub(crate) enum HashWalk {
    Recursed,
    Outermost,
    Inner,
}

pub(crate) fn hash_rec_enter(vm: &Vm, x: Value) -> HashWalk {
    let id = oid(vm, x);
    let mut w = vm.ec.walking.borrow_mut();
    let outermost = !w.iter().any(|e| e.0 == Rec::Hash);
    if w.contains(&(Rec::Hash, id, 0)) {
        vm.ec.hash_recursed.set(true);
        return HashWalk::Recursed;
    }
    w.push((Rec::Hash, id, 0));
    if outermost { HashWalk::Outermost } else { HashWalk::Inner }
}

/// Leaves; for the outermost call, true if a recursion was met below it.
pub(crate) fn hash_rec_leave(vm: &Vm, outermost: bool) -> bool {
    vm.ec.walking.borrow_mut().pop();
    outermost && vm.ec.hash_recursed.replace(false)
}
