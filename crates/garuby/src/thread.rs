//! Threads (docs/threads.md): each on a fiber of its own (fiber.rs), one at a time on the interpreter's native thread.
//!
//! A Thread is switched away from where it waits (`thread_block`, under `Vm::blop_wait`) and where interrupts are
//! looked at (`thread_ints`, under `Vm::check_ints_at`), nowhere else.  What another Thread ends a wait by is an entry
//! of `Threads::waiters`: Mutex, ConditionVariable, Queue, `join` and `sleep` are all built on `wait_on`.
//!
//! Only Threads that live are in the table; one that ended has its value in hidden instance variables of its object.
//! The constants and the methods are made at the first reference to one of `NAMES`.
#![forbid(unsafe_code)]

use super::*;
use crate::blop::{Id, Op as Wait};
use crate::interrupt;
use crate::signal_os::Timer;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub(crate) const NAMES: [&str; 9] = ["Thread", "ThreadGroup", "ThreadError", "ClosedQueueError", "Mutex", "ConditionVariable", "Queue", "SizedQueue", "Monitor"];

/// How long a Thread runs while others could (CRuby's).
const QUANTUM: Duration = Duration::from_millis(100);
/// How often a Thread that computes looks at the descriptors that others wait for.
const LOOK: Duration = Duration::from_millis(10);
/// Where a switch was not possible, so many checks after it try again (the method ends soon), and then those this much later.
const TRIES: u32 = 100;
const AGAIN: Duration = Duration::from_millis(1);
/// So often in a row (twice the time slice): it is switched all the same, a method that `holds` or not.
const HELD: u32 = 200;
/// The watchdog: far more ticks than come in the longest time slice, `TRIES` and `HELD` included.
const UNSWITCHED: u32 = 60_000;

/// Does the method `name` of `<internal:file>` change its receiver, an argument or a table in more than one step?  Another
/// Thread sees none of them half done, as in CRuby, where these are C (the table: docs/threads.md 3).
fn holds(file: &str, name: &str) -> bool {
    match file {
        "thread" | "monitor" | "ractor" | "objspace" | "stringio" | "strscan" | "env" | "encoding" | "process" | "argf" => true,
        "set" => matches!(name, "initialize" | "initialize_copy" | "add?" | "delete?" | "replace" | "merge" | "subtract" | "hash" | "reset" | "__flatten_from" | "compare_by_identity") || name.ends_with('!'),
        "dirext" => matches!(name, "chdir" | "each" | "children" | "read" | "pos=" | "seek" | "rewind" | "close" | "__entries" | "__on"),
        "enumx" => matches!(name, "feed" | "rewind" | "initialize_copy"),
        "timeext" => matches!(name, "utc" | "localtime" | "__civil"),
        // Array, Hash and String
        _ => name.ends_with('!') || matches!(name, "[]=" | "insert" | "replace" | "update" | "delete_if" | "keep_if"),
    }
}
/// The bits of an owner (`Vm::me`) that are the index of its Thread.
const INDEX_BITS: u32 = 16;

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// It runs, or is in the run queue.
    Run,
    Wait,
    /// The entry has no Thread.
    Free,
}

struct Thread {
    obj: Value,
    state: State,
    /// Where it goes on (while it does not run), and its first one.
    fiber: usize,
    root: usize,
    /// The number of its first fiber: an owner with a smaller one was another Thread with this index.
    born: i64,
    /// What its block gets.
    args: Vec<Value>,
    kw: bool,
    /// What other Threads sent it: an exception, or true for a kill.
    ints: VecDeque<Value>,
    /// `handle_interrupt`: Hashes, the innermost last.
    masks: Vec<Value>,
    killed: bool,
    /// It takes a Mutex back whatever comes: interrupts wait.
    hard: bool,
    /// It runs a finalizer, which drops what is raised in it: what was sent comes after it.
    finalizes: bool,
    /// `$?` while it does not run.
    status: Value,
    /// The operation it waits for (the innermost: a handler may wait in a wait).
    parked: Option<Id>,
}

impl Thread {
    fn new(obj: Value, state: State) -> Self {
        Thread { obj, state, fiber: 0, root: 0, born: 0, args: Vec::new(), kw: false, ints: VecDeque::new(), masks: Vec::new(), killed: false, hard: false, finalizes: false, status: Value::NIL, parked: None }
    }
}

/// What a Thread waits for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum On {
    /// A Mutex or a Monitor.
    Lock,
    /// A ConditionVariable (with a `Sleep` in it: the Mutex's).
    Cond,
    /// Something in a Queue; room in one.
    Pop,
    Push,
    /// The end of a Thread (nil: of all but the main one).
    Join,
    /// The end of a `require` or an `autoload` by another Thread.
    Load,
    /// Another Thread to end its read or write of the same IO.
    Io,
    /// `Mutex#sleep`, `Thread.stop`: counts for a deadlock.
    Stop,
    /// `Kernel#sleep`: does not.
    Sleep,
}

struct Waiter {
    id: u64,
    thread: usize,
    what: On,
    on: Value,
    woken: bool,
    op: Option<Id>,
    /// In the handler of a signal, which may have interrupted another wait of the Thread.
    held: bool,
}

/// The names of the hidden instance variables.
struct Names {
    index: Sym,
    value: Sym,
    error: Sym,
    locals: Sym,
    owner: Sym,
    count: Sym,
    items: Sym,
    closed: Sym,
    max: Sym,
    status: Sym,
    priority: Sym,
}

pub(crate) struct Threads {
    /// 0 is the main one.
    list: Vec<Thread>,
    cur: usize,
    /// How many live.
    live: usize,
    /// Those that could run, but the one that does.
    queue: VecDeque<usize>,
    waiters: Vec<Waiter>,
    /// By `On`: how many of them are not woken.
    waiting: [usize; On::Sleep as usize + 1],
    next_waiter: u64,
    /// When the one running was switched to.
    since: Option<Instant>,
    /// The checks in a row at which it could not be switched, and how often there were `TRIES` of them.
    tries: u32,
    held: u32,
    /// The tick that is due was made for such a try.
    again: bool,
    /// When a tick last looked at the descriptors, and the ticks since then (for the watchdog).
    looked: Option<Instant>,
    unlooked: u32,
    /// The ticks since the last switch while others could run (counted for the watchdog).
    unswitched: u32,
    timer: Option<Timer>,
    /// When it fires.
    tick_at: Option<Instant>,
    /// `GARUBY_THREAD_STRESS`: the state of its random numbers (0: off).
    stress: u64,
    /// The defaults of new Threads, and what `Thread.ignore_deadlock` is.
    report: bool,
    abort: bool,
    ignore_deadlock: bool,
    /// Classes: Thread and Location from the start, the others once `make` ran.
    pub(crate) class: ClassId,
    pub(crate) location: ClassId,
    mutex: ClassId,
    monitor: ClassId,
    error: ClassId,
    closed_error: ClassId,
    fatal: ClassId,
    names: Option<Names>,
}

impl Threads {
    pub(crate) fn new() -> Self {
        let c = ClassId::OBJECT;
        let e = ClassId::STANDARD_ERROR;
        Threads { list: vec![Thread::new(Value::NIL, State::Run)], cur: 0, live: 1, queue: VecDeque::new(), waiters: Vec::new(), waiting: Default::default(), next_waiter: 0, since: None, tries: 0, held: 0, again: false, looked: None, unlooked: 0, unswitched: 0, timer: None, tick_at: None, stress: 0, report: true, abort: false, ignore_deadlock: false, class: c, location: c, mutex: c, monitor: c, error: e, closed_error: e, fatal: ClassId::EXCEPTION, names: None }
    }

    pub(crate) fn current(&self) -> usize { self.cur }
    /// The timer fired (one set before the others ended, too): it is not set any more.
    pub(crate) fn forget_tick(&mut self) -> bool {
        let fired = interrupt::take_tick();
        if fired {
            self.tick_at = None;
        }
        self.show();
        fired
    }
    pub(crate) fn made(&self) -> bool { self.names.is_some() }
    pub(crate) fn stressed(&self) -> bool { self.stress != 0 && self.live > 1 }
    /// One Thread, and nothing was sent to it.
    pub(crate) fn quiet(&self) -> bool { self.live == 1 && self.list[0].ints.is_empty() }

    pub(crate) fn trace(&mut self, c: &mut crate::heap::Collector) {
        for t in self.list.iter_mut().filter(|t| t.state != State::Free) {
            c.forward(&mut t.obj);
            c.forward(&mut t.status);
            t.args.iter_mut().chain(t.ints.iter_mut()).chain(t.masks.iter_mut()).for_each(|v| c.forward(v));
        }
        self.waiters.iter_mut().for_each(|w| c.forward(&mut w.on));
    }

    fn random(&mut self, below: usize) -> usize {
        // (xorshift)
        self.stress ^= self.stress << 13;
        self.stress ^= self.stress >> 7;
        self.stress ^= self.stress << 17;
        (self.stress >> 16) as usize % below
    }

    /// For the watchdog.
    fn show(&self) {
        if crate::watch::on() {
            crate::watch::saw(self.queue.len(), self.tick_at);
        }
    }

    /// The Thread running waits for `id`; what it waited for.
    pub(crate) fn park(&mut self, id: Option<Id>) -> Option<Id> { std::mem::replace(&mut self.list[self.cur].parked, id) }

    /// Takes the next one to run out of the queue.
    fn pick(&mut self) -> Option<usize> {
        if self.queue.is_empty() {
            return None;
        }
        let i = if self.stress != 0 { self.random(self.queue.len()) } else { 0 };
        self.queue.remove(i)
    }

    fn names(&self) -> &Names { self.names.as_ref().expect("made with the classes") }
}

