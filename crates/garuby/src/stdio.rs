//! The class `IO`, `$stdout` / `$stderr` / `$stdin` and their constants (docs/io.md).  Each is an
//! IO object (io.rs) of `Kind::Io`.  Only `sync`, `sync=`, `flush`, `fileno`, `write`, `<<`, `print`,
//! `puts`, `putc` and `inspect` are made at the first call of one of them; the first call of any other
//! method (or `IO.new`, or a class method) loads io.rb (`load_full`).

use crate::builtins::to_s;
use crate::insn::intern;
use crate::io::{At, CLOSED, INITED, IoData, STD, SYNC};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Vm, err};

const NAMES: [&str; 10] = ["sync", "sync=", "fileno", "flush", "write", "<<", "print", "puts", "inspect", "putc"];

/// What `respond_to?` says of the methods that io.rb defines (a stub has none until it loads).
const MORE_NAMES: &[&str] = &[
    "read", "gets", "readline", "readlines", "each_line", "each", "each_byte", "each_char", "getc", "getbyte", "readchar", "readbyte", "ungetc", "ungetbyte", "close", "closed?", "close_read", "close_write", "eof?", "eof", "pos", "pos=", "tell", "seek",
    "rewind", "lineno", "lineno=", "binmode", "binmode?", "isatty", "tty?", "fsync", "fdatasync", "to_io", "to_i", "readpartial", "read_nonblock", "write_nonblock", "sysread", "syswrite", "sysseek", "pread", "pwrite", "printf", "external_encoding",
    "internal_encoding", "set_encoding", "autoclose?", "autoclose=", "close_on_exec?", "close_on_exec=", "stat", "fcntl", "ioctl", "pid", "reopen", "path", "to_path", "flock", "truncate", "size", "chmod", "chown", "mtime", "atime", "ctime", "lstat", "wait_readable", "wait_writable", "wait", "wait_priority", "birthtime", "timeout", "timeout=", "each_codepoint", "set_encoding_by_bom", "advise", "nonblock?", "nonblock=", "nonblock",
];

