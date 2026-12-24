//! Signals in the VM (docs/interrupts.md): what is done at a check, `trap`, `Process.kill`.
//!
//! A submodule of `vm`.  The handlers are in the Array `$__trap`, by the signal's number: nil
//! (the default), true (ignored), false (none, as `trap(sig, nil)`), "EXIT", or what `call`s.

use super::*;
use crate::builtins::{const_class, str_at};
use crate::interrupt;
use crate::signal_os::{self, Action};

/// What CRuby catches from the start: the default of each is an exception.
const CAUGHT: [i32; 7] = [1, 2, 3, 14, 15, 10, 12];
const INT: usize = 2;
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
    pub(crate) fn check_ints_at(&mut self, top: usize) -> Result<()> {
        if self.int_stress != 0 {
            self.int_stress_tick();
        }
        if !interrupt::came() {
            return Ok(());
        }
        interrupt::disarm(&self.ints, &self.redefined);
        if interrupt::held() {
            return Ok(());
        }
        let top = top.max(self.ec.sp);
        self.int_served += 1;
        while let Some(n) = interrupt::take() {
            interrupt::hold(true);
            let r = self.signal_exec(n, top);
            interrupt::hold(false);
            r?;
        }
        // (`hold(false)` armed for those that the loop took since)
        Ok(())
    }

    /// `run`'s check: before the frame on top, just pushed, starts.  It is as at its start for the
    /// collector, and gone if a handler raises.  A frame that goes on (`jit_leave`) comes to its own checks.
    fn check_ints_entered(&mut self) -> Result<()> {
        let (f, n) = (*self.cur(), self.ec.frames.len());
        if f.pc != 0 {
            return Ok(());
        }
        let outer = std::mem::replace(&mut self.ec.sp, f.base as usize + self.codes[f.func.0 as usize].frame as usize);
        let r = self.check_ints();
        self.ec.sp = outer;
        if r.is_err() {
            self.ec.frames.truncate(n - 1);
            if f.flags & PUSHED != 0 {
                self.ec.blocks.truncate(f.blk as usize);
            }
        }
        r
    }

    /// (`run` stays as short as it was: this is all of its other way.)
    #[cold]
    #[inline(never)]
    pub(super) fn run_checked(&mut self) -> Result {
        self.check_ints_entered()?;
        self.run_now()
    }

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
                if self.int_events % 2 == 0 {
                    self.collect(ClassId::OBJECT, &mut ());
                }
                return Ok(());
            }
            if !CAUGHT.contains(&(n as i32)) {
                return Ok(());
            }
            let e = if n == INT { self.ext_exception("Interrupt", b"", top)? } else { self.signal_exception(n, top)? };
            return Err(self.raised(e));
        }
        if cmd == Value::TRUE || cmd == Value::FALSE {
            return Ok(());
        }
        if self.string_bytes(cmd).is_some_and(|b| b == b"EXIT") {
            let e = self.ext_exception("SystemExit", b"exit", top)?;
            return Err(self.raised(e));
        }
        self.trap_call(cmd, n, top)
    }

    pub(crate) fn int_counts(&self) -> (u64, u64) { (self.int_served, self.int_exits) }

    /// The error of a new exception object, raised here.
    fn raised(&mut self, v: Value) -> Box<RubyError> {
        let _ = crate::builtins::set_cause(self, v, None);
        self.error_from(v)
    }

    fn ext_exception(&mut self, class: &str, msg: &[u8], top: usize) -> Result {
        if !self.ext_loaded {
            self.load_ext(top)?;
        }
        let class = const_class(self, ClassId::OBJECT, class).expect("ext.rb");
        let msg = self.new_string(msg.to_vec());
        self.send(Value::class(class), intern("new"), &[msg], top)
    }

    fn signal_exception(&mut self, n: usize, top: usize) -> Result {
        if !self.ext_loaded {
            self.load_ext(top)?;
        }
        let class = const_class(self, ClassId::OBJECT, "SignalException").expect("ext.rb");
        self.send(Value::class(class), intern("new"), &[Value::fixnum(n as i64).expect("a small number")], top)
    }

    /// `trap("EXIT")`'s handler, once, before the `at_exit` blocks (CRuby's rb_vm_trap_exit).
    pub(super) fn run_trap_exit(&mut self) -> Result<()> {
        let cmd = self.trap_entry(0);
        if cmd == Value::NIL || cmd == Value::TRUE || cmd == Value::FALSE {
            return Ok(());
        }
        let list = self.global(intern("$__trap"));
        self.heap.array_mut(list).expect("an Array")[0] = Value::NIL;
        self.trap_call(cmd, 0, 0)
    }

    /// `cmd.call(n)`; of a Proc without a frame of `call`'s, as in CRuby's backtraces.
    fn trap_call(&mut self, cmd: Value, n: usize, top: usize) -> Result<()> {
        let n = [Value::fixnum(n as i64).expect("a small number")];
        if self.proc_data(cmd).is_some() { self.call_proc(cmd, &n, top) } else { self.send(cmd, intern("call"), &n, top) }.map(|_| ())
    }

    /// The signal that an uncaught exception ends the process with.
    pub(super) fn exit_signal(&self, r: &std::result::Result<Value, Box<RubyError>>) -> Option<i32> {
        let Err(e) = r else { return None };
        let class = const_class(self, ClassId::OBJECT, "SignalException").filter(|_| self.ext_loaded)?;
        if e.jump.is_some() || !self.subclass_of(e.class, class) {
            return None;
        }
        Some(self.get_ivar(e.obj?, intern("@signo"))).filter(|v| v.is_fixnum()).map(|v| v.as_fixnum() as i32)
    }

    /// `GARUBY_INT_STRESS`: an event; at every N-th a signal comes, as one would.
    pub(crate) fn int_stress_tick(&mut self) {
        self.int_events = self.int_events.wrapping_add(1);
        if self.int_events.is_multiple_of(self.int_stress) && !interrupt::held() {
            interrupt::arrived(STRESS_SIGNAL);
        }
    }
}

