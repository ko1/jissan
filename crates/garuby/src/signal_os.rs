//! The operating system's side of signals (docs/interrupts.md, docs/unsafe.md 5): the handler, its
//! registration, and what waits for a signal.

use crate::interrupt::Words;
use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::Relaxed, Ordering::SeqCst};

#[repr(C)]
struct SigAction {
    handler: usize,
    mask: [u64; 16],
    flags: c_int,
    restorer: usize,
}
#[repr(C)]
struct TimeSpec {
    sec: i64,
    nsec: i64,
}

// S1: libc, through std's link to it.  (Linux's layouts and numbers, x86-64 and arm64.)
unsafe extern "C" {
    fn sigaction(signo: c_int, new: *const SigAction, old: *mut SigAction) -> c_int;
    fn pthread_sigmask(how: c_int, set: *const [u64; 16], old: *mut [u64; 16]) -> c_int;
    fn kill(pid: c_int, signo: c_int) -> c_int;
    fn timer_create(clock: c_int, event: *const SigEvent, timer: *mut usize) -> c_int;
    fn timer_settime(timer: usize, flags: c_int, new: *const [TimeSpec; 2], old: *mut [TimeSpec; 2]) -> c_int;
    fn gettid() -> c_int;
    fn tgkill(pid: c_int, tid: c_int, signo: c_int) -> c_int;
    fn sigtimedwait(set: *const [u64; 16], info: *mut u8, timeout: *const TimeSpec) -> c_int;
    fn ppoll(fds: *mut PollFd, n: u64, timeout: *const TimeSpec, mask: *const [u64; 16]) -> c_int;
}

const SA_ONSTACK: c_int = 0x0800_0000;
const SIG_DFL: usize = 0;
const SIG_IGN: usize = 1;
const SIG_SETMASK: c_int = 2;
/// A fault's signals: never blocked (ILL, TRAP, ABRT, BUS, FPE, SEGV).
const FAULTS: u64 = 1 << 3 | 1 << 4 | 1 << 5 | 1 << 6 | 1 << 7 | 1 << 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Default,
    Ignore,
    /// Counted for the VM.
    Catch,
    /// (as the old one) Someone else's.
    Other,
}

/// Words that the interpreter's loop reads and a signal changes.  Not atomics: LLVM (Rust 1.9x) does not
/// make an atomic load an operand of the `test` it is for, which is an instruction more for
/// each arithmetic op of the interpreter.
pub struct Shared<T, const N: usize>(std::cell::UnsafeCell<[T; N]>);

// S7: the one thread that runs the VM reads and writes them, and the signal handler on that same
// thread (the others have the signals blocked).
unsafe impl<T: Copy, const N: usize> Sync for Shared<T, N> {}

impl<T: Copy, const N: usize> Shared<T, N> {
    pub const fn new(v: [T; N]) -> Self { Shared(std::cell::UnsafeCell::new(v)) }

    #[inline(always)]
    pub fn get(&self, i: usize) -> T {
        assert!(i < N);
        // S8: in bounds; one aligned word, which the handler writes whole; volatile, so that each
        // look is one read.
        unsafe { (self.0.get() as *const T).add(i).read_volatile() }
    }

    #[inline(always)]
    pub fn set(&self, i: usize, v: T) {
        assert!(i < N);
        // S9: as S8.  No reference to the array exists.
        unsafe { (self.0.get() as *mut T).add(i).write_volatile(v) }
    }
}

static WORDS: AtomicPtr<Words> = AtomicPtr::new(std::ptr::null_mut());

/// The words that a signal arms, from now until `disconnect`.
pub fn connect(w: &Words) { WORDS.store(w as *const Words as *mut Words, Relaxed); }
pub fn disconnect() { WORDS.store(std::ptr::null_mut(), Relaxed); }

pub(crate) fn words() -> Option<&'static Words> {
    // S2: `connect`'s argument, a field of the `Vm`, which does not move or end before `disconnect`
    // (`Vm::run_main` does both).  All its fields are atomics.
    unsafe { WORDS.load(Relaxed).as_ref() }
}

