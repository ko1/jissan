//! Fiber, with CRuby's rules (cont.c): `resume` / `Fiber.yield` / `transfer` / `raise`.
//!
//! A fiber has an execution context of its own (`Ctx`: registers, frames, blocks, roots) and,
//! from its first run to its end, a native stack (fiber_os.rs): a switch trades both, so Rust
//! code that called Ruby (a builtin's block, `<=>`, `to_s`) is suspended with it
//! (docs/frames.md 8).  The context running is `Vm::ec`; the others are in the table here.
//!
//! GC (`Fibers::trace`, docs/gc.md "Fibers"): the root fiber, the one running and those
//! waiting in `resume` are roots; any other is traced (its context and block) only when its
//! Fiber object is reached, and released when it is not.  A suspended native stack is never
//! traced: Rust code keeps no heap value across a call (docs/gc.md), and a switch is a call.
//!
//! What goes through a switch (values, or an exception to raise there) is left in `Fibers`.

use crate::fiber_os::{self, Host, STACK_BYTES, Stack};
use crate::heap::Collector;
use crate::insn::intern;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Ctx, NO_BLOCK, Result, RubyError, Vm, err};

/// A nested `run` in a fiber raises SystemStackError this close to the end of its native stack
/// (for what Rust code uses past the check).
const NATIVE_MARGIN: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Created,
    /// It runs.
    Resumed,
    /// It waits: in `Fiber.yield`, `resume` or `transfer`.
    Suspended,
    Terminated,
    /// An entry with no fiber (its Fiber object was collected); `Fibers::free` has it.
    Free,
}

struct Fiber<'p> {
    /// Its context while it does not run (the one running has `Vm::ec`).
    ec: Ctx,
    /// From its first run until after its end.
    stack: Option<Stack<Vm<'p>>>,
    state: State,
    /// It left by `Fiber.yield` (so `resume`, not `transfer`, continues it).
    yielding: bool,
    /// The fiber that resumed it, and the one it resumed.
    prev: Option<usize>,
    resuming: Option<usize>,
    /// The Fiber object (nil: the root's until `Fiber.current` asks, or not allocated yet).
    obj: Value,
    /// Its block, as a Proc (nil once it has ended).
    block: Value,
    /// Its storage (`Fiber[]`): a Hash of its own, or nil (none yet).
    storage: Value,
    /// The Thread it belongs to (thread.rs), and its number: never given again (what owns a Mutex).
    thread: u32,
    /// The number of that Thread (its first fiber's; the index is given again when it ended).
    of: i64,
    serial: i64,
    /// A Thread runs on it (`Threads`), and the fiber that a Thread not running goes on in: roots.
    root: bool,
    parked: bool,
    /// `Thread#[]` of a fiber that is not its Thread's first: a Hash, or nil.
    locals: Value,
}

impl Fiber<'_> {
    fn new(state: State, block: Value) -> Self {
        Fiber { ec: Ctx::default(), stack: None, state, yielding: false, prev: None, resuming: None, obj: Value::NIL, block, storage: Value::NIL, thread: 0, of: 0, serial: 0, root: false, parked: false, locals: Value::NIL }
    }
}

pub(crate) struct Fibers<'p> {
    /// 0 is the root: what runs on the thread's own stack.  A Fiber object has its index.
    list: Vec<Fiber<'p>>,
    cur: usize,
    /// A fiber that ended: its stack is released by the next one to run (not on itself).
    zombie: Option<usize>,
    /// What the last switch passes: the arguments of `resume` / `Fiber.yield` / `transfer`, or
    /// the block's value; or the exception to raise in the fiber switched to.
    xfer: Vec<Value>,
    /// The last of `xfer` is the Hash of keywords, for a fiber that starts.
    xfer_kw: bool,
    xfer_err: Option<Box<RubyError>>,
    /// `xfer_err` is what ended a fiber, raised on in the one switched to.
    xfer_ended: bool,
    /// The entries of `list` that are `State::Free`, for the next `Fiber.new`.
    free: Vec<usize>,
    /// The last `Fiber::serial`.
    serial: i64,
}

