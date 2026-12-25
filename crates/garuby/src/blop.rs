//! Blocking operations (blop, docs/io.md 2): what the program waits for.  The words are koruby's, the form is
//! saruby's: the slab owns every operation in flight and its buffer, and who waits keeps an `Id`.
//!
//! `Vm::blop_wait` is the only place where Ruby code waits, and the engine's `pump` the only one where the
//! interpreter's thread sleeps.
#![forbid(unsafe_code)]

use crate::interrupt;
use crate::io_fd as sys;
use crate::signal_os::{self, POLLIN, POLLOUT, PollFd};
use crate::vm::{Result, Vm};
use std::time::{Duration, Instant};

/// What POLLOUT promises of a pipe: a blocking write of so much does not wait.
pub const WRITE_CHUNK: usize = 4096;
pub const ETIMEDOUT: i32 = 110;
pub const ECANCELED: i32 = 125;

/// A call that cannot be polled, on a thread of its own.
pub struct Worker {
    thread: Option<std::thread::JoinHandle<std::io::Result<usize>>>,
    /// Readable once it ended (the write end goes with the thread).
    end: i32,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// What a value is for if nobody takes it (a descriptor is closed).
    undo: fn(usize),
}

impl Worker {
    /// `call` is called again after an EINTR, unless the wait was given up.  It sees nothing of the VM: `Send`.
    pub fn new(mut call: impl FnMut() -> std::io::Result<usize> + Send + 'static, undo: fn(usize)) -> std::io::Result<Worker> {
        use std::os::fd::IntoRawFd;
        let (r, w) = std::io::pipe()?;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = stop.clone();
        signal_os::catch_kick();
        // (signals are the interpreter's thread's: the new one starts with them blocked)
        let thread = signal_os::without_signals(|| {
            std::thread::Builder::new().stack_size(64 << 10).spawn(move || {
                signal_os::allow_kick();
                let _w = w;
                loop {
                    if stopped.load(std::sync::atomic::Ordering::SeqCst) {
                        return Err(std::io::Error::from_raw_os_error(ECANCELED));
                    }
                    match call() {
                        Err(e) if e.raw_os_error() == Some(sys::EINTR) => {}
                        r => return r,
                    }
                }
            })
        })
        .inspect_err(|_| signal_os::free_kick())?;
        Ok(Worker { thread: Some(thread), end: r.into_raw_fd(), stop, undo })
    }

    fn finish(&mut self) -> Res {
        match self.thread.take().expect("a worker is finished once").join() {
            Ok(r) => r.map_err(errno_of),
            Err(_) => Err(ECANCELED),
        }
    }

    /// Ends the call.  It may have come to its end before that: then its result.
    fn cancel(&mut self) -> Res {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        // Again and again: a kick that comes before the thread is in the call does not end it.
        while let Some(t) = &self.thread
            && !t.is_finished()
        {
            sys::kick(t);
            signal_os::poll(&mut [PollFd::new(self.end, POLLIN)], Some(Duration::from_millis(1)), true);
        }
        self.finish()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.thread.is_some()
            && let Ok(v) = self.cancel()
        {
            (self.undo)(v);
        }
        let _ = sys::close_fd(self.end);
        signal_os::free_kick();
    }
}

pub fn errno_of(e: std::io::Error) -> i32 { e.raw_os_error().unwrap_or(5) }

pub enum Op {
    /// Readiness of the descriptors: how many are ready (their `revents`); 0: the time is over.
    Poll(Vec<PollFd>),
    /// One read into `buf[at..]`, one write from it: the bytes moved.  `ask`: the descriptor blocks, so it is asked before.
    Read { fd: i32, buf: Vec<u8>, at: usize, ask: bool },
    Write { fd: i32, buf: Vec<u8>, at: usize, ask: bool },
    /// Time only: 0 at its end.
    Timer,
    /// (koruby's CFUNC) The call's value.
    Cfunc(Worker),
}

