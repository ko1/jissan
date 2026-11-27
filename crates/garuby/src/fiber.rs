//! Fiber, with CRuby's rules (cont.c): `resume` / `Fiber.yield` / `transfer` / `raise`.
//!
//! A fiber has an execution context of its own (`Ctx`: registers, frames, blocks, roots) and,
//! from its first run to its end, a native stack (fiber_os.rs): a switch trades both, so Rust
//! code that called Ruby (a builtin's block, `<=>`, `to_s`) is suspended with it
//! (docs/frames.md 8).  The context running is `Vm::ec`; the others are in the table here.
//!
//! GC: the contexts in the table are roots (`Vm::collect`), as the block and the object of each
//! fiber that has not ended.  A suspended native stack is not: Rust code keeps no heap value
//! across a call (docs/gc.md), and a switch is a call.  A fiber that has not ended is never
//! collected (docs/frames.md 8.3).
//!
//! What goes through a switch (values, or an exception to raise there) is left in `Fibers`.

use crate::fiber_os::{self, Host, STACK_BYTES, Stack};
use crate::heap::{Body, Object};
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
    /// The Fiber object (nil: the root's until `Fiber.current` asks, or it has ended).
    obj: Value,
    /// Its block, as a Proc.
    block: Value,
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
    xfer_err: Option<Box<RubyError>>,
}

impl Fibers<'_> {
    pub(crate) fn new() -> Self {
        let root = Fiber { ec: Ctx::default(), stack: Some(Stack::thread()), state: State::Resumed, yielding: false, prev: None, resuming: None, obj: Value::NIL, block: Value::NIL };
        Fibers { list: vec![root], cur: 0, zombie: None, xfer: Vec::new(), xfer_err: None }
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
    }

    /// The index of the fiber running.
    pub(crate) fn current(&self) -> usize { self.cur }

    /// The contexts that do not run.
    pub(crate) fn contexts(&mut self) -> impl Iterator<Item = &mut Ctx> { self.list.iter_mut().map(|f| &mut f.ec) }

    /// The heap values of the table (not those of the contexts).
    pub(crate) fn each_root(&mut self, mut f: impl FnMut(&mut Value)) {
        for fiber in &mut self.list {
            f(&mut fiber.obj);
            f(&mut fiber.block);
        }
        self.xfer.iter_mut().for_each(f);
    }
}

impl<'p> Host for Vm<'p> {
    fn stack(&mut self, i: usize) -> &mut Stack<Self> { self.fibers.list[i].stack.as_mut().expect("a fiber without a native stack") }

    /// The first thing on a fiber's native stack: calls its block with what `resume` passed,
    /// and gives its value (or its exception) to the fiber that resumed it.
    fn fiber_main(&mut self) -> ! {
        self.fiber_reap();
        let me = self.fibers.cur;
        debug_assert!(self.fibers.xfer_err.is_none(), "an exception passed to a fiber that has not run");
        // Nothing that owns memory is left in this frame at the last switch: it never returns.
        let r = {
            let args = std::mem::take(&mut self.fibers.xfer);
            self.call_proc_with(self.fibers.list[me].block, &args, false, NO_BLOCK, 0)
        };
        let r = match r {
            // `break` or `return` out of the block: there is nothing to leave.
            Err(e) if e.jump.is_some() => err(ClassId::LOCAL_JUMP_ERROR, e.msg),
            r => r,
        };
        let f = &mut self.fibers.list[me];
        (f.state, f.obj, f.block) = (State::Terminated, Value::NIL, Value::NIL);
        // CRuby's return_fiber(true): the fiber that resumed it, or (it was transferred to)
        // the one the root's chain of resumes ends at.
        let to = match f.prev.take() {
            Some(prev) => {
                self.fibers.list[prev].resuming = None;
                prev
            }
            None => {
                let mut to = 0;
                while let Some(r) = self.fibers.list[to].resuming {
                    to = r;
                }
                to
            }
        };
        match r {
            Ok(v) => self.fibers.xfer.push(v),
            Err(e) => self.fibers.xfer_err = Some(e),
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
        }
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
        let next = std::mem::take(&mut self.fibers.list[to].ec);
        self.fibers.list[from].ec = std::mem::replace(&mut self.ec, next);
        self.fibers.cur = to;
        fiber_os::switch(self, from, to);
    }

