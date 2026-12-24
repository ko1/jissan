//! The operating system's side of signals (docs/interrupts.md, docs/unsafe.md 5): the handler, its
//! registration, and what waits for a signal.

use crate::interrupt::Words;
use std::ffi::c_int;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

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
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

/// Waits for `time` (None: for ever), or until a signal is pending.
pub fn sleep(time: Option<std::time::Duration>) { wait(None, 1, time, false); }

/// Waits until `fd` can be read (or is at its end), or a signal is pending.  True: the first.
pub fn wait_readable(fd: std::os::fd::BorrowedFd) -> bool { wait(Some(fd), 1, None, false) }

/// `wait_readable` for `events` (POLLIN 1, POLLOUT 4) within `time`: true if `fd` is ready.  An IO's
/// builtins (rails1d) look at `interrupt::came()` when this says false.
pub fn wait_fd(fd: std::os::fd::BorrowedFd, events: i16, time: Option<std::time::Duration>) -> bool { wait(Some(fd), events, time, false) }

/// Is `fd` ready now?  (No wait: a signal is no matter.)
pub fn ready_now(fd: std::os::fd::BorrowedFd, events: i16) -> bool { wait(Some(fd), events, Some(std::time::Duration::ZERO), true) }

/// A signal that comes between the look and the wait ends the wait: it is blocked from before the
/// look, and let in by `ppoll`.
fn wait(fd: Option<std::os::fd::BorrowedFd>, events: i16, time: Option<std::time::Duration>, probe: bool) -> bool {
    use std::os::fd::AsRawFd;
    let mut p = PollFd { fd: fd.map_or(-1, |f| f.as_raw_fd()), events, revents: 0 };
    let ts = time.map(|t| TimeSpec { sec: t.as_secs() as i64, nsec: t.subsec_nanos() as i64 });
    let old = set_mask(&[!FAULTS; 16]);
    if probe || !crate::interrupt::came() {
        // S6: one descriptor (-1: ignored), a timeout and a set, of libc's layout.
        unsafe { ppoll(&mut p, 1, ts.as_ref().map_or(std::ptr::null(), |t| t), &old) };
    }
    set_mask(&old);
    p.revents != 0
}