impl Vm<'_> {
    /// The program starts: `GARUBY_THREAD_STRESS=<seed>`.
    pub(super) fn threads_start(&mut self) {
        if let Some(seed) = std::env::var("GARUBY_THREAD_STRESS").ok().and_then(|v| v.parse::<u64>().ok()) {
            self.threads.stress = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            interrupt::ask_always();
            interrupt::set_ops(&self.redefined);
        }
    }

    /// The watchdog: what the scheduler can see itself, after `drain_woken`.
    fn watch_look(&mut self) {
        let done = |id| self.blop.as_ref().is_some_and(|b| b.finished(id));
        if let Some(i) = self.threads.list.iter().position(|t| t.state == State::Wait && t.parked.is_some_and(done)) {
            self.watch_stop(&format!("Thread {i} sleeps, and what it waits for is done"));
        }
        if self.threads.unlooked > 2 * TRIES && self.threads.looked.or(self.threads.since).is_none_or(|t| t.elapsed() > 100 * LOOK) {
            self.watch_stop("tick after tick, and nobody looks at the descriptors");
        }
        if self.threads.unswitched > UNSWITCHED {
            self.watch_stop("the time is over again and again, and no other Thread runs");
        }
    }

    /// Shows everything and stops the process.
    #[cold]
    pub(super) fn watch_stop(&mut self, why: &str) -> ! {
        let t = &self.threads;
        let ago = |at: Option<Instant>| at.map(|a| (Instant::now().saturating_duration_since(a), a.saturating_duration_since(Instant::now())));
        eprintln!("garuby: watch: {why}\n  marks: {}", interrupt::marks());
        eprintln!("  running {} since {:?}, queue {:?}, timer (ago, to come) {:?}, tries {}, held {}, again {}, unswitched {}, core loads {}, may switch {}",
            t.cur, ago(t.since).map(|x| x.0), t.queue, ago(t.tick_at), t.tries, t.held, t.again, t.unswitched, self.internal_load, self.may_switch());
        for (i, x) in t.list.iter().enumerate().filter(|(_, x)| x.state != State::Free) {
            let done = x.parked.map(|id| self.blop.as_ref().is_some_and(|b| b.finished(id)));
            eprintln!("  Thread {i}: fiber {}, sent {}, masks {}, killed {}, hard {}, finalizes {}, waits for a done operation: {done:?}", x.fiber, x.ints.len(), x.masks.len(), x.killed, x.hard, x.finalizes);
        }
        let text = self.threads_text();
        eprintln!("{text}");
        std::process::exit(crate::watch::STATUS)
    }

    pub(crate) fn thread_err<T>(&self, msg: impl Into<String>) -> Result<T> { err(self.threads.error, msg) }

    /// The first fiber of the Thread running.
    pub(crate) fn thread_root(&self) -> usize { self.threads.list[self.threads.cur].root }

    // --- the scheduler

    /// `t` may run (if it waits).
    fn thread_wake(&mut self, t: usize) {
        if self.threads.list[t].state == State::Wait {
            self.threads.list[t].state = State::Run;
            self.threads.queue.push_back(t);
            // (the first in the queue: the time of the one running counts from now on)
            if self.threads.queue.len() == 1 {
                self.thread_timer();
            }
            self.threads.show();
        }
    }

    /// The main Thread runs next: a signal is for it.
    fn thread_wake_main(&mut self) {
        self.thread_wake(0);
        if let Some(i) = self.threads.queue.iter().position(|&t| t == 0) {
            self.threads.queue.remove(i);
            self.threads.queue.push_front(0);
        }
    }

    fn drain_woken(&mut self) {
        if let Some(b) = &mut self.blop
            && !b.woken().is_empty()
        {
            for t in std::mem::take(b.woken()) {
                self.thread_wake(t as usize);
            }
        }
    }

    /// The main Thread does not take signals now: a handler runs in it, or it takes a Mutex back.
    fn main_holds(&mut self) -> bool {
        let held = if self.threads.cur == 0 { interrupt::held() } else { self.fibers.context(self.threads.list[0].fiber).held };
        held || self.threads.list[0].hard
    }

    /// The Thread running waits until something wakes it: others run meanwhile, and when none can, the engine pumps.
    pub(crate) fn thread_block(&mut self) {
        let me = self.threads.cur;
        self.threads.list[me].state = State::Wait;
        let to = self.thread_next();
        if to != me {
            self.thread_switch(to);
        } else {
            self.int_resumed();
        }
    }

    /// The next Thread to run (it may be the one that asks).
    fn thread_next(&mut self) -> usize {
        loop {
            self.drain_woken();
            let came = interrupt::came();
            if came && interrupt::signals() && !self.main_holds() {
                self.thread_wake_main();
            }
            if let Some(t) = self.threads.pick() {
                // (it may be the one that asks: no switch then, which would tell the watchdog)
                self.threads.show();
                return t;
            }
            if came {
                // (a tick, or a signal that is to wait: the pump would not sleep)
                // (the order is copied in handover.rs `every_order_shows_the_tick`: change both)
                interrupt::disarm(&self.ints, &self.redefined);
                self.threads.forget_tick();
                // (a signal may have come since it was looked for)
                if interrupt::signals() && !self.main_holds() {
                    interrupt::poke();
                }
                continue;
            }
            if !self.threads_have_hope() && self.threads_deadlock() {
                continue;
            }
            if crate::watch::on() {
                self.threads.show();
                self.watch_look();
            }
            self.blop.get_or_insert_default().pump();
        }
    }

    /// Somebody waits for what comes from outside.
    fn threads_have_hope(&self) -> bool { self.threads.ignore_deadlock || self.blop.as_ref().is_some_and(|b| b.has_hope()) || self.threads.waiting[On::Sleep as usize] != 0 }

    /// CRuby's rb_check_deadlock: a `fatal` for the main Thread.  False: it has one already.
    fn threads_deadlock(&mut self) -> bool {
        let fatal = self.threads.fatal;
        if self.threads.list[0].ints.iter().any(|&v| v.is_object() && self.heap.class(v) == fatal) {
            return false;
        }
        let msg = format!("No live threads left. Deadlock?\n{}", self.threads_text());
        let data = ExceptionData { msg, enc: Enc::UTF8, raw: None, backtrace: Vec::new(), jump: None };
        let e = self.new_exception(fatal, data, &[]);
        self.thread_send(0, e);
        true
    }

    /// Each Thread and what it waits for, as CRuby's debug_deadlock_check.
    fn threads_text(&mut self) -> String {
        let live = self.threads.live;
        let mut s = format!("{live} threads, {live} sleeps current:{:x} main thread:0\n", self.threads.cur);
        for t in 0..self.threads.list.len() {
            if self.threads.list[t].state == State::Free {
                continue;
            }
            let waits: Vec<String> = self.threads.waiters.iter().filter(|w| w.thread == t).map(|w| self.wait_text(w)).collect();
            let obj = self.threads.list[t].obj;
            let at = self.get_ivar(obj, intern("@__at"));
            let at = self.array(at).filter(|x| x.len() == 2).map_or(String::new(), |x| format!(" {}:{}", String::from_utf8_lossy(self.string_bytes(x[0]).unwrap_or_default()), x[1].as_fixnum()));
            s += &format!("* #<{}:0x{:016x}{at} sleep_forever>\n   thread {t} waits in: {}\n    ", self.class_name(self.real_class(self.class_of(obj))), self.heap.identity(obj), if waits.is_empty() { "nothing".to_string() } else { waits.join(", ") });
            s += &self.thread_places(t).iter().map(|p| self.place_string(p)).collect::<Vec<_>>().join("\n    ");
            s.push('\n');
        }
        s
    }

    fn wait_text(&self, w: &Waiter) -> String {
        let what = match w.what {
            On::Lock => "lock",
            On::Cond => "wait of a condition variable",
            On::Pop => "pop",
            On::Push => "push",
            On::Join => "join",
            On::Load => "require",
            On::Io => "an IO that another uses",
            On::Stop | On::Sleep => "sleep",
        };
        match (w.what, self.owner_index(w.on)) {
            (On::Lock, Some(t)) => format!("{what} (owned by thread {t})"),
            _ => what.to_string(),
        }
    }

    /// `to` goes on.  It returns when the Thread running is switched back to.
    fn thread_switch(&mut self, to: usize) {
        let from = self.threads.cur;
        let status = self.threads.names().status;
        self.threads.list[from].status = self.global(status);
        self.set_global(status, self.threads.list[to].status);
        self.threads.list[from].fiber = self.fibers.current();
        self.threads.cur = to;
        self.threads.since = Some(Instant::now());
        self.threads.unswitched = 0;
        self.threads.show();
        self.thread_timer();
        self.fiber_switch_thread(self.threads.list[to].fiber);
        self.int_resumed();
    }

    /// This Thread goes on: what was sent to it, and finalizers (their mark went down in `thread_next`, where none can run).
    fn int_resumed(&self) {
        if self.int_waits() || self.weak.as_ref().is_some_and(|w| w.is_due()) {
            interrupt::poke();
        }
    }

    /// Lets another run, if one can (`Thread.pass`, the end of a time slice).
    fn thread_yield(&mut self) {
        self.drain_woken();
        if let Some(to) = self.threads.pick() {
            self.threads.queue.push_back(self.threads.cur);
            self.thread_switch(to);
        }
    }

    /// Sets the timer if the Thread running has to be stopped for others: when its time is over, when a wait of another
    /// ends, and now and then to look at the descriptors that others wait for.
    fn thread_timer(&mut self) {
        if self.threads.live == 1 {
            return;
        }
        let now = Instant::now();
        let slice = (!self.threads.queue.is_empty()).then(|| self.threads.since.unwrap_or(now) + self.quantum());
        let (fds, deadline) = self.blop.as_mut().map_or((None, None), |b| (b.has_fds().then(|| now + LOOK), b.next_deadline()));
        if let Some(at) = [slice, fds, deadline].into_iter().flatten().min() {
            self.thread_tick_at(at, now);
        }
    }

    /// The time slice of the Thread running: twice as long for each step of its priority, as CRuby's.
    fn quantum(&self) -> Duration {
        let p = self.get_ivar(self.threads.list[self.threads.cur].obj, self.threads.names().priority);
        match if p.is_fixnum() { p.as_fixnum() } else { 0 } {
            p @ 0.. => QUANTUM * (1 << p.min(3)),
            p => QUANTUM / (1 << p.unsigned_abs().min(3)),
        }
    }

    fn thread_tick_at(&mut self, at: Instant, now: Instant) {
        // (one whose time has come is on its way: set again and again it would never fire)
        if self.threads.tick_at.is_some_and(|t| t <= at || t <= now) {
            return;
        }
        if self.threads.timer.is_none() {
            self.threads.timer = Timer::new();
        }
        if let Some(t) = &self.threads.timer {
            t.set(at.saturating_duration_since(now).max(Duration::from_micros(50)));
            self.threads.tick_at = Some(at);
            self.threads.show();
        }
    }

    /// Not while a file of the core is loaded, nor in a method of the core that `holds` (from the top to the program's
    /// first frame), if it got no block (docs/threads.md 3).
    pub(super) fn may_switch(&self) -> bool {
        self.internal_load == 0
            && self.ec.frames.iter().rev().filter(|f| f.flags & BUILTIN == 0).map_while(|f| {
                let code = &self.codes[f.func.0 as usize];
                let file = &*self.files[code.file as usize];
                let own = match file.strip_prefix("<internal:") {
                    Some(n) => Some(n.trim_end_matches('>')),
                    // (`…/stringio.rb`)
                    None if self.embedded.contains(&code.file) => file.rsplit('/').next().and_then(|n| n.strip_suffix(".rb")),
                    None => None,
                };
                own.map(|n| f.blk == NO_BLOCK && holds(n, &code.name))
            }).all(|held| !held)
    }

    // --- interrupts

    /// What a check does for the Threads, after the handlers of signals: a switch, and what was sent to this one.
    #[cold]
    #[inline(never)]
    pub(super) fn thread_ints(&mut self, blocking: bool) -> Result<()> {
        // (the order is copied in handover.rs `every_order_shows_the_tick`: change both)
        let tick = self.threads.forget_tick();
        // (a tick that only tries again: the descriptors were looked at just now, or a real one came with it)
        let again = std::mem::take(&mut self.threads.again);
        self.threads.unlooked += tick as u32;
        if tick && (!again || self.threads.looked.is_none_or(|t| t.elapsed() >= LOOK)) {
            (self.threads.unlooked, self.threads.looked) = (0, Some(Instant::now()));
            if let Some(b) = &mut self.blop {
                b.look();
            }
        }
        self.drain_woken();
        if tick && crate::watch::on() {
            self.threads.unswitched += (!self.threads.queue.is_empty() && self.internal_load == 0) as u32;
            self.watch_look();
        }
        let me = self.threads.cur;
        let signal = me != 0 && interrupt::signals() && !self.main_holds();
        let over = tick && self.threads.since.is_none_or(|s| s.elapsed() >= self.quantum());
        let switch = signal || !self.threads.queue.is_empty() && (over || self.threads.stress != 0 && self.threads.random(3) == 0);
        let wanted = switch || self.int_index(blocking).is_some();
        if wanted && !blocking && !self.may_switch() && (self.internal_load != 0 || self.threads.held < HELD) {
            if self.threads.tries < TRIES {
                self.threads.tries += 1;
                self.threads.again = true;
                interrupt::tick();
            } else {
                (self.threads.tries, self.threads.held) = (0, self.threads.held + 1);
                let now = Instant::now();
                self.thread_tick_at(now + AGAIN, now);
            }
            return Ok(());
        }
        if wanted {
            (self.threads.tries, self.threads.held) = (0, 0);
        }
        if signal {
            self.thread_wake_main();
            self.threads.queue.pop_front();
            self.threads.queue.push_back(me);
            self.thread_switch(0);
        } else if switch {
            self.thread_yield();
        }
        self.thread_timer();
        self.thread_deliver(blocking)
    }

    /// The first interrupt sent to the Thread running that its masks let through.
    fn int_index(&self, blocking: bool) -> Option<usize> {
        let t = &self.threads.list[self.threads.cur];
        if t.finalizes {
            return None;
        }
        t.ints.iter().position(|&v| match self.int_timing(t, v) {
            Some(n) if n == "never" => false,
            Some(n) if n == "on_blocking" => blocking,
            _ => true,
        })
    }

    /// CRuby's rb_threadptr_pending_interrupt_check_mask.  (A kill is an Integer there.)
    fn int_timing(&self, t: &Thread, v: Value) -> Option<String> {
        if t.masks.is_empty() {
            return None;
        }
        let of = self.ancestors(if v == Value::TRUE { ClassId::INTEGER } else { self.class_of(v) });
        t.masks.iter().rev().find_map(|&m| {
            let h = self.hash(m)?;
            of.iter().find_map(|&c| h.pairs().find(|p| p.0 == Value::class(c))).map(|p| match p.1.kind() {
                Kind::Symbol(s) => s.name().to_string(),
                _ => String::new(),
            })
        })
    }

    /// Something that a wait lets through was sent to the Thread running.
    #[inline]
    pub(crate) fn int_waits(&self) -> bool { !self.threads.list[self.threads.cur].ints.is_empty() && self.int_index(true).is_some() }

    /// The next check looks again, if there is something to see.
    pub(super) fn int_again(&self) {
        if interrupt::ticked() || !self.threads.list[self.threads.cur].ints.is_empty() || self.weak.as_ref().is_some_and(|w| w.is_due()) {
            interrupt::poke();
        }
    }

    /// Raises what was sent.
    fn thread_deliver(&mut self, blocking: bool) -> Result<()> {
        let Some(i) = self.int_index(blocking) else { return Ok(()) };
        let t = &mut self.threads.list[self.threads.cur];
        let v = t.ints.remove(i).expect("its index");
        if v == Value::TRUE {
            return self.thread_die();
        }
        self.int_again();
        Err(self.error_from(v))
    }

    /// An exception of a signal: raised, or as one that another Thread sent if `handle_interrupt` may hold it back.
    pub(super) fn thread_masked(&mut self, e: Box<RubyError>) -> Result<()> {
        if self.threads.list[0].masks.is_empty() {
            return Err(e);
        }
        let v = self.exception_value(*e);
        self.thread_send(0, v);
        Ok(())
    }

    /// The Thread running is killed: its `ensure`s run.
    fn thread_die<T>(&mut self) -> Result<T> {
        let t = &mut self.threads.list[self.threads.cur];
        t.ints.clear();
        t.killed = true;
        jump(JumpKind::Kill, 0, Value::NIL)
    }

    /// Rust code drops the error in `r`: if it is a kill, that comes again at the next check.
    pub(crate) fn keep_kill(&mut self, r: &Option<Result>) {
        if let Some(Err(e)) = r
            && e.jump.is_some_and(|j| j.kind == JumpKind::Kill && j.tag == 0)
        {
            self.threads.list[self.threads.cur].killed = false;
            self.thread_send(self.threads.cur, Value::TRUE);
        }
    }

    /// An interrupt for `t` (an exception, or true: a kill), which looks at it as soon as it runs.
    fn thread_send(&mut self, t: usize, v: Value) {
        self.threads.list[t].ints.push_back(v);
        if t == self.threads.cur {
            interrupt::poke();
        }
        self.thread_wake(t);
    }

    // --- waiting for another Thread

    /// Until another Thread wakes it (true) or `deadline`; Err: an interrupt.  Who waits looks again at what it waits for.
    pub(crate) fn wait_on(&mut self, what: On, on: Value, deadline: Option<Instant>, top: usize) -> Result<bool> {
        let id = self.waiter(what, on);
        let r = self.blop_wait_or(Wait::Timer, deadline, false, Some(id), top);
        let w = self.end_waiter(id);
        match r {
            Ok(_) => Ok(w.woken),
            Err(e) => {
                // It was woken for something and does not take it: the next one gets it.
                if w.woken && !matches!(what, On::Sleep | On::Stop | On::Join | On::Load | On::Io) {
                    self.wake_first(what, w.on);
                }
                Err(e)
            }
        }
    }

    fn waiter(&mut self, what: On, on: Value) -> u64 {
        self.threads.next_waiter += 1;
        let id = self.threads.next_waiter;
        self.threads.waiting[what as usize] += 1;
        self.threads.waiters.push(Waiter { id, thread: self.threads.cur, what, on, woken: false, op: None, held: interrupt::held() });
        id
    }

    fn end_waiter(&mut self, id: u64) -> Waiter {
        let i = self.threads.waiters.iter().rposition(|w| w.id == id).expect("a waiter ends once");
        let w = self.threads.waiters.remove(i);
        self.threads.waiting[w.what as usize] -= !w.woken as usize;
        w
    }

    /// `w` is woken (`Waiter::woken`).
    fn mark_woken(&mut self, i: usize) {
        let w = &mut self.threads.waiters[i];
        self.threads.waiting[w.what as usize] -= !std::mem::replace(&mut w.woken, true) as usize;
    }

    /// (`blop_wait_or`) Its operation is `op`.  It may have been woken already: a check comes before the operation, and
    /// another Thread ran there.
    pub(crate) fn wait_by(&mut self, id: u64, op: Id) {
        let w = self.threads.waiters.iter_mut().rev().find(|w| w.id == id).expect("it waits");
        w.op = Some(op);
        if w.woken
            && let Some(b) = &mut self.blop
        {
            b.complete(op, Ok(1));
        }
    }
    pub(crate) fn wait_is_hard(&self) -> bool { self.threads.list[self.threads.cur].hard }

    fn wake_at(&mut self, i: usize) {
        self.mark_woken(i);
        let w = &self.threads.waiters[i];
        let (t, op) = (w.thread, w.op);
        if let (Some(op), Some(b)) = (op, &mut self.blop) {
            b.complete(op, Ok(1));
        }
        self.thread_wake(t);
    }

    /// Wakes the first that waits for `what` of `on`.
    fn wake_first(&mut self, what: On, on: Value) -> bool {
        if self.threads.waiting[what as usize] == 0 {
            return false;
        }
        match self.threads.waiters.iter().position(|w| w.what == what && w.on == on && !w.woken) {
            Some(i) => {
                self.wake_at(i);
                true
            }
            None => false,
        }
    }

    fn wake_all(&mut self, what: On, on: Value) { while self.wake_first(what, on) {} }

    /// Ends the `sleep` that `t` is in.
    fn wake_sleeper(&mut self, t: usize) {
        if let Some(i) = self.threads.waiters.iter().rposition(|w| w.thread == t && matches!(w.what, On::Sleep | On::Stop) && !w.woken) {
            self.wake_at(i);
        }
    }

    /// A `require` or an `autoload` of another Thread ends.
    pub(crate) fn wait_for_load(&mut self, top: usize) -> Result<()> { self.wait_on(On::Load, Value::NIL, None, top).map(|_| ()) }
    pub(crate) fn load_ended(&mut self) { self.wake_all(On::Load, Value::NIL) }

    pub(crate) fn wake_io(&mut self, io: Value) { self.wake_all(On::Io, io) }

    /// `f`, a finalizer: what other Threads send comes after it.
    pub(super) fn finalizing<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let me = self.threads.cur;
        self.threads.list[me].finalizes = true;
        let r = f(self);
        self.threads.list[me].finalizes = false;
        r
    }

    /// `f`, and nothing interrupts it where it waits (CRuby's rb_uninterruptible).
    pub(crate) fn uninterrupted<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let me = self.threads.cur;
        let was = std::mem::replace(&mut self.threads.list[me].hard, true);
        let r = f(self);
        self.threads.list[me].hard = was;
        if me == 0 && interrupt::signals() {
            interrupt::poke();
        }
        self.int_again();
        r
    }

    /// `Kernel#sleep`.
    pub(super) fn thread_sleep(&mut self, time: Option<Duration>, top: usize) -> Result<()> {
        self.wait_on(On::Sleep, Value::NIL, time.map(|t| Instant::now() + t), top)?;
        if self.int_waits() { self.check_ints_blocking(top) } else { Ok(()) }
    }

    // --- Mutex and Monitor

    /// The fiber running, as an owner: its number and the index of its Thread.
    fn me(&self) -> Value { Value::fixnum(self.fibers.serial() << INDEX_BITS | self.threads.cur as i64).expect("a number of a fiber") }

    /// The Thread that owns `m` (None: nobody, or one that ended).
    fn owner_index(&self, m: Value) -> Option<usize> {
        let o = self.get_ivar(m, self.threads.names().owner);
        if !o.is_fixnum() {
            return None;
        }
        let (n, t) = (o.as_fixnum() >> INDEX_BITS, (o.as_fixnum() & ((1 << INDEX_BITS) - 1)) as usize);
        self.threads.list.get(t).filter(|x| x.state != State::Free && x.born <= n).map(|_| t)
    }

    /// `dup` and `clone` made `copy`: a Mutex or a Monitor that nobody holds.
    pub(crate) fn lock_copied(&mut self, copy: Value) {
        if self.threads.made() && [self.threads.mutex, self.threads.monitor].iter().any(|&k| self.subclass_of(self.heap.class(copy), k)) {
            self.set_owner(copy, Value::NIL);
        }
    }

    fn owns(&self, m: Value) -> bool { self.get_ivar(m, self.threads.names().owner) == self.me() }

    fn set_owner(&mut self, m: Value, o: Value) {
        let name = self.threads.names().owner;
        self.set_ivar_unchecked(m, name, o).expect("an object");
    }

    fn try_lock(&mut self, m: Value) -> bool {
        let free = self.get_ivar(m, self.threads.names().owner) == Value::NIL || self.owner_index(m).is_none();
        if free {
            self.set_owner(m, self.me());
        }
        free
    }

    /// `at`: the register of the Mutex, which is read again after a wait.
    fn lock(&mut self, at: usize, top: usize) -> Result<()> {
        if interrupt::held() && self.internal_load == 0 && !self.threads.list[self.threads.cur].hard {
            return self.thread_err("can't be called from trap context");
        }
        while !self.try_lock(self.ec.regs[at]) {
            let m = self.ec.regs[at];
            if self.owns(m) {
                return self.thread_err("deadlock; recursive locking");
            }
            if self.owner_index(m) == Some(self.threads.cur) {
                return self.thread_err("deadlock; lock already owned by another fiber belonging to the same thread");
            }
            self.wait_on(On::Lock, m, None, top)?;
        }
        Ok(())
    }

    fn unlock(&mut self, m: Value) -> Result<()> {
        if !self.owns(m) {
            return self.thread_err(if self.owner_index(m).is_none() { "Attempt to unlock a mutex which is not locked" } else { "Attempt to unlock a mutex which is locked by another thread/fiber" });
        }
        self.set_owner(m, Value::NIL);
        self.wake_first(On::Lock, m);
        Ok(())
    }

    /// CRuby's rb_mutex_sleep: false if the time ended it.
    fn lock_sleep(&mut self, at: usize, time: Option<Duration>, top: usize) -> Result<bool> {
        self.unlock(self.ec.regs[at])?;
        let me = self.threads.cur;
        // (`signal` may have come before: a wait that a program's own `sleep` got to late)
        let signaled = self.threads.waiters.iter().rev().find(|w| w.thread == me).is_some_and(|w| w.what == On::Cond && w.woken);
        let r = if signaled { Ok(true) } else { self.wait_on(On::Stop, Value::NIL, time.map(|t| Instant::now() + t), top) };
        // The lock is taken back before anything else, also by a Thread that is killed.
        let (r, root) = match r {
            Ok(woken) => (Ok(woken), None),
            Err(e) => {
                let v = self.error_value(e);
                (Err(()), Some(self.push_root(v)))
            }
        };
        let l = self.uninterrupted(|vm| vm.lock(at, top));
        let e = root.map(|_| {
            let v = self.pop_root();
            self.error_from(v)
        });
        match (r, e) {
            (_, Some(e)) => Err(e),
            (r, _) => {
                l?;
                self.check_ints_blocking(top)?;
                Ok(r.unwrap_or(false))
            }
        }
    }

    // --- the life of a Thread

    /// A Thread for the object in the root `obj`, which runs the block of `a`; Err: a ThreadError.
    fn thread_create(&mut self, obj: usize, a: &Args) -> Result<()> {
        if a.blk == NO_BLOCK {
            return self.thread_err("must be called with a block");
        }
        let index = self.threads.names().index;
        if self.get_ivar(self.root(obj), index) != Value::NIL {
            let at = self.get_ivar(self.root(obj), intern("@__at"));
            let text = |v: Value| self.string_bytes(v).map_or_else(|| v.as_fixnum().to_string(), |b| String::from_utf8_lossy(b).into_owned());
            let at = self.array(at).filter(|x| x.len() == 2).map_or(String::new(), |x| format!(" - {}:{}", text(x[0]), text(x[1])));
            return self.thread_err(format!("already initialized thread{at}"));
        }
        let group = self.get_ivar(self.threads.list[self.threads.cur].obj, intern("@__group"));
        if group != Value::NIL && self.is_frozen(group) {
            return self.thread_err("can't start a new thread (frozen ThreadGroup)");
        }
        let block = self.block_to_proc(a.blk);
        let block = self.push_root(block);
        let func = self.proc_data(self.root(block)).expect("a Proc").func;
        let at = if func.0 == u32::MAX || self.files[self.codes[func.0 as usize].file as usize].starts_with("<internal:") { Value::NIL } else { crate::method::source_location(self, func) };
        self.set_ivar_unchecked(self.root(obj), intern("@__at"), at)?;
        let storage = self.fibers.storage(self.fibers.current());
        if storage != Value::NIL {
            let h = self.hash(storage).expect("a Hash").clone();
            let h = self.new_external(ClassId::HASH, h);
            self.ec.roots.push(h);
        } else {
            self.ec.roots.push(Value::NIL);
        }
        let cur = self.threads.cur;
        // From here on nothing allocates.
        let t = self.threads.list.iter().position(|t| t.state == State::Free).unwrap_or(self.threads.list.len());
        if t >> INDEX_BITS != 0 {
            return self.thread_err("can't create Thread: Resource temporarily unavailable");
        }
        let Some(fiber) = self.fiber_for_thread(t, self.root(block)) else { return self.thread_err("can't create Thread: Resource temporarily unavailable") };
        let storage = self.pop_root();
        self.fibers.set_storage(fiber, storage);
        // (made in the handler of a signal: it is not in it)
        self.fibers.context(fiber).held = false;
        let obj = self.root(obj);
        let args = (0..a.argc).map(|i| self.arg(a, i)).collect();
        let entry = Thread { fiber, root: fiber, born: self.fibers.last_serial(), args, kw: a.kw, masks: self.threads.list[cur].masks.clone(), ..Thread::new(obj, State::Run) };
        match self.threads.list.get_mut(t) {
            Some(x) => *x = entry,
            None => self.threads.list.push(entry),
        }
        let parent = self.threads.list[cur].obj;
        for n in ["@__group", "@__priority"] {
            let v = self.get_ivar(parent, intern(n));
            self.set_ivar_unchecked(obj, intern(n), v)?;
        }
        self.set_ivar_unchecked(obj, intern("@__report"), Value::bool(self.threads.report))?;
        self.set_ivar_unchecked(obj, index, Value::fixnum(t as i64).expect("an index"))?;
        self.threads.live += 1;
        self.threads.queue.push_back(t);
        if self.threads.since.is_none() {
            self.threads.since = Some(Instant::now());
        }
        self.thread_timer();
        Ok(())
    }

    /// The first thing on a Thread's native stack.
    pub(crate) fn thread_main(&mut self) -> ! {
        // Nothing that owns memory is left in this frame at the last switch: it never returns.
        {
            let t = self.threads.cur;
            self.ec.root_home = self.proc_data(self.fiber_block()).map_or(0, |p| p.home);
            self.ec.root_match = self.next_frame();
            // (what was sent before it ran)
            let r = match self.check_ints_blocking(0) {
                Ok(()) => {
                    let args = std::mem::take(&mut self.threads.list[t].args);
                    self.call_proc_with(self.fiber_block(), &args, self.threads.list[t].kw, NO_BLOCK, 0)
                }
                Err(e) => Err(e),
            };
            self.thread_end(r);
        }
        let to = self.thread_next();
        self.thread_switch(to);
        unreachable!("a Thread that ended was switched to")
    }

    /// The Thread running ended with `r`: its object gets the value, who waits for it wakes.
    fn thread_end(&mut self, r: Result) {
        let t = self.threads.cur;
        let (mut value, mut error) = (Value::NIL, Value::NIL);
        match r {
            Ok(v) => value = v,
            Err(e) if e.jump.is_some_and(|j| j.kind == JumpKind::Kill) => {}
            Err(mut e) => {
                if e.jump.is_some() {
                    // `break` or `return` out of the block: there is nothing to leave.
                    e = err::<()>(ClassId::LOCAL_JUMP_ERROR, e.msg).unwrap_err();
                }
                let v = self.error_value(e);
                let at = self.push_root(v);
                self.thread_report(t, at);
                error = self.pop_root();
            }
        }
        let names = self.threads.names();
        let (n_value, n_error, n_index) = (names.value, names.error, names.index);
        let obj = self.threads.list[t].obj;
        for (n, v) in [(n_value, value), (n_error, error), (n_index, Value::FALSE)] {
            self.set_ivar_unchecked(obj, n, v).expect("an object");
        }
        // (no allocation from here: `obj` is no root any more)
        self.threads.list[t] = Thread::new(Value::NIL, State::Free);
        self.threads.live -= 1;
        self.wake_all(On::Join, obj);
        self.wake_all(On::Join, Value::NIL);
        self.wake_for_dead_owners();
        self.fiber_end_thread();
    }

    /// The Mutexes of Threads that ended are open.
    fn wake_for_dead_owners(&mut self) {
        if self.threads.waiting[On::Lock as usize] == 0 {
            return;
        }
        for i in 0..self.threads.waiters.len() {
            let w = &self.threads.waiters[i];
            if w.what == On::Lock && !w.woken && self.owner_index(w.on).is_none() {
                self.wake_at(i);
            }
        }
    }

    /// The exception in the root `at` ended the Thread `t`: tells of it, or of its end to the main Thread.
    fn thread_report(&mut self, t: usize, at: usize) {
        let class = self.class_of(self.root(at));
        let exit = crate::builtins::const_class(self, ClassId::OBJECT, "SystemExit").is_some_and(|c| self.subclass_of(class, c));
        let flag = |vm: &Self, n: &str| vm.get_ivar(vm.threads.list[t].obj, intern(n)).truthy();
        if !exit && flag(self, "@__report") {
            let e = self.error_from(self.root(at));
            let text = self.uncaught(&e, Value::NIL).text(&self.script_name());
            let name = self.send(self.threads.list[t].obj, intern("to_s"), &[], 0);
            let name = name.ok().and_then(|n| self.string_bytes(n).map(|b| String::from_utf8_lossy(b).into_owned())).unwrap_or_default();
            let s = self.new_string(format!("{name} terminated with exception (report_on_exception is true):\n{text}\n").into_bytes());
            let _ = self.send(self.global(intern("$stderr")), intern("write"), &[s], 0);
        }
        if exit || self.threads.abort || flag(self, "@__abort") || self.global(intern("$DEBUG")).truthy() {
            self.thread_send(0, self.root(at));
        }
    }

    /// The main Thread ended: the others are killed, and it waits until their `ensure`s ran (rb_thread_terminate_all).
    pub(super) fn threads_end(&mut self) {
        if self.threads.live > 1 {
            // Its Mutexes are open from now on.
            self.threads.list[0].born = i64::MAX;
            // (`alive?` is false: it only waits)
            let (index, obj) = (self.threads.names().index, self.threads.list[0].obj);
            self.set_ivar_unchecked(obj, index, Value::FALSE).expect("an object");
            self.wake_for_dead_owners();
        }
        'kill: while self.threads.live > 1 {
            for t in 1..self.threads.list.len() {
                if self.threads.list[t].state != State::Free {
                    self.thread_send(t, Value::TRUE);
                }
            }
            while self.threads.live > 1 {
                if self.wait_on(On::Join, Value::NIL, Some(Instant::now() + Duration::from_secs(1)), 0).is_err() {
                    continue 'kill;
                }
                // (those that an `ensure` made meanwhile)
                for t in 1..self.threads.list.len() {
                    let x = &self.threads.list[t];
                    if x.state != State::Free && !x.killed && x.ints.is_empty() {
                        self.thread_send(t, Value::TRUE);
                    }
                }
            }
        }
        if let Some(t) = &self.threads.timer {
            t.set(Duration::ZERO);
        }
    }

    /// The frames of `t`, innermost first.
    fn thread_places(&mut self, t: usize) -> Vec<Place> {
        if t == self.threads.cur {
            return self.frame_places(false);
        }
        let f = self.threads.list[t].fiber;
        std::mem::swap(&mut self.ec, self.fibers.context(f));
        let p = self.frame_places(false);
        std::mem::swap(&mut self.ec, self.fibers.context(f));
        p
    }

    /// The entry of the Thread object `v`; None: it ended.
    fn thread_index(&self, v: Value) -> Result<Option<usize>> {
        let i = self.get_ivar(v, self.threads.names().index);
        if i == Value::NIL {
            return self.thread_err("uninitialized thread");
        }
        Ok(i.is_fixnum().then(|| i.as_fixnum() as usize))
    }

    /// `Thread#join`: false when the time is over.
    fn thread_join(&mut self, a: &Args, deadline: Option<Instant>) -> Result<bool> {
        match self.thread_index(self.recv(a))? {
            Some(t) if t == self.threads.cur => return self.thread_err("Target thread must not be current thread"),
            Some(0) => return self.thread_err("Target thread must not be main thread"),
            _ => {}
        }
        while self.thread_index(self.recv(a))?.is_some() {
            if deadline.is_some_and(|d| d <= Instant::now()) {
                self.check_ints_blocking(a.top())?;
                return Ok(self.thread_index(self.recv(a))?.is_none());
            }
            self.wait_on(On::Join, self.recv(a), deadline, a.top())?;
        }
        let e = self.get_ivar(self.recv(a), self.threads.names().error);
        if e == Value::NIL { Ok(true) } else { Err(self.error_from(e)) }
    }

    fn thread_status(&self, t: usize) -> &'static str {
        let t = &self.threads.list[t];
        match t.state {
            State::Wait => "sleep",
            _ if t.killed => "aborting",
            _ => "run",
        }
    }

    /// The Hash of `Thread#[]` of the Thread object `v` (nil: none yet).
    fn thread_locals(&mut self, v: Value) -> Result {
        let fiber = self.thread_index(v)?.map(|t| if t == self.threads.cur { self.fibers.current() } else { self.threads.list[t].fiber });
        let other = fiber.and_then(|f| self.fibers.locals(f).map(|h| *h));
        Ok(other.unwrap_or_else(|| self.get_ivar(v, self.threads.names().locals)))
    }

    fn set_thread_locals(&mut self, v: Value, h: Value) -> Result<()> {
        let fiber = self.thread_index(v)?.map(|t| if t == self.threads.cur { self.fibers.current() } else { self.threads.list[t].fiber });
        if let Some(l) = fiber.and_then(|f| self.fibers.locals(f)) {
            *l = h;
            return Ok(());
        }
        let name = self.threads.names().locals;
        self.set_ivar_unchecked(v, name, h)
    }
}

