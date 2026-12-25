//! Signals in the VM (docs/interrupts.md): what is done at a check, `trap`, `Process.kill`.
//!
//! A submodule of `vm`.  The handlers are in the Array `$__trap`, by the signal's number: nil
//! (the default), true (ignored), false (none, as `trap(sig, nil)`), "EXIT", or what `call`s.

use super::*;
use crate::builtins::const_class;
use crate::interrupt;
use crate::signal_os::{self, Action};

/// What CRuby catches from the start: the default of each is an exception.
const CAUGHT: [i32; 7] = [1, 2, 3, 14, 15, 10, 12];
const INT: usize = 2;
const SIGPIPE: i32 = 13;
const SIGSYS: i32 = 31;
pub(crate) const SIGCHLD: i32 = 17;
/// The signal that interrupt stress sends (a real-time one, so that a program has its own to itself): what
/// it does without a `trap` is nothing, or a collection.
const STRESS_SIGNAL: usize = 63;

impl Vm<'_> {
    /// The signals from now on (`disconnect`: until the program ended).
    pub(super) fn signals_start(&mut self) {
        self.int_stress = interrupt::stress_every();
        signal_os::connect(&self.ints);
        for s in CAUGHT {
            // One that is ignored from outside (`nohup`) stays so.
            if signal_os::set(s, Action::Catch) == Ok(Action::Ignore) {
                let _ = signal_os::set(s, Action::Ignore);
            }
        }
        signal_os::block(false);
    }

    /// The limit of native calls gets `limit`; what it was.
    #[inline(always)]
    pub(super) fn set_jit_limit(&mut self, limit: usize) -> usize { interrupt::set_jit_limit(&self.ints, limit) }

    /// `fiber_switch_raw`, before and after `ec` is another: a handler that runs holds the signals
    /// back in its own context only (as CRuby's `interrupt_mask`), and the limit is the context's.
    pub(crate) fn signals_leave_context(&mut self) { (self.ec.held, self.ec.jit_limit) = (interrupt::held(), interrupt::jit_limit(&self.ints)); }
    pub(crate) fn signals_enter_context(&mut self) {
        self.set_jit_limit(self.ec.jit_limit);
        interrupt::hold(self.ec.held);
    }

    /// A check: the tests that the interrupt made fail are what they were, and the handlers run.
    /// Err: one raised.  The frame on top has its pc and `sp` covers its registers; any Ruby
    /// code may run, and the collector.
    #[cold]
    #[inline(never)]
    pub(crate) fn check_ints(&mut self) -> Result<()> { self.check_ints_at(self.ec.sp) }

    /// `check_ints` in a builtin, whose registers in use end at `top`.
    pub(crate) fn check_ints_at(&mut self, top: usize) -> Result<()> { self.ints_at(top, false) }

    /// `check_ints_at` where the program waits (`handle_interrupt`'s `:on_blocking`).
    pub(crate) fn check_ints_blocking(&mut self, top: usize) -> Result<()> { self.ints_at(top, true) }

    fn ints_at(&mut self, top: usize, blocking: bool) -> Result<()> {
        if self.int_stress != 0 {
            self.int_stress_tick();
        }
        if !interrupt::came() && !(blocking && self.int_waits()) && !self.threads.stressed() {
            return Ok(());
        }
        // (the order from here to the end of `thread_ints` is copied in handover.rs `every_order_shows_the_tick`: change both)
        interrupt::disarm(&self.ints, &self.redefined);
        if crate::watch::asked() {
            self.watch_stop("asked by the timer's thread");
        }
        let top = top.max(self.ec.sp);
        // The main Thread runs the handlers.
        if !interrupt::held() && self.threads.current() == 0 {
            self.int_served += 1;
            while let Some(n) = interrupt::take() {
                interrupt::show_tick();
                interrupt::hold(true);
                let r = self.signal_exec(n, top);
                interrupt::hold(false);
                if r.is_err() {
                    self.int_again();
                }
                r?;
            }
        }
        // (`hold(false)` armed for those that the loop took since)
        if self.weak.as_ref().is_some_and(|w| w.is_due()) {
            if blocking || self.may_switch() {
                self.run_finalizers(top)?;
            } else {
                interrupt::poke();
            }
        }
        if self.threads.quiet() {
            self.threads.forget_tick();
            return Ok(());
        }
        self.thread_ints(blocking)
    }

    /// `run` while an interrupt is pending: the frame on top returns, and then the handlers run, as after
    /// CRuby's `leave`.  Not before it starts: its arguments are read, and what they were read from
    /// must not change until the callee can see both.  (`run` stays as short as it was: this is all
    /// of its other way.)
    #[cold]
    #[inline(never)]
    pub(super) fn run_checked(&mut self) -> Result {
        let v = self.run_now()?;
        self.check_ints_with(v)
    }

    /// A call that an op made while an interrupt is pending, the frame pushed: it runs here, for
    /// `run_checked`, and its value goes to register `dst`.
    #[cold]
    #[inline(never)]
    pub(super) fn run_pushed(&mut self, dst: usize) -> Result<bool> {
        self.ec.frames.last_mut().expect("no frame").flags |= ENTRY;
        let v = self.run()?;
        self.ec.regs[dst] = v;
        Ok(false)
    }

    /// The check of a comparison that ends in a branch (`interrupt::OPS`), before it compares what is
    /// in its registers: as CRuby's, which is after, before the branch.
    #[inline]
    pub(super) fn check_branch(&mut self) -> Result<()> { if interrupt::pending() { self.check_ints() } else { Ok(()) } }

    /// `v`, where Rust code stopped an exception, a `throw` or a `break` on its way: a check, for a recursion that
    /// returns by nothing else.
    pub(crate) fn taken(&mut self, v: Value) -> Result { if interrupt::pending() { self.check_ints_with(v) } else { Ok(v) } }

    /// `check_ints` of Rust code that holds `x`.
    #[cold]
    #[inline(never)]
    pub(super) fn check_ints_with(&mut self, x: Value) -> Result { Ok(self.check_ints_rooted(&[x], 0)?[0]) }

    #[cold]
    #[inline(never)]
    pub(super) fn check_ints_rooted(&mut self, args: &[Value], top: usize) -> Result<Vec<Value>> {
        let at = self.ec.roots.len();
        self.ec.roots.extend_from_slice(args);
        let r = self.check_ints_at(top);
        let args = self.ec.roots[at..at + args.len()].to_vec();
        self.ec.roots.truncate(at);
        r.map(|()| args)
    }

    fn trap_entry(&self, n: usize) -> Value { self.array(self.global(intern("$__trap"))).and_then(|a| a.get(n)).copied().unwrap_or(Value::NIL) }

    /// CRuby's rb_signal_exec.
    fn signal_exec(&mut self, n: usize, top: usize) -> Result<()> {
        let cmd = self.trap_entry(n);
        if cmd == Value::NIL {
            if self.int_stress != 0 && n == STRESS_SIGNAL {
                // (not each time: a program with many turns would only collect)
                if self.int_events % 8 == 0 {
                    self.collect(ClassId::OBJECT, &mut ());
                }
                return Ok(());
            }
            if !CAUGHT.contains(&(n as i32)) {
                return Ok(());
            }
            let (class, msg) = if n == INT { ("Interrupt", String::new()) } else { ("SignalException", format!("SIG{}", signame(n as i64).expect("one of `CAUGHT`"))) };
            let e = self.ext_exception(class, msg, "@signo", n, top)?;
            return self.thread_masked(e);
        }
        // (CRuby runs no immediate: `trap(sig, 3)`)
        if !cmd.is_object() {
            return Ok(());
        }
        if self.string_bytes(cmd).is_some_and(|b| b == b"EXIT") {
            let e = self.ext_exception("SystemExit", "exit".to_string(), "@status", 0, top)?;
            return self.thread_masked(e);
        }
        self.trap_call(cmd, n, top)
    }

    pub(crate) fn int_counts(&self) -> (u64, u64) { (self.int_served, self.int_exits) }

    /// An object of one of ext.rb's classes, as its `initialize` would make it.  No method is called: the
    /// program may have its own `Hash#key` or `Array#each`.
    pub(crate) fn ext_exception(&mut self, class: &str, msg: String, ivar: &str, n: usize, top: usize) -> Result<Box<RubyError>> {
        self.load_core(super::lazydefs::File::Ext, top)?;
        let class = const_class(self, ClassId::OBJECT, class).expect("ext.rb");
        let data = crate::heap::ExceptionData { msg, enc: crate::enc::Enc::BINARY, raw: None, backtrace: Vec::new(), jump: None };
        let v = self.new_exception(class, data, &[(intern(ivar), Value::fixnum(n as i64).expect("a small number"))]);
        let _ = crate::builtins::set_cause(self, v, None);
        Ok(self.error_from(v))
    }

    /// `trap("EXIT")`'s handler, once, before the `at_exit` blocks (CRuby's rb_vm_trap_exit).
    pub(super) fn run_trap_exit(&mut self) -> Result<()> {
        let cmd = self.trap_entry(0);
        if cmd == Value::NIL || cmd == Value::TRUE || cmd == Value::FALSE {
            return Ok(());
        }
        let list = self.global(intern("$__trap"));
        self.heap.array_mut(list).expect("an Array")[0] = Value::NIL;
        let held = interrupt::held();
        interrupt::hold(true);
        let r = self.trap_call(cmd, 0, 0);
        interrupt::hold(held);
        r
    }

    /// `cmd.call(n)`; of a Proc without a frame of `call`'s, as in CRuby's backtraces.
    fn trap_call(&mut self, cmd: Value, n: usize, top: usize) -> Result<()> {
        let n = [Value::fixnum(n as i64).expect("a small number")];
        if self.string_bytes(cmd).is_some() {
            return self.send(Value::NIL, intern("__trap_eval"), &[cmd], top).map(|_| ());
        }
        if self.proc_data(cmd).is_some() { self.call_proc(cmd, &n, top) } else { self.send(cmd, intern("call"), &n, top) }.map(|_| ())
    }

    /// The signal that an uncaught exception ends the process with.
    /// With it: is the exception reported?  (All but a plain SignalException, as CRuby's exiting_split.)
    pub(super) fn exit_signal(&self, e: &RubyError) -> Option<(i32, bool)> {
        if self.classes[e.class.0 as usize].name == super::EPIPE {
            let v = e.exception_obj().map(|o| self.get_ivar(o, intern("signo"))).filter(|v| v.is_fixnum());
            return v.map(|v| v.as_fixnum() as i32).or(e.ends_by()).map(|n| (n, false));
        }
        let class = const_class(self, ClassId::OBJECT, "SignalException").filter(|_| self.core_loaded(super::lazydefs::File::Ext))?;
        if e.jump.is_some() || !self.subclass_of(e.class, class) {
            return None;
        }
        Some(self.get_ivar(e.obj?, intern("@signo"))).filter(|v| v.is_fixnum()).map(|v| (v.as_fixnum() as i32, e.class != class || v.as_fixnum() == 11))
    }

    /// `GARUBY_INT_STRESS`: an event; at every N-th a signal comes, as one would.
    pub(crate) fn int_stress_tick(&mut self) {
        self.int_events = self.int_events.wrapping_add(1);
        if self.int_events.is_multiple_of(self.int_stress) && !interrupt::held() {
            interrupt::arrived(STRESS_SIGNAL);
        }
    }
}

