//! The watchdog of the scheduler of the Threads (docs/threads.md 10): `GARUBY_THREAD_WATCH=1`, and always in a checking
//! build.  A mark that is set and never looked at leaves no check behind that could notice: so the thread of the timer
//! looks from outside.  It reads nothing of the `Vm`, only the words here, and asks the interpreter's thread, by the
//! timer's signal, to show everything and stop.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How often it looks.
pub const EVERY: Duration = Duration::from_millis(50);
/// So long may the interpreter's thread run (its own CPU time: the machine may be busy) without a look at the marks.
const LIMIT: Duration = Duration::from_millis(300);

/// How the process ends then.
pub const STATUS: i32 = 99;

static ON: AtomicBool = AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();
/// Threads that could run and do not.
static RUNNABLE: AtomicUsize = AtomicUsize::new(0);
/// When the timer fires, in ms since `START` (0: it is not set).
static TICK_AT: AtomicU64 = AtomicU64::new(0);
/// Goes up with every look at the marks, switch and setting of the timer.
static TURNS: AtomicU64 = AtomicU64::new(0);
static ASKED: AtomicBool = AtomicBool::new(false);

pub fn start() {
    if cfg!(feature = "gc_check") || std::env::var_os("GARUBY_THREAD_WATCH").is_some_and(|v| !v.is_empty()) {
        START.get_or_init(Instant::now);
        ON.store(true, Relaxed);
    }
}

#[inline]
pub fn on() -> bool { ON.load(Relaxed) }

/// What the scheduler has now.
pub fn saw(runnable: usize, tick_at: Option<Instant>) {
    let ms = |t: Instant| START.get().map_or(0, |s| t.saturating_duration_since(*s).as_millis() as u64 + 1);
    RUNNABLE.store(runnable, Relaxed);
    TICK_AT.store(tick_at.map_or(0, ms), Relaxed);
    TURNS.fetch_add(1, Relaxed);
}

/// The interpreter's thread is to show its state and stop.
pub fn asked() -> bool { ASKED.load(Relaxed) }

/// What the timer's thread saw first of a state that does not change.
#[derive(Default)]
pub struct Watch {
    since: Option<(u64, Duration)>,
}

impl Watch {
    /// One look, with `at_work`: nothing is on its way to the interpreter's thread `tid` (it may be in C code: a tick that
    /// came in there is marked, and one that is late without that mark is lost).  True: it
    /// is to be asked (its next check, which the signal makes come).
    pub fn observe(&mut self, tid: i32, at_work: bool) -> bool {
        let (runnable, tick_at, turns) = (RUNNABLE.load(Relaxed), TICK_AT.load(Relaxed), TURNS.load(Relaxed));
        let now = START.get().map_or(0, |s| s.elapsed().as_millis() as u64);
        let late = if tick_at == 0 { runnable > 0 } else { tick_at < now };
        // (the marks are up: it looks when the builtin that runs returns)
        if !at_work || !late || crate::interrupt::shown() {
            self.since = None;
            return false;
        }
        let cpu = cpu_time(tid);
        match self.since {
            Some((t, from)) if t == turns => {
                if cpu.saturating_sub(from) < LIMIT {
                    return false;
                }
                if asked() {
                    eprintln!("garuby: watch: no check came after the question either");
                    std::process::exit(STATUS);
                }
                eprintln!("garuby: watch: nobody looks at the marks: {runnable} Threads can run, the timer {}", if tick_at == 0 { "is not set".into() } else { format!("fired {} ms ago", now - tick_at) });
                ASKED.store(true, Relaxed);
                self.since = None;
                true
            }
            _ => {
                self.since = Some((turns, cpu));
                false
            }
        }
    }
}

/// The CPU time that the thread has used.
fn cpu_time(tid: i32) -> Duration {
    let s = std::fs::read_to_string(format!("/proc/self/task/{tid}/schedstat")).unwrap_or_default();
    Duration::from_nanos(s.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0))
}