/// What `Thread#raise` and `Fiber#raise` raise elsewhere (rb_exception_setup): what Kernel#raise makes of the arguments
/// (without any a new RuntimeError, not `$!`), with `$!` here as its cause.  Err: the arguments are wrong.
pub(crate) fn raised(vm: &mut Vm, a: &Args) -> Result<Box<RubyError>> {
    let mut no_cause = false;
    if a.kw {
        let h = vm.hash(vm.arg(a, a.argc - 1)).expect("the keywords");
        let cause = h.pairs().find(|p| p.0 == Value::symbol(crate::builtins::cause_sym())).map(|p| p.1);
        if cause.is_some() && a.argc == 1 {
            return err(ClassId::ARGUMENT_ERROR, "only cause is given with no arguments");
        }
        if cause.is_some_and(|c| c != Value::NIL && !vm.heap.is_a(c, HeapKind::Exception)) {
            return err(ClassId::TYPE_ERROR, "exception object expected");
        }
        no_cause = cause == Some(Value::NIL);
    }
    let first = if a.argc == 1 { vm.arg(a, 0) } else { Value::NIL };
    // (one that was raised before keeps its backtrace)
    let old = vm.heap.external::<ExceptionData>(first).is_some_and(|d| !d.backtrace.is_empty());
    let v = crate::builtins::raise_makes(vm, *a)?;
    if no_cause && !vm.is_frozen(v) && !vm.has_ivar(v, crate::builtins::cause_sym()) {
        // (`cause: nil`: none, also where it is raised)
        vm.set_ivar_unchecked(v, crate::builtins::cause_sym(), Value::NIL)?;
    }
    let mut e = vm.error_from(v);
    vm.cause_here(&mut e);
    if !old {
        e.clear_backtrace();
    }
    Ok(e)
}