/// CRuby's `siglist`, in its order.
const SIGNALS: [(&str, i32); 34] = [
    ("EXIT", 0), ("HUP", 1), ("INT", 2), ("QUIT", 3), ("ILL", 4), ("TRAP", 5), ("ABRT", 6), ("IOT", 6), ("FPE", 8), ("KILL", 9), ("BUS", 7), ("SEGV", 11),
    ("SYS", 31), ("PIPE", 13), ("ALRM", 14), ("TERM", 15), ("URG", 23), ("STOP", 19), ("TSTP", 20), ("CONT", 18), ("CHLD", 17), ("CLD", 17), ("TTIN", 21),
    ("TTOU", 22), ("IO", 29), ("XCPU", 24), ("XFSZ", 25), ("VTALRM", 26), ("PROF", 27), ("WINCH", 28), ("USR1", 10), ("USR2", 12), ("PWR", 30), ("POLL", 29),
];
fn signame(n: i64) -> Option<&'static str> { SIGNALS.iter().find(|s| s.1 as i64 == n).map(|s| s.0) }

/// The number that a signal's name gives (CRuby's signm2signo).  `negative`: `-TERM` is a process group's;
/// `exit`: EXIT is a name.
fn number(vm: &mut Vm, sig: Value, negative: bool, exit: bool, top: usize) -> Result<i32> {
    let class = |vm: &Vm| vm.class_name(vm.real_class(vm.class_of(sig))).to_string();
    let name = match sig.kind() {
        Kind::Symbol(s) => s.name().as_bytes().to_vec(),
        _ => match vm.string_bytes(sig) {
            Some(b) => b.to_vec(),
            None => {
                let bad = format!("bad signal type {}", class(vm));
                let s = if vm.lookup(vm.class_of(sig), intern("to_str")).is_some() { vm.send(sig, intern("to_str"), &[], top)? } else { Value::NIL };
                match vm.string_bytes(s) {
                    Some(b) => b.to_vec(),
                    None => return err(ClassId::ARGUMENT_ERROR, bad),
                }
            }
        },
    };
    if name.contains(&0) {
        return err(ClassId::ARGUMENT_ERROR, "signal name with null byte");
    }
    let name = String::from_utf8_lossy(&name).into_owned();
    let (group, rest) = name.strip_prefix('-').map_or((false, &name[..]), |r| (true, r));
    if group && !negative {
        return err(ClassId::ARGUMENT_ERROR, format!("negative signal name: {name}"));
    }
    let key = rest.strip_prefix("SIG").unwrap_or(rest);
    match SIGNALS.iter().find(|s| s.0 == key && (exit || s.1 != 0)) {
        Some(s) => Ok(if group { -s.1 } else { s.1 }),
        None => err(ClassId::ARGUMENT_ERROR, format!("unsupported signal 'SIG{key}'")),
    }
}