/// The C handler.  It runs on the thread's alternate stack, so no matter which fiber's stack was
/// in use or how full it is; it stores into atomics and returns.
extern "C" fn on_signal(signo: c_int) { crate::interrupt::arrived(signo as usize); }

/// Sets what `signo` does; what it did.  Err: the system refused.
pub fn set(signo: i32, to: Action) -> Result<Action, i32> {
    let handler = match to {
        Action::Default | Action::Other => SIG_DFL,
        Action::Ignore => SIG_IGN,
        Action::Catch => on_signal as *const () as usize,
    };
    // (no SA_RESTART: a call that waits ends)
    let new = SigAction { handler, mask: [!0; 16], flags: SA_ONSTACK, restorer: 0 };
    let mut old = SigAction { handler: 0, mask: [0; 16], flags: 0, restorer: 0 };
    // S3: both point to structs of libc's layout; the handler is async-signal-safe (above).
    if unsafe { sigaction(signo, &new, &mut old) } != 0 {
        return Err(errno());
    }
    Ok(action(old.handler))
}

/// What `signo` does now.
pub fn now(signo: i32) -> Result<Action, i32> {
    let mut old = SigAction { handler: 0, mask: [0; 16], flags: 0, restorer: 0 };
    // S3: as in `set`; no new action.
    if unsafe { sigaction(signo, std::ptr::null(), &mut old) } != 0 { Err(errno()) } else { Ok(action(old.handler)) }
}

/// `f`, and what `signo` does and the signals that are blocked as they were (`Command::exec` that comes back changed them).
pub fn keeping<R>(signo: i32, f: impl FnOnce() -> R) -> R {
    let mut old = SigAction { handler: 0, mask: [0; 16], flags: 0, restorer: 0 };
    // S3: as in `now`, and what it gave put back.
    let known = unsafe { sigaction(signo, std::ptr::null(), &mut old) } == 0;
    let mask = set_mask(&[!FAULTS; 16]);
    set_mask(&mask);
    let r = f();
    set_mask(&mask);
    if known {
        unsafe { sigaction(signo, &old, std::ptr::null_mut()) };
    }
    r
}

fn action(handler: usize) -> Action {
    match handler {
        SIG_DFL => Action::Default,
        SIG_IGN => Action::Ignore,
        h if h == on_signal as *const () as usize => Action::Catch,
        _ => Action::Other,
    }
}

fn errno() -> i32 { std::io::Error::last_os_error().raw_os_error().unwrap_or(0) }

fn set_mask(new: &[u64; 16]) -> [u64; 16] {
    let mut old = [0; 16];
    // S4: two sets of libc's size.
    unsafe { pthread_sigmask(SIG_SETMASK, new, &mut old) };
    old
}

/// The thread takes no signals (`on`), or all.  A thread starts as the one that made it.
pub fn block(on: bool) { set_mask(&if on { [!FAULTS; 16] } else { [0; 16] }); }

/// `block`, the signals of faults too: for a thread that only waits.
pub fn block_all() { set_mask(&[!0; 16]); }

/// Err: errno.
pub fn send(pid: i32, signo: i32) -> Result<(), i32> {
    // S5: two integers.
    if unsafe { kill(pid, signo) } == 0 { Ok(()) } else { Err(errno()) }
}