    /// `fiber_switch_raw`, passing `args` (or raising `exc` there); its value is what the
    /// switch back passes, or the exception it raises here.
    fn fiber_switch(&mut self, to: usize, args: Vec<Value>, exc: Option<Box<RubyError>>) -> Result {
        (self.fibers.xfer, self.fibers.xfer_err) = (args, exc);
        self.fiber_switch_raw(to);
        self.fiber_reap();
        if let Some(e) = self.fibers.xfer_err.take() {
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
    fn fiber_resume(&mut self, i: usize, args: Vec<Value>, exc: Option<Box<RubyError>>) -> Result {
        let cur = self.fibers.cur;
        let f = &self.fibers.list[i];
        let refused = match f.state {
            State::Created if exc.is_some() => Some("cannot raise exception on unborn fiber"),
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

    /// `Fiber#transfer` (CRuby's fiber_transfer_kw).
    fn fiber_transfer(&mut self, i: usize, args: Vec<Value>, exc: Option<Box<RubyError>>) -> Result {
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
        match self.heap_body(v) {
            Some(Body::Fiber(i)) => *i as usize,
            _ => unreachable!("not a Fiber"),
        }
    }
}

pub fn define(vm: &mut Vm) {
    let meta = vm.classes[ClassId::FIBER.0 as usize].meta.unwrap();
    // Its arguments (`blocking:`, `storage:`) are not looked at.
    vm.def(meta, "new", -1, |vm, a| {
        if a.blk == NO_BLOCK {
            return err(ClassId::ARGUMENT_ERROR, "tried to create Proc object without a block");
        }
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let block = vm.block_to_proc(a.blk);
        // In the table (a root) before the object is allocated.
        let i = vm.fibers.list.len();
        vm.fibers.list.push(Fiber { ec: Ctx::default(), stack: None, state: State::Created, yielding: false, prev: None, resuming: None, obj: Value::NIL, block });
        let obj = vm.alloc(Object::new(c, Body::Fiber(i as u32)));
        vm.fibers.list[i].obj = obj;
        Ok(obj)
    });
    vm.def(meta, "yield", -1, |vm, a| {
        let args = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.fiber_yield(args)
    });
    vm.def(meta, "current", 0, |vm, _| {
        let cur = vm.fibers.cur;
        if vm.fibers.list[cur].obj == Value::NIL {
            // The root's, made when first asked for.
            let obj = vm.alloc(Object::new(ClassId::FIBER, Body::Fiber(cur as u32)));
            vm.fibers.list[cur].obj = obj;
        }
        Ok(vm.fibers.list[cur].obj)
    });

    let class = ClassId::FIBER;
    vm.def(class, "resume", -1, |vm, a| {
        let args = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.fiber_resume(vm.fiber_index(vm.recv(&a)), args, None)
    });
    vm.def(class, "transfer", -1, |vm, a| {
        let args = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.fiber_transfer(vm.fiber_index(vm.recv(&a)), args, None)
    });
    vm.def(class, "alive?", 0, |vm, a| Ok(Value::bool(vm.fibers.list[vm.fiber_index(vm.recv(&a))].state != State::Terminated)));
    // The exception is what Kernel#raise makes of the arguments; its backtrace is where the
    // fiber is suspended.
    vm.def(class, "raise", -1, |vm, a| {
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        let mut e = match vm.send(vm.main, intern("raise"), &args, a.top()) {
            Err(e) => e,
            Ok(_) => unreachable!("Kernel#raise returned"),
        };
        e.clear_backtrace();
        vm.fiber_raise(vm.fiber_index(vm.recv(&a)), e)
    });
}
