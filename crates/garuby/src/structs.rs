//! `Struct.new(:a, :b, keyword_init: ...)`: a new class (no name until a constant gets it) with
//! accessors on the instance variables `@a`, `@b`.  The rest of Struct is in prelude.rb.
//! The members and the `keyword_init` are the class's `@__members` and `@__kw` (a subclass reads
//! its superclass's).  Struct.new with a block and the `Struct.new("Name")` form are not here.
//! The instance side is struct.rb, run at the first `Struct.new`.
//! `Data` is the same: data.rb (all in Ruby) is run at the first `Data.define`.

use crate::builtins::class_new;
use crate::insn::intern;
use crate::signal_os::{self, Action};
use crate::vm::signals::SIGCHLD;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Visibility, Vm, err};

pub fn define(vm: &mut Vm) {
    let st = vm.new_class(ClassId::OBJECT, intern("Struct"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[st.0 as usize].meta.unwrap();
    vm.def(meta, "new", -1, struct_new);
    vm.def(meta, "__build", 2, struct_build);
    vm.def(meta, "members", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let m = class_ivar(vm, c, "@__members");
        if m == Value::NIL {
            return err(ClassId::NO_METHOD_ERROR, "undefined method 'members' for class Struct");
        }
        let elems = vm.array(m).map(<[Value]>::to_vec).unwrap_or_default();
        Ok(vm.new_array(elems))
    });
    vm.def(meta, "keyword_init?", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        Ok(class_ivar(vm, c, "@__kw"))
    });
}

/// The ivar `name` of `c` or the nearest superclass that has it (nil if none).
fn class_ivar(vm: &Vm, mut c: ClassId, name: &str) -> Value {
    let name = intern(name);
    loop {
        if let Some(&(_, v)) = vm.classes[c.0 as usize].ivars.iter().find(|(n, _)| *n == name) {
            return v;
        }
        match vm.classes[c.0 as usize].superclass {
            Some(s) => c = s,
            None => return Value::NIL,
        }
    }
}

fn struct_new(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(recv) = vm.recv(&a).kind() else { unreachable!() };
    // struct.rb (the instance side and `__create`) is compiled at the first `Struct.new`, not at every start.
    let st = struct_class(vm);
    if vm.classes[st.0 as usize].constants.get(&intern("__Loaded")).is_none() {
        vm.classes[st.0 as usize].constants.insert(intern("__Loaded"), Value::TRUE);
        vm.def_private(st, "__vals", 2, struct_values);
        crate::require::load_source(vm, "<internal:struct>", include_bytes!("struct.rb"), a.top())?;
    }
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(Value::class(recv), intern("__create"), &args, a.blk, a.kw, a.top())
}

/// `__vals(struct, i)`: the value of member `i`, or (nil) an Array of all, not through the accessors (hidden, for struct.rb).
fn struct_values(vm: &mut Vm, a: Args) -> Result {
    let (s, i) = (vm.arg(&a, 0), vm.arg(&a, 1));
    let members = vm.array(class_ivar(vm, vm.real_class(vm.class_of(s)), "@__members")).unwrap_or_default();
    let value = |m: &Value| if let Kind::Symbol(m) = m.kind() { vm.get_ivar(s, intern(&format!("@{}", m.name()))) } else { Value::NIL };
    if i.is_fixnum() {
        return Ok(members.get(i.as_fixnum() as usize).map_or(Value::NIL, value));
    }
    let values = members.iter().map(value).collect();
    Ok(vm.new_array(values))
}

fn struct_class(vm: &Vm) -> ClassId {
    vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Struct")).and_then(|v| if let Kind::Class(c) = v.kind() { Some(c) } else { None }).unwrap()
}

