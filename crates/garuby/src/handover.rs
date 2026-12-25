//! How a tick of the timer gets from the timer's thread to the interpreter's (docs/threads.md 4 and 10).  One value says
//! where the interpreter's thread is; every move of it is one of the functions here, made in one `fetch_update`: a look and
//! a change that are apart have lost a tick (what the other thread does in between was not seen).  The test goes through
//! every order of the steps of both threads, the kernel and a signal.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU8, Ordering::SeqCst};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Place {
    /// The interpreter, a builtin: a signal of the timer does no harm.
    Ruby,
    /// So, and one is on its way.
    Sent,
    /// C code of an extension, whose system calls a signal would end (`nanosleep`, `poll`: never restarted).
    InC,
    /// So, and the time came: the tick is made when C returns.
    Late,
}
use Place::*;

/// The timer fired.  True: its thread sends the signal.
fn fired(p: Place) -> (Place, bool) {
    match p {
        Ruby => (Sent, true),
        InC => (Late, false),
        // (the one under way is seen after this)
        Sent | Late => (p, false),
    }
}

/// Into C.  None: not yet, a signal is on its way.
fn enter(p: Place) -> Option<Place> {
    match p {
        Ruby => Some(InC),
        Sent => None,
        InC | Late => Some(p),
    }
}

/// Out of C, or into Ruby that C calls.  True: a tick is to be made here.
fn leave(p: Place) -> (Place, bool) {
    match p {
        InC => (Ruby, false),
        Late => (Ruby, true),
        Ruby | Sent => (p, false),
    }
}

/// The signal has come, and its tick is made.  (One that somebody else sent changes nothing.)
fn arrived(p: Place) -> Place { if p == Sent { Ruby } else { p } }

pub struct Handover(AtomicU8);

impl Handover {
    pub const fn new() -> Self { Handover(AtomicU8::new(Ruby as u8)) }

    /// `f` of the value, in one step: what `f` gave with it.
    #[inline]
    fn step<T>(&self, f: impl Fn(Place) -> (Place, T)) -> T {
        let mut now = self.0.load(SeqCst);
        loop {
            let (to, r) = f(place(now));
            match self.0.compare_exchange_weak(now, to as u8, SeqCst, SeqCst) {
                Ok(_) => return r,
                Err(seen) => now = seen,
            }
        }
    }

    pub fn at(&self) -> Place { place(self.0.load(SeqCst)) }
    pub fn fired(&self) -> bool { self.step(fired) }
    /// False: again, when the signal has come.
    #[inline]
    pub fn enter(&self) -> bool { self.step(|p| enter(p).map_or((p, false), |to| (to, true))) }
    #[inline]
    pub fn leave(&self) -> bool { self.step(leave) }
    pub fn arrived(&self) { self.step(|p| (arrived(p), ())) }
}

