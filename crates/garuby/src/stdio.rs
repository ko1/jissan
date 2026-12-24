//! `$stdout` / `$stderr` / `STDOUT` / `STDERR`: IO objects that write to the process's streams
//! through the same path as `Kernel#puts` (`Vm::out` for stdout).  Only `sync`, `sync=`, `flush`,
//! `fileno`, `write`, `<<`, `print`, `puts` and `inspect`; no files, pipes or reading.

use crate::builtins::{str_at, to_s};
use crate::insn::intern;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Vm, err};
use std::io::Write;

const NAMES: [&str; 9] = ["sync", "sync=", "fileno", "flush", "write", "<<", "print", "puts", "inspect"];

/// Only two stubs exist at start (each method costs startup instructions): the first call of any
/// other method on an IO defines the real ones, removes the stubs and calls again.
pub fn define(vm: &mut Vm) {
    let io = vm.new_class(ClassId::OBJECT, intern("IO"), Some(ClassId::OBJECT), false);
    vm.def_private(io, "method_missing", -1, |vm, a| {
        let Some(Kind::Class(c)) = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("IO")).map(|v| v.kind()) else {
            return err(ClassId::RUNTIME_ERROR, "IO is gone");
        };
        define_methods(vm, c);
        let (recv, Kind::Symbol(name)) = (vm.recv(&a), vm.arg(&a, 0).kind()) else {
            return err(ClassId::ARGUMENT_ERROR, "no method name given");
        };
        let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_kw(recv, name, &args, a.blk, a.kw, a.top())
    });
    vm.def_private(io, "respond_to_missing?", -1, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        Ok(Value::bool(NAMES.contains(&name.name().as_str())))
    });
    let fd_sym = intern("@__fd");
    for (name, gname, fd) in [("STDOUT", "$stdout", 1), ("STDERR", "$stderr", 2)] {
        let o = vm.new_object(io);
        vm.set_ivar_unchecked(o, fd_sym, Value::fixnum(fd).unwrap()).expect("an object");
        vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern(name), o);
        vm.set_global(intern(gname), o);
    }
}

/// Defines the methods of `o` if it is an IO that has only the stubs (nothing is allocated).
pub(crate) fn make_methods(vm: &mut Vm, o: Value) {
    let mm = intern("method_missing");
    if let Some((Method::Builtin(..), _, owner)) = vm.lookup_entry(vm.class_of(o), mm)
        && vm.class_name(owner) == "IO"
    {
        define_methods(vm, owner);
    }
}

