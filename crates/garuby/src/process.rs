//! Child processes (docs/io.md 5): one way to start them, for `system`, `spawn`, backquotes, `popen` and `exec`
//! (process.rb makes the arguments of `__spawn` from the program's).

use crate::insn::intern;
use crate::io::{c_string, errno_error};
use crate::io_fd as sys;
use crate::value::{ClassId, Value};
use crate::vm::{Args, Result, Vm, err};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::process::Command;

fn fix(n: i64) -> Value { Value::fixnum(n).unwrap() }

/// Argument `i`, an Array, as Strings (nil: None).
fn strings(vm: &Vm, a: &Args, i: usize) -> Result<Vec<Option<Vec<u8>>>> {
    let Some(x) = vm.array(vm.arg(a, i)) else { return err(ClassId::TYPE_ERROR, "an Array is needed") };
    x.iter().map(|&v| vm.string_bytes(v).map(|b| c_string(b.to_vec()).map(|c| c.into_bytes())).transpose()).collect()
}

fn number(vm: &Vm, a: &Args, i: usize) -> Option<i32> {
    let v = vm.arg(a, i);
    if v.is_fixnum() { i32::try_from(v.as_fixnum()).ok() } else { None }
}

/// The arguments: (the program, [argv0, arguments ..], [name, value or nil, ..], no other variables, [its number, the
/// parent's descriptor (nil: closed; -1 - n: the child's own n), ..], directory, process group, umask).
fn command(vm: &Vm, a: &Args, spawn: bool) -> Result<std::io::Result<(Command, Vec<i32>)>> {
    let prog = vm.bytes_arg(a, 0)?;
    let argv = strings(vm, a, 1)?;
    let mut c = Command::new(OsStr::from_bytes(&prog));
    if let Some(Some(a0)) = argv.first() {
        c.arg0(OsStr::from_bytes(a0));
    }
    c.args(argv.iter().skip(1).flatten().map(|x| OsStr::from_bytes(x)));
    // (`ENV` is a table of its own once the program used it: env.rb)
    let env = crate::env::table(vm);
    if vm.arg(a, 3).truthy() || env.is_some() {
        c.env_clear();
    }
    if !vm.arg(a, 3).truthy() {
        for (k, v) in env.iter().flatten() {
            c.env(OsStr::from_bytes(k), OsStr::from_bytes(v));
        }
    }
    for kv in strings(vm, a, 2)?.chunks(2) {
        let k = OsStr::from_bytes(kv[0].as_deref().unwrap_or(b""));
        match &kv[1] {
            Some(v) => c.env(k, OsStr::from_bytes(v)),
            None => c.env_remove(k),
        };
    }
    let fds: Vec<i64> = vm.array(vm.arg(a, 4)).map_or(Vec::new(), |x| x.iter().map(|v| if v.is_fixnum() { v.as_fixnum() } else { i64::MIN }).collect());
    if let Some(d) = vm.string_bytes(vm.arg(a, 5)) {
        c.current_dir(OsStr::from_bytes(d));
    }
    if let Some(g) = number(vm, a, 6) {
        c.process_group(g);
    }
    // Copies of the parent's descriptors, above all numbers that the child is to have: none is overwritten before it is
    // copied (`1 => 2, 2 => 1`).
    let pairs: Vec<(i32, i64)> = fds.chunks(2).map(|p| (p[0] as i32, p[1])).collect();
    let (mut first, mut then, mut copies) = (Vec::new(), Vec::new(), Vec::new());
    let above = pairs.iter().map(|p| p.0 + 1).max().unwrap_or(0).max(3);
    for (to, from) in pairs {
        match from {
            i64::MIN => then.push((to, None)),
            n if n < 0 => then.push((to, Some((-1 - n) as i32))),
            n => match sys::dup_fd_from(n as i32, above) {
                Ok(d) => {
                    copies.push(d);
                    first.push((to, Some(d)));
                }
                Err(e) => {
                    copies.iter().for_each(|&d| _ = sys::close_fd(d));
                    return Ok(Err(e));
                }
            },
        }
    }
    first.extend(then);
    if spawn {
        // The numbers that the child is to have are taken until it runs: std tells of an exec that failed by a pipe of its
        // own, which would be one of them.
        let null = first.iter().any(|f| !sys::is_open(f.0)).then(|| sys::open_path(c"/dev/null", 0, 0));
        if let Some(Ok(null)) = null {
            for &(to, _) in &first {
                while !sys::is_open(to)
                    && let Ok(n) = sys::dup_fd_from(null, to)
                {
                    copies.push(n);
                }
            }
            copies.push(null);
        }
    }
    let mask = number(vm, a, 7).map(|m| m as u32);
    sys::in_child(&mut c, first, mask);
    Ok(Ok((c, copies)))
}