pub fn define(vm: &mut Vm) {
    let io = vm.new_class(ClassId::OBJECT, intern("IO"), Some(ClassId::OBJECT), false);
    vm.def_private(io, "method_missing", -1, |vm, a| {
        let c = io_class(vm)?;
        let Kind::Symbol(name) = vm.arg(&a, 0).kind() else { return err(ClassId::ARGUMENT_ERROR, "no method name given") };
        let n = name.name();
        if NAMES.contains(&n.as_str()) {
            define_methods(vm, c);
        } else {
            load_full(vm, c, a.top())?;
        }
        // (after the load, which collects)
        let recv = vm.recv(&a);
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
        // (not a dispatch by name: a subclass's `initialize` may have called this)
        let class = vm.class_of(recv);
        let file = crate::io::class_named(vm, "File");
        let owner = if vm.subclass_of(class, file) { file } else { c };
        let m = vm.methods.get(&(owner, intern("initialize"))).cloned().expect("io.rb defines it");
        vm.call_kw(m, recv, &args, a.blk, a.kw, a.top())
    });
    // (`$stdout.dup`)
    vm.def_private(io, "initialize_copy", 1, |vm, a| {
        let c = io_class(vm)?;
        load_full(vm, c, a.top())?;
        vm.send(vm.recv(&a), intern("initialize_copy"), &[vm.arg(&a, 0)], a.top())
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
    // (gets, readline)
    vm.def_private(ClassId::KERNEL, "__set_last_line", 1, |vm, a| {
        let l = vm.arg(&a, 0);
        vm.set_last_line(l);
        Ok(l)
    });
    // (ext.rb's stubs of Process)
    vm.def_private(ClassId::KERNEL, "__load_io", 0, |vm, a| {
        load_io(vm, a.top())?;
        Ok(Value::NIL)
    });
    vm.new_class(ClassId::OBJECT, intern("IOError"), Some(ClassId::STANDARD_ERROR), false);
    // Kernel's: io.rb and process.rb define them.
    fn stub<const N: usize>(vm: &mut Vm, a: Args) -> Result { kernel_stub(vm, a, KERNEL[N]) }
    let stubs: [crate::vm::Builtin; KERNEL.len()] = [stub::<0>, stub::<1>, stub::<2>, stub::<3>, stub::<4>, stub::<5>, stub::<6>, stub::<7>];
    for (n, f) in KERNEL.iter().zip(stubs) {
        vm.def_private(ClassId::KERNEL, n, -1, f);
    }
    let ioerr = crate::io::class_named(vm, "IOError");
    vm.new_class(ClassId::OBJECT, intern("NoMemoryError"), Some(ClassId::EXCEPTION), false);
    vm.new_class(ClassId::OBJECT, intern("EOFError"), Some(ioerr), false);
    crate::io::make_std_streams(vm, io);
    for (k, (name, gname)) in [("STDIN", "$stdin"), ("STDOUT", "$stdout"), ("STDERR", "$stderr")].into_iter().enumerate() {
        let v = vm.std_streams[k];
        vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern(name), v);
        vm.set_global(intern(gname), v);
    }
}

const KERNEL: [&str; 8] = ["system", "gets", "readline", "readlines", "open", "`", "spawn", "exec"];

/// `v` is an IO with no method of its own, whose `write` is the builtin one: what `puts` and the like of Kernel write to
/// without a call.
#[inline]
pub(crate) fn plain_io(vm: &mut Vm, v: Value) -> bool {
    if !vm.heap.is_a(v, crate::heap::Kind::Io) {
        return false;
    }
    let c = vm.class_of(v);
    if vm.plain_io == (vm.serial, c) {
        return true;
    }
    let yes = plain_class(vm, c);
    if yes {
        vm.plain_io = (vm.serial, c);
    }
    yes
}

#[cold]
#[inline(never)]
fn plain_class(vm: &Vm, c: ClassId) -> bool {
    // (the usual: STDOUT itself, and nobody defined a method `write` for IO)
    let io = vm.class_of(vm.std_streams[1]);
    if vm.classes[c.0 as usize].is_singleton {
        return false;
    }
    match vm.methods.get(&(io, intern("write"))) {
        None | Some(Method::Builtin(..)) if c == io => true,
        None if c != io => false,
        _ => matches!(vm.lookup(c, intern("write")), Some(Method::Builtin(..))),
    }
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
    for n in ["method_missing", "respond_to_missing?", "initialize", "initialize_copy"] {
        vm.methods.remove(&(io, intern(n)));
        vm.visibility.remove(&(io, intern(n)));
    }
    let sc = vm.singleton_class(Value::class(io))?;
    vm.methods.remove(&(sc, intern("method_missing")));
    vm.visibility.remove(&(sc, intern("method_missing")));
    crate::io::define_helpers(vm);
    crate::process::define(vm);
    crate::require::load_source(vm, "<internal:io>", include_bytes!("io.rb"), top)?;
    // (which has stubs of what process.rb defines)
    vm.load_core(crate::vm::lazydefs::File::Ext, top)?;
    crate::require::load_source(vm, "<internal:process>", include_bytes!("process.rb"), top).map(|_| ())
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
    vm.def(io, "sync", 0, |vm, a| Ok(Value::bool(crate::io::open_io(vm, vm.recv(&a), 0)?.is(SYNC))));
    vm.def(io, "sync=", 1, |vm, a| {
        let on = vm.arg(&a, 0).truthy();
        crate::io::open_io(vm, vm.recv(&a), 0)?.set(SYNC, on);
        // (what waits is written now, not after what comes next)
        if on {
            vm.io_flush(a.recv_at(), a.top())?;
        }
        Ok(vm.arg(&a, 0))
    });
    vm.def(io, "fileno", 0, |vm, a| Ok(Value::fixnum(crate::io::open_io(vm, vm.recv(&a), 0)?.fd as i64).unwrap()));
    vm.def(io, "<<", 1, |vm, a| {
        if own_write(vm, &a) {
            crate::builtins::print_to_obj(vm, vm.recv(&a), &a, false)?;
            return Ok(vm.recv(&a));
        }
        vm.io_write_value(a.recv_at(), vm.arg(&a, 0), a.top())?;
        Ok(vm.recv(&a))
    });
    vm.def(io, "inspect", 0, |vm, a| {
        let o = vm.recv(&a);
        let cname = vm.class_name(vm.real_class(vm.class_of(o))).to_string();
        let s = match vm.heap.external::<IoData>(o) {
            Some(d) if d.is(INITED) => {
                let what = d.path.as_ref().map_or_else(|| if d.is(CLOSED) { String::new() } else { format!("fd {}", d.fd) }, |p| String::from_utf8_lossy(p).into_owned());
                let closed = if d.is(CLOSED) { if what.is_empty() { "(closed)" } else { " (closed)" } } else { "" };
                format!("#<{}:{what}{closed}>", if d.is(STD) { "IO" } else { &cname })
            }
            _ => crate::builtins::addr_to_s(vm, o),
        };
        Ok(vm.new_external_string(s.into_bytes()))
    });
    vm.def(io, "flush", 0, |vm, a| {
        crate::io::open_io(vm, vm.recv(&a), 0)?;
        vm.io_flush(a.recv_at(), a.top())?;
        // (as CRuby: what was read ahead goes back as well)
        vm.io_give_back(a.recv_at());
        Ok(vm.recv(&a))
    });
    vm.def(io, "write", -1, |vm, a| {
        if a.argc == 0 {
            crate::io::open_io(vm, vm.recv(&a), crate::io::WRITABLE)?;
        }
        write_point(vm, a.top())?;
        let mut total = 0;
        for i in 0..a.argc {
            total += vm.io_write_value(a.recv_at(), vm.arg(&a, i), a.top())?;
        }
        Ok(Value::fixnum(total as i64).unwrap())
    });
    // (`$stdout.putc` found Kernel's private one through `method_missing`, once)
    vm.def(io, "putc", 1, |vm, a| {
        let c = vm.arg(&a, 0);
        let s = if vm.string_bytes(c).is_some() {
            let t = vm.str(c).expect("a String");
            let b = t.pieces().next().map_or(Vec::new(), |p| p.to_vec());
            let e = t.enc();
            vm.new_str(b, e)
        } else {
            let n = crate::builtins::implicit(vm, &a, 0, "to_int", "Integer")?;
            let n = if n.is_fixnum() { n.as_fixnum() as u8 } else { return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'") };
            vm.new_str(vec![n], crate::enc::Enc::BINARY)
        };
        vm.send(vm.recv(&a), intern("write"), &[s], a.top())?;
        Ok(vm.arg(&a, 0))
    });
    vm.def(io, "print", -1, |vm, a| {
        if own_write(vm, &a) {
            return crate::builtins::print_to_obj(vm, vm.recv(&a), &a, true).map(|()| Value::NIL);
        }
        print(vm, a.recv_at(), &a).map(|()| Value::NIL)
    });
    vm.def(io, "puts", -1, |vm, a| {
        if own_write(vm, &a) {
            return crate::builtins::puts_to_obj(vm, vm.recv(&a), &a).map(|()| Value::NIL);
        }
        puts(vm, a.recv_at(), &a).map(|()| Value::NIL)
    });
}

/// The program gave the receiver a `write` of its own (`def $stderr.write`, a subclass): `puts` and the others call it.
fn own_write(vm: &mut Vm, a: &Args) -> bool {
    let o = vm.recv(a);
    !plain_io(vm, o) && !matches!(vm.lookup(vm.class_of(o), intern("write")), Some(Method::Builtin(..)))
}

/// CRuby waits in `write`, `print` and `puts`, or could: what `handle_interrupt` holds until then comes before anything is
/// written.  (Not in `p`.)
fn write_point(vm: &mut Vm, top: usize) -> Result<()> { if vm.int_waits() { vm.check_ints_blocking(top) } else { Ok(()) } }

/// `print` to the IO at `io`, as rb_io_print: no argument prints `$_`; `$,` goes between, `$\` after.
pub(crate) fn print(vm: &mut Vm, io: At, a: &Args) -> Result<()> {
    write_point(vm, a.top())?;
    let (fs, rs) = (intern("$,"), intern("$\\"));
    for i in 0..a.argc.max(1) {
        if i > 0 && vm.global(fs) != Value::NIL {
            vm.io_write_value(io, vm.global(fs), a.top())?;
        }
        let x = if a.argc == 0 { vm.last_line() } else { vm.arg(a, i) };
        vm.io_write_value(io, x, a.top())?;
    }
    if vm.global(rs) != Value::NIL {
        vm.io_write_value(io, vm.global(rs), a.top())?;
    }
    Ok(())
}

/// `puts` to the IO at `io`, as rb_io_puts.
pub(crate) fn puts(vm: &mut Vm, io: At, a: &Args) -> Result<()> {
    write_point(vm, a.top())?;
    if a.argc == 0 {
        return vm.io_write(io, b"\n", a.top());
    }
    for i in 0..a.argc {
        puts_one(vm, io, vm.arg(a, i), a.top())?;
    }
    Ok(())
}

/// One value: an Array is each of its elements (in order, read again after each).
fn puts_one(vm: &mut Vm, io: At, x: Value, top: usize) -> Result<()> {
    use crate::builtins::{Rec, rec_enter, rec_leave};
    if vm.string_bytes(x).is_some() {
        return write_line(vm, io, x, false, top);
    }
    if vm.array(x).is_none() && !x.is_fixnum() && vm.class_of(x) != ClassId::SYMBOL {
        // (`to_ary`, as rb_check_array_type)
        let at = vm.push_root(x);
        let r = vm.check_array_type(x, top);
        let x = vm.root(at);
        vm.ec.roots.truncate(at);
        let Some(r) = r? else {
            let s = to_s(vm, x, top)?;
            return write_line(vm, io, s, false, top);
        };
        return puts_array(vm, io, r, top);
    }
    if vm.array(x).is_some() {
        return puts_array(vm, io, x, top);
    }
    fn puts_array(vm: &mut Vm, io: At, x: Value, top: usize) -> Result<()> {
        if rec_enter(vm, Rec::Puts, x, Value::NIL) {
            return vm.io_write(io, b"[...]\n", top);
        }
        let at = vm.push_root(x);
        let mut i = 0;
        let r = loop {
            let Some(&e) = vm.array(vm.root(at)).unwrap().get(i) else { break Ok(()) };
            if let Err(e) = puts_one(vm, io, e, top) {
                break Err(e);
            }
            i += 1;
        };
        vm.ec.roots.truncate(at);
        rec_leave(vm);
        r
    }
    let s = to_s(vm, x, top)?;
    write_line(vm, io, s, false, top)
}

/// The String `s` and a newline (unless it ends with one: `always` says that no matter).
pub(crate) fn write_line(vm: &mut Vm, io: At, s: Value, always: bool, top: usize) -> Result<()> { vm.io_write_line(io, s, always, top) }