/// The count, or the errno; ETIMEDOUT: the time is over (not of a `Poll` or a `Timer`); EINTR: a signal came first (of
/// a `Read` or a `Write` only: nothing was moved, and who waits puts the buffer back before the handlers run).
pub type Res = std::result::Result<usize, i32>;

impl Op {
    pub fn poll1(fd: i32, events: i16) -> Op { Op::Poll(vec![PollFd::new(fd, events)]) }

    /// The operation if it need not wait: None: it must.
    fn attempt(&mut self) -> Option<Res> {
        let ready = |fd: i32, ev: i16| signal_os::poll(&mut [PollFd::new(fd, ev)], Some(Duration::ZERO), true) > 0;
        let r = match self {
            Op::Read { fd, buf, at, ask } => {
                if *ask && !ready(*fd, POLLIN) {
                    return None;
                }
                sys::read(*fd, &mut buf[*at..])
            }
            Op::Write { fd, buf, at, ask } => {
                if *ask && !ready(*fd, POLLOUT) {
                    return None;
                }
                let end = if *ask { buf.len().min(*at + WRITE_CHUNK) } else { buf.len() };
                sys::write(*fd, &buf[*at..end])
            }
            Op::Poll(fds) => {
                let n = signal_os::poll(fds, Some(Duration::ZERO), true);
                return (n > 0).then_some(Ok(n));
            }
            Op::Timer => return None,
            Op::Cfunc(w) => return w.thread.as_ref().is_some_and(|t| t.is_finished()).then(|| w.finish()),
        };
        match r.map_err(errno_of) {
            Err(sys::EAGAIN) => None,
            r => Some(r),
        }
    }

    /// What it waits for: (index in the op, descriptor, events).
    fn interest(&self) -> impl Iterator<Item = (u32, i32, i16)> + '_ {
        let (many, one): (&[PollFd], _) = match self {
            Op::Poll(fds) => (fds, None),
            Op::Read { fd, .. } => (&[], Some((0, *fd, POLLIN))),
            Op::Write { fd, .. } => (&[], Some((0, *fd, POLLOUT))),
            Op::Cfunc(w) => (&[], Some((0, w.end, POLLIN))),
            Op::Timer => (&[], None),
        };
        many.iter().enumerate().map(|(i, p)| (i as u32, p.fd(), p.events())).chain(one)
    }
}

/// An operation in flight: an index and the generation of the slot, so that an old one names no other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Id {
    index: u32,
    generation: u32,
}

enum Slot {
    Free,
    Pending(Op, Option<Instant>),
    Done(Op, Res),
}

#[derive(Default)]
pub struct Slab {
    /// (generation, the operation, the Thread that waits)
    slots: Vec<(u32, Slot, u32)>,
    free: Vec<u32>,
    /// The Threads whose operations ended since the scheduler looked.
    pub(crate) woken: Vec<u32>,
    /// Of the pending ones: how many wait for a descriptor, how many have a deadline, and the first of those
    /// (None with some: not known, `first_deadline` looks).
    fds: usize,
    timed: usize,
    first: Option<Instant>,
}

/// One descriptor of an operation is ready (engine -> slab).
pub struct Ready {
    pub id: Id,
    pub index: u32,
    pub revents: i16,
}

impl Slab {
    fn insert(&mut self, op: Op, deadline: Option<Instant>, thread: u32) -> Id {
        self.fds += op.interest().next().is_some() as usize;
        if let Some(d) = deadline {
            self.first = if self.timed == 0 { Some(d) } else { self.first.map(|f| f.min(d)) };
            self.timed += 1;
        }
        let index = self.free.pop().unwrap_or_else(|| {
            self.slots.push((0, Slot::Free, 0));
            self.slots.len() as u32 - 1
        });
        let s = &mut self.slots[index as usize];
        (s.1, s.2) = (Slot::Pending(op, deadline), thread);
        Id { index, generation: s.0 }
    }

    fn slot(&mut self, id: Id) -> Option<&mut Slot> { self.slots.get_mut(id.index as usize).filter(|s| s.0 == id.generation).map(|s| &mut s.1) }