/// As rb_out_of_int.
fn too_big<T>(n: i64) -> Result<T> { err(ClassId::RANGE_ERROR, format!("integer {n} too {} to convert to 'int'", if n > 0 { "big" } else { "small" })) }

fn system_error<T>(vm: &mut Vm, what: Option<String>, errno: i32, top: usize) -> Result<T> {
    let class = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("SystemCallError")).copied().expect("SystemCallError");
    let what = what.map_or(Value::NIL, |w| vm.new_string(w.into_bytes()));
    let e = vm.send(class, intern("new"), &[what, Value::fixnum(errno as i64).expect("an errno")], top)?;
    Err(vm.error_from(e))
}

/// `trap(sig, command)`, `trap(sig) { }` (CRuby's sig_trap).
fn trap(vm: &mut Vm, a: Args) -> Result {
    if !(1..=2).contains(&a.argc) {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
    }
    let sig = vm.arg(&a, 0);
    let n = match sig.is_fixnum() {
        true if i32::try_from(sig.as_fixnum()).is_err() => return too_big(sig.as_fixnum()),
        true if !(0..interrupt::NSIG as i64).contains(&sig.as_fixnum()) => return err(ClassId::ARGUMENT_ERROR, format!("invalid signal number ({})", sig.as_fixnum() as i32)),
        true => sig.as_fixnum() as i32,
        false => number(vm, sig, false, true, a.top())?,
    };
    let name = format!("SIG{}", signame(n as i64).map_or(n.to_string(), |s| s.to_string()));
    // (ILL, BUS, FPE, SEGV, VTALRM)
    if [4, 7, 8, 11, 26].contains(&n) {
        return err(ClassId::ARGUMENT_ERROR, format!("can't trap reserved signal: {name}"));
    }
    let mut given = if a.argc == 1 {
        if a.blk == NO_BLOCK {
            return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
        }
        vm.block_to_proc(a.blk)
    } else {
        vm.arg(&a, 1)
    };
    let text = match given.kind() {
        Kind::Symbol(s) => Some(s.name().as_bytes().to_vec()),
        _ => vm.string_bytes(given).map(|b| b.to_vec()),
    };
    // (the entry in `$__trap`, what the system is to do)
    let (entry, to) = match text.as_deref() {
        _ if given == Value::NIL => (Some(Value::FALSE), Action::Ignore),
        // (0 in CRuby's table, as no handler)
        _ if given == Value::FALSE => (Some(Value::NIL), Action::Catch),
        Some(b"" | b"SIG_IGN" | b"IGNORE") => (Some(Value::TRUE), Action::Ignore),
        // (SIGPIPE, SIGSYS and SIGCHLD are caught by default, for nothing)
        Some(b"SIG_DFL" | b"DEFAULT") => (Some(Value::NIL), if CAUGHT.contains(&n) || [SIGPIPE, SIGSYS, SIGCHLD].contains(&n) { Action::Catch } else { Action::Default }),
        Some(b"SYSTEM_DEFAULT") => (Some(Value::NIL), Action::Default),
        _ => (None, Action::Catch),
    };
    let list = intern("$__trap");
    if vm.global(list) == Value::NIL {
        vm.push_root(given);
        let l = vm.new_array(vec![Value::NIL; interrupt::NSIG]);
        given = vm.pop_root();
        vm.set_global(list, l);
    }
    let was = vm.trap_entry(n as usize);
    let first = !std::mem::replace(&mut vm.trapped[n as usize], true);
    let was_os = match if n == 0 { Ok(Action::Other) } else { signal_os::set(n, to) } {
        // (what CRuby has for these from the start is no handler of its own, but for SIGCHLD)
        Ok(Action::Default) if first && [6, SIGSYS].contains(&n) => None,
        Ok(Action::Default) if first && n == SIGCHLD => Some("DEFAULT"),
        Ok(Action::Ignore | Action::Catch) if [SIGPIPE, SIGSYS].contains(&n) && was == Value::NIL => None,
        Ok(Action::Default) => Some("SYSTEM_DEFAULT"),
        Ok(Action::Ignore) => Some("IGNORE"),
        Ok(Action::Catch) => Some("DEFAULT"),
        Ok(Action::Other) => None,
        Err(e) => return system_error(vm, Some(name), e, a.top()),
    };
    // (read again: `block_to_proc` made it, or it is the argument; a Symbol's text is a new String)
    let entry = match entry {
        Some(v) => v,
        None => {
            vm.push_root(was);
            vm.push_root(given);
            let s = if matches!(given.kind(), Kind::Symbol(_)) { Some(vm.new_string(text.expect("a Symbol's"))) } else { None };
            let v = vm.pop_root();
            vm.pop_root();
            s.unwrap_or(v)
        }
    };
    let l = vm.global(list);
    let was = std::mem::replace(&mut vm.heap.array_mut(l).expect("an Array")[n as usize], entry);
    if was == Value::FALSE {
        return Ok(Value::NIL);
    }
    if was == Value::NIL || was == Value::TRUE {
        return Ok(was_os.map_or(Value::NIL, |s| vm.new_string(s.as_bytes().to_vec())));
    }
    Ok(was)
}