/// The natives of ext.rb's `trap`, `Process.kill` and `sleep`.
pub(crate) fn define(vm: &mut Vm) {
    // __sigaction(number, "DEFAULT" | "SYSTEM_DEFAULT" | "IGNORE" | "CATCH"): what it was.
    vm.def_private(ClassId::KERNEL, "__sigaction", 2, |vm, a| {
        let n = vm.arg(&a, 0).as_fixnum() as i32;
        let to = match str_at(vm, &a, 1)? {
            s if s == "IGNORE" => Action::Ignore,
            s if s == "SYSTEM_DEFAULT" => Action::Default,
            // (SIGPIPE is caught by default, for nothing: a write fails instead)
            s if s == "DEFAULT" && !CAUGHT.contains(&n) && n != 13 => Action::Default,
            _ => Action::Catch,
        };
        match signal_os::set(n, to) {
            // (CRuby catches SIGCHLD too, and does nothing)
            Ok(Action::Default) if n == 17 => Ok(vm.new_string(b"DEFAULT".to_vec())),
            Ok(Action::Default) => Ok(vm.new_string(b"SYSTEM_DEFAULT".to_vec())),
            Ok(Action::Ignore) => Ok(vm.new_string(b"IGNORE".to_vec())),
            Ok(Action::Catch) => Ok(vm.new_string(b"DEFAULT".to_vec())),
            Ok(Action::Other) => Ok(Value::NIL),
            Err(e) => Ok(Value::fixnum(e as i64).expect("an errno")),
        }
    });
    vm.def_private(ClassId::KERNEL, "__define_kill", 0, |vm, _| {
        let process = const_class(vm, ClassId::OBJECT, "Process").expect("Process");
        let meta = vm.classes[process.0 as usize].meta.expect("Process's singleton class");
        vm.def(meta, "kill", -1, kill);
        vm.def_private(process, "kill", -1, kill);
        Ok(Value::NIL)
    });
    // __sleep(seconds or nil): what is slept, rounded.  Handlers run, and it sleeps on.
    vm.def_private(ClassId::KERNEL, "__sleep", 1, |vm, a| {
        let secs = if vm.arg(&a, 0) == Value::NIL { None } else { Some(vm.float_of(vm.arg(&a, 0)).unwrap_or(0.0)) };
        if let Some(secs) = secs && (secs.is_nan() || secs >= 9.2e18) {
            let shown = if secs.is_nan() { "NaN".to_string() } else if secs.is_infinite() { "Inf".to_string() } else { format!("{secs:.6}") };
            return err(ClassId::RANGE_ERROR, format!("{shown} out of Time range"));
        }
        vm.flush_out();
        let t = std::time::Instant::now();
        let all = secs.map(|s| std::time::Duration::from_secs_f64(s.clamp(0.0, 1e9)));
        loop {
            let left = all.map(|d| d.saturating_sub(t.elapsed()));
            if interrupt::came() {
                vm.check_ints_at(a.top())?;
            } else if left.is_some_and(|d| d.is_zero()) {
                break;
            } else {
                signal_os::sleep(left);
            }
        }
        Ok(Value::fixnum(t.elapsed().as_secs_f64().round() as i64).unwrap())
    });
}

