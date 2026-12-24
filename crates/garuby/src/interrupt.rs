//! Interrupts (docs/interrupts.md): what a signal changes so that the VM's own tests fail, and
//! what the VM reads of it.  Nothing here waits or locks: the signal handler (signal_os.rs) calls
//! `arrived` between any two instructions of the interpreter's thread, the only thread that
//! takes signals.  So `Relaxed` is enough, with compiler fences for the order.
//!
//! One set for the process: it has one `Vm`.

use crate::signal_os::Shared;
use crate::vm::{NBOPS, SMALL_FRAME};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed, Ordering::SeqCst, compiler_fence};

pub const NSIG: usize = 65;

/// Something came: `Vm::check_ints` has work (`CAME`), or is asked at every check (`STRESS`).
static PENDING: Shared<u32, 1> = Shared::new([0]);
const CAME: u32 = 1;
const STRESS: u32 = 2;
/// `PENDING` without a signal: 0, or `STRESS`.
static QUIET: AtomicU32 = AtomicU32::new(0);
/// How often each signal came and was not dealt with yet.
static COUNT: [AtomicU32; NSIG] = [const { AtomicU32::new(0) }; NSIG];
/// Signals wait (`hold`): a handler of the program runs (as in CRuby), nothing is armed.
static HELD: AtomicBool = AtomicBool::new(false);

/// `Vm::send_op` makes the frame itself of a method whose frame has at most this many registers:
/// `SMALL_FRAME`, or 0 (armed; no frame is so small).
pub static SMALL: Shared<u16, 1> = Shared::new([SMALL_FRAME as u16]);
/// What the interpreter's loop reads of `Vm::redefined` (`vm::ops_word`), all ones when armed.  It is
/// a copy: nobody learns from it what is redefined, and nothing is written back from it.
pub static OPS: Shared<u8, NBOPS> = Shared::new([0; NBOPS]);

/// What machine code reads, in the `Vm`.
#[repr(C)]
#[derive(Default)]
pub struct Words {
    /// How deep machine code calls natively (docs/jit.md 5.6, "Depth and room"), or 0 (armed; `limit` has it).
    pub jit_limit: AtomicUsize,
    limit: AtomicUsize,
    /// Not 0: armed.
    pub flag: AtomicU64,
}

#[inline(always)]
pub fn pending() -> bool { PENDING.get(0) != 0 }
#[inline(always)]
pub fn came() -> bool { PENDING.get(0) & CAME != 0 }

// (each is one store: a signal between a read and a write would be lost)
fn set_came(on: bool) { PENDING.set(0, QUIET.load(Relaxed) | on as u32 * CAME); }

/// A signal: called by the C handler, or by who stands for it.
pub fn arrived(signo: usize) {
    if let Some(c) = COUNT.get(signo) {
        c.fetch_add(1, Relaxed);
    }
    compiler_fence(SeqCst);
    if !HELD.load(Relaxed) {
        set_came(true);
        compiler_fence(SeqCst);
        arm();
    }
}

/// Makes the tests fail.
fn arm() {
    SMALL.set(0, 0);
    (0..NBOPS).for_each(|i| OPS.set(i, !0));
    if let Some(w) = crate::signal_os::words() {
        // (0: it is armed already)
        match w.jit_limit.load(Relaxed) {
            0 => {}
            l => w.limit.store(l, Relaxed),
        }
        w.jit_limit.store(0, Relaxed);
        w.flag.store(1, Relaxed);
    }
}

/// Makes the tests what they were.  A signal that comes meanwhile sets `PENDING` again (it is
/// cleared first) and is seen at the end: none is lost, whatever of its arming is undone here.
pub fn disarm(words: &Words, redefined: &[u16; NBOPS]) {
    set_came(false);
    compiler_fence(SeqCst);
    SMALL.set(0, SMALL_FRAME as u16);
    redefined.iter().enumerate().for_each(|(i, r)| OPS.set(i, crate::vm::ops_word(*r)));
    words.jit_limit.store(words.limit.load(Relaxed), Relaxed);
    words.flag.store(0, Relaxed);
    again();
}

/// After a store to one of the armed words: armed again if a signal came before it.
#[inline(always)]
fn again() {
    compiler_fence(SeqCst);
    if came() {
        arm();
    }
}

/// `Words::jit_limit` gets `to`; what it was.  (If that was 0, the limit of no machine code, a signal just
/// now makes it `to`: nothing calls natively until it is set again.)
#[inline(always)]
pub fn set_jit_limit(words: &Words, to: usize) -> usize {
    let was = words.jit_limit.load(Relaxed);
    words.jit_limit.store(to, Relaxed);
    compiler_fence(SeqCst);
    if came() { set_jit_limit_armed(words, was, to) } else { was }
}

/// `set_jit_limit` by who looks at `pending` next, and calls that if there is something.
#[inline(always)]
pub fn put_jit_limit(words: &Words, to: usize) { words.jit_limit.store(to, Relaxed); }

/// A signal came before `to` was stored, or after.
#[cold]
#[inline(never)]
fn set_jit_limit_armed(words: &Words, was: usize, to: usize) -> usize {
    let was = if was == 0 { words.limit.load(Relaxed) } else { was };
    words.limit.store(to, Relaxed);
    words.jit_limit.store(0, Relaxed);
    was
}

/// The limit, armed or not.
pub fn jit_limit(words: &Words) -> usize {
    match words.jit_limit.load(Relaxed) {
        0 => words.limit.load(Relaxed),
        l => l,
    }
}

pub fn set_ops(redefined: &[u16; NBOPS]) {
    redefined.iter().enumerate().for_each(|(i, r)| OPS.set(i, crate::vm::ops_word(*r)));
    again();
}

/// The next signal to deal with, the lowest number first (as CRuby); it is counted off.
pub fn take() -> Option<usize> {
    let n = COUNT.iter().position(|c| c.load(Relaxed) > 0)?;
    COUNT[n].fetch_sub(1, Relaxed);
    Some(n)
}

/// While a handler runs, or a part of the core library is loaded.  At its end: the signals that
/// waited are pending.
pub fn hold(on: bool) {
    HELD.store(on, Relaxed);
    compiler_fence(SeqCst);
    if !on && COUNT.iter().any(|c| c.load(Relaxed) > 0) {
        set_came(true);
        compiler_fence(SeqCst);
        arm();
    }
}
pub fn held() -> bool { HELD.load(Relaxed) }

/// `GARUBY_INT_STRESS`: every check asks.
/// Before anything is compiled: the code keeps every `check_ints` then.
pub fn stress_from_env() -> Result<(), String> {
    match std::env::var("GARUBY_INT_STRESS") {
        Ok(v) if !v.is_empty() => STRESS_EVERY.store(v.parse().map_err(|_| format!("GARUBY_INT_STRESS={v}: not a number"))?, Relaxed),
        _ => {}
    }
    if stress_every() != 0 {
        QUIET.store(STRESS, Relaxed);
        set_came(came());
    }
    Ok(())
}
static STRESS_EVERY: AtomicU32 = AtomicU32::new(0);
pub fn stress_every() -> u32 { STRESS_EVERY.load(Relaxed) }