    fn done(&mut self, id: Id) -> bool { !matches!(self.slot(id), Some(Slot::Pending(..))) }

    /// A pending operation is one no longer.
    fn ended(&mut self, op: &Op, deadline: Option<Instant>) {
        self.fds -= op.interest().next().is_some() as usize;
        if deadline.is_some() {
            self.timed -= 1;
            if self.first == deadline {
                self.first = None;
            }
        }
    }

    fn first_deadline(&mut self) -> Option<Instant> {
        if self.timed != 0 && self.first.is_none() {
            self.first = self.pending().filter_map(|p| p.2).min();
        }
        self.first.filter(|_| self.timed != 0)
    }

    /// (koruby's post) The result of a pending operation; a second one is dropped: the first to end it wins.
    pub fn complete(&mut self, id: Id, r: Res) {
        if let Some(s) = self.slot(id)
            && let Slot::Pending(..) = s
            && let Slot::Pending(op, deadline) = std::mem::replace(s, Slot::Free)
        {
            self.ended(&op, deadline);
            self.slots[id.index as usize].1 = Slot::Done(op, r);
            self.woken.push(self.slots[id.index as usize].2);
        }
    }

    /// The operation back, with its result: ECANCELED if it had none yet.
    fn take(&mut self, id: Id) -> (Op, Res) {
        let s = std::mem::replace(self.slot(id).expect("an operation is taken once"), Slot::Free);
        let e = &mut self.slots[id.index as usize];
        e.0 = e.0.wrapping_add(1);
        self.free.push(id.index);
        match s {
            Slot::Done(op, r) => (op, r),
            Slot::Pending(op, deadline) => {
                self.ended(&op, deadline);
                (op, Err(ECANCELED))
            }
            Slot::Free => unreachable!("a slot of this generation is not free"),
        }
    }

    pub fn pending(&self) -> impl Iterator<Item = (Id, &Op, Option<Instant>)> {
        self.slots.iter().enumerate().filter_map(|(i, (generation, s, _))| match s {
            Slot::Pending(op, d) => Some((Id { index: i as u32, generation: *generation }, op, *d)),
            _ => None,
        })
    }

    /// (koruby's cancel_fd) What waits for `fd` ends: it is to be closed, and the number may be another file's then.
    pub fn cancel_fd(&mut self, fd: i32) {
        let ids: Vec<Id> = self.pending().filter(|p| p.1.interest().any(|i| i.1 == fd)).map(|p| p.0).collect();
        ids.iter().for_each(|&id| self.complete(id, Err(sys::EBADF)));
    }

    fn expire(&mut self) {
        if self.first_deadline().is_some_and(|d| d <= Instant::now()) {
            let now = Instant::now();
            let due: Vec<(Id, bool)> = self.pending().filter(|p| p.2.is_some_and(|d| d <= now)).map(|p| (p.0, matches!(p.1, Op::Poll(_) | Op::Timer))).collect();
            due.iter().for_each(|&(id, none)| self.complete(id, if none { Ok(0) } else { Err(ETIMEDOUT) }));
        }
    }

    /// What a readiness engine reported becomes results: a `Read` or `Write` is made here.
    fn apply(&mut self, ready: &[Ready]) {
        let mut ids: Vec<Id> = Vec::new();
        for r in ready {
            if let Some(Slot::Pending(Op::Poll(fds), _)) = self.slot(r.id) {
                fds[r.index as usize].set_revents(r.revents);
            }
            if ids.last() != Some(&r.id) {
                ids.push(r.id);
            }
        }
        for id in ids {
            let Some(Slot::Pending(op, _)) = self.slot(id) else { continue };
            let res = match op {
                Op::Poll(fds) => Some(Ok(fds.iter().filter(|f| f.revents() != 0).count())),
                Op::Cfunc(w) => Some(w.finish()),
                // (another may have taken what was there: it goes on waiting)
                op => op.attempt(),
            };
            if let Some(r) = res {
                self.complete(id, r);
            }
        }
    }
}