/// `Process.kill` (CRuby's rb_f_kill).  A signal to this process is dealt with before it returns.
fn kill(vm: &mut Vm, a: Args) -> Result {
    if a.argc < 2 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 2+)", a.argc));
    }
    let sig = vm.arg(&a, 0);
    let name = match sig.kind() {
        Kind::Symbol(s) => Some(s.name().to_string()),
        _ => vm.string_bytes(sig).map(|b| String::from_utf8_lossy(b).into_owned()),
    };
    let mut n = match name {
        Some(s) => {
            let (group, s) = s.strip_prefix('-').map_or((false, &s[..]), |t| (true, t));
            let key = s.strip_prefix("SIG").unwrap_or(s);
            let Some(n) = number(vm, key).filter(|n| *n != 0) else { return err(ClassId::ARGUMENT_ERROR, format!("unsupported signal '{}SIG{key}'", if group { "-" } else { "" })) };
            if group { -n } else { n }
        }
        None if sig.is_fixnum() => i32::try_from(sig.as_fixnum()).unwrap_or(i32::MAX),
        None => return err(ClassId::ARGUMENT_ERROR, format!("bad signal type {}", vm.class_name(vm.real_class(vm.class_of(sig))))),
    };
    let group = n < 0;
    n = n.abs();
    vm.flush_out();
    for i in 1..a.argc {
        let pid = vm.arg(&a, i);
        if !pid.is_fixnum() {
            return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", vm.class_name(vm.real_class(vm.class_of(pid)))));
        }
        let pid = i32::try_from(pid.as_fixnum()).unwrap_or(i32::MAX);
        // (CRuby counts it for itself, and nothing comes of it)
        if n as usize >= interrupt::NSIG && pid == std::process::id() as i32 {
            continue;
        }
        if let Err(e) = signal_os::send(if group { -pid } else { pid }, n) {
            let class = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("SystemCallError")).copied().expect("SystemCallError");
            let e = vm.send(class, intern("new"), &[Value::NIL, Value::fixnum(e as i64).expect("an errno")], a.top())?;
            return Err(vm.error_from(e));
        }
    }
    if interrupt::came() {
        vm.check_ints_at(a.top())?;
    }
    Ok(Value::fixnum(a.argc as i64 - 1).expect("a count"))
}

/// The number of the signal `key` (`Signal::LIST`).
fn number(vm: &Vm, key: &str) -> Option<i32> {
    let list = const_class(vm, ClassId::OBJECT, "Signal").and_then(|c| vm.classes[c.0 as usize].constants.get(&intern("LIST")).copied())?;
    let h = vm.hash(list)?;
    h.pairs().find(|(k, _)| vm.string_bytes(*k).is_some_and(|b| b == key.as_bytes())).map(|(_, v)| v.as_fixnum() as i32)
}