/// A time in seconds as `Mutex#sleep` takes it (rb_time_interval).
fn interval(vm: &mut Vm, a: &Args, i: usize) -> Result<Option<Duration>> {
    if a.argc <= i || vm.arg(a, i) == Value::NIL {
        return Ok(None);
    }
    let v = vm.arg(a, i);
    let class = vm.class_of(v);
    let f = if v.is_fixnum() {
        v.as_fixnum() as f64
    } else if let Some(f) = vm.float_of(v) {
        f
    } else if class == ClassId::INTEGER {
        return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
    } else if crate::builtins::const_class(vm, ClassId::OBJECT, "Numeric").is_some_and(|n| vm.subclass_of(class, n)) {
        let f = vm.send(v, intern("to_f"), &[], a.top())?;
        vm.float_of(f).unwrap_or(0.0)
    } else {
        return err(ClassId::TYPE_ERROR, format!("can't convert {} into time interval", vm.class_name(vm.real_class(class))));
    };
    if f < 0.0 {
        return err(ClassId::ARGUMENT_ERROR, "time interval must not be negative");
    }
    Ok(Some(Duration::try_from_secs_f64(f).unwrap_or(FOREVER).min(FOREVER)))
}
/// Longer than any program runs (an `Instant` can be so far away).
const FOREVER: Duration = Duration::from_secs(1 << 32);