/// How the descriptors are waited for.  A readiness engine reports `Ready`s; one of completions (io_uring) would call
/// `Slab::complete` itself.
pub trait Engine {
    fn submit(&mut self, id: Id, op: &Op);
    /// `op` ended, or is given up.
    fn retire(&mut self, id: Id, op: &Op);
    /// Sleeps until something is ready, `time` is over (None: never) or a signal is there.
    fn pump(&mut self, slab: &mut Slab, time: Option<Duration>, ready: &mut Vec<Ready>);
}

/// poll(2): the descriptors are collected from the slab each time.
#[derive(Default)]
struct PollEngine {
    fds: Vec<PollFd>,
    who: Vec<(Id, u32)>,
}

impl Engine for PollEngine {
    fn submit(&mut self, _: Id, _: &Op) {}
    fn retire(&mut self, _: Id, _: &Op) {}
    fn pump(&mut self, slab: &mut Slab, time: Option<Duration>, ready: &mut Vec<Ready>) {
        self.fds.clear();
        self.who.clear();
        for (id, op, _) in slab.pending() {
            for (i, fd, events) in op.interest() {
                self.fds.push(PollFd::new(fd, events));
                self.who.push((id, i));
            }
        }
        if signal_os::poll(&mut self.fds, time, false) > 0 {
            ready.extend(self.fds.iter().zip(&self.who).filter(|(f, _)| f.revents() != 0).map(|(f, &(id, index))| Ready { id, index, revents: f.revents() }));
        }
    }
}

pub struct Blop {
    slab: Slab,
    engine: Box<dyn Engine>,
}

impl Default for Blop {
    fn default() -> Self { Blop { slab: Slab::default(), engine: Box::new(PollEngine::default()) } }
}

impl Blop {
    /// Something here can end by itself: a descriptor, a deadline.
    pub(crate) fn has_hope(&self) -> bool { self.slab.fds != 0 || self.slab.timed != 0 }
    pub(crate) fn has_fds(&self) -> bool { self.slab.fds != 0 }
    pub(crate) fn next_deadline(&mut self) -> Option<Instant> { self.slab.first_deadline() }
    /// (for the watchdog)
    pub(crate) fn finished(&self, id: Id) -> bool { !self.slab.pending().any(|p| p.0 == id) }
    /// `id` waits, and its time ends.
    pub(crate) fn ends(&self, id: Id) -> bool { self.slab.pending().any(|p| p.0 == id && p.2.is_some()) }
    pub(crate) fn complete(&mut self, id: Id, r: Res) { self.slab.complete(id, r); }
    pub(crate) fn woken(&mut self) -> &mut Vec<u32> { &mut self.slab.woken }

    /// What is ready now, without sleeping: for a Thread that computes while others wait.
    pub(crate) fn look(&mut self) {
        let mut ready = Vec::new();
        self.engine.pump(&mut self.slab, Some(Duration::ZERO), &mut ready);
        self.slab.apply(&ready);
        self.slab.expire();
    }

    /// Sleeps until an operation can go on; its results are in the slab then.
    pub(crate) fn pump(&mut self) {
        let next = self.slab.first_deadline();
        let mut ready = Vec::new();
        self.engine.pump(&mut self.slab, next.map(|d| d.saturating_duration_since(Instant::now())), &mut ready);
        self.slab.apply(&ready);
        self.slab.expire();
    }
}