fn define_methods(vm: &mut Vm, io: ClassId) {
    for n in ["method_missing", "respond_to_missing?"] {
        vm.methods.remove(&(io, intern(n)));
        vm.visibility.remove(&(io, intern(n)));
    }
    vm.def(io, "sync", 0, |vm, a| {
        let fd = fd_of(vm, &a)?;
        let v = vm.get_ivar(vm.recv(&a), intern("@__sync"));
        Ok(if v == Value::NIL { Value::bool(fd == 2) } else { v })
    });
    vm.def(io, "sync=", 1, |vm, a| {
        fd_of(vm, &a)?;
        let v = vm.arg(&a, 0);
        vm.set_ivar(vm.recv(&a), intern("@__sync"), Value::bool(v.truthy()))?;
        Ok(v)
    });
    vm.def(io, "fileno", 0, |vm, a| Ok(Value::fixnum(fd_of(vm, &a)?).unwrap()));
    vm.def(io, "<<", 1, |vm, a| {
        let fd = fd_of(vm, &a)?;
        if own_write(vm, &a) {
            crate::builtins::print_to_obj(vm, vm.recv(&a), &a, false)?;
            return Ok(vm.recv(&a));
        }
        let s = to_s(vm, vm.arg(&a, 0), a.top())?;
        let bytes = vm.string_bytes(s).unwrap().to_vec();
        emit(vm, fd, &bytes);
        Ok(vm.recv(&a))
    });
    vm.def(io, "inspect", 0, |vm, a| {
        let fd = fd_of(vm, &a)?;
        Ok(vm.new_string(format!("#<IO:<{}>>", if fd == 1 { "STDOUT" } else { "STDERR" }).into_bytes()))
    });
    vm.def(io, "flush", 0, |vm, a| {
        fd_of(vm, &a)?;
        vm.flush_out();
        Ok(vm.recv(&a))
    });
    vm.def(io, "write", -1, |vm, a| {
        let fd = fd_of(vm, &a)?;
        let mut total = 0;
        for i in 0..a.argc {
            let s = to_s(vm, vm.arg(&a, i), a.top())?;
            let bytes = vm.string_bytes(s).unwrap().to_vec();
            total += bytes.len();
            emit(vm, fd, &bytes);
        }
        Ok(Value::fixnum(total as i64).unwrap())
    });
    // (`$stdout.putc` found Kernel's private one through `method_missing`, once)
    vm.def(io, "putc", 1, |vm, a| {
        let c = vm.arg(&a, 0);
        let bytes = if c.is_fixnum() { vec![c.as_fixnum() as u8] } else { str_at(vm, &a, 0)?.chars().take(1).collect::<String>().into_bytes() };
        let s = vm.new_string(bytes);
        vm.send(vm.recv(&a), intern("write"), &[s], a.top())?;
        Ok(vm.arg(&a, 0))
    });
    // As rb_io_print: no argument prints `$_`; `$,` goes between, `$\` after.
    vm.def(io, "print", -1, |vm, a| {
        let fd = fd_of(vm, &a)?;
        if own_write(vm, &a) {
            return crate::builtins::print_to_obj(vm, vm.recv(&a), &a, true).map(|()| Value::NIL);
        }
        let (fs, rs, last) = (intern("$,"), intern("$\\"), intern("$_"));
        for i in 0..a.argc.max(1) {
            if i > 0 {
                if let Some(b) = vm.string_bytes(vm.global(fs)) {
                    let b = b.to_vec();
                    emit(vm, fd, &b);
                }
            }
            let x = if a.argc == 0 { vm.global(last) } else { vm.arg(&a, i) };
            let s = to_s(vm, x, a.top())?;
            let bytes = vm.string_bytes(s).unwrap().to_vec();
            emit(vm, fd, &bytes);
        }
        if let Some(b) = vm.string_bytes(vm.global(rs)) {
            let b = b.to_vec();
            emit(vm, fd, &b);
        }
        Ok(Value::NIL)
    });
    vm.def(io, "puts", -1, |vm, a| {
        let fd = fd_of(vm, &a)?;
        if own_write(vm, &a) {
            return crate::builtins::puts_to_obj(vm, vm.recv(&a), &a).map(|()| Value::NIL);
        }
        let mut out = Vec::new();
        if a.argc == 0 {
            out.push(b'\n');
        }
        for i in 0..a.argc {
            crate::builtins::puts_text(vm, vm.arg(&a, i), a.top(), &mut out)?;
        }
        emit(vm, fd, &out);
        Ok(Value::NIL)
    });
}

fn fd_of(vm: &Vm, a: &Args) -> Result<i64> {
    let v = vm.get_ivar(vm.recv(a), intern("@__fd"));
    if v.is_fixnum() { Ok(v.as_fixnum()) } else { err(ClassId::RUNTIME_ERROR, "uninitialized stream") }
}

/// The program gave the receiver a `write` of its own (`def $stderr.write`): `puts` and the others call it.
fn own_write(vm: &Vm, a: &Args) -> bool {
    let c = vm.class_of(vm.recv(a));
    vm.classes[c.0 as usize].is_singleton && !(vm.lookup(c, intern("write")).is_some() && vm.is_default(c, intern("write")))
}

fn emit(vm: &mut Vm, fd: i64, bytes: &[u8]) {
    if fd == 1 {
        vm.out.write_all(bytes).ok();
    } else {
        vm.flush_out();
        std::io::stderr().write_all(bytes).ok();
    }
}