/// `limit` / `timeout:` (rb_num2dbl): the moment; None: nil.
fn deadline(vm: &mut Vm, v: Value, top: usize) -> Result<Option<Instant>> {
    if v == Value::NIL {
        return Ok(None);
    }
    let f = if v.is_fixnum() {
        v.as_fixnum() as f64
    } else if let Some(f) = vm.float_of(v) {
        f
    } else if v.is_object() && vm.string_bytes(v).is_none() && vm.lookup(vm.class_of(v), intern("to_f")).is_some() {
        let f = vm.send(v, intern("to_f"), &[], top)?;
        vm.float_of(f).unwrap_or(0.0)
    } else {
        let class = vm.class_name(vm.real_class(vm.class_of(v)));
        let what = match v.kind() {
            Kind::True | Kind::False => format!("no implicit conversion of {} into Float", v == Value::TRUE),
            Kind::Symbol(_) => format!("no implicit conversion of {class} into Float"),
            _ if vm.string_bytes(v).is_some() => format!("no implicit conversion of {class} into Float"),
            _ => format!("can't convert {class} into Float"),
        };
        return err(ClassId::TYPE_ERROR, what);
    };
    Ok(Some(Instant::now() + Duration::try_from_secs_f64(f.max(0.0)).unwrap_or(FOREVER).min(FOREVER)))
}