/// `Process.kill` (CRuby's rb_f_kill).  A signal to this process is dealt with before it returns.
fn kill(vm: &mut Vm, a: Args) -> Result {
    if a.argc < 2 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 2+)", a.argc));
    }
    let sig = vm.arg(&a, 0);
    let n = if sig.is_fixnum() {
        match i32::try_from(sig.as_fixnum()) {
            Ok(n) => n,
            Err(_) => return too_big(sig.as_fixnum()),
        }
    } else { number(vm, sig, true, false, a.top())? };
    let (group, n) = (n < 0, n.saturating_abs());
    for i in 1..a.argc {
        let pid = vm.arg(&a, i);
        if !pid.is_fixnum() {
            let class = vm.class_of(pid);
            let what = if pid == Value::NIL { "nil".to_string() } else { vm.class_name(vm.real_class(class)).to_string() };
            return if class == ClassId::INTEGER { err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'") } else { err(ClassId::TYPE_ERROR, format!("no implicit conversion of {what} into Integer")) };
        }
        let Ok(pid) = i32::try_from(pid.as_fixnum()) else { return too_big(pid.as_fixnum()) };
        let own = pid == std::process::id() as i32 && !group;
        // (CRuby counts it for itself, and nothing comes of it; SIGSYS it catches, for nothing)
        if own && (n as usize >= interrupt::NSIG || n == SIGSYS && !vm.trapped[n as usize]) {
            continue;
        }
        // What ends the process does so here, whatever has a handler for faults, and before the next op.
        let ends = own && [4, 5, 6, 7, 8, 11].contains(&n) && matches!(signal_os::now(n), Ok(Action::Default | Action::Other));
        if ends {
            signal_os::end_by(n);
        }
        if let Err(e) = signal_os::send(if group { -pid } else { pid }, n) {
            return system_error(vm, None, e, a.top());
        }
    }
    if interrupt::came() {
        vm.check_ints_blocking(a.top())?;
    }
    Ok(Value::fixnum(a.argc as i64 - 1).expect("a count"))
}