/// Starts the child of `command`'s arguments: its pid, or -errno.
fn spawn(vm: &mut Vm, a: &Args) -> Result<i64> {
    crate::io::reap();
    // What was printed comes before what the child prints (CRuby's prefork).
    for n in ["$stdout", "$stderr"] {
        let v = vm.global(intern(n));
        if vm.heap.is_a(v, crate::heap::Kind::Io) && vm.heap.external::<crate::io::IoData>(v).is_some_and(|d| !d.is(crate::io::CLOSED)) {
            let at = vm.push_root(v);
            let r = vm.io_flush(crate::io::At::Root(at), a.top());
            vm.ec.roots.truncate(at);
            r?;
        }
    }
    let r = vm.with_fds(|vm| {
        let (mut c, copies) = match command(vm, a, true)? {
            Ok(x) => x,
            Err(e) => return Ok(Err(e)),
        };
        let r = c.spawn();
        copies.iter().for_each(|&d| _ = sys::close_fd(d));
        Ok(r)
    })?;
    Ok(match r {
        Ok(child) => child.id() as i64,
        Err(e) => -(crate::blop::errno_of(e) as i64),
    })
}

pub fn define(vm: &mut Vm) {
    let k = ClassId::KERNEL;
    // __spawn(..): the child's pid, or -errno.  (`command` has the arguments)
    vm.def_private(k, "__spawn", 8, |vm, a| Ok(fix(spawn(vm, &a)?)));
    // __spawn_wait(..): the same, and waits: [pid, raw status], [-1, 0] if its status went (SIGCHLD is ignored), or
    // -errno.  One call: a handler of SIGCHLD that waits comes after it.
    vm.def_private(k, "__spawn_wait", 8, |vm, a| {
        let pid = spawn(vm, &a)?;
        if pid < 0 {
            return Ok(fix(pid));
        }
        let (p, st) = vm.wait_child(pid as i32, a.top()).inspect_err(|_| crate::io::orphan(pid as i32))?.unwrap_or((-1, 0));
        Ok(vm.new_array(vec![fix(p as i64), fix(st as i64)]))
    });
    // __exec(..): the errno, if it comes back.
    vm.def_private(k, "__exec", 8, |vm, a| {
        // (nothing is flushed, as in CRuby)
        let e = match command(vm, &a, false)? {
            Ok((mut c, copies)) => {
                let e = crate::signal_os::keeping(13, || c.exec());
                copies.iter().for_each(|&d| _ = sys::close_fd(d));
                e
            }
            Err(e) => e,
        };
        Ok(fix(crate::blop::errno_of(e) as i64))
    });
    // __wait(pid, options): [pid, raw status], nil (WNOHANG: none ended), or the errno.
    vm.def_private(k, "__wait", 2, |vm, a| {
        let (Some(pid), Some(options)) = (number(vm, &a, 0), number(vm, &a, 1)) else { return err(ClassId::RANGE_ERROR, "integer too big to convert to 'int'") };
        let answer = |vm: &mut Vm, p: i32, st: i32| vm.new_array(vec![fix(p as i64), fix(st as i64)]);
        if options == 0 && pid > 0 {
            return Ok(match vm.wait_child(pid, a.top())? {
                Some((p, st)) => answer(vm, p, st),
                None => fix(10),
            });
        }
        let r = vm.blop_retry(a.top(), |_| {
            Ok(match sys::wait_child(pid, options | 1) {
                Ok((0, _)) if options & 1 == 0 => None,
                r => Some(r),
            })
        })?;
        Ok(match r {
            Ok((0, _)) => Value::NIL,
            Ok((p, st)) => answer(vm, p, st),
            Err(e) => fix(crate::blop::errno_of(e) as i64),
        })
    });
    vm.def_private(k, "__set_status_obj", 1, |vm, a| {
        let st = vm.arg(&a, 0);
        vm.set_global(intern("$?"), st);
        Ok(st)
    });
    // __fds: the numbers of the open descriptors that stay open at exec, from 3 on (`close_others: true`).
    vm.def_private(k, "__fds", 0, |vm, _| {
        let mut v: Vec<i32> = match std::fs::read_dir("/proc/self/fd") {
            Ok(d) => d.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).filter(|&n| n > 2 && sys::cloexec(n).is_ok_and(|c| !c)).collect(),
            Err(e) => return errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
        };
        v.sort_unstable();
        Ok(vm.new_array(v.into_iter().map(|n| fix(n as i64)).collect()))
    });
}