/// The value of the keyword `timeout:`, and how many arguments there are without the keywords.
fn timeout_arg(vm: &mut Vm, a: &Args) -> Result<(Value, usize)> {
    if !a.kw || a.argc == 0 {
        return Ok((Value::NIL, a.argc));
    }
    let h = vm.hash(vm.arg(a, a.argc - 1)).expect("the keywords");
    let mut time = Value::NIL;
    let mut unknown = None;
    for (k, v) in h.pairs() {
        match k.kind() {
            Kind::Symbol(s) if s.name() == "timeout" => time = v,
            _ => unknown = Some(k),
        }
    }
    if let Some(k) = unknown {
        let k = crate::builtins::inspect_plain(vm, k);
        return err(ClassId::ARGUMENT_ERROR, format!("unknown keyword: {k}"));
    }
    Ok((time, a.argc - 1))
}

fn arity(n: usize, min: usize, max: usize) -> Result<()> {
    if (min..=max).contains(&n) {
        return Ok(());
    }
    let want = if min == max { min.to_string() } else { format!("{min}..{max}") };
    err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {n}, expected {want})"))
}

/// Makes the constants of `NAMES` with their methods.
#[cold]
#[inline(never)]
pub(super) fn make(vm: &mut Vm, top: usize) -> Result<()> {
    crate::watch::start();
    let thread = vm.threads.class;
    vm.threads.names = Some(Names {
        index: intern("__thread"),
        value: intern("__value"),
        error: intern("__error"),
        locals: intern("@__locals"),
        owner: intern("__owner"),
        count: intern("__count"),
        items: intern("__items"),
        closed: intern("__closed"),
        max: intern("__max"),
        status: intern("$?"),
        priority: intern("@__priority"),
    });
    let own: Vec<(Sym, Value)> = NAMES.iter().filter_map(|n| vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern(n)).map(|&v| (intern(n), v))).collect();
    let object = Some(ClassId::OBJECT);
    vm.threads.error = vm.new_class(ClassId::OBJECT, intern("ThreadError"), Some(ClassId::STANDARD_ERROR), false);
    vm.threads.closed_error = vm.new_class(ClassId::OBJECT, intern("ClosedQueueError"), Some(ClassId::STOP_ITERATION), false);
    vm.threads.fatal = vm.new_class(ClassId::OBJECT, intern("fatal"), Some(ClassId::EXCEPTION), false);
    vm.classes[ClassId::OBJECT.0 as usize].constants.remove(&intern("fatal"));
    vm.new_class(ClassId::OBJECT, intern("ThreadGroup"), object, false);
    let set = |vm: &mut Vm, n: &str, c: ClassId| vm.classes[ClassId::OBJECT.0 as usize].constants.insert(intern(n), Value::class(c));
    set(vm, "Thread", thread);
    let mutex = vm.new_class(thread, intern("Mutex"), object, false);
    let cond = vm.new_class(thread, intern("ConditionVariable"), object, false);
    let queue = vm.new_class(thread, intern("Queue"), object, false);
    let sized = vm.new_class(thread, intern("SizedQueue"), Some(queue), false);
    let monitor = vm.new_class(thread, intern("Monitor"), object, false);
    for (n, c) in [("Mutex", mutex), ("ConditionVariable", cond), ("Queue", queue), ("SizedQueue", sized), ("Monitor", monitor)] {
        set(vm, n, c);
    }
    (vm.threads.mutex, vm.threads.monitor) = (mutex, monitor);
    // (a program's own of the name stays)
    for (n, v) in own {
        vm.classes[ClassId::OBJECT.0 as usize].constants.insert(n, v);
    }
    for n in NAMES {
        vm.forget_const_place(ClassId::OBJECT, intern(n));
    }
    let main = vm.new_object(thread);
    vm.threads.list[0].obj = main;
    let index = vm.threads.names().index;
    vm.set_ivar_unchecked(main, index, Value::fixnum(0).expect("0"))?;
    vm.set_ivar_unchecked(main, intern("@__report"), Value::TRUE)?;
    define_thread(vm, thread);
    define_mutex(vm, mutex);
    define_monitor(vm, monitor);
    define_cond(vm, cond);
    define_queue(vm, queue, sized);
    vm.consts_changed(None, false);
    crate::require::load_source(vm, "<internal:thread>", include_bytes!("thread.rb"), top).map(|_| ())
}

fn define_thread(vm: &mut Vm, thread: ClassId) {
    let meta = vm.classes[thread.0 as usize].meta.expect("Thread's singleton class");
    vm.def(meta, "new", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let obj = vm.new_object(c);
        let at = vm.push_root(obj);
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_passing(obj, intern("initialize"), &args, &a)?;
        let obj = vm.root(at);
        vm.ec.roots.truncate(at);
        if vm.get_ivar(obj, vm.threads.names().index) == Value::NIL {
            return vm.thread_err(format!("uninitialized thread - check '{}#initialize'", vm.class_display(c)));
        }
        Ok(obj)
    });
    for name in ["start", "fork"] {
        vm.def(meta, name, -1, |vm, a| {
            let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
            if a.blk == NO_BLOCK {
                return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
            }
            let obj = vm.new_object(c);
            let at = vm.push_root(obj);
            let r = vm.thread_create(at, &a);
            let obj = vm.root(at);
            vm.ec.roots.truncate(at);
            r.map(|()| obj)
        });
    }
    vm.def_private(thread, "initialize", -1, |vm, a| {
        let at = vm.push_root(vm.recv(&a));
        let r = vm.thread_create(at, &a);
        vm.ec.roots.truncate(at);
        r.map(|()| vm.recv(&a))
    });
    vm.def(meta, "current", 0, |vm, _| Ok(vm.threads.list[vm.threads.cur].obj));
    vm.def(meta, "main", 0, |vm, _| Ok(vm.threads.list[0].obj));
    vm.def(meta, "list", 0, |vm, _| {
        let l = vm.threads.list.iter().filter(|t| t.state != State::Free).map(|t| t.obj).collect();
        Ok(vm.new_array(l))
    });
    vm.def(meta, "pass", 0, |vm, a| {
        vm.thread_yield();
        // (no wait: what `:on_blocking` holds back stays)
        if vm.int_index(false).is_some() || interrupt::came() {
            interrupt::poke();
            vm.check_ints_at(a.top())?;
        }
        Ok(Value::NIL)
    });
    vm.def(meta, "stop", 0, |vm, a| {
        if vm.threads.live == 1 {
            return vm.thread_err("stopping only thread\n\tnote: use sleep to stop forever");
        }
        vm.wait_on(On::Stop, Value::NIL, None, a.top())?;
        Ok(Value::NIL)
    });
    vm.def(meta, "handle_interrupt", 1, handle_interrupt);
    // __default(which, value or nil): `Thread.report_on_exception` (0), `abort_on_exception` (1), `ignore_deadlock` (2).
    vm.def_private(meta, "__default", -1, |vm, a| {
        let v = (a.argc == 2).then(|| vm.arg(&a, 1).truthy());
        let which = vm.arg(&a, 0).as_fixnum();
        let t = &mut vm.threads;
        let slot = match which {
            0 => &mut t.report,
            1 => &mut t.abort,
            _ => &mut t.ignore_deadlock,
        };
        if let Some(v) = v {
            *slot = v;
        }
        Ok(Value::bool(*slot))
    });

    fn kill(vm: &mut Vm, a: Args) -> Result {
        match vm.thread_index(vm.recv(&a))? {
            Some(0) => Err(vm.ext_exception("SystemExit", "exit".to_string(), "@status", 0, a.top())?),
            Some(t) if vm.threads.list[t].killed => Ok(vm.recv(&a)),
            Some(t) if t == vm.threads.cur => vm.thread_die(),
            Some(t) => {
                vm.thread_send(t, Value::TRUE);
                Ok(vm.recv(&a))
            }
            None => Ok(vm.recv(&a)),
        }
    }
    for name in ["kill", "terminate", "exit"] {
        vm.def(thread, name, 0, kill);
    }
    vm.def(thread, "raise", -1, |vm, a| {
        let Some(t) = vm.thread_index(vm.recv(&a))? else { return Ok(Value::NIL) };
        let e = raised(vm, &a)?;
        let v = vm.exception_value(*e);
        // (making it may have run other Threads)
        if vm.thread_index(vm.recv(&a))? != Some(t) {
            return Ok(Value::NIL);
        }
        vm.thread_send(t, v);
        if t == vm.threads.cur {
            vm.thread_deliver(false)?;
        }
        Ok(Value::NIL)
    });
    vm.def(thread, "wakeup", 0, |vm, a| match vm.thread_index(vm.recv(&a))? {
        Some(t) => {
            vm.wake_sleeper(t);
            Ok(vm.recv(&a))
        }
        None => vm.thread_err("killed thread"),
    });
    vm.def(thread, "join", -1, |vm, a| {
        arity(a.argc, 0, 1)?;
        let limit = if a.argc == 1 { deadline(vm, vm.arg(&a, 0), a.top())? } else { None };
        Ok(if vm.thread_join(&a, limit)? { vm.recv(&a) } else { Value::NIL })
    });
    vm.def(thread, "value", 0, |vm, a| {
        vm.thread_join(&a, None)?;
        Ok(vm.get_ivar(vm.recv(&a), vm.threads.names().value))
    });
    vm.def(thread, "alive?", 0, |vm, a| Ok(Value::bool(vm.thread_index(vm.recv(&a))?.is_some())));
    vm.def(thread, "stop?", 0, |vm, a| Ok(Value::bool(vm.thread_index(vm.recv(&a))?.is_none_or(|t| vm.threads.list[t].state == State::Wait))));
    vm.def(thread, "status", 0, |vm, a| {
        let v = vm.recv(&a);
        Ok(match vm.thread_index(v)? {
            Some(t) => {
                let s = vm.thread_status(t);
                vm.new_string(s.as_bytes().to_vec())
            }
            None if vm.get_ivar(v, vm.threads.names().error) != Value::NIL => Value::NIL,
            None => Value::FALSE,
        })
    });
    // It waits without an end (`inspect` says so).
    vm.def_private(thread, "__forever?", 0, |vm, a| {
        let t = vm.thread_index(vm.recv(&a))?;
        let w = t.and_then(|t| vm.threads.waiters.iter().rev().find(|w| w.thread == t));
        let end = w.and_then(|w| w.op).is_some_and(|op| vm.blop.as_ref().is_some_and(|b| b.ends(op)));
        Ok(Value::bool(w.is_some() && !end))
    });
    fn backtrace(vm: &mut Vm, a: Args, locations: bool) -> Result {
        let Some(t) = vm.thread_index(vm.recv(&a))? else { return Ok(Value::NIL) };
        for i in 0..a.argc {
            let v = vm.arg(&a, i);
            if v.is_object() && vm.heap.range(v).is_none() {
                let n = crate::builtins::implicit(vm, &a, i, "to_int", "Integer")?;
                vm.set_arg(&a, i, n);
            }
        }
        let mut p = vm.thread_places(t);
        if t == vm.threads.cur && !p.is_empty() {
            // (as CRuby, whose own frame is in it)
            p[0].at = p.get(1).map_or(p[0].at, |q| q.at);
        }
        if a.argc == 0 {
            // (`caller` starts at 1)
            let zero = Value::fixnum(0).expect("0");
            return vm.with_no_args(a.top(), NO_BLOCK, |vm, _| {
                let at = vm.ec.sp;
                vm.reserve(at + 2)?;
                vm.ec.regs[at + 1] = zero;
                crate::builtins::places_value(vm, &Args { at, argc: 1, blk: NO_BLOCK, kw: false, own: false }, p, locations)
            });
        }
        crate::builtins::places_value(vm, &a, p, locations)
    }
    vm.def(thread, "backtrace", -1, |vm, a| backtrace(vm, a, false));
    vm.def(thread, "backtrace_locations", -1, |vm, a| backtrace(vm, a, true));
    vm.def(thread, "pending_interrupt?", -1, |vm, a| {
        arity(a.argc, 0, 1)?;
        let i = vm.get_ivar(vm.recv(&a), vm.threads.names().index);
        let Some(t) = i.is_fixnum().then(|| i.as_fixnum() as usize) else { return Ok(Value::FALSE) };
        if a.argc == 0 || vm.threads.list[t].ints.is_empty() {
            return Ok(Value::bool(!vm.threads.list[t].ints.is_empty()));
        }
        let Kind::Class(c) = vm.arg(&a, 0).kind() else { return err(ClassId::TYPE_ERROR, "class or module required for rescue clause") };
        Ok(Value::bool(vm.threads.list[t].ints.iter().any(|&v| vm.ancestors(if v == Value::TRUE { ClassId::INTEGER } else { vm.class_of(v) }).contains(&c))))
    });
    vm.def(thread, "[]", 1, |vm, a| {
        let k = Value::symbol(vm.name_arg_conv(&a, 0)?);
        let h = vm.thread_locals(vm.recv(&a))?;
        if h == Value::NIL {
            return Ok(Value::NIL);
        }
        Ok(vm.hash_get(h, k, a.top())?.unwrap_or(Value::NIL))
    });
    vm.def(thread, "[]=", 2, |vm, a| {
        let k = Value::symbol(vm.name_arg_conv(&a, 0)?);
        if vm.is_frozen(vm.recv(&a)) {
            return err(ClassId::FROZEN_ERROR, "can't modify frozen thread locals");
        }
        let mut h = vm.thread_locals(vm.recv(&a))?;
        if vm.arg(&a, 1) == Value::NIL {
            if h != Value::NIL {
                vm.send(h, intern("delete"), &[k], a.top())?;
            }
            return Ok(Value::NIL);
        }
        if h == Value::NIL {
            h = vm.new_hash();
            vm.set_thread_locals(vm.recv(&a), h)?;
        }
        vm.hash_set(h, k, vm.arg(&a, 1), a.top())?;
        Ok(vm.arg(&a, 1))
    });
    // The Hash of `[]`, or nil.
    vm.def_private(thread, "__locals", 0, |vm, a| vm.thread_locals(vm.recv(&a)));
}