/// `Struct.__build(members, keyword_init)`: the new class; the members are checked in struct.rb.
fn struct_build(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(recv) = vm.recv(&a).kind() else { unreachable!() };
    let members: Vec<_> = vm.array(vm.arg(&a, 0)).map(<[Value]>::to_vec).unwrap_or_default().iter().filter_map(|v| if let Kind::Symbol(s) = v.kind() { Some(s) } else { None }).collect();
    let c = vm.new_anon_class(recv);
    // No collection between the allocation and the store: the Array is reachable from the class.
    let list = vm.new_array(members.iter().map(|&m| Value::symbol(m)).collect());
    vm.set_ivar(Value::class(c), intern("@__members"), list)?;
    // Read again: the allocation of the Array may have moved it.
    vm.set_ivar(Value::class(c), intern("@__kw"), vm.arg(&a, 1))?;
    let meta = vm.classes[c.0 as usize].meta.unwrap();
    for name in [intern("new"), intern("[]")] {
        vm.set_method(meta, name, Method::Builtin(class_new, -1, meta, name), Visibility::Public);
    }
    for m in members {
        let ivar = intern(&format!("@{}", m.name()));
        vm.set_method(c, m, Method::AttrReader(ivar), Visibility::Public);
        vm.set_method(c, intern(&format!("{}=", m.name())), Method::AttrWriter(ivar), Visibility::Public);
    }
    Ok(Value::class(c))
}