/// The natives of ext.rb's `trap`, `Process.kill` and `sleep`.
pub(crate) fn define(vm: &mut Vm) {
    // The methods that ext.rb has stubs of or names in `#: ` lines (for the table, lazydefs.rs): here, for their frames in
    // backtraces, and because the program may have methods of its own that Ruby code would call.
    vm.def_private(ClassId::KERNEL, "__define_signals", 0, |vm, _| {
        let of = |vm: &Vm, name: &str| {
            let c = const_class(vm, ClassId::OBJECT, name).expect("a module of ext.rb");
            (c, vm.classes[c.0 as usize].meta.expect("a module's singleton class"))
        };
        let (process, meta) = of(vm, "Process");
        vm.def(meta, "kill", -1, kill);
        vm.def_private(process, "kill", -1, kill);
        let (_, signal) = of(vm, "Signal");
        vm.def(signal, "trap", -1, trap);
        vm.def(signal, "signame", 1, |vm, a| {
            let n = crate::builtins::implicit(vm, &a, 0, "to_int", "Integer")?;
            if !n.is_fixnum() {
                return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
            }
            let n = n.as_fixnum();
            if i32::try_from(n).is_err() {
                return too_big(n);
            }
            Ok(signame(n).map_or(Value::NIL, |s| vm.new_string(s.as_bytes().to_vec())))
        });
        // SignalException#initialize's arguments (CRuby's esignal_init): [the number, the message].
        vm.def_private(ClassId::KERNEL, "__signal_exception", -1, |vm, a| {
            if a.argc == 0 {
                return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1)");
            }
            let x = vm.arg(&a, 0);
            let int = vm.class_of(x) == ClassId::INTEGER || vm.lookup(vm.class_of(x), intern("to_int")).is_some();
            if a.argc > 1 + int as usize {
                return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected {})", a.argc, if int { "1..2" } else { "1" }));
            }
            let (n, msg) = if int {
                let n = crate::builtins::implicit(vm, &a, 0, "to_int", "Integer")?;
                if !n.is_fixnum() {
                    return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
                }
                let n = n.as_fixnum();
                if i32::try_from(n).is_err() {
                    return too_big(n);
                }
                if !(0..=interrupt::NSIG as i64).contains(&n) {
                    return err(ClassId::ARGUMENT_ERROR, format!("invalid signal number ({n})"));
                }
                (n, if a.argc == 2 { vm.arg(&a, 1) } else { vm.new_string(format!("SIG{}", signame(n).map_or(n.to_string(), |s| s.to_string())).into_bytes()) })
            } else {
                let n = number(vm, x, false, false, a.top())? as i64;
                let x = vm.arg(&a, 0);
                let name = if let Kind::Symbol(s) = x.kind() { s.name().to_string() } else { vm.string_bytes(x).map_or_else(|| signame(n).expect("found by its name").to_string(), |b| String::from_utf8_lossy(b).into_owned()) };
                (n, vm.new_string(if name.starts_with("SIG") { name } else { format!("SIG{name}") }.into_bytes()))
            };
            Ok(vm.new_array(vec![Value::fixnum(n).expect("a small number"), msg]))
        });
        let (kernel, meta) = of(vm, "Kernel");
        vm.def(meta, "trap", -1, trap);
        vm.def_private(kernel, "trap", -1, trap);
        Ok(Value::NIL)
    });
    // __sleep(seconds or nil): what is slept, rounded.  Handlers run, and it sleeps on.
    vm.def_private(ClassId::KERNEL, "__sleep", 1, |vm, a| {
        let secs = if vm.arg(&a, 0) == Value::NIL { None } else { Some(vm.float_of(vm.arg(&a, 0)).unwrap_or(0.0)) };
        if let Some(secs) = secs && (secs.is_nan() || secs >= 9.2e18) {
            let shown = if secs.is_nan() { "NaN".to_string() } else if secs.is_infinite() { "Inf".to_string() } else { format!("{secs:.6}") };
            return err(ClassId::RANGE_ERROR, format!("{shown} out of Time range"));
        }
        let t = std::time::Instant::now();
        vm.thread_sleep(secs.map(|s| std::time::Duration::from_secs_f64(s.clamp(0.0, 1e9))), a.top())?;
        Ok(Value::fixnum(t.elapsed().as_secs_f64().round() as i64).unwrap())
    });
}