/// `Thread.handle_interrupt(Class => timing) { }`.
fn handle_interrupt(vm: &mut Vm, a: Args) -> Result {
    if a.blk == NO_BLOCK {
        return err(ClassId::ARGUMENT_ERROR, "block is needed.");
    }
    let Some(h) = vm.hash(vm.arg(&a, 0)) else {
        return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Hash", vm.class_name(vm.real_class(vm.class_of(vm.arg(&a, 0))))));
    };
    if h.pairs().any(|(_, v)| !matches!(v.kind(), Kind::Symbol(s) if ["immediate", "on_blocking", "never"].contains(&s.name().as_str()))) {
        return err(ClassId::ARGUMENT_ERROR, "unknown mask signature");
    }
    let h = h.clone();
    if h.len() == 0 {
        return vm.yield_block(&a, &[]);
    }
    let mask = vm.new_external(ClassId::HASH, h);
    let t = vm.threads.cur;
    let depth = vm.threads.list[t].masks.len();
    vm.threads.list[t].masks.push(mask);
    // (what came before and this lets through: before the block)
    let r = match if vm.threads.list[t].ints.is_empty() { Ok(()) } else { vm.int_again(); vm.check_ints_at(a.top()) } {
        Ok(()) => vm.yield_block(&a, &[]),
        Err(e) => Err(e),
    };
    vm.threads.list[t].masks.truncate(depth);
    vm.int_again();
    if vm.threads.list[t].ints.is_empty() {
        return r;
    }
    match r {
        Ok(v) => vm.check_ints_with(v),
        Err(e) => {
            let v = vm.error_value(e);
            let v = vm.check_ints_with(v)?;
            Err(vm.error_from(v))
        }
    }
}

fn define_mutex(vm: &mut Vm, c: ClassId) {
    vm.def(c, "lock", 0, |vm, a| {
        vm.lock(a.at, a.top())?;
        Ok(vm.recv(&a))
    });
    vm.def(c, "try_lock", 0, |vm, a| Ok(Value::bool(vm.try_lock(vm.recv(&a)))));
    vm.def(c, "unlock", 0, |vm, a| {
        vm.unlock(vm.recv(&a))?;
        Ok(vm.recv(&a))
    });
    vm.def(c, "locked?", 0, |vm, a| Ok(Value::bool(vm.owner_index(vm.recv(&a)).is_some())));
    // (a copy is not locked)
    vm.def(c, "owned?", 0, |vm, a| Ok(Value::bool(vm.owns(vm.recv(&a)))));
    vm.def(c, "synchronize", 0, |vm, a| {
        if a.blk == NO_BLOCK {
            return vm.thread_err("must be called with a block");
        }
        vm.lock(a.at, a.top())?;
        let r = vm.yield_block(&a, &[]);
        vm.unlock(vm.recv(&a))?;
        r
    });
    vm.def(c, "sleep", -1, |vm, a| {
        arity(a.argc, 0, 1)?;
        let time = interval(vm, &a, 0)?;
        sleep_result(vm, a.at, time, a.top())
    });
}

/// `Mutex#sleep`: the seconds, or nil when the time was over.
fn sleep_result(vm: &mut Vm, at: usize, time: Option<Duration>, top: usize) -> Result {
    let start = std::time::SystemTime::now();
    let woken = vm.lock_sleep(at, time, top)?;
    let secs = |t: std::time::SystemTime| t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    Ok(if woken || time.is_none() { Value::fixnum(secs(std::time::SystemTime::now()) - secs(start)).expect("seconds") } else { Value::NIL })
}

/// Monitor: a Mutex whose owner may enter it again.
fn define_monitor(vm: &mut Vm, c: ClassId) {
    fn count(vm: &Vm, m: Value) -> i64 {
        let n = vm.get_ivar(m, vm.threads.names().count);
        if n.is_fixnum() { n.as_fixnum() } else { 0 }
    }
    fn set_count(vm: &mut Vm, m: Value, n: i64) {
        let name = vm.threads.names().count;
        vm.set_ivar_unchecked(m, name, Value::fixnum(n).expect("a count")).expect("an object");
    }
    fn enter(vm: &mut Vm, a: &Args) -> Result<()> {
        if vm.owns(vm.recv(a)) {
            let n = count(vm, vm.recv(a));
            set_count(vm, vm.recv(a), n + 1);
            return Ok(());
        }
        vm.lock(a.at, a.top())?;
        set_count(vm, vm.recv(a), 1);
        Ok(())
    }
    fn check(vm: &Vm, a: &Args) -> Result<()> { if vm.owns(vm.recv(a)) { Ok(()) } else { vm.thread_err("current fiber not owner") } }
    fn exit(vm: &mut Vm, a: &Args) -> Result<()> {
        check(vm, a)?;
        let m = vm.recv(a);
        let n = count(vm, m) - 1;
        set_count(vm, m, n);
        if n > 0 { Ok(()) } else { vm.unlock(m) }
    }
    vm.def(c, "enter", 0, |vm, a| enter(vm, &a).map(|()| Value::NIL));
    vm.def(c, "exit", 0, |vm, a| exit(vm, &a).map(|()| Value::NIL));
    vm.def(c, "try_enter", 0, |vm, a| {
        let m = vm.recv(&a);
        if !vm.owns(m) {
            if !vm.try_lock(m) {
                return Ok(Value::FALSE);
            }
            set_count(vm, m, 0);
        }
        let n = count(vm, m);
        set_count(vm, m, n + 1);
        Ok(Value::TRUE)
    });
    vm.def(c, "synchronize", 0, |vm, a| {
        enter(vm, &a)?;
        let r = vm.yield_block(&a, &[]);
        exit(vm, &a)?;
        r
    });
    vm.def(c, "mon_locked?", 0, |vm, a| Ok(Value::bool(vm.owner_index(vm.recv(&a)).is_some())));
    vm.def(c, "mon_owned?", 0, |vm, a| Ok(Value::bool(vm.owns(vm.recv(&a)))));
    vm.def(c, "mon_check_owner", 0, |vm, a| check(vm, &a).map(|()| Value::NIL));
    // The Monitor is given as the Mutex: `lock_sleep` takes either.
    vm.def(c, "wait_for_cond", 2, |vm, a| {
        let n = count(vm, vm.recv(&a));
        let r = vm.send(vm.arg(&a, 0), intern("wait"), &[vm.recv(&a), vm.arg(&a, 1)], a.top());
        set_count(vm, vm.recv(&a), n);
        Ok(Value::bool(r?.truthy()))
    });
}