impl Fibers<'_> {
    pub(crate) fn new() -> Self {
        // The root's context is `Vm::ec` while it runs; this one only takes its place.
        let root = Fiber { stack: Some(Stack::thread()), serial: 1, root: true, ..Fiber::new(State::Resumed, Value::NIL) };
        Fibers { list: vec![root], cur: 0, zombie: None, xfer: Vec::new(), xfer_kw: false, xfer_err: None, xfer_ended: false, free: Vec::new(), serial: 1 }
    }

    /// Drops every fiber but the root (which must be running): their suspended code never runs.
    pub(crate) fn reset(&mut self) {
        assert_eq!(self.cur, 0, "the script ended in a fiber");
        self.list.truncate(1);
        self.list[0].resuming = None;
        self.list[0].obj = Value::NIL;
        self.zombie = None;
        self.xfer.clear();
        self.xfer_err = None;
        self.free.clear();
    }

    /// The index of the fiber running.
    pub(crate) fn current(&self) -> usize { self.cur }

    /// The number of the fiber running.
    pub(crate) fn serial(&self) -> i64 { self.list[self.cur].serial }
    pub(crate) fn last_serial(&self) -> i64 { self.serial }
    /// The Thread of the fiber `i`.
    pub(crate) fn thread_of(&self, i: usize) -> usize { self.list[i].thread as usize }
    /// `Thread#[]` of the fiber `i`; None: it is its Thread's first, whose are in the Thread object.
    pub(crate) fn locals(&mut self, i: usize) -> Option<&mut Value> { Some(&mut self.list[i]).filter(|f| !f.root).map(|f| &mut f.locals) }
    pub(crate) fn storage(&self, i: usize) -> Value { self.list[i].storage }
    pub(crate) fn set_storage(&mut self, i: usize, v: Value) { self.list[i].storage = v; }
    /// A context that does not run.
    pub(crate) fn context(&mut self, i: usize) -> &mut Ctx { &mut self.list[i].ec }

    /// The entry `i` has a fiber (a Fiber object may refer to it).
    pub(crate) fn is_live(&self, i: usize) -> bool { self.list[i].state != State::Free }

    /// A new entry (Created) for a fiber with the block `block`; its object is set after.
    fn add(&mut self, block: Value) -> usize {
        self.serial += 1;
        let f = Fiber { thread: self.list[self.cur].thread, of: self.list[self.cur].of, serial: self.serial, ..Fiber::new(State::Created, block) };
        match self.free.pop() {
            Some(i) => {
                self.list[i] = f;
                i
            }
            None => {
                self.list.push(f);
                self.list.len() - 1
            }
        }
    }

    /// The fiber `i` is a root whether its Fiber object is reached or not: the root fiber, the
    /// one running, one that waits in `resume` (`resuming`) or was resumed (`prev`: something
    /// switches back to it without its object), and one whose object is not allocated yet.
    fn is_root(&self, i: usize) -> bool {
        let f = &self.list[i];
        f.root || f.parked || i == self.cur || f.prev.is_some() || f.resuming.is_some() || (f.obj == Value::NIL && f.state != State::Free)
    }

    // The GC's last step before `Heap::finish`, after every other root is forwarded: traces the
    // roots of the table (`trace_roots`), then the context and block of each fiber whose Fiber
    // object the collection has reached, until a pass reaches no more (`trace_reached`, a pass
    // per link of a chain of fibers that refer to each other only from their contexts); releases
    // the others (`release`: their suspended code never runs, as CRuby: no `ensure`).

    /// The first step: the roots of the table.  What has been traced, by index.
    pub(crate) fn trace_roots(&mut self, c: &mut Collector) -> Vec<bool> {
        self.xfer.iter_mut().for_each(|v| c.forward(v));
        let mut traced = vec![false; self.list.len()];
        for i in 0..self.list.len() {
            if self.is_root(i) {
                traced[i] = true;
                self.trace_one(i, c);
            }
        }
        traced
    }

    /// One pass (after a drain): traces each fiber whose object has been reached.
    /// Whether it traced one.
    pub(crate) fn trace_reached(&mut self, c: &mut Collector, traced: &mut [bool]) -> bool {
        let mut more = false;
        for i in 0..self.list.len() {
            if !traced[i] && c.reached(self.list[i].obj) {
                traced[i] = true;
                self.trace_one(i, c);
                more = true;
            }
        }
        more
    }

    /// The last step: releases the fibers not traced.  Whether it released one.
    pub(crate) fn release(&mut self, traced: &[bool]) -> bool {
        let mut freed = false;
        for (i, &t) in traced.iter().enumerate() {
            let f = &mut self.list[i];
            if !t && f.state != State::Free {
                debug_assert!(self.zombie != Some(i), "a fiber released before its stack was");
                // Its native stack goes back to the pool; the Rust values on it are not dropped.
                *f = Fiber::new(State::Free, Value::NIL);
                self.free.push(i);
                freed = true;
            }
        }
        freed
    }

    /// The contexts of the fibers that are not released (not the one running: `Vm::ec`).
    pub(crate) fn contexts(&self) -> impl Iterator<Item = &Ctx> { self.list.iter().filter(|f| f.state != State::Free).map(|f| &f.ec) }

    /// The same with their numbers (locals.rs).
    pub(crate) fn numbered(&self) -> impl Iterator<Item = (usize, &Ctx)> { self.list.iter().enumerate().filter(|(_, f)| f.state != State::Free).map(|(i, f)| (i, &f.ec)) }
    pub(crate) fn numbered_mut(&mut self, i: usize) -> Option<&mut Ctx> { self.list.get_mut(i).filter(|f| f.state != State::Free).map(|f| &mut f.ec) }

    pub(crate) fn contexts_mut(&mut self) -> impl Iterator<Item = &mut Ctx> { self.list.iter_mut().filter(|f| f.state != State::Free).map(|f| &mut f.ec) }

    fn trace_one(&mut self, i: usize, c: &mut Collector) {
        let f = &mut self.list[i];
        f.ec.forward_roots(c);
        if let Some(s) = &f.stack {
            f.ec.cext.trace(c, Some(s.suspended_at()));
        }
        c.forward(&mut f.obj);
        c.forward(&mut f.block);
        c.forward(&mut f.storage);
        c.forward(&mut f.locals);
    }
}

