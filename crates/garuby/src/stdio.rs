//! The class `IO`, `$stdout` / `$stderr` / `$stdin` and their constants (docs/io.md).  Each is an
//! IO object (io.rs) of `Kind::Io`.  Only `sync`, `sync=`, `flush`, `fileno`, `write`, `<<`, `print`,
//! `puts`, `putc` and `inspect` are made at the first call of one of them; the first call of any other
//! method (or `IO.new`, or a class method) loads io.rb (`load_full`).

use crate::builtins::{str_at, to_s};
use crate::insn::intern;
use crate::io::{IoData, write_to};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Vm, err};

const NAMES: [&str; 10] = ["sync", "sync=", "fileno", "flush", "write", "<<", "print", "puts", "inspect", "putc"];

/// What `respond_to?` says of the methods that io.rb defines (a stub has none until it loads).
const MORE_NAMES: &[&str] = &[
    "read", "gets", "readline", "readlines", "each_line", "each", "each_byte", "each_char", "getc", "getbyte", "readchar", "readbyte", "ungetc", "ungetbyte", "close", "closed?", "close_read", "close_write", "eof?", "eof", "pos", "pos=", "tell", "seek",
    "rewind", "lineno", "lineno=", "binmode", "binmode?", "isatty", "tty?", "fsync", "fdatasync", "to_io", "to_i", "readpartial", "read_nonblock", "write_nonblock", "sysread", "syswrite", "sysseek", "pread", "pwrite", "printf", "external_encoding",
    "internal_encoding", "set_encoding", "autoclose?", "autoclose=", "close_on_exec?", "close_on_exec=", "stat", "fcntl", "ioctl", "pid", "reopen", "path", "to_path", "flock", "truncate", "size", "chmod", "chown", "mtime", "atime", "ctime", "lstat", "wait_readable", "wait_writable", "wait",
];

pub fn define(vm: &mut Vm) {
    let io = vm.new_class(ClassId::OBJECT, intern("IO"), Some(ClassId::OBJECT), false);
    vm.def_private(io, "method_missing", -1, |vm, a| {
        let c = io_class(vm)?;
        let (recv, Kind::Symbol(name)) = (vm.recv(&a), vm.arg(&a, 0).kind()) else {
            return err(ClassId::ARGUMENT_ERROR, "no method name given");
        };
        let n = name.name();
        if NAMES.contains(&n.as_str()) {
            define_methods(vm, c);
        } else {
            load_full(vm, c, a.top())?;
        }
        let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_kw(recv, name, &args, a.blk, a.kw, a.top())
    });
    vm.def_private(io, "respond_to_missing?", -1, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        let n = name.name();
        Ok(Value::bool(NAMES.contains(&n.as_str()) || MORE_NAMES.contains(&n.as_str())))
    });
    // `IO.new` and `File.new` come here: initialize is io.rb's.
    vm.def_private(io, "initialize", -1, |vm, a| {
        let c = io_class(vm)?;
        load_full(vm, c, a.top())?;
        let recv = vm.recv(&a);
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_kw(recv, intern("initialize"), &args, a.blk, a.kw, a.top())
    });
    // Class methods (`IO.read`, `IO.pipe`, `File.open` ...): io.rb.
    let sc = vm.singleton_class(Value::class(io)).expect("IO has a singleton class");
    vm.def_private(sc, "method_missing", -1, |vm, a| {
        let c = io_class(vm)?;
        load_full(vm, c, a.top())?;
        let Kind::Symbol(name) = vm.arg(&a, 0).kind() else { return err(ClassId::ARGUMENT_ERROR, "no method name given") };
        let recv = vm.recv(&a);
        let args: Vec<Value> = (1..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_kw(recv, name, &args, a.blk, a.kw, a.top())
    });
    vm.new_class(ClassId::OBJECT, intern("IOError"), Some(ClassId::STANDARD_ERROR), false);
    // Kernel's: io.rb defines them.
    vm.def_private(ClassId::KERNEL, "system", -1, |vm, a| kernel_stub(vm, a, "system"));
    vm.def_private(ClassId::KERNEL, "gets", -1, |vm, a| kernel_stub(vm, a, "gets"));
    vm.def_private(ClassId::KERNEL, "readline", -1, |vm, a| kernel_stub(vm, a, "readline"));
    vm.def_private(ClassId::KERNEL, "readlines", -1, |vm, a| kernel_stub(vm, a, "readlines"));
    vm.def_private(ClassId::KERNEL, "open", -1, |vm, a| kernel_stub(vm, a, "open"));
    let ioerr = crate::io::class_named(vm, "IOError");
    vm.new_class(ClassId::OBJECT, intern("EOFError"), Some(ioerr), false);
    let base = crate::io::std_streams(vm, io);
    // Read from the roots after each allocation (a collection moves the objects).
    for (k, (name, gname, fd)) in [("STDIN", "$stdin", 0), ("STDOUT", "$stdout", 1), ("STDERR", "$stderr", 2)].into_iter().enumerate() {
        if fd > 0 {
            let v = vm.root(base + k);
            vm.set_ivar_unchecked(v, intern("@__fd"), Value::fixnum(fd).unwrap()).expect("an object");
        }
        let v = vm.root(base + k);
        vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern(name), v);
        vm.set_global(intern(gname), v);
    }
    vm.ec.roots.truncate(base);
}