/// `Data`: only the class and the stubs that load data.rb (which replaces them) exist at start.
pub fn define_data(vm: &mut Vm) {
    let d = vm.new_class(ClassId::OBJECT, intern("Data"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[d.0 as usize].meta.unwrap();
    vm.def(meta, "define", -1, |vm, a| data_stub(vm, a, "define"));
    vm.def(meta, "new", -1, |vm, a| data_stub(vm, a, "new"));
    vm.def(meta, "members", 0, |vm, a| data_stub(vm, a, "members"));
}

/// `Set`: like Data, only the class and the stubs that load set.rb (which removes or replaces them) exist at start.
/// `Enumerable#to_set` is a stub too (the prelude reopens the module).
pub fn define_set(vm: &mut Vm) {
    let s = vm.new_class(ClassId::OBJECT, intern("Set"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[s.0 as usize].meta.unwrap();
    vm.def(meta, "new", -1, |vm, a| set_stub(vm, a, "new"));
    vm.def(meta, "[]", -1, |vm, a| set_stub(vm, a, "[]"));
    let e = vm.new_class(ClassId::OBJECT, intern("Enumerable"), None, true);
    vm.def(e, "to_set", -1, |vm, a| set_stub(vm, a, "to_set"));
    vm.def(e, "lazy", 0, lazy_stub);
    vm.def(e, "collect_concat", -1, |vm, a| late_load(vm, a, "Enumerable", "collect_concat"));
    vm.def(e, "cycle", -1, |vm, a| late_load(vm, a, "Enumerable", "cycle"));
    vm.def(e, "zip", -1, |vm, a| late_load(vm, a, "Enumerable", "zip"));
    vm.def(e, "sum", -1, |vm, a| late_load(vm, a, "Enumerable", "sum"));
    vm.def_private(e, "__enum_sum", -1, |vm, a| late_load(vm, a, "Enumerable", "__enum_sum"));
    vm.def(e, "minmax", 0, crate::array::enum_minmax);
    vm.def(e, "chain", -1, |vm, a| enumx_load(vm, a, "Enumerable", "chain"));
}

/// `Enumerable#lazy` loads lazy.rb, which replaces this stub.
fn lazy_stub(vm: &mut Vm, a: Args) -> Result { stub_run(vm, a, load_lazy, false, "Enumerable", "lazy") }

pub(crate) fn load_lazy(vm: &mut Vm, top: usize) -> Result<()> {
    if !vm.lazy_loaded {
        vm.lazy_loaded = true;
        crate::require::load_source(vm, "<internal:lazy>", include_bytes!("lazy.rb"), top)?;
    }
    Ok(())
}

/// `Enumerator::Yielder`: like Set, only the class and a `new` stub that loads yielder.rb (which removes the stub) exist at start.
pub fn define_yielder(vm: &mut Vm) {
    let e = vm.new_class(ClassId::OBJECT, intern("Enumerator"), Some(ClassId::OBJECT), false);
    let y = vm.new_class(e, intern("Yielder"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[y.0 as usize].meta.unwrap();
    vm.def(meta, "new", -1, yielder_stub);
    vm.def(e, "__gen_init", -1, yielder_stub);
    vm.def(e, "with_object", -1, |vm, a| late_load(vm, a, "Enumerator", "with_object"));
    vm.def(e, "each_with_index", -1, |vm, a| late_load(vm, a, "Enumerator", "each_with_index"));
    macro_rules! x {
        ($d:ident, $c:expr, $o:literal, $n:literal) => { vm.$d($c, $n, -1, |vm, a| enumx_load(vm, a, $o, $n)); };
    }
    x!(def, e, "Enumerator", "next_values");
    x!(def, e, "Enumerator", "peek_values");
    x!(def, e, "Enumerator", "+");
    x!(def, e, "Enumerator", "feed");
    x!(def, e, "Enumerator", "next");
    x!(def, e, "Enumerator", "peek");
    x!(def, e, "Enumerator", "rewind");
    x!(def_private, e, "Enumerator", "initialize_copy");
    let emeta = vm.classes[e.0 as usize].meta.unwrap();
    x!(def, emeta, "Enumerator.", "produce");
    x!(def_private, e, "Enumerator", "__each_args");
    // `each(*args)` adds arguments to the call (enumx.rb); without them it is prelude.rb's `__each0`.
    vm.def(e, "each", -1, |vm, a| {
        let recv = vm.recv(&a);
        if a.argc > 0 {
            let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
            return vm.send_kw(recv, intern("__each_args"), &args, a.blk, a.kw, a.top());
        }
        vm.send_kw(recv, intern("__each0"), &[], a.blk, false, a.top())
    });
    x!(def, ClassId::NUMERIC, "Numeric", "step");
    x!(def_private, ClassId::NUMERIC, "Numeric", "__nstep");
    x!(def_private, ClassId::KERNEL, "Kernel", "__aseq");
    // `Enumerator::Lazy` named before the first `lazy`: load lazy.rb (which has no stub to remove: the const exists afterwards).
    let esc = vm.singleton_class(Value::class(e)).expect("Enumerator has a singleton class");
    vm.def_private(esc, "const_missing", 1, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        if matches!(name.name().as_str(), "Chain" | "ArithmeticSequence") {
            load_enumx(vm, a.top())?;
            let recv = vm.recv(&a);
            return vm.send_kw(recv, intern("const_get"), &[Value::symbol(name)], a.blk, a.kw, a.top());
        }
        if name.name() != "Lazy" {
            let m = format!("uninitialized constant Enumerator::{}", name.name());
            return crate::vm::err_named(ClassId::NAME_ERROR, m, name, vm.recv(&a));
        }
        load_lazy(vm, a.top())?;
        let recv = vm.recv(&a);
        vm.send_kw(recv, intern("const_get"), &[Value::symbol(name)], a.blk, a.kw, a.top())
    });
}

/// enumx.rb (Enumerator::Chain, ArithmeticSequence, next_values, Numeric#step): loaded at the first call of any stub, then `name` is sent again.
#[cold]
#[inline(never)]
fn enumx_load(vm: &mut Vm, a: Args, owner: &str, name: &str) -> Result { stub_run(vm, a, load_enumx, false, owner, name) }

pub(crate) fn load_enumx(vm: &mut Vm, top: usize) -> Result<()> {
    if vm.enumx_loaded {
        return Ok(());
    }
    vm.enumx_loaded = true;
    vm.def_private(ClassId::KERNEL, "__fstep_size", 4, |vm, a| {
        let (Some(b), Some(e), Some(u)) = (vm.num_of(vm.arg(&a, 0)), vm.num_of(vm.arg(&a, 1)), vm.num_of(vm.arg(&a, 2))) else {
            return err(ClassId::TYPE_ERROR, "step: not a number");
        };
        let n = crate::float::float_step_size(b, e, u, vm.arg(&a, 3).truthy());
        Ok(if n.is_infinite() {
            vm.new_float(n)
        } else {
            // NaN (a NaN step) and negatives are an empty sequence
            let big = crate::bigint::BigInt::from_f64(if n.is_nan() || n < 0.0 { 0.0 } else { n });
            vm.new_integer(big)
        })
    });
    crate::require::load_source(vm, "<internal:enumx>", include_bytes!("enumx.rb"), top)?;
    Ok(())
}

fn yielder_stub(vm: &mut Vm, a: Args) -> Result {
    crate::require::load_source(vm, "<internal:yielder>", include_bytes!("yielder.rb"), a.top())?;
    // Read after the load (a GC point), as lazy_stub
    let recv = vm.recv(&a);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    // The stub was called as `new` on Yielder or as `__gen_init` on an Enumerator.
    let name = if matches!(recv.kind(), Kind::Class(_)) { "new" } else { "__gen_init" };
    vm.send_kw(recv, intern(name), &args, a.blk, a.kw, a.top())
}

/// Methods of later additions (late.rb): the first call of any loads the file, which redefines them all, and calls again.
pub fn define_late(vm: &mut Vm) {
    vm.def(ClassId::ARRAY, "values_at", -1, |vm, a| late_load(vm, a, "Array", "values_at"));
    vm.def(ClassId::ARRAY, "product", -1, |vm, a| late_load(vm, a, "Array", "product"));
    vm.def(ClassId::KERNEL, "at_exit", -1, |vm, a| late_load(vm, a, "Kernel", "at_exit"));
    vm.def(ClassId::NUMERIC, "nonzero?", 0, |vm, a| late_load(vm, a, "Numeric", "nonzero?"));
    vm.def(ClassId::PROC, "clone", -1, |vm, a| late_load(vm, a, "Proc", "clone"));
    vm.def(ClassId::NUMERIC, "to_int", 0, |vm, a| late_load(vm, a, "Numeric", "to_int"));
    crate::pack::define(vm);
    vm.def(ClassId::STRING, "unpack", -1, |vm, a| pack_load(vm, a, "unpack"));
    vm.def(ClassId::STRING, "unpack1", -1, |vm, a| pack_load(vm, a, "unpack1"));
    vm.def_private(ClassId::KERNEL, "`", 1, |vm, a| late_load(vm, a, "Kernel", "`"));
    vm.def_private(ClassId::KERNEL, "__xsh", 1, xsh);
    vm.def_private(ClassId::KERNEL, "__set_status", 1, |vm, a| {
        let st = vm.arg(&a, 0);
        vm.set_global(intern("$?"), st);
        Ok(st)
    });
}

/// Runs `c` and reads what it writes: (its pid, its status, that).  The handlers of a signal run
/// meanwhile; one that raises leaves the child to itself (`Vm::children`).
fn xsh_run(vm: &mut Vm, c: &mut std::process::Command, top: usize) -> Result<std::io::Result<(u32, i32, Vec<u8>)>> {
    use std::io::Read;
    use std::os::fd::AsFd;
    use std::os::unix::process::ExitStatusExt;
    // (SIGCHLD that the program traps comes while it waits here: as any)
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => return Ok(Err(e)),
    };
    let mut pipe = child.stdout.take().expect("piped");
    let (mut out, mut buf, mut open) = (Vec::new(), [0; 4096], true);
    loop {
        if crate::interrupt::came() && let Err(e) = vm.check_ints_at(top) {
            vm.children.push(child);
            return Err(e);
        }
        if open {
            if !signal_os::wait_readable(pipe.as_fd()) {
                continue;
            }
            match pipe.read(&mut buf) {
                Ok(0) => open = false,
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Ok(Err(e)),
            }
            continue;
        }
        match child.try_wait() {
            Ok(Some(s)) => return Ok(Ok((child.id(), s.into_raw(), out))),
            // (it closed its output and runs on, or is about to end)
            Ok(None) => signal_os::sleep(Some(std::time::Duration::from_millis(1))),
            Err(e) => return Ok(Err(e)),
        }
    }
}

/// `__xsh(cmd)`: runs `cmd` (by the shell only if it needs one, as CRuby), stdin and stderr
/// inherited; `[stdout, pid, raw wait status]`, or the errno Integer when it could not start.
fn xsh(vm: &mut Vm, a: Args) -> Result {
    use std::os::unix::ffi::OsStrExt;
    use std::process::{Command, Stdio};
    const META: &[u8] = b"*?{}[]<>()~&|\\$;'`\"\n#=%";
    const RESERVED: [&str; 28] = [".", ":", "break", "case", "continue", "do", "done", "elif", "else", "esac", "eval", "exec", "exit", "export", "fi", "for", "if", "in", "readonly", "return", "set", "shift", "then", "times", "trap", "unset", "until", "while"];
    let Some(cmd) = vm.string_bytes(vm.arg(&a, 0)).map(|b| b.to_vec()) else {
        return err(ClassId::TYPE_ERROR, "no implicit conversion into String");
    };
    let words: Vec<&[u8]> = cmd.split(|c| c.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect();
    let direct = !cmd.iter().any(|c| META.contains(c)) && words.first().is_some_and(|w| !RESERVED.iter().any(|r| r.as_bytes() == *w));
    let mut c = if direct {
        let mut c = Command::new(std::ffi::OsStr::from_bytes(words[0]));
        c.args(words[1..].iter().map(|w| std::ffi::OsStr::from_bytes(w)));
        c
    } else {
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg(std::ffi::OsStr::from_bytes(&cmd));
        c
    };
    c.stdout(Stdio::piped());
    // (the ends of those that an exception left behind)
    vm.children.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
    // SIGCHLD ignored would take the child's status away.
    let was = signal_os::set(SIGCHLD, Action::Default);
    if matches!(was, Ok(Action::Catch)) {
        let _ = signal_os::set(SIGCHLD, Action::Catch);
    }
    let r = xsh_run(vm, &mut c, a.top());
    if was == Ok(Action::Ignore) {
        let _ = signal_os::set(SIGCHLD, Action::Ignore);
    }
    let (pid, raw, out) = match r? {
        Ok(r) => r,
        Err(e) => return Ok(Value::fixnum(e.raw_os_error().unwrap_or(2) as i64).unwrap()),
    };
    let s = vm.new_external_string(out);
    vm.push_root(s);
    // (`$?` is nil then, as CRuby has no status to get)
    let raw = if was == Ok(Action::Ignore) { Value::NIL } else { Value::fixnum(raw as i64).unwrap() };
    let r = vm.new_array(vec![s, Value::fixnum(pid as i64).unwrap(), raw]);
    vm.pop_root();
    Ok(r)
}

#[cold]
#[inline(never)]
pub(crate) fn load_late(vm: &mut Vm, top: usize) -> Result<()> {
    if !vm.late_loaded {
        vm.late_loaded = true;
        crate::require::load_source(vm, "<internal:late>", include_bytes!("late.rb"), top)?;
    }
    Ok(())
}

/// A stub of late.rb: loads it, then runs the method late.rb defined in `owner` (not a dispatch by name:
/// the stub may be an alias, or the name overridden, and a send would come back here).
#[cold]
#[inline(never)]
pub(crate) fn late_load(vm: &mut Vm, a: Args, owner: &str, name: &str) -> Result { stub_run(vm, a, load_late, true, owner, name) }

/// `direct`: late.rb and pack.rb define the real method in the stub's own class; set.rb, lazy.rb and enumx.rb define it in
/// subclasses too (`Range#to_set`), so those stubs dispatch by name again.
pub(crate) fn stub_run(vm: &mut Vm, a: Args, load: fn(&mut Vm, usize) -> Result<()>, direct: bool, owner: &str, name: &str) -> Result {
    load(vm, a.top())?;
    // Read after the load (a GC point): the receiver and block stay rooted in the args.
    let recv = vm.recv(&a);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    let mid = intern(name);
    // "Set." is the singleton class of Set.  The owner's own table: a prepended module must not be asked again.
    let (cname, meta) = owner.strip_suffix('.').map_or((owner, false), |n| (n, true));
    let owner = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern(cname)).and_then(|v| if let Kind::Class(c) = v.kind() { Some(c) } else { None });
    let owner = if meta { owner.and_then(|c| vm.classes[c.0 as usize].meta) } else { owner };
    match owner.and_then(|c| vm.methods.get(&(c, mid)).cloned()).filter(|_| direct) {
        Some(m) => vm.call_kw(m, recv, &args, a.blk, a.kw, a.top()),
        None => vm.send_kw(recv, mid, &args, a.blk, a.kw, a.top()),
    }
}

/// pack.rb (String#unpack, unpack1): loaded at the first call of either; the float native comes with it.
#[cold]
#[inline(never)]
pub(crate) fn load_pack(vm: &mut Vm, top: usize) -> Result<()> {
    if !vm.pack_loaded {
        vm.pack_loaded = true;
        vm.def_private(ClassId::STRING, "__bytes_float", 0, |vm, a| {
            let b = vm.string_bytes(vm.recv(&a)).unwrap();
            let x = if b.len() == 4 { f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 } else { f64::from_le_bytes(b.try_into().unwrap()) };
            Ok(vm.new_float(x))
        });
        crate::require::load_source(vm, "<internal:pack>", include_bytes!("pack.rb"), top)?;
    }
    Ok(())
}

#[cold]
#[inline(never)]
fn pack_load(vm: &mut Vm, a: Args, name: &str) -> Result { stub_run(vm, a, load_pack, true, "String", name) }

fn set_stub(vm: &mut Vm, a: Args, name: &str) -> Result {
    // `to_set` is Enumerable's; `new` and `[]` are Set's singleton methods.
    let owner = if name == "to_set" { "Enumerable" } else { "Set." };
    stub_run(vm, a, load_set, false, owner, name)
}

pub(crate) fn load_set(vm: &mut Vm, top: usize) -> Result<()> {
    let set = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Set")).and_then(|v| if let Kind::Class(c) = v.kind() { Some(c) } else { None }).unwrap();
    // set.rb replaces the stubs: only the first stub loads it.
    if vm.classes[set.0 as usize].constants.get(&intern("__Loaded")).is_none() {
        vm.classes[set.0 as usize].constants.insert(intern("__Loaded"), Value::TRUE);
        crate::require::load_source(vm, "<internal:set>", include_bytes!("set.rb"), top)?;
    }
    Ok(())
}

fn data_stub(vm: &mut Vm, a: Args, name: &str) -> Result {
    let Kind::Class(recv) = vm.recv(&a).kind() else { unreachable!() };
    let data = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Data")).and_then(|v| if let Kind::Class(c) = v.kind() { Some(c) } else { None }).unwrap();
    // The stubs are replaced by data.rb; reaching one again would loop.
    if vm.classes[data.0 as usize].constants.get(&intern("__Loaded")).is_some() {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, "Data is not loaded");
    }
    vm.classes[data.0 as usize].constants.insert(intern("__Loaded"), Value::TRUE);
    crate::require::load_source(vm, "<internal:data>", include_bytes!("data.rb"), a.top())?;
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(Value::class(recv), intern(&format!("__{name}")), &args, a.blk, a.kw, a.top())
}