/// Ends the process by the signal, as if it had never been caught.
pub fn end_by(signo: i32) {
    let _ = set(signo, Action::Default);
    let _ = send(std::process::id() as i32, signo);
    block(false);
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

pub const POLLIN: i16 = 1;
pub const POLLOUT: i16 = 4;

impl PollFd {
    pub fn new(fd: i32, events: i16) -> PollFd { PollFd { fd, events, revents: 0 } }
    pub fn fd(&self) -> i32 { self.fd }
    pub fn events(&self) -> i16 { self.events }
    pub fn revents(&self) -> i16 { self.revents }
    pub fn set_revents(&mut self, r: i16) { self.revents = r; }
}

/// Waits until one of `fds` is ready, for at most `time` (None: for ever), or until a signal is pending: how many are
/// ready.  `probe`: a signal does not matter.  The pump of the blop engine sleeps here (blop.rs).
///
/// A signal that comes between the look and the wait ends the wait: it is blocked from before the look, and let in by
/// `ppoll`.
pub fn poll(fds: &mut [PollFd], time: Option<std::time::Duration>, probe: bool) -> usize {
    // (a time of centuries: for ever)
    let ts = time.and_then(|t| Some(TimeSpec { sec: i64::try_from(t.as_secs()).ok()?, nsec: t.subsec_nanos() as i64 }));
    let call = |fds: &mut [PollFd], mask: *const [u64; 16]| {
        // S6: a slice of descriptors, a timeout and a set (or none), of libc's layout.
        unsafe { ppoll(fds.as_mut_ptr(), fds.len() as u64, ts.as_ref().map_or(std::ptr::null(), |t| t), mask) }
    };
    let n = if probe {
        call(fds, std::ptr::null())
    } else {
        let old = set_mask(&[!FAULTS; 16]);
        let n = if crate::interrupt::came() { -1 } else { call(fds, &old) };
        set_mask(&old);
        n
    };
    if n < 0 {
        fds.iter_mut().for_each(|f| f.revents = 0);
    }
    n.max(0) as usize
}

/// `struct sigevent`.
#[repr(C)]
struct SigEvent {
    value: usize,
    signo: c_int,
    notify: c_int,
    tid: c_int,
    rest: [c_int; 11],
}

/// The signal of the timer: CRuby keeps it for its own use too (`trap` refuses it).
const VTALRM: c_int = 26;
const SA_RESTART: c_int = 0x1000_0000;
const SIGEV_THREAD_ID: c_int = 4;
const MONOTONIC: c_int = 1;

/// What the interpreter's thread is in, for the timer's (`RUBY`, or one of the others).
static PLACE: AtomicU32 = AtomicU32::new(RUBY);
/// There is a timer.
static TIMED: AtomicBool = AtomicBool::new(false);
const RUBY: u32 = 0;
/// The signal is on its way to it.
const SENT: u32 = 1;
/// In C code of an extension, whose system calls a signal would end (`nanosleep`, `poll`: never restarted).
const IN_C: u32 = 2;
/// So, and the time came: the tick is made when C returns.
const LATE: u32 = 3;

extern "C" fn on_timer(_: c_int) {
    crate::interrupt::tick();
    PLACE.store(RUBY, SeqCst);
}

/// The interpreter's thread goes into C code of an extension.  No signal of the timer comes in it: one that was sent is waited for.
#[inline]
pub fn enter_c() {
    while TIMED.load(Relaxed) && PLACE.compare_exchange(RUBY, IN_C, SeqCst, SeqCst).is_err_and(|p| p == SENT) {
        std::thread::yield_now();
    }
}

/// It is back in Rust, or C called it.
#[inline]
pub fn leave_c() {
    if TIMED.load(Relaxed) && PLACE.swap(RUBY, SeqCst) == LATE {
        crate::interrupt::tick();
    }
}

/// The timer's thread: hands each firing on to the interpreter's thread `tid`, or leaves it for `leave_c`.
fn pass_on(tid: c_int) -> ! {
    let set: [u64; 16] = std::array::from_fn(|i| if i == 0 { 1 << (VTALRM - 1) } else { 0 });
    let every = TimeSpec { sec: 0, nsec: crate::watch::EVERY.as_nanos() as i64 };
    let limit = if crate::watch::on() { &raw const every } else { std::ptr::null() };
    let mut watch = crate::watch::Watch::default();
    loop {
        // S13: a set, and a time or none.
        let fired = unsafe { sigtimedwait(&set, std::ptr::null_mut(), limit) } == VTALRM;
        if !fired && !(crate::watch::on() && watch.observe(tid, PLACE.load(SeqCst) == RUBY)) {
            continue;
        }
        if PLACE.compare_exchange(RUBY, SENT, SeqCst, SeqCst).is_ok() {
            // S14: three integers.
            unsafe { tgkill(std::process::id() as c_int, tid, VTALRM) };
        } else {
            let _ = PLACE.compare_exchange(IN_C, LATE, SeqCst, SeqCst);
        }
    }
}

/// The timer of the Threads (docs/threads.md 4).
pub struct Timer(usize);

impl Timer {
    /// One that calls `interrupt::tick` on the thread that makes it, but not in C code (`enter_c`): its signal goes to a
    /// thread of its own, which sends it on.  Other system calls go on after it (`SA_RESTART`).  A child process gets
    /// neither the timer nor the handler.
    pub fn new() -> Option<Timer> {
        let new = SigAction { handler: on_timer as *const () as usize, mask: [!0; 16], flags: SA_ONSTACK | SA_RESTART, restorer: 0 };
        // S3: as in `set`; the handler is async-signal-safe.
        if unsafe { sigaction(VTALRM, &new, std::ptr::null_mut()) } != 0 {
            return None;
        }
        // S10: no argument.
        let me = unsafe { gettid() };
        let (send, get) = std::sync::mpsc::channel();
        let old = set_mask(&[!0; 16]);
        let made = std::thread::Builder::new().name("timer".into()).stack_size(1 << 16).spawn(move || {
            // S10: as above.
            let _ = send.send(unsafe { gettid() });
            pass_on(me)
        });
        set_mask(&old);
        made.ok()?;
        let tid = get.recv().ok()?;
        TIMED.store(true, Relaxed);
        let event = SigEvent { value: 0, signo: VTALRM, notify: SIGEV_THREAD_ID, tid, rest: [0; 11] };
        let mut id = 0;
        // S11: structs of libc's layout; the id is written when it is 0.
        if unsafe { timer_create(MONOTONIC, &event, &mut id) } != 0 { None } else { Some(Timer(id)) }
    }

    /// Once, after `time` (zero: never).
    pub fn set(&self, time: std::time::Duration) {
        let new = [TimeSpec { sec: 0, nsec: 0 }, TimeSpec { sec: time.as_secs() as i64, nsec: time.subsec_nanos() as i64 }];
        // S12: a timer that `new` made and nothing deletes.
        unsafe { timer_settime(self.0, 0, &new, std::ptr::null_mut()) };
    }
}

/// What ends the system call of a worker (blop.rs): the last real-time signal.  (Not the timer's: that one restarts calls.)
pub const KICK: c_int = 64;

extern "C" fn on_kick(_: c_int) {}

/// How many workers there are, and what `KICK` did before the first (the program may `trap(64)`).
static KICKED: std::sync::Mutex<(usize, usize)> = std::sync::Mutex::new((0, SIG_DFL));

/// `KICK` does nothing but that, until `free_kick`.
pub fn catch_kick() {
    let mut k = KICKED.lock().expect("nothing panics with it");
    k.0 += 1;
    if k.0 > 1 {
        return;
    }
    let mut old = SigAction { handler: 0, mask: [0; 16], flags: 0, restorer: 0 };
    let new = SigAction { handler: on_kick as *const () as usize, mask: [!0; 16], flags: SA_ONSTACK, restorer: 0 };
    // S3: as in `set`; the handler does nothing.
    unsafe { sigaction(KICK, &new, &mut old) };
    k.1 = old.handler;
}

/// The other end of `catch_kick`.
pub fn free_kick() {
    let mut k = KICKED.lock().expect("nothing panics with it");
    k.0 -= 1;
    if k.0 == 0 {
        let old = SigAction { handler: k.1, mask: [!0; 16], flags: SA_ONSTACK, restorer: 0 };
        // S3: what was there before.
        unsafe { sigaction(KICK, &old, std::ptr::null_mut()) };
    }
}

/// `f` with the signals blocked: a thread that it makes starts so.
pub fn without_signals<R>(f: impl FnOnce() -> R) -> R {
    let old = set_mask(&[!0; 16]);
    let r = f();
    set_mask(&old);
    r
}

/// This thread takes `KICK` and nothing else.
pub fn allow_kick() {
    let mut m = [!0; 16];
    m[0] = !(1 << (KICK - 1));
    set_mask(&m);
}