impl<'p> Host for Vm<'p> {
    fn stack(&mut self, i: usize) -> &mut Stack<Self> { self.fibers.list[i].stack.as_mut().expect("a fiber without a native stack") }

    /// The first thing on a fiber's native stack: calls its block with what `resume` passed,
    /// and gives its value (or its exception) to the fiber that resumed it.
    fn fiber_main(&mut self) -> ! {
        self.fiber_reap();
        let me = self.fibers.cur;
        if self.fibers.list[me].root {
            self.thread_main()
        }
        debug_assert!(self.fibers.xfer_err.is_none(), "an exception passed to a fiber that has not run");
        // Nothing that owns memory is left in this frame at the last switch: it never returns.
        let r = {
            let args = std::mem::take(&mut self.fibers.xfer);
            // The block's own `$~`, not that of the method it was made in (CRuby's `root_svar`).
            self.ec.root_home = self.proc_data(self.fibers.list[me].block).map_or(0, |p| p.home);
            self.ec.root_match = self.next_frame();
            let kw = std::mem::take(&mut self.fibers.xfer_kw);
            self.call_proc_with(self.fibers.list[me].block, &args, kw, NO_BLOCK, 0)
        };
        let r = match r {
            Err(e) if e.jump.is_some_and(|j| j.kind == crate::heap::JumpKind::Kill && j.tag == self.fibers.list[me].serial as usize) => Ok(Value::NIL),
            // `break` or `return` out of the block: there is nothing to leave.  (A kill ends its Thread: it goes on.)
            Err(e) if e.jump.is_some_and(|j| j.kind != crate::heap::JumpKind::Kill) => err(ClassId::LOCAL_JUMP_ERROR, e.msg),
            r => r,
        };
        let f = &mut self.fibers.list[me];
        // The object stays: the entry goes when the object does (`trace`).
        (f.state, f.block) = (State::Terminated, Value::NIL);
        // CRuby's return_fiber(true): the fiber that resumed it, or (it was transferred to)
        // the one the root's chain of resumes ends at.
        let to = match f.prev.take() {
            Some(prev) => {
                self.fibers.list[prev].resuming = None;
                prev
            }
            None => {
                let mut to = self.thread_root();
                while let Some(r) = self.fibers.list[to].resuming {
                    to = r;
                }
                to
            }
        };
        match r {
            Ok(v) => self.fibers.xfer.push(v),
            Err(e) => (self.fibers.xfer_err, self.fibers.xfer_ended) = (Some(e), true),
        }
        self.fibers.zombie = Some(me);
        self.fiber_switch_raw(to);
        unreachable!("a fiber that ended was switched to")
    }
}