#[inline]
fn place(n: u8) -> Place { [Ruby, Sent, InC, Late][n as usize & 3] }

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, VecDeque};

    // The steps of the VM are copied from `Vm::ints_at` (signals.rs), `Vm::thread_ints` and `Vm::thread_next` (thread.rs) and
    // `Vm::run_finalizers` (weak.rs), which name this test.

    /// What the interpreter's thread does next.  `bool`: in the handler of a signal (or a finalizer), which may never return.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Vm {
        Ruby(bool),
        C(bool),
        /// `leave` gave a tick that is not made yet.
        Left(bool),
        /// A check: `disarm` is done; the signals; the tick; the timer.
        Check(bool),
        Look(bool),
        Arm(bool),
        /// `thread_next`: `disarm` is done; the tick; the signals again.
        Next(bool),
        NextSignals(bool),
    }

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    enum Timer {
        Idle,
        /// It has the firing.
        Got,
        /// (`Break::TwoTries`: the first try failed)
        Second,
        Send,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    struct State {
        vm: Vm,
        place: Place,
        came: bool,
        tick: bool,
        /// A signal of the program's is counted.
        signal: bool,
        tick_at: bool,
        /// The kernel's: the timer is set; it fired for the timer's thread; the signal waits for the interpreter's.
        set: bool,
        due: bool,
        sent: bool,
        timer: Timer,
        /// The handler of the timer's signal has made the tick, and not yet moved `place`.
        ticked: bool,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Break {
        No,
        /// The timer's thread tries RUBY -> SENT, and then IN_C -> LATE (24f2591).
        TwoTries,
        /// The handler of a signal runs, and nobody has looked at the tick (66d3c48).
        HiddenTick,
        /// The tick is taken, `tick_at` stays (41b1309).
        TickAtStays,
        /// `thread_next` does not look at the signals after its `disarm`.
        NoSecondLook,
        /// `enter` does not wait for the signal that is on its way.
        NoWait,
    }

    /// Every state that one step of anybody leads to, with its name.
    fn steps(s: State, b: Break) -> Vec<(&'static str, State)> {
        let mut l = Vec::new();
        // The kernel, and somebody who sends the process a signal.
        if s.set {
            l.push(("the timer fires", State { set: false, due: true, ..s }));
        }
        // The timer's thread.
        match s.timer {
            Timer::Idle if s.due => l.push(("sigtimedwait", State { due: false, timer: Timer::Got, ..s })),
            Timer::Idle => {}
            Timer::Got if b == Break::TwoTries => l.push(if s.place == Ruby { ("RUBY -> SENT", State { place: Sent, timer: Timer::Send, ..s }) } else { ("not RUBY", State { timer: Timer::Second, ..s }) }),
            Timer::Second => l.push(("IN_C -> LATE?", State { place: if s.place == InC { Late } else { s.place }, timer: Timer::Idle, ..s })),
            Timer::Got => {
                let (place, send) = fired(s.place);
                l.push(("fired", State { place, timer: if send { Timer::Send } else { Timer::Idle }, ..s }));
            }
            Timer::Send => l.push(("tgkill", State { sent: true, timer: Timer::Idle, ..s })),
        }
        // The interpreter's thread, in the timer's handler: nothing else of it goes on.
        if s.ticked {
            l.push(("on_timer ends", State { ticked: false, place: arrived(s.place), ..s }));
            return l;
        }
        if s.sent {
            l.push(("on_timer", State { sent: false, ticked: true, tick: true, came: true, ..s }));
        }
        let held = matches!(s.vm, Vm::Ruby(true) | Vm::C(true) | Vm::Left(true) | Vm::Check(true) | Vm::Look(true) | Vm::Arm(true) | Vm::Next(true) | Vm::NextSignals(true));
        l.push(("a signal", State { signal: true, came: s.came || !held, ..s }));
        let taken = |s: State| State { tick: false, tick_at: s.tick_at && (!s.tick || b == Break::TickAtStays), ..s };
        // (others can run all the time: the timer is wanted)
        let armed = |s: State| if s.tick_at { s } else { State { tick_at: true, set: true, ..s } };
        match s.vm {
            Vm::Ruby(h) => {
                if s.came {
                    l.push(("disarm (a check)", State { came: false, vm: Vm::Check(h), ..s }));
                    l.push(("disarm (thread_next)", State { came: false, vm: Vm::Next(h), ..s }));
                }
                match enter(s.place) {
                    Some(place) => l.push(("enter_c", State { place, vm: Vm::C(h), ..s })),
                    None if b == Break::NoWait => l.push(("enter_c", State { place: InC, vm: Vm::C(h), ..s })),
                    None => {}
                }
                if h {
                    l.push(("the handler returns", State { came: s.came || s.signal, vm: Vm::Check(false), ..s }));
                }
            }
            Vm::C(h) => {
                let (place, tick) = leave(s.place);
                l.push(("leave_c", State { place, vm: if tick { Vm::Left(h) } else { Vm::Ruby(h) }, ..s }));
            }
            Vm::Left(h) => l.push(("tick", State { tick: true, came: true, vm: Vm::Ruby(h), ..s })),
            Vm::Check(false) if s.signal => {
                let came = s.came || s.tick && b != Break::HiddenTick;
                l.push(("show_tick, the handler", State { signal: false, came, vm: Vm::Ruby(true), ..s }));
            }
            Vm::Check(h) => l.push(("no signal", State { vm: Vm::Look(h), ..s })),
            Vm::Look(h) => {
                if s.tick {
                    l.push(("a switch is refused: again", State { tick: true, came: true, vm: Vm::Ruby(h), tick_at: false, ..s }));
                }
                l.push(("forget_tick", State { vm: Vm::Arm(h), ..taken(s) }));
            }
            Vm::Arm(h) => l.push(("thread_timer", State { vm: Vm::Ruby(h), ..armed(s) })),
            Vm::Next(h) => l.push(("forget_tick", State { vm: Vm::NextSignals(h), ..taken(s) })),
            Vm::NextSignals(h) => {
                let came = s.came || s.signal && !h && b != Break::NoSecondLook;
                l.push(("signals again, thread_timer", State { came, vm: Vm::Ruby(h), ..armed(s) }));
            }
        }
        l
    }

    /// What is wrong with `s`, if anything.
    fn wrong(s: &State) -> Option<&'static str> {
        if s.ticked && matches!(s.vm, Vm::C(_)) {
            return Some("a signal of the timer in C code");
        }
        // Nobody else has anything to do, and Ruby or C code may go on for ever as it is.
        let quiet = !s.set && !s.due && !s.sent && !s.ticked && s.timer == Timer::Idle;
        match s.vm {
            Vm::Ruby(_) | Vm::C(_) if quiet && s.tick_at && !s.came && s.place != Late => Some("a tick that nobody will see"),
            Vm::Ruby(false) if s.signal && !s.came => Some("a signal that nobody will see"),
            _ => None,
        }
    }

    /// Goes through all states: how many, or the shortest way to a wrong one.
    fn explore(b: Break) -> Result<usize, String> {
        let first = State { vm: Vm::Ruby(false), place: Ruby, came: false, tick: false, signal: false, tick_at: true, set: true, due: false, sent: false, timer: Timer::Idle, ticked: false };
        let mut from: HashMap<State, Option<(State, &str)>> = HashMap::from([(first, None)]);
        let mut next = VecDeque::from([first]);
        while let Some(s) = next.pop_front() {
            if let Some(what) = wrong(&s) {
                let (mut way, mut at) = (vec![], s);
                while let Some((p, step)) = from[&at] {
                    way.push(step);
                    at = p;
                }
                way.reverse();
                return Err(format!("{what}: {}\n{s:?}", way.join(", ")));
            }
            for (name, t) in steps(s, b) {
                from.entry(t).or_insert_with(|| {
                    next.push_back(t);
                    Some((s, name))
                });
            }
        }
        Ok(from.len())
    }

    #[test]
    fn every_order_shows_the_tick() {
        let n = explore(Break::No).unwrap_or_else(|e| panic!("{e}"));
        assert!(n > 250, "only {n} states");
        // (the test sees the errors there were)
        for (b, what) in [
            (Break::TwoTries, "a tick that nobody will see"),
            (Break::HiddenTick, "a tick that nobody will see"),
            (Break::TickAtStays, "a tick that nobody will see"),
            (Break::NoSecondLook, "a signal that nobody will see"),
            (Break::NoWait, "a signal of the timer in C code"),
        ] {
            let e = explore(b).expect_err(&format!("{b:?} is not found"));
            assert!(e.starts_with(what), "{b:?}: {e}");
            println!("{b:?}: {e}");
        }
        println!("{n} states");
    }

    #[test]
    fn the_steps_are_the_functions() {
        let h = Handover::new();
        assert!(h.enter() && !h.fired() && h.at() == Late && h.leave() && h.at() == Ruby);
        assert!(h.fired() && !h.enter() && !h.leave() && h.at() == Sent);
        h.arrived();
        assert!(h.at() == Ruby && h.enter() && !h.leave());
    }

    /// Both threads for real: each firing is seen once, as a signal or as a late tick.  (Counted after
    /// `arrived`: one that comes before it is a part of the tick that was just made.)
    #[test]
    fn two_threads() {
        use std::sync::atomic::{AtomicBool, AtomicU32};
        let (h, stop, seen, signals) = (Handover::new(), AtomicBool::new(false), AtomicU32::new(0), AtomicU32::new(0));
        let mut fires = 0;
        std::thread::scope(|sc| {
            sc.spawn(|| {
                while !stop.load(SeqCst) {
                    while !h.enter() {
                        if signals.swap(0, SeqCst) != 0 {
                            h.arrived();
                            seen.fetch_add(1, SeqCst);
                        }
                    }
                    if h.leave() {
                        seen.fetch_add(1, SeqCst);
                    }
                    if signals.swap(0, SeqCst) != 0 {
                        h.arrived();
                        seen.fetch_add(1, SeqCst);
                    }
                }
            });
            for _ in 0..20_000 {
                if h.fired() {
                    signals.store(1, SeqCst);
                }
                fires += 1;
                let t = std::time::Instant::now();
                while seen.load(SeqCst) != fires {
                    if t.elapsed().as_secs() > 60 {
                        stop.store(true, SeqCst);
                        panic!("firing {fires} was not seen: {:?}", h.at());
                    }
                    std::hint::spin_loop();
                }
            }
            stop.store(true, SeqCst);
        });
    }
}