fn kernel_stub(vm: &mut Vm, a: Args, name: &str) -> Result {
    load_io(vm, a.top())?;
    let recv = vm.recv(&a);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(recv, intern(name), &args, a.blk, a.kw, a.top())
}

fn io_class(vm: &Vm) -> Result<ClassId> {
    match vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("IO")).map(|v| v.kind()) {
        Some(Kind::Class(c)) => Ok(c),
        _ => err(ClassId::RUNTIME_ERROR, "IO is gone"),
    }
}

/// io.rb is loaded (or loading: its primitives are defined before it runs).
pub(crate) fn io_rb_loaded(vm: &Vm) -> bool { vm.methods.contains_key(&(ClassId::KERNEL, intern("__io_open"))) }

/// io.rb, unless it is loaded.
pub(crate) fn load_io(vm: &mut Vm, top: usize) -> Result<()> {
    let c = io_class(vm)?;
    if io_rb_loaded(vm) {
        return Ok(());
    }
    load_full(vm, c, top)
}

/// io.rb and its primitives, and the Rust methods; the stubs are removed.
fn load_full(vm: &mut Vm, io: ClassId, top: usize) -> Result<()> {
    define_methods(vm, io);
    for n in ["method_missing", "respond_to_missing?", "initialize"] {
        vm.methods.remove(&(io, intern(n)));
        vm.visibility.remove(&(io, intern(n)));
    }
    let sc = vm.singleton_class(Value::class(io))?;
    vm.methods.remove(&(sc, intern("method_missing")));
    vm.visibility.remove(&(sc, intern("method_missing")));
    crate::io::define_helpers(vm);
    crate::require::load_source(vm, "<internal:io>", include_bytes!("io.rb"), top).map(|_| ())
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
    if vm.methods.contains_key(&(io, intern("write"))) {
        return;
    }
    vm.def(io, "sync", 0, |vm, a| Ok(Value::bool(crate::io::open_io(vm, vm.recv(&a))?.sync)));
    vm.def(io, "sync=", 1, |vm, a| {
        let v = vm.arg(&a, 0);
        crate::io::open_io(vm, vm.recv(&a))?.sync = v.truthy();
        Ok(v)
    });
    vm.def(io, "fileno", 0, |vm, a| Ok(Value::fixnum(crate::io::open_io(vm, vm.recv(&a))?.fd()).unwrap()));
    vm.def(io, "<<", 1, |vm, a| {
        if own_write(vm, &a) {
            crate::builtins::print_to_obj(vm, vm.recv(&a), &a, false)?;
            return Ok(vm.recv(&a));
        }
        let s = to_s(vm, vm.arg(&a, 0), a.top())?;
        let bytes = vm.string_bytes(s).unwrap().to_vec();
        write_to(vm, vm.recv(&a), &bytes)?;
        Ok(vm.recv(&a))
    });
    vm.def(io, "inspect", 0, |vm, a| {
        let o = vm.recv(&a);
        let cname = vm.class_name(vm.real_class(vm.class_of(o))).to_string();
        let Some(d) = vm.heap.external::<IoData>(o) else { return Ok(vm.new_string(format!("#<{cname}:(uninitialized)>").into_bytes())) };
        let what = match (&d.path, d.fd()) {
            (Some(p), _) => String::from_utf8_lossy(p).into_owned(),
            (None, fd) => format!("fd {fd}"),
        };
        let closed = if d.closed { " (closed)" } else if !d.inited { return Ok(vm.new_string(format!("#<{cname}:(uninitialized)>").into_bytes())) } else { "" };
        let s = if d.std != 0 { format!("#<IO:{what}>") } else { format!("#<{cname}:{what}{closed}>") };
        Ok(vm.new_string(s.into_bytes()))
    });
    vm.def(io, "flush", 0, |vm, a| {
        let o = vm.recv(&a);
        let d = crate::io::open_io(vm, o)?;
        if d.std == 1 {
            vm.flush_out();
        }
        Ok(o)
    });
    vm.def(io, "write", -1, |vm, a| {
        let mut total = 0;
        for i in 0..a.argc {
            let s = to_s(vm, vm.arg(&a, i), a.top())?;
            let bytes = vm.string_bytes(s).unwrap().to_vec();
            total += bytes.len();
            write_to(vm, vm.recv(&a), &bytes)?;
        }
        if a.argc == 0 {
            crate::io::writer(vm, vm.recv(&a))?;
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
        let o = vm.recv(&a);
        if own_write(vm, &a) {
            return crate::builtins::print_to_obj(vm, o, &a, true).map(|()| Value::NIL);
        }
        let (fs, rs, last) = (intern("$,"), intern("$\\"), intern("$_"));
        crate::io::writer(vm, o)?;
        for i in 0..a.argc.max(1) {
            if i > 0 {
                if let Some(b) = vm.string_bytes(vm.global(fs)) {
                    let b = b.to_vec();
                    write_to(vm, vm.recv(&a), &b)?;
                }
            }
            let x = if a.argc == 0 { vm.global(last) } else { vm.arg(&a, i) };
            let s = to_s(vm, x, a.top())?;
            let bytes = vm.string_bytes(s).unwrap().to_vec();
            write_to(vm, vm.recv(&a), &bytes)?;
        }
        if let Some(b) = vm.string_bytes(vm.global(rs)) {
            let b = b.to_vec();
            write_to(vm, vm.recv(&a), &b)?;
        }
        Ok(Value::NIL)
    });
    vm.def(io, "puts", -1, |vm, a| {
        let o = vm.recv(&a);
        if own_write(vm, &a) {
            return crate::builtins::puts_to_obj(vm, o, &a).map(|()| Value::NIL);
        }
        crate::io::writer(vm, o)?;
        let mut out = Vec::new();
        if a.argc == 0 {
            out.push(b'\n');
        }
        for i in 0..a.argc {
            crate::builtins::puts_text(vm, vm.arg(&a, i), a.top(), &mut out)?;
        }
        write_to(vm, vm.recv(&a), &out)?;
        Ok(Value::NIL)
    });
}

/// The program gave the receiver a `write` of its own (`def $stderr.write`): `puts` and the others call it.
fn own_write(vm: &Vm, a: &Args) -> bool {
    let c = vm.class_of(vm.recv(a));
    vm.classes[c.0 as usize].is_singleton && !matches!(vm.lookup(c, intern("write")), Some(Method::Builtin(..)))
}