fn define_cond(vm: &mut Vm, c: ClassId) {
    vm.def(c, "wait", -1, |vm, a| {
        arity(a.argc, 1, 2)?;
        let id = vm.waiter(On::Cond, vm.recv(&a));
        let class = vm.class_of(vm.arg(&a, 0));
        let r = if class == vm.threads.mutex || class == vm.threads.monitor {
            interval(vm, &a, 1).and_then(|time| sleep_result(vm, a.at + 1, time, a.top()))
        } else {
            let time = if a.argc == 2 { vm.arg(&a, 1) } else { Value::NIL };
            vm.send(vm.arg(&a, 0), intern("sleep"), &[time], a.top())
        };
        let w = vm.end_waiter(id);
        if r.is_err() && w.woken {
            signal(vm, w.on);
        }
        r
    });
    /// Wakes the first that waits for `c`.
    fn signal(vm: &mut Vm, c: Value) -> bool {
        if vm.threads.waiting[On::Cond as usize] == 0 {
            return false;
        }
        let Some(i) = vm.threads.waiters.iter().position(|w| w.what == On::Cond && w.on == c && !w.woken) else { return false };
        vm.mark_woken(i);
        // Its own sleep: not one of a handler that runs in the middle of it.
        let w = &vm.threads.waiters;
        let own = |k: &usize| w[*k].thread == w[i].thread && w[*k].held == w[i].held && matches!(w[*k].what, On::Sleep | On::Stop) && !w[*k].woken;
        if let Some(k) = (i + 1..w.len()).find(own) {
            vm.wake_at(k);
        }
        true
    }
    vm.def(c, "signal", 0, |vm, a| {
        signal(vm, vm.recv(&a));
        Ok(vm.recv(&a))
    });
    vm.def(c, "broadcast", 0, |vm, a| {
        while signal(vm, vm.recv(&a)) {}
        Ok(vm.recv(&a))
    });
}

fn define_queue(vm: &mut Vm, queue: ClassId, sized: ClassId) {
    /// The Array of what is in it.
    fn items(vm: &mut Vm, q: Value) -> Result {
        let v = vm.get_ivar(q, vm.threads.names().items);
        if v == Value::NIL {
            return err(ClassId::TYPE_ERROR, format!("{} not initialized", crate::builtins::inspect_plain(vm, q)));
        }
        Ok(v)
    }
    fn len(vm: &mut Vm, q: Value) -> Result<usize> {
        let v = items(vm, q)?;
        Ok(vm.array(v).expect("an Array").len())
    }
    fn closed(vm: &Vm, q: Value) -> bool { vm.get_ivar(q, vm.threads.names().closed) == Value::TRUE }
    fn max(vm: &Vm, q: Value) -> usize {
        let m = vm.get_ivar(q, vm.threads.names().max);
        if m.is_fixnum() { m.as_fixnum() as usize } else { usize::MAX }
    }
    fn waiting(vm: &Vm, q: Value) -> usize { vm.threads.waiters.iter().filter(|w| matches!(w.what, On::Pop | On::Push) && w.on == q).count() }
    fn put(vm: &mut Vm, a: &Args) -> Result {
        let q = vm.recv(a);
        let v = items(vm, q)?;
        if closed(vm, q) {
            return err(vm.threads.closed_error, "queue closed");
        }
        let x = vm.arg(a, 0);
        vm.with_array(v, |l| l.push(x));
        vm.wake_first(On::Pop, q);
        Ok(q)
    }
    fn setup(vm: &mut Vm, a: &Args, list: Vec<Value>) -> Result {
        if vm.get_ivar(vm.recv(a), vm.threads.names().items) != Value::NIL {
            return err(ClassId::RUNTIME_ERROR, "cannot initialize twice");
        }
        let l = vm.new_array(list);
        let name = vm.threads.names().items;
        vm.set_ivar_unchecked(vm.recv(a), name, l)?;
        Ok(vm.recv(a))
    }
    fn is_zero(vm: &Vm, v: Value) -> bool { v == Value::fixnum(0).expect("0") || vm.float_of(v) == Some(0.0) }
    fn pop(vm: &mut Vm, a: Args) -> Result {
        let (time, argc) = timeout_arg(vm, &a)?;
        arity(argc, 0, 1)?;
        let now = argc == 1 && vm.arg(&a, 0).truthy();
        if now && time != Value::NIL {
            return err(ClassId::ARGUMENT_ERROR, "can't set a timeout if non_block is enabled");
        }
        let empty = len(vm, vm.recv(&a))? == 0;
        if empty && now {
            return vm.thread_err("queue empty");
        }
        if empty && is_zero(vm, time) {
            return Ok(Value::NIL);
        }
        // (a wrong `timeout:` is an error also when nothing is waited for)
        let end = deadline(vm, time, a.top())?;
        if empty {
            while len(vm, vm.recv(&a))? == 0 {
                if closed(vm, vm.recv(&a)) || end.is_some_and(|e| e <= Instant::now()) {
                    return Ok(Value::NIL);
                }
                vm.wait_on(On::Pop, vm.recv(&a), end, a.top())?;
            }
        }
        let q = vm.recv(&a);
        let l = items(vm, q)?;
        let v = vm.with_array(l, |l| l.remove(0));
        if max(vm, q) != usize::MAX {
            vm.wake_first(On::Push, q);
        }
        Ok(v)
    }
    vm.def_private(queue, "initialize", -1, |vm, a| {
        arity(a.argc, 0, 1)?;
        if a.argc == 0 || vm.arg(&a, 0) == Value::NIL {
            return setup(vm, &a, Vec::new());
        }
        let mut l = vm.arg(&a, 0);
        if vm.array(l).is_none() {
            let class = vm.class_name(vm.real_class(vm.class_of(l))).to_string();
            if vm.lookup(vm.class_of(l), intern("to_a")).is_none() {
                return err(ClassId::TYPE_ERROR, format!("can't convert {class} into Array"));
            }
            l = vm.send(l, intern("to_a"), &[], a.top())?;
            if vm.array(l).is_none() {
                let got = vm.class_name(vm.real_class(vm.class_of(l))).to_string();
                return err(ClassId::TYPE_ERROR, format!("can't convert {class} into Array ({class}#to_a gives {got})"));
            }
        }
        let l = vm.array(l).expect("an Array").to_vec();
        setup(vm, &a, l)
    });
    for n in ["push", "enq", "<<"] {
        vm.def(queue, n, 1, |vm, a| put(vm, &a));
        vm.def(sized, n, -1, |vm, a| {
            let (time, argc) = timeout_arg(vm, &a)?;
            arity(argc, 1, 2)?;
            let now = argc == 2 && vm.arg(&a, 1).truthy();
            if now && time != Value::NIL {
                return err(ClassId::ARGUMENT_ERROR, "can't set a timeout if non_block is enabled");
            }
            let q = vm.recv(&a);
            let full = len(vm, q)? >= max(vm, q);
            if full && now {
                return vm.thread_err("queue full");
            }
            if full && is_zero(vm, time) {
                return Ok(Value::NIL);
            }
            let end = deadline(vm, time, a.top())?;
            if full {
                while len(vm, vm.recv(&a))? >= max(vm, vm.recv(&a)) {
                    if closed(vm, vm.recv(&a)) {
                        return err(vm.threads.closed_error, "queue closed");
                    }
                    if end.is_some_and(|e| e <= Instant::now()) {
                        return Ok(Value::NIL);
                    }
                    vm.wait_on(On::Push, vm.recv(&a), end, a.top())?;
                }
            }
            put(vm, &a)
        });
    }
    for n in ["pop", "shift", "deq"] {
        vm.def(queue, n, -1, pop);
        vm.def(sized, n, -1, pop);
    }
    for n in ["length", "size"] {
        vm.def(queue, n, 0, |vm, a| Ok(Value::fixnum(len(vm, vm.recv(&a))? as i64).expect("a length")));
    }
    vm.def(queue, "empty?", 0, |vm, a| Ok(Value::bool(len(vm, vm.recv(&a))? == 0)));
    vm.def(queue, "clear", 0, |vm, a| {
        let q = vm.recv(&a);
        let l = items(vm, q)?;
        vm.with_array(l, |l| l.clear());
        vm.wake_all(On::Push, q);
        Ok(q)
    });
    vm.def(queue, "close", 0, |vm, a| {
        let q = vm.recv(&a);
        items(vm, q)?;
        let name = vm.threads.names().closed;
        vm.set_ivar_unchecked(q, name, Value::TRUE)?;
        vm.wake_all(On::Pop, q);
        vm.wake_all(On::Push, q);
        Ok(q)
    });
    vm.def(queue, "closed?", 0, |vm, a| Ok(Value::bool(closed(vm, vm.recv(&a)))));
    vm.def(queue, "num_waiting", 0, |vm, a| Ok(Value::fixnum(waiting(vm, vm.recv(&a)) as i64).expect("a count")));

    /// The argument of `SizedQueue.new` and `max=`.
    fn max_arg(vm: &mut Vm, a: &Args) -> Result {
        let n = crate::builtins::implicit(vm, a, 0, "to_int", "Integer")?;
        if !n.is_fixnum() {
            return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
        }
        if n.as_fixnum() <= 0 { err(ClassId::ARGUMENT_ERROR, "queue size must be positive") } else { Ok(n) }
    }
    vm.def_private(sized, "initialize", 1, |vm, a| {
        let n = max_arg(vm, &a)?;
        setup(vm, &a, Vec::new())?;
        let name = vm.threads.names().max;
        vm.set_ivar_unchecked(vm.recv(&a), name, n)?;
        Ok(vm.recv(&a))
    });
    vm.def(sized, "max", 0, |vm, a| {
        items(vm, vm.recv(&a))?;
        Ok(vm.get_ivar(vm.recv(&a), vm.threads.names().max))
    });
    vm.def(sized, "max=", 1, |vm, a| {
        let n = max_arg(vm, &a)?;
        let q = vm.recv(&a);
        items(vm, q)?;
        let more = (n.as_fixnum() as usize).saturating_sub(max(vm, q));
        let name = vm.threads.names().max;
        vm.set_ivar_unchecked(q, name, n)?;
        for _ in 0..more {
            if !vm.wake_first(On::Push, q) {
                break;
            }
        }
        Ok(vm.arg(&a, 0))
    });
}