impl Vm<'_> {
    /// Releases the native stack and the context of the fiber that ended before this one ran.
    fn fiber_reap(&mut self) {
        if let Some(z) = self.fibers.zombie.take() {
            let f = &mut self.fibers.list[z];
            (f.stack, f.ec) = (None, Ctx::default());
            // (a Thread's: no object may be there that would release it)
            (f.root, f.parked) = (false, false);
            if f.obj == Value::NIL {
                *f = Fiber::new(State::Free, Value::NIL);
                self.fibers.free.push(z);
            }
        }
    }

    /// The fiber of a new Thread `t` that runs `block`, with a stack.  None: no memory for one.
    pub(crate) fn fiber_for_thread(&mut self, t: usize, block: Value) -> Option<usize> {
        let i = self.fibers.add(block);
        let f = &mut self.fibers.list[i];
        (f.root, f.thread, f.of) = (true, t as u32, f.serial);
        if self.fiber_start(i).is_err() {
            self.fibers.list[i] = Fiber::new(State::Free, Value::NIL);
            self.fibers.free.push(i);
            return None;
        }
        Some(i)
    }

    /// The fiber of the Thread that ends, on it: its stack goes when another runs.
    pub(crate) fn fiber_end_thread(&mut self) {
        let me = self.fibers.cur;
        let f = &mut self.fibers.list[me];
        (f.state, f.block, f.locals) = (State::Terminated, Value::NIL, Value::NIL);
        self.fibers.zombie = Some(me);
    }

    pub(crate) fn fiber_block(&self) -> Value { self.fibers.list[self.fibers.cur].block }

    /// Another Thread goes on, in its fiber `to`: the states of the fibers stay (a fiber that runs in its Thread is
    /// `Resumed` while another Thread runs).  It returns when a Thread switches back.
    pub(crate) fn fiber_switch_thread(&mut self, to: usize) {
        let from = self.fibers.cur;
        self.fibers.list[from].parked = true;
        let f = &mut self.fibers.list[to];
        (f.parked, f.state) = (false, State::Resumed);
        // Machine code of `from` goes on with the addresses it has (docs/jit.md 3.2).
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        let stacks = self.ec.stacks();
        self.fiber_trade(from, to);
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        assert!(stacks == self.ec.stacks(), "the stacks of a context moved while another Thread ran");
        self.fiber_reap();
    }

    /// Gives the fiber `i` a native stack, if it has not run yet.
    fn fiber_start(&mut self, i: usize) -> Result<()> {
        let f = &mut self.fibers.list[i];
        if f.state == State::Created && f.stack.is_none() {
            let Some(stack) = Stack::new() else { return err(ClassId::FIBER_ERROR, "can't alloc machine stack to fiber") };
            f.ec = Ctx::on_stack(stack.top(), STACK_BYTES - NATIVE_MARGIN);
            f.stack = Some(stack);
        }
        Ok(())
    }

    /// Leaves the fiber running for `to` (which has a native stack): the contexts and the
    /// native stacks trade places.  It returns when something switches back.
    fn fiber_switch_raw(&mut self, to: usize) {
        let from = self.fibers.cur;
        let f = &mut self.fibers.list[from];
        if f.state == State::Resumed {
            f.state = State::Suspended;
        }
        self.fibers.list[to].state = State::Resumed;
        self.fiber_trade(from, to);
    }

    /// The contexts and the native stacks trade places.
    fn fiber_trade(&mut self, from: usize, to: usize) {
        self.signals_leave_context();
        let next = std::mem::take(&mut self.fibers.list[to].ec);
        self.fibers.list[from].ec = std::mem::replace(&mut self.ec, next);
        self.fibers.cur = to;
        self.signals_enter_context();
        crate::cext::around_switch(self, |vm| fiber_os::switch(vm, from, to));
    }

    /// `fiber_switch_raw`, passing `args` (or raising `exc` there); its value is what the
    /// switch back passes, or the exception it raises here.
    fn fiber_switch(&mut self, to: usize, args: Vec<Value>, mut exc: Option<Box<RubyError>>) -> Result {
        // `Fiber#raise`: the cause is `$!` here, not there.
        if let Some(e) = &mut exc {
            self.cause_here(e);
        }
        (self.fibers.xfer, self.fibers.xfer_err) = (args, exc);
        self.fiber_switch_raw(to);
        self.fiber_reap();
        if let Some(mut e) = self.fibers.xfer_err.take() {
            if std::mem::take(&mut self.fibers.xfer_ended) {
                self.cause_here(&mut e);
            }
            return Err(e);
        }
        let args = std::mem::take(&mut self.fibers.xfer);
        Ok(self.passed(args))
    }

    /// The value of several passed (CRuby's make_passing_arg): nil, the one, or an Array.
    fn passed(&mut self, mut args: Vec<Value>) -> Value {
        match args.len() {
            0 => Value::NIL,
            1 => args.pop().unwrap(),
            _ => self.new_array(args),
        }
    }

    /// `Fiber#resume` (CRuby's fiber_resume_kw).
    fn fiber_resume(&mut self, i: usize, args: Vec<Value>, mut exc: Option<Box<RubyError>>) -> Result {
        // `Fiber#raise`: the cause is `$!` here, not there.
        if let Some(e) = &mut exc {
            self.cause_here(e);
        }
        let cur = self.fibers.cur;
        let f = &self.fibers.list[i];
        let refused = match f.state {
            State::Created if exc.is_some() => Some("cannot raise exception on unborn fiber"),
            State::Created if f.block == Value::NIL && i != 0 => Some("uninitialized fiber"),
            State::Terminated => Some("attempt to resume a terminated fiber"),
            _ if i == cur => Some("attempt to resume the current fiber"),
            _ if f.prev.is_some() => Some("attempt to resume a resumed fiber (double resume)"),
            _ if f.resuming.is_some() => Some("attempt to resume a resuming fiber"),
            State::Suspended if !f.yielding => Some("attempt to resume a transferring fiber"),
            _ => None,
        };
        if let Some(msg) = refused {
            return err(ClassId::FIBER_ERROR, msg);
        }
        self.fiber_of_this_thread(i)?;
        self.fiber_start(i)?;
        let f = &mut self.fibers.list[i];
        (f.prev, f.yielding) = (Some(cur), false);
        self.fibers.list[cur].resuming = Some(i);
        self.fiber_switch(i, args, exc)
    }

    /// `Fiber.yield`: back to the fiber that resumed this one (CRuby's return_fiber(false)).
    fn fiber_yield(&mut self, args: Vec<Value>) -> Result {
        let cur = self.fibers.cur;
        let Some(prev) = self.fibers.list[cur].prev.take() else { return err(ClassId::FIBER_ERROR, "attempt to yield on a not resumed fiber") };
        self.fibers.list[prev].resuming = None;
        self.fibers.list[cur].yielding = true;
        self.fiber_switch(prev, args, None)
    }

    fn fiber_of_this_thread(&self, i: usize) -> Result<()> {
        if self.fibers.list[i].of == self.fibers.list[self.fibers.cur].of { Ok(()) } else { err(ClassId::FIBER_ERROR, "fiber called across threads") }
    }

    /// `Fiber#transfer` (CRuby's fiber_transfer_kw).
    fn fiber_transfer(&mut self, i: usize, args: Vec<Value>, mut exc: Option<Box<RubyError>>) -> Result {
        // `Fiber#raise`: the cause is `$!` here, not there.
        if let Some(e) = &mut exc {
            self.cause_here(e);
        }
        let f = &self.fibers.list[i];
        if f.resuming.is_some() {
            return err(ClassId::FIBER_ERROR, "attempt to transfer to a resuming fiber");
        }
        if f.yielding {
            return err(ClassId::FIBER_ERROR, "attempt to transfer to a yielding fiber");
        }
        if i == self.fibers.cur {
            return match exc {
                Some(e) => Err(e),
                None => Ok(self.passed(args)),
            };
        }
        if f.state == State::Terminated {
            return err(ClassId::FIBER_ERROR, "dead fiber called");
        }
        self.fiber_of_this_thread(i)?;
        self.fiber_start(i)?;
        self.fiber_switch(i, args, exc)
    }

    /// `Fiber#raise` (CRuby's fiber_raise): in the fiber `i`, or in the one its resumes end at.
    fn fiber_raise(&mut self, mut i: usize, e: Box<RubyError>) -> Result {
        while let Some(r) = self.fibers.list[i].resuming {
            i = r;
        }
        let f = &self.fibers.list[i];
        if i == self.fibers.cur {
            Err(e)
        } else if f.state == State::Suspended && !f.yielding {
            self.fiber_transfer(i, Vec::new(), Some(e))
        } else {
            self.fiber_resume(i, Vec::new(), Some(e))
        }
    }

    /// The index of the Fiber `v`.
    fn fiber_index(&self, v: Value) -> usize {
        self.heap.fiber(v).expect("not a Fiber") as usize
    }
}