impl Vm<'_> {
    /// Before an IO closes `fd`.
    pub(crate) fn blop_cancel_fd(&mut self, fd: i32) {
        if let Some(b) = &mut self.blop {
            b.slab.cancel_fd(fd);
        }
    }

    /// Does `op`, waiting for as long as it takes, or until `deadline`: the operation back, and its result.
    ///
    /// Handlers of signals run meanwhile, in the frame whose registers end at `top` (Err: one raised; the operation is
    /// gone), but for a `Read` or a `Write`: EINTR.  So it is a GC point.
    pub(crate) fn blop_wait(&mut self, op: Op, deadline: Option<Instant>, top: usize) -> Result<(Op, Res)> {
        let moves = matches!(op, Op::Read { .. } | Op::Write { .. });
        self.blop_wait_or(op, deadline, moves, None, top)
    }

    /// `moves`: no handler runs here, whatever the operation is: EINTR.  `waiter`: the entry of `Threads::waiters` that
    /// another Thread ends it by.
    pub(crate) fn blop_wait_or(&mut self, mut op: Op, deadline: Option<Instant>, moves: bool, waiter: Option<u64>, top: usize) -> Result<(Op, Res)> {
        // Nothing is lost if an interrupt comes before a result that is there too.
        let first = matches!(op, Op::Timer | Op::Poll(_));
        let hard = self.wait_is_hard();
        if !hard && (interrupt::came() || self.int_waits()) {
            if moves {
                return Ok((op, Err(sys::EINTR)));
            }
            self.check_ints_blocking(top)?;
        }
        if let Some(r) = op.attempt() {
            return Ok((op, r));
        }
        let b = self.blop.get_or_insert_default();
        let id = b.slab.insert(op, deadline, self.threads.current() as u32);
        let Blop { slab, engine } = &mut **b;
        if let Some(Slot::Pending(op, _)) = slab.slot(id) {
            engine.submit(id, op);
        }
        if let Some(w) = waiter {
            self.wait_by(w, id);
        }
        let r = self.park(id, moves, hard, first, top);
        let Blop { slab, engine } = &mut **self.blop.as_mut().expect("made above");
        let (op, res) = slab.take(id);
        engine.retire(id, &op);
        if let Err(e) = r {
            if let (Op::Cfunc(w), Ok(v)) = (&op, res) {
                (w.undo)(v);
            }
            return Err(e);
        }
        Ok((op, if moves && res == Err(ECANCELED) { Err(sys::EINTR) } else { res }))
    }

    /// Until `id` is done, or (`moves`) an interrupt came; `hard`: no interrupt is looked at.  What is done wins over an
    /// interrupt that came too, which is seen at the next check; but not of a wait that moved nothing (`first`).
    fn park(&mut self, id: Id, moves: bool, hard: bool, first: bool, top: usize) -> Result<()> {
        loop {
            if first && !hard && !moves && self.int_waits() {
                self.check_ints_blocking(top)?;
            }
            if self.blop.as_mut().expect("an operation is in it").slab.done(id) {
                return Ok(());
            }
            if !hard && (interrupt::came() || self.int_waits()) {
                if moves {
                    return Ok(());
                }
                self.check_ints_blocking(top)?;
                // (a handler, or another Thread, may have ended it)
                continue;
            }
            let outer = self.threads.park(Some(id));
            self.thread_block();
            self.threads.park(outer);
        }
    }

    /// Until `f` gives something: it is asked when `fd` is readable, or without one again and again, with longer and
    /// longer pauses (1 to 20 ms).  After a signal it is asked before the handlers run, which may take what it is for
    /// (`trap(:CHLD) { Process.wait }`).
    pub(crate) fn blop_until<T>(&mut self, fd: Option<i32>, top: usize, mut f: impl FnMut(&mut Self) -> Result<Option<T>>) -> Result<T> {
        let mut pause = 1;
        loop {
            if let Some(r) = f(self)? {
                return Ok(r);
            }
            if interrupt::came() || self.int_waits() {
                self.check_ints_blocking(top)?;
                continue;
            }
            match fd {
                Some(fd) => _ = self.blop_wait_or(Op::poll1(fd, POLLIN), None, true, None, top)?,
                None => {
                    _ = self.blop_wait_or(Op::Timer, Some(Instant::now() + Duration::from_millis(pause)), true, None, top)?;
                    pause = (pause * 2).min(20);
                }
            }
        }
    }

    pub(crate) fn blop_retry<T>(&mut self, top: usize, f: impl FnMut(&mut Self) -> Result<Option<T>>) -> Result<T> { self.blop_until(None, top, f) }
}