pub fn define(vm: &mut Vm) {
    let meta = vm.classes[ClassId::FIBER.0 as usize].meta.unwrap();
    // `blocking:` is not looked at.  `storage:` true (the default) copies the storage of the fiber that makes it,
    // nil gives it none, a Hash is copied.
    vm.def(meta, "new", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        // In the table (a root while its object is nil) before the object is allocated.
        let i = vm.fibers.add(Value::NIL);
        let obj = vm.new_fiber(c, i as u32);
        vm.fibers.list[i].obj = obj;
        let at = vm.push_root(obj);
        let r = if c == ClassId::FIBER {
            fiber_init(vm, &a, i)
        } else {
            let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
            vm.send_kw(obj, intern("initialize"), &args, a.blk, a.kw, a.top()).map(|_| ())
        };
        vm.ec.roots.truncate(at);
        r?;
        Ok(vm.fibers.list[i].obj)
    });
    vm.def_private(ClassId::FIBER, "initialize", -1, |vm, a| {
        let i = vm.fiber_index(vm.recv(&a));
        fiber_init(vm, &a, i)?;
        Ok(vm.recv(&a))
    });
    fn fiber_init(vm: &mut Vm, a: &crate::vm::Args, i: usize) -> Result<()> {
        if a.blk == NO_BLOCK {
            return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
        }
        let want = Value::symbol(intern("storage"));
        let given = if a.kw { vm.hash(vm.arg(a, a.argc - 1)).and_then(|h| h.pairs().find(|&(k, _)| k == want).map(|(_, v)| v)) } else { None };
        // (a Hash passed as storage is copied after the block's Proc is made: it is read again then)
        if let Some(x) = given && x != Value::TRUE && x != Value::NIL {
            let Some(h) = vm.hash(x) else { return err(ClassId::TYPE_ERROR, "storage must be a hash") };
            if let Some((k, _)) = h.pairs().find(|(k, _)| !matches!(k.kind(), Kind::Symbol(_))) {
                let name = vm.class_name(vm.class_of(k));
                return err(ClassId::TYPE_ERROR, format!("wrong argument type {name} (expected Symbol)"));
            }
        }
        let block = vm.block_to_proc(a.blk);
        vm.fibers.list[i].block = block;
        let given = if a.kw { vm.hash(vm.arg(a, a.argc - 1)).and_then(|h| h.pairs().find(|&(k, _)| k == want).map(|(_, v)| v)) } else { None };
        let from = match given {
            Some(x) if x == Value::NIL => Value::NIL,
            Some(x) if x != Value::TRUE => x,
            _ => vm.fibers.list[vm.fibers.cur].storage,
        };
        if from != Value::NIL {
            let h = vm.hash(from).unwrap().clone();
            let copy = vm.new_external(ClassId::HASH, h);
            vm.fibers.list[i].storage = copy;
        }
        Ok(())
    }
    // __fiber_storage(fiber): its Hash, or nil; __fiber_set_storage(fiber, hash_or_nil).
    vm.def_private(ClassId::KERNEL, "__fiber_storage", 1, |vm, a| Ok(vm.fibers.list[vm.fiber_index(vm.arg(&a, 0))].storage));
    vm.def_private(ClassId::KERNEL, "__fiber_set_storage", 2, |vm, a| {
        let i = vm.fiber_index(vm.arg(&a, 0));
        vm.fibers.list[i].storage = vm.arg(&a, 1);
        Ok(Value::NIL)
    });
    vm.def(meta, "yield", -1, |vm, a| {
        let args = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.fiber_yield(args)
    });
    vm.def(meta, "current", 0, |vm, _| {
        let cur = vm.fibers.cur;
        if vm.fibers.list[cur].obj == Value::NIL {
            // The root's, made when first asked for.
            let obj = vm.new_fiber(ClassId::FIBER, cur as u32);
            vm.fibers.list[cur].obj = obj;
        }
        Ok(vm.fibers.list[cur].obj)
    });

    let class = ClassId::FIBER;
    vm.def(class, "resume", -1, |vm, a| {
        let args = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.fibers.xfer_kw = a.kw;
        let r = vm.fiber_resume(vm.fiber_index(vm.recv(&a)), args, None);
        vm.fibers.xfer_kw = false;
        r
    });
    vm.def(class, "transfer", -1, |vm, a| {
        let args = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.fibers.xfer_kw = a.kw;
        let r = vm.fiber_transfer(vm.fiber_index(vm.recv(&a)), args, None);
        vm.fibers.xfer_kw = false;
        r
    });
    vm.def(class, "alive?", 0, |vm, a| Ok(Value::bool(vm.fibers.list[vm.fiber_index(vm.recv(&a))].state != State::Terminated)));
    // It ends: its `ensure`s run.
    vm.def(class, "kill", 0, |vm, a| {
        let i = vm.fiber_index(vm.recv(&a));
        let f = &mut vm.fibers.list[i];
        match f.state {
            // (as CRuby)
            State::Terminated => return Ok(Value::FALSE),
            State::Created => (f.state, f.block) = (State::Terminated, Value::NIL),
            _ => {
                let tag = f.serial as usize;
                vm.fiber_raise(i, crate::vm::kill_fiber(tag))?;
            }
        }
        Ok(vm.recv(&a))
    });
    // The exception is what Kernel#raise makes of the arguments; its backtrace is where the
    // fiber is suspended.
    vm.def(class, "raise", -1, |vm, a| {
        let e = crate::vm::thread::raised(vm, &a)?;
        vm.fiber_raise(vm.fiber_index(vm.recv(&a)), e)
    });
}
