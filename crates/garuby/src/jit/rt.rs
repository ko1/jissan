//! What machine code calls, and the way into it (docs/jit.md 3.3–3.5).  Safe bodies: the
//! `extern` entries that take the VM as a raw pointer are in `jit/enter.rs`.
//!
//! A submodule of `vm` (not of `jit`): `jit_op` is the interpreter's code for one op.
//!
//! A body returns the value its frame returns, or `CONT`: the interpreter goes on with the
//! frame on top of `frames`, at its pc (a side exit set it), or `EXC`: `Vm::jit_err` is on its
//! way, the frame's pc is after the op that raised.

use super::*;
use crate::jit::kassan::{Callee, Leaf, RecvGuard};
use crate::jit::{CONT, EXC, Entry, Layout, MISS, NO_CELL, NO_CHAIN, SYM_SENDS, SymSend, enter};

/// A builtin's calls of its block, one argument each (`Vm::block_call`, docs/jit.md 5.13).  No
/// value of the heap is kept: `self` and the environment are read from the block at each call.
pub(crate) struct BlockCall<'p> {
    /// The block's function, if its body is called at once.
    code: Option<CodeRef<'p>>,
    func: FuncId,
    /// Its `enter` op's number when this was made: the body is `body` while the op is that.
    enter: u32,
    /// The block takes the argument (else it has no parameter).
    takes: bool,
    /// The function's frame is more than 8 registers.
    big: bool,
    nregs: u32,
    body: usize,
    /// The frame stack's length at the calls.
    depth: usize,
    top: usize,
    /// `Ctx::sp` and `Ctx::jit_limit` (0: as it is) while the body runs.
    sp: usize,
    limit: usize,
    /// The bodies made when this was.
    seen: usize,
}

impl<'p> Vm<'p> {
    /// `Op::Enter` of a compiled function: runs the frame on top in its machine code.  As `slow_op`: true, `run`
    /// continues with the frame on top.
    #[inline(never)]
    pub(crate) fn enter_jit(&mut self, entry: usize) -> Result<bool> {
        // A body that calls natively, or assumes `self`'s class, has `ENTER_CALLS` in its
        // number: past the entries' end, so that the others pay nothing for the test.
        let Some(&entry) = self.jit.entries.get(entry) else { return self.enter_jit_calls(entry & !(crate::code::ENTER_CALLS as usize)) };
        self.jit.ran[0] += 1;
        let n = self.ec.frames.len();
        let base = self.ec.frames[n - 1].base as usize;
        debug_assert!(self.ec.regs.as_ptr() == self.ec.regs_base && self.ec.frames.as_ptr() == self.ec.frames_base);
        let regs = self.ec.regs[base..].as_ptr() as usize;
        let frame = self.ec.frames[n - 1..].as_ptr() as usize;
        match enter::call(self, entry.body, regs, frame) {
            CONT => Ok(true),
            EXC => Err(self.jit_err.take().expect("EXC without an exception")),
            x => {
                // What `Op::Return` does.  The frame on top is the one entered: a body
                // returns a value only from its own frame.
                let x = Value::from_raw(x);
                let f = &mut self.ec.frames[n - 1];
                if f.flags & (ENTRY | PUSHED) == 0 {
                    let dst = f.dst as usize;
                    self.ec.frames.truncate(n - 1);
                    self.ec.regs[dst] = x;
                } else {
                    // `run` leaves such a frame itself: at a `return` op of the code.
                    f.pc = entry.ret.0;
                    self.ec.regs[base + entry.ret.1 as usize] = x;
                }
                Ok(true)
            }
        }
    }

    /// `enter_jit` of a body that calls natively or assumes `self`'s class (docs/jit.md 3.3):
    /// `self` must be of that class (else the frame is the interpreter's, and the function's
    /// next body assumes none); the limit of native calls is set for this frame's place in
    /// the stacks; and when the body returns, the frames above this one are gone whatever
    /// the frame stack's length says (machine code pushes and pops without it).
    #[inline(never)]
    fn enter_jit_calls(&mut self, at: usize) -> Result<bool> {
        let entry = self.jit.entries[at];
        self.jit.ran[0] += 1;
        let n = self.ec.frames.len();
        let base = self.ec.frames[n - 1].base as usize;
        let Some(r) = self.jit_call_calls(at, n, base) else { return Ok(false) };
        match r {
            CONT => Ok(true),
            EXC => Err(self.jit_err.take().expect("EXC without an exception")),
            x => {
                // As `enter_jit`, once the frame is on top for `frames` too.
                self.ec.frames.truncate(n);
                let x = Value::from_raw(x);
                let f = &mut self.ec.frames[n - 1];
                if f.flags & (ENTRY | PUSHED) == 0 {
                    let dst = f.dst as usize;
                    self.ec.frames.truncate(n - 1);
                    self.ec.regs[dst] = x;
                } else {
                    f.pc = entry.ret.0;
                    self.ec.regs[base + entry.ret.1 as usize] = x;
                }
                Ok(true)
            }
        }
    }

    /// The call of the body `at`, which calls natively or assumes `self`'s class, for frame
    /// `n - 1` (on top).  None: `self` is of another class, and the body is retired.
    #[inline(always)]
    fn jit_call_calls(&mut self, at: usize, n: usize, base: usize) -> Option<u64> {
        if let Some(class) = self.jit.info[at].self_class && self.class_of(self.ec.regs[base]).0 != class {
            self.jit_class_miss(at);
            return None;
        }
        // Room for some calls (not an error if there is none: the calls go the slow way).
        let sp = self.ec.sp;
        let _ = self.reserve(sp + NATIVE_ROOM);
        // The callee of a native call from frame `c` (a frame of at most `SMALL_FRAME`
        // registers, as every frame between) ends below `sp + SMALL_FRAME * (c + 2 - n)`.
        let most = (n - 1 + (self.ec.regs.len() - sp) / SMALL_FRAME).min(MAX_FRAMES - 1);
        let outer = self.set_jit_limit(self.ec.frames_base as usize + most * size_of::<Frame>());
        let regs = self.ec.regs[base..].as_ptr() as usize;
        let frame = self.ec.frames[n - 1..].as_ptr() as usize;
        let r = enter::call(self, self.jit.entries[at].body, regs, frame);
        self.set_jit_limit(outer);
        Some(r)
    }

    /// `run` when machine code exists: a frame at its start (one just pushed, `ENTRY`) whose
    /// function has a body runs in it, called from here as machine code calls a callee
    /// (`NATIVE`: the body returns the frame's value or `EXC`, and `jit_leave` finishes a
    /// frame that leaves its body).  No `run` loop, no `Enter` op, no `enter_jit`.
    #[inline(never)]
    pub(crate) fn run_jit(&mut self) -> Result {
        let n = self.ec.frames.len();
        let f = &mut self.ec.frames[n - 1];
        if f.pc != 0 {
            return self.run_interp();
        }
        let code = self.codes[f.func.0 as usize];
        let at = match code.ops[0].get() {
            Op::Enter(e) if e >= crate::code::ENTER_JIT => (e - crate::code::ENTER_JIT) as usize,
            _ => return self.run_interp(),
        };
        let (base, pushed, blk) = (f.base as usize, f.flags & PUSHED != 0, f.blk);
        f.flags |= NATIVE;
        let outer = std::mem::replace(&mut self.ec.sp, base + code.frame as usize);
        gc_point!(self);
        self.jit.ran[4] += 1;
        let r = match self.jit.entries.get(at) {
            Some(e) => {
                let regs = self.ec.regs[base..].as_ptr() as usize;
                let frame = self.ec.frames[n - 1..].as_ptr() as usize;
                enter::call(self, e.body, regs, frame)
            }
            None => match self.jit_call_calls(at & !(crate::code::ENTER_CALLS as usize), n, base) {
                Some(r) => r,
                // The interpreter's: its `Enter` counts again (the op was replaced).
                None => {
                    self.ec.frames[n - 1].flags &= !NATIVE;
                    self.ec.sp = outer;
                    return self.run_interp();
                }
            },
        };
        self.ec.sp = outer;
        match r {
            EXC => Err(self.jit_err.take().expect("EXC without an exception")),
            CONT => unreachable!("a body entered as a native callee returned CONT"),
            x => {
                // The body returned: the frame is there (and those above it, for all the
                // length says).  A nested `run` finished it (`jit_leave`): it is gone.
                if self.ec.frames.len() >= n {
                    self.ec.frames.truncate(n - 1);
                    if pushed {
                        self.ec.blocks.truncate(blk as usize);
                    }
                }
                Ok(Value::from_raw(x))
            }
        }
    }

    /// For a builtin that calls its block with one argument in a loop (docs/jit.md 5.13): None
    /// without machine code (the builtin's loop is then as it was), else what `block_yield`
    /// needs to call the block's body at once.  The class of the block's `self` is compared
    /// here, not at each call: **between two calls the builtin must run no Ruby code** (no
    /// `<=>`, `hash`, `to_ary`), which could give that object a singleton class while the
    /// block has no frame for `jit_class_changed` to see.  (A signal's handler does: `block_yield` makes
    /// the `BlockCall` again after one.)
    #[inline]
    pub(crate) fn block_call(&mut self, a: &Args) -> Option<BlockCall<'p>> {
        if !self.jit.has_bodies() {
            return None;
        }
        Some(self.block_call_at(a.blk, a.top()))
    }

    /// What is the same for every call of the block `h` at `top` by one builtin's frame: the
    /// checks of `enter_block_fast` on the block's function, `run`'s of the native stack,
    /// `run_jit`'s of the function's body and `jit_call_calls`' of `self`'s class and of the
    /// room for native calls.  `code` None: the calls are `invoke_block`'s.
    #[inline(never)]
    fn block_call_at(&mut self, h: Blk, top: usize) -> BlockCall<'p> {
        let seen = self.jit.entries.len();
        let none = BlockCall { code: None, func: NO_FUNC, enter: 0, takes: false, big: false, nregs: 0, body: 0, depth: 0, top, sp: 0, limit: 0, seen };
        let Some(br) = self.ec.blocks.get(h as usize).copied() else { return none };
        if br.sym.is_some() || br.lambda {
            return none;
        }
        let code = self.codes[br.func.0 as usize];
        let n = code.fast_lo as usize;
        let depth = self.ec.frames.len();
        let sp = top + code.frame as usize;
        if !code.fast_block || 1usize.wrapping_sub(n) > code.fast_span as usize || depth >= MAX_FRAMES || self.ec.regs.len() < top + SMALL_FRAME || code.nregs as usize >= SMALL_FRAME {
            return none;
        }
        let enter = match code.ops[0].get() {
            Op::Enter(e) if e >= crate::code::ENTER_JIT => e,
            _ => return none,
        };
        if self.ec.native_base.saturating_sub(native_sp()) > self.ec.native_limit {
            return none;
        }
        let at = (enter - crate::code::ENTER_JIT) as usize;
        let (body, limit) = match self.jit.entries.get(at) {
            Some(e) => (e.body, 0),
            None => {
                let at = at & !(crate::code::ENTER_CALLS as usize);
                // (`invoke_block`'s way retires the body, and the next look finds another)
                if let Some(class) = self.jit.info[at].self_class && self.class_of(br.self_v).0 != class {
                    return none;
                }
                let _ = self.reserve(sp + NATIVE_ROOM);
                // As `jit_call_calls`: the block's frame will be frame `depth`.  The registers
                // only get more while the builtin runs.
                let most = (depth + (self.ec.regs.len() - sp) / SMALL_FRAME).min(MAX_FRAMES - 1);
                (self.jit.entries[at].body, self.ec.frames_base as usize + most * size_of::<Frame>())
            }
        };
        BlockCall { code: Some(code), func: br.func, enter, takes: n == 1, big: code.frame > 8, nregs: code.nregs, body, depth, top, sp, limit, seen }
    }

    /// `yield_block(a, &[x])` by a builtin that asked `block_call`: the block's frame is
    /// pushed as `enter_block_fast` pushes it and its body is called as `run_jit` calls it,
    /// while the block's function has the body `c` was made for and the frame stack is as
    /// deep as it was.  Else `invoke_block`, and `c` is made again when bodies were made.
    #[inline(never)]
    pub(crate) fn block_yield(&mut self, c: &mut BlockCall<'p>, a: &Args, x: Value) -> Result {
        let h = a.blk;
        if let Some(code) = c.code
            && let Some(br) = self.ec.blocks.get(h as usize)
            && br.func == c.func
            && matches!(code.ops[0].get(), Op::Enter(e) if e == c.enter)
            && self.ec.frames.len() == c.depth
            && let Some(callee) = self.ec.regs.get_mut(c.top..).and_then(|r| r.first_chunk_mut::<SMALL_FRAME>())
        {
            callee[0] = br.self_v;
            if c.big {
                callee[1..].fill(Value::NIL);
            } else {
                callee[1..8].fill(Value::NIL);
            }
            if c.takes {
                callee[1] = x;
            }
            callee[c.nregs as usize] = br.env;
            let regs = callee.as_ptr() as usize;
            let f = Frame { func: br.func, base: c.top as u32, pc: 0, dst: 0, blk: br.outer, own: h, cref: br.cref, flags: ENTRY | NATIVE, method: br.method, home: br.home };
            self.ec.frames.push(f);
            self.jit.ran[5] += 1;
            let frame = self.ec.frames[c.depth..].as_ptr() as usize;
            let outer = std::mem::replace(&mut self.ec.sp, c.sp);
            gc_point!(self);
            let (r, limit) = if c.limit != 0 {
                let limit = self.set_jit_limit(c.limit);
                let r = enter::call(self, c.body, regs, frame);
                crate::interrupt::put_jit_limit(&self.ints, limit);
                (r, limit)
            } else {
                (enter::call(self, c.body, regs, frame), 0)
            };
            self.ec.sp = outer;
            // Once a turn of the builtin's loop (docs/interrupts.md), and what `put_jit_limit` asks for.
            if crate::interrupt::pending() {
                if limit != 0 {
                    self.set_jit_limit(limit);
                }
                if r != EXC {
                    self.ec.frames.truncate(c.depth);
                    let x = self.check_ints_with(Value::from_raw(r))?;
                    // Ruby code ran between two calls of the block: what `c` holds is found again.
                    *c = self.block_call_at(h, a.top());
                    return Ok(x);
                }
            }
            return match r {
                EXC => Err(self.jit_err.take().expect("EXC without an exception")),
                CONT => unreachable!("a body entered as a native callee returned CONT"),
                x => {
                    // As `run_jit`.
                    if self.ec.frames.len() > c.depth {
                        self.ec.frames.truncate(c.depth);
                    }
                    Ok(Value::from_raw(x))
                }
            };
        }
        // (it looks for interrupts too)
        let r = self.invoke_block(h, &[x], false, NO_BLOCK, a.top());
        if r.is_ok() && (c.code.is_some() || c.seen != self.jit.entries.len()) {
            *c = self.block_call_at(h, a.top());
        }
        r
    }

    /// `frames` as machine code has them: `frame` (its `r13`) is the record of the frame on
    /// top.  Machine code pushes a frame by writing its record and pops it by returning, so
    /// the length is brought up to date here, before the interpreter's code reads `frames`.
    /// The frame's depth.
    #[inline]
    pub(super) fn jit_sync(&mut self, frame: usize) -> usize {
        let depth = self.jit_len(frame);
        // one test of the record on top (the length is `depth` now)
        if self.ec.frames.last().is_none_or(|f| f.flags == COMPACT) {
            self.jit_fill(depth);
        }
        depth
    }

    /// `jit_sync` without the look at the record on top (`jit_op` looks, for the pc).
    #[inline]
    fn jit_len(&mut self, frame: usize) -> usize {
        let depth = (frame - self.ec.frames_base as usize) / size_of::<Frame>() + 1;
        if self.ec.frames.len() != depth {
            enter::set_frames(&mut self.ec.frames, depth);
        }
        depth
    }

    /// Makes the records of the frames that machine code pushed since a helper last looked
    /// (`COMPACT`: they are the top ones, each called natively by the frame below it), from
    /// their call sites' descriptors.  The caller's pc is the call's; a frame gets its serial
    /// only here, so a callee that returns without entering a helper never has one.
    #[cold]
    #[inline(never)]
    fn jit_fill(&mut self, depth: usize) {
        let mut first = depth - 1;
        while self.ec.frames[first - 1].flags == COMPACT {
            first -= 1;
        }
        for i in first..depth {
            let n = (self.ec.frames[i].cref & 0x7fff_ffff) as usize;
            let d = self.jit.descs[n];
            if d.block {
                // A `yield`: the block is the caller's (its record is made by now), as
                // `enter_block_fast` pushes its frame.
                let below = &mut self.ec.frames[i - 1];
                below.pc = d.pc;
                let (base, h) = (below.base + d.frame, below.blk);
                let br = self.ec.blocks[h as usize];
                self.ec.frames[i] = Frame { func: br.func, base, pc: 0, dst: 0, blk: br.outer, own: h, cref: br.cref, flags: ENTRY | NATIVE, method: br.method, home: br.home };
                continue;
            }
            // Often: the caller's next body writes the record (`Callee::full`).  Not counted for an interrupt, which
            // makes those of all the frames there are (a tick in a deep recursion made each call cost a third more for good).
            if self.jit.fills[n] < crate::jit::FILLS && !crate::interrupt::came() {
                self.jit.fills[n] += 1;
                if self.jit.fills[n] == crate::jit::FILLS || self.jit.full.get(d.func as usize).is_some_and(|f| *f) {
                    self.jit.fills[n] = crate::jit::FILLS;
                    if self.jit.full.len() <= d.func as usize {
                        self.jit.full.resize(d.func as usize + 1, false);
                    }
                    self.jit.full[d.func as usize] = true;
                    // Patched too: a frame in a loop of the caller's body leaves it.
                    let caller = self.ec.frames[i - 1].func.0 as usize;
                    if let Some(e) = self.jit.live.get(caller).copied().flatten() {
                        self.jit_invalidate(e as usize, Retired::Late);
                    }
                    self.jit_loops(caller as u32).into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::Late));
                }
            }
            let below = &mut self.ec.frames[i - 1];
            below.pc = d.pc;
            let base = below.base + d.frame;
            self.frame_serial += 1;
            self.ec.frames[i] = Frame { func: FuncId(d.func), base, pc: 0, dst: 0, blk: NO_BLOCK, own: NO_BLOCK, cref: d.cref, flags: ENTRY | IS_HOME | NATIVE, method: (ClassId(d.owner), Sym(d.mid)), home: self.frame_serial };
        }
    }

    /// `jit_op` in a body that calls natively or is called so: the function is the body's,
    /// and the registers' address says where the frame's start (its record may not be made).
    #[inline(always)]
    pub(crate) fn jit_op_native(&mut self, pc: usize, func: FuncId, frame: usize, regs: usize) -> u64 {
        let base = (regs - self.ec.regs_base as usize) / size_of::<Value>();
        self.jit_op(pc, func, base, Some(frame))
    }

    /// The op `code.ops[pc - 1]` of the frame whose record is at `frame` (the one running:
    /// function `func`, registers from `base`), as `run` does it: its registers
    /// are in memory, and so is its result afterwards.  0, or not 0: leave by the `EXIT_EXC` exit.
    ///
    /// `frame` None: a body that makes no native calls and is not called natively (`BodyInfo::native`),
    /// so that `frames` and `sp` are as the interpreter left them when the body was entered,
    /// and its pc is set.  Some: the record is made and gets its pc only for an op that is
    /// not one of `run`'s loop.
    #[inline(always)]
    pub(crate) fn jit_op(&mut self, pc: usize, func: FuncId, base: usize, frame: Option<usize>) -> u64 {
        let code = self.code(func);
        // The ops of `run`'s loop read and write registers and the heap only: `frames` and
        // `sp` are brought up to date for the others.  (`STEP`: the op may be one of them.)
        let step = pc & crate::jit::STEP != 0;
        let pc = pc & !crate::jit::STEP;
        if step && self.jit_step(code, base, pc) {
            return 0;
        }
        let depth = match frame {
            Some(frame) => {
                self.ec.sp = base + code.frame as usize;
                let depth = self.jit_len(frame);
                if !enter::record_pc(frame, pc as u32) {
                    self.jit_fill(depth);
                    self.ec.frames[depth - 1].pc = pc as u32;
                }
                depth
            }
            None => self.ec.frames.len(),
        };
        gc_point!(self);
        let r = self.slow_op(code, base, pc);
        self.jit_done(r, depth)
    }

    /// What `jit_op` returns for what the op's code returned, in the frame at `depth - 1`: a
    /// frame the op pushed is run here first, as a call from Rust (`invoke`).
    #[inline(always)]
    fn jit_done(&mut self, r: Result<bool>, depth: usize) -> u64 {
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        self.jit_check_consts();
        match r {
            Ok(false) => 0,
            Ok(true) if self.ec.frames.len() == depth + 1 => {
                let f = &mut self.ec.frames[depth];
                f.flags |= ENTRY;
                let dst = f.dst as usize;
                self.jit.ran[1] += 1;
                match self.run() {
                    Ok(v) => {
                        self.ec.regs[dst] = v;
                        0
                    }
                    Err(e) => {
                        self.jit_err = Some(e);
                        EXC
                    }
                }
            }
            // The frames are others now: the interpreter goes on with the one on top.
            Ok(true) => 1,
            Err(e) => {
                self.jit_err = Some(e);
                EXC
            }
        }
    }

    /// `jit_op` for an op that is none of `jit_step`'s, by the function that does it (`K`:
    /// `DIRECT_*`): what `slow_op` and `opt_op` would find out from the op again.  The frame
    /// is told as for `jit_op_native`, whatever the body.
    #[inline(always)]
    fn jit_direct<const K: u8>(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 {
        use crate::jit::*;
        let (pc, frame) = (pc as usize, frame as usize);
        let code = self.code(FuncId(func as u32));
        let base = (regs as usize - self.ec.regs_base as usize) / size_of::<Value>();
        // `run`'s cases of a binary `opt_*` op first: registers only.
        if K == DIRECT_BINARY && self.jit_step_binary(code.ops[pc - 1].get(), base) {
            return 0;
        }
        let top = base + code.frame as usize;
        self.ec.sp = top;
        let depth = self.jit_len(frame);
        if !enter::record_pc(frame, pc as u32) {
            self.jit_fill(depth);
            self.ec.frames[depth - 1].pc = pc as u32;
        }
        gc_point!(self);
        let r = match K {
            DIRECT_SEND => self.send_op(code, base, top, pc),
            DIRECT_LTLT => self.opt_ltlt(code, base, top, pc),
            DIRECT_PLAIN => self.opt_plain(code, base, top, pc),
            DIRECT_ASET => self.opt_aset(code, base, top, pc),
            DIRECT_SIZE => self.opt_size(code, base, top, pc),
            DIRECT_CONST => self.get_constant(code, base, top, pc),
            DIRECT_YIELD => self.invoke_block_op(code, base, top, pc),
            DIRECT_BUILTIN => self.send_builtin(code, base, top, pc),
            // (a receiver that is no object may need `opt_float`)
            DIRECT_BINARY
                if let op = code.ops[pc - 1].get().unfused()
                    && let Op::OptPlus(_, a, ..) | Op::OptEq(_, a, ..) | Op::OptNeq(_, a, ..) = op
                    && self.ec.regs[base + a as usize].is_object() =>
            {
                self.opt_str(op, base, top)
            }
            _ => self.other_op(code, base, top, pc),
        };
        self.jit_done(r, depth)
    }

    pub(crate) fn jit_do_send(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_SEND }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_ltlt(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_LTLT }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_plain(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_PLAIN }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_aset(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_ASET }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_size(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_SIZE }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_const(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_CONST }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_yield(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_YIELD }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_other(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_OTHER }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_binary(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_BINARY }>(pc, frame, regs, func) }
    pub(crate) fn jit_do_builtin(&mut self, pc: u64, frame: u64, regs: u64, func: u64) -> u64 { self.jit_direct::<{ crate::jit::DIRECT_BUILTIN }>(pc, frame, regs, func) }

    /// `Op::Send` at a site whose cache held a builtin called plainly when the body was made
    /// (`Sites::builtins`): the cache's test (the serial, the receiver's class, whatever its
    /// kind of value) and the builtin, as `send_op_other` calls it for a heap object.  Else
    /// `send_op`, which is the send whole (a receiver that is not a heap object goes
    /// `send_op_full` -> `send_slow` -> `call_site` there).
    #[inline(always)]
    fn send_builtin(&mut self, code: &Code, base: usize, top: usize, pc: usize) -> Result<bool> {
        let Op::Send(d, recv, site) = code.ops[pc - 1].get() else { unreachable!("not a send") };
        let r = self.ec.regs[base + recv as usize];
        let class = if r.is_object() { self.heap.class(r) } else { self.class_of(r) };
        let c = &self.caches[site as usize];
        if c.fast == 1 && c.serial == self.serial && c.class == class && let Method::Builtin(f, arity, owner, mid) = c.method {
            let args = &code.pool[c.args as usize..][..c.nargs as usize];
            self.reserve(top + 1 + args.len())?;
            for (i, a) in args.iter().enumerate() {
                self.ec.regs[top + 1 + i] = self.ec.regs[base + a.index()];
            }
            self.ec.regs[top] = r;
            let a = Args { at: top, argc: args.len(), blk: NO_BLOCK, kw: false, own: false };
            #[cfg(any(debug_assertions, feature = "gc_check"))]
            self.gc_point_regs(a.at, a.top());
            let v = self.invoke_builtin(f, arity, owner, mid, a)?;
            self.ec.regs[base + d as usize] = v;
            return Ok(false);
        }
        self.send_op(code, base, top, pc)
    }

    /// One op, if it is done by a case `run` has in its loop: true.  False: `slow_op` does it.
    /// The cases that machine code calls by themselves (docs/jit.md 5.9) are the functions
    /// below, so that there is one copy of each.
    #[inline(always)]
    fn jit_step(&mut self, code: &Code, base: usize, pc: usize) -> bool {
        let op = code.ops[pc - 1].get();
        macro_rules! reg {
            ($v:expr) => {
                self.ec.regs[base + $v as usize]
            };
        }
        // a helper's value or `MISS`
        macro_rules! got {
            ($d:expr, $v:expr) => {{
                let v = $v;
                if v == MISS {
                    return false;
                }
                reg!($d) = Value::from_raw(v);
            }};
        }
        match op {
            Op::Lit(d, v) => reg!(d) = v,
            Op::GetLocal(d, e, p) => reg!(d) = Value::from_raw(self.jit_getlocal(reg!(e), p)),
            Op::SetLocal(e, p, v) => {
                self.jit_setlocal(reg!(e), p, reg!(v));
            }
            Op::OuterEnv(d) => reg!(d) = reg!(code.nregs),
            Op::ArgumentMissing(d, v) => reg!(d) = Value::bool(reg!(v) == Value::UNDEF),
            Op::OptAref(d, a, b, _) => got!(d, self.jit_aref(reg!(a), reg!(b))),
            Op::OptSize(d, a, site) => got!(d, self.jit_size(reg!(a), if site & crate::code::OPT_LENGTH != 0 { BOP_LENGTH } else { BOP_SIZE } as u32)),
            Op::GetInstanceVariable(d, shape, index) | Op::GetInstanceVariableBranch(d, shape, index) => got!(d, self.jit_getivar(reg!(0), shape, index)),
            Op::SetInstanceVariable(v, shape, index) => return self.jit_setivar(reg!(0), reg!(v), shape, index) == 0,
            // (a binary `opt_*` op: `jit_step_binary`, by `jit_direct`)
            _ => return false,
        }
        true
    }

    /// `run`'s cases of a binary `opt_*` op: two Fixnums, two flonums (`DIRECT_BINARY`).  Not
    /// a case of `jit_step`: after its other cases this cost mandelbrot +1.3 %.
    #[inline(always)]
    fn jit_step_binary(&mut self, op: Op, base: usize) -> bool {
        // (the fused forms too: the op is unfused only where it is done)
        let (d, a, y) = match op {
            Op::OptPlus(d, a, b, _) | Op::OptMinus(d, a, b, _) | Op::OptMult(d, a, b, _) | Op::OptDiv(d, a, b, _) | Op::OptMod(d, a, b, _) => (d, a, self.ec.regs[base + b as usize]),
            Op::OptLt(d, a, b, _) | Op::OptLe(d, a, b, _) | Op::OptGt(d, a, b, _) | Op::OptGe(d, a, b, _) | Op::OptEq(d, a, b, _) | Op::OptNeq(d, a, b, _) => (d, a, self.ec.regs[base + b as usize]),
            Op::OptLtBranch(d, a, b, _) | Op::OptLeBranch(d, a, b, _) | Op::OptGtBranch(d, a, b, _) | Op::OptGeBranch(d, a, b, _) | Op::OptEqBranch(d, a, b, _) | Op::OptNeqBranch(d, a, b, _) => (d, a, self.ec.regs[base + b as usize]),
            Op::OptAnd(d, a, b, _) | Op::OptOr(d, a, b, _) | Op::OptGtgt(d, a, b, _) => (d, a, self.ec.regs[base + b as usize]),
            Op::OptPlusImm(d, a, i, _) | Op::OptMinusImm(d, a, i, _) | Op::OptLtImm(d, a, i, _) | Op::OptLeImm(d, a, i, _) | Op::OptGtImm(d, a, i, _) | Op::OptGeImm(d, a, i, _) => (d, a, Value::from_i32(i)),
            Op::OptLtImmBranch(d, a, i, _) | Op::OptLeImmBranch(d, a, i, _) | Op::OptGtImmBranch(d, a, i, _) | Op::OptGeImmBranch(d, a, i, _) | Op::OptEqImmBranch(d, a, i, _) | Op::OptNeqImmBranch(d, a, i, _) => (d, a, Value::from_i32(i)),
            Op::OptEqImm(d, a, i, _) | Op::OptNeqImm(d, a, i, _) | Op::OptAndImm(d, a, i, _) | Op::OptModImm(d, a, i, _) | Op::OptOrImm(d, a, i, _) => (d, a, Value::from_i32(i)),
            _ => return false,
        };
        let x = self.ec.regs[base + a as usize];
        if x.both_fixnum(y) {
            let Some(bop) = op.unfused().binary_op() else { return false };
            if self.redefined[bop as usize] & INTEGER_FLAG == 0 && let Some(v) = fix_op(bop, x, y) {
                self.ec.regs[base + d as usize] = v;
                return true;
            }
        } else if x.both_flonum(y) {
            let Some(bop) = op.unfused().binary_op() else { return false };
            // No profile: an op that comes here was not typed.
            if self.redefined[bop as usize] & FLOAT_FLAG == 0 && let Some(v) = flo_op(bop, x.as_flonum(), y.as_flonum()) {
                self.ec.regs[base + d as usize] = v;
                return true;
            }
        }
        false
    }

    /// `yield` of `argc` plain arguments from machine code (docs/jit.md 5.10), which has put
    /// them in the registers after the frame's (`at`: the frame's size << 32 | the pc after
    /// the op) and is below `Ctx::jit_limit`.  If the frame's block is one
    /// `enter_block_fast` takes and its function has a body that machine code may call, the
    /// block's frame is pushed as `invoke_block_op` pushes it (but `ENTRY | NATIVE`: the body
    /// returns the block's value or `EXC`) and the body's address is the result.  Else 0, and
    /// nothing is done: the op is the interpreter's.  No allocation.
    #[inline(always)]
    pub(crate) fn jit_yield(&mut self, frame: u64, regs: u64, at: u64, argc: u64) -> u64 {
        let body = self.jit_yield_to(frame, regs, at, argc);
        if body == 0 {
            self.jit.yielded_by_helper.1 += 1;
        } else {
            self.jit.yielded_by_helper.0 += 1;
        }
        body
    }

    #[inline(always)]
    fn jit_yield_to(&mut self, frame: u64, regs: u64, at: u64, argc: u64) -> u64 {
        let depth = self.jit_len(frame as usize);
        let Frame { flags, blk: h, .. } = self.ec.frames[depth - 1];
        // A record machine code wrote: a native callee, which has no block.
        if flags == COMPACT {
            return 0;
        }
        let Some(br) = self.ec.blocks.get(h as usize) else { return 0 };
        if br.sym.is_some() || br.lambda {
            return 0;
        }
        let code = crate::code::share(&self.codes[br.func.0 as usize]);
        let n = code.fast_lo as usize;
        if !code.fast_block || (argc as usize).wrapping_sub(n) > code.fast_span as usize {
            return 0;
        }
        let entry = match code.ops[0].get() {
            Op::Enter(e) if e >= crate::code::ENTER_JIT => ((e - crate::code::ENTER_JIT) & !crate::code::ENTER_CALLS) as usize,
            _ => return self.jit_yield_miss(br.func, None),
        };
        let info = &self.jit.info[entry];
        if !info.direct {
            return self.jit_yield_miss(br.func, Some(entry));
        }
        // (a `self` of another class: the interpreter's entry retires the body)
        if let Some(class) = info.self_class && self.class_of(br.self_v).0 != class {
            return 0;
        }
        let top = (regs as usize - self.ec.regs_base as usize) / size_of::<Value>() + (at >> 32) as usize;
        let Some(callee) = self.ec.regs.get_mut(top..).and_then(|r| r.first_chunk_mut::<SMALL_FRAME>()) else { return 0 };
        // As `enter_block_fast`; the arguments are there, the ones the block does not take go.
        callee[0] = br.self_v;
        let end = if code.frame <= 8 { 8 } else { SMALL_FRAME };
        match n {
            0 => callee[1..end].fill(Value::NIL),
            1 => callee[2..end].fill(Value::NIL),
            _ => callee[1 + n..end].fill(Value::NIL),
        }
        callee[code.nregs as usize] = br.env;
        self.ec.frames[depth - 1].pc = at as u32;
        let f = Frame { func: br.func, base: top as u32, pc: 0, dst: 0, blk: br.outer, own: h, cref: br.cref, flags: ENTRY | NATIVE, method: br.method, home: br.home };
        self.ec.frames.push(f);
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        self.gc_point_frame(depth);
        self.jit.entries[entry].body as u64
    }

    /// `send` / `__send__` of a Symbol from machine code (docs/jit.md 5.16), which is below
    /// `Ctx::jit_limit` and has put the receiver (and, unless the site is a splat, the
    /// arguments after the Symbol) in the registers after the frame's (`at`: the frame's size
    /// << 32 | the pc after the op).  `x`: the Symbol, or the splat's Array; `sn`: the site <<
    /// 32 | the arguments with the Symbol (0: a splat).  If the site's cache still holds the
    /// builtin for the receiver's class and `Jit::sym_sends` has the method for the class, the
    /// Symbol and the number of arguments, the method's frame is pushed as `send_symbol`
    /// pushes it (`ENTRY | NATIVE`) and the result is what its cell holds: its body, or the
    /// thunk.  Else 0, and nothing is done: the op is the interpreter's.  No allocation.
    #[inline(always)]
    pub(crate) fn jit_send_sym(&mut self, frame: u64, regs: u64, at: u64, x: Value, sn: u64) -> u64 {
        let top = (regs as usize - self.ec.regs_base as usize) / size_of::<Value>() + (at >> 32) as usize;
        let Some(&r) = self.ec.regs.get(top) else { return 0 };
        let class = if r.is_object() { self.heap.class(r) } else { self.class_of(r) };
        let c = &self.caches[(sn >> 32) as usize];
        if c.fast != SEND_SYMBOL || c.serial != self.serial || c.class != class || !matches!(c.method, Method::Builtin(..)) {
            return 0;
        }
        let Some(callee) = self.ec.regs.get_mut(top..).and_then(|r| r.first_chunk_mut::<SMALL_FRAME>()) else { return 0 };
        let (name, n) = match sn as u32 as usize {
            0 => {
                let Some(v) = self.heap.array(x) else { return 0 };
                if self.marked_hashes && v.last().is_some_and(|h| h.is_object() && self.heap.external::<crate::hash::RHash>(*h).is_some_and(|h| h.keywords.0)) {
                    return 0;
                }
                match *v {
                    [s] => (s, 1),
                    [s, a] => {
                        callee[1] = a;
                        (s, 2)
                    }
                    [s, a, b] => {
                        callee[1..3].copy_from_slice(&[a, b]);
                        (s, 3)
                    }
                    [s, ref rest @ ..] if rest.len() < SMALL_FRAME => {
                        callee[1..1 + rest.len()].copy_from_slice(rest);
                        (s, v.len())
                    }
                    _ => return 0,
                }
            }
            n => (x, n),
        };
        if name.raw() & 0xff != Value::symbol(Sym(0)).raw() {
            return 0;
        }
        let name = Sym((name.raw() >> 8) as u32);
        let i = (class.0.wrapping_mul(0x9e37_79b9) ^ name.0) as usize & (SYM_SENDS - 1);
        let (func, method, cref, cell, big) = match self.jit.sym_sends.0.get(i) {
            Some(e) if e.serial == self.serial && e.class == class && e.name == name && e.argc as usize == n => (e.func, (e.owner, e.mid), e.cref, e.cell, e.frame > 8),
            _ => return self.jit_send_sym_miss(i, class, name, n),
        };
        if cell == NO_CELL {
            return 0;
        }
        // The registers past the arguments start nil.
        match n {
            _ if big => callee[n..].fill(Value::NIL),
            1 => callee[1..8].fill(Value::NIL),
            2 => callee[2..8].fill(Value::NIL),
            3 => callee[3..8].fill(Value::NIL),
            _ => callee[n.min(8)..8].fill(Value::NIL),
        }
        let depth = self.jit_len(frame as usize);
        if !enter::record_pc(frame as usize, at as u32) {
            self.jit_fill(depth);
            self.ec.frames[depth - 1].pc = at as u32;
        }
        let home = self.next_frame();
        self.ec.frames.push(Frame { func, base: top as u32, pc: 0, dst: 0, blk: NO_BLOCK, own: NO_BLOCK, cref, flags: IS_HOME | ENTRY | NATIVE, method, home });
        #[cfg(any(debug_assertions, feature = "gc_check"))]
        self.gc_point_frame(depth);
        self.jit.sym_sent += 1;
        self.jit.cell_now(cell) as u64
    }

    /// `jit_send_sym` found no entry for the class, the Symbol and `n` arguments: it is made.
    /// A method that a native call can enter (a simple function given all its arguments in a
    /// small frame) gets a cell; anything else an entry without one.  0: this send is the
    /// interpreter's.
    #[cold]
    #[inline(never)]
    fn jit_send_sym_miss(&mut self, i: usize, class: ClassId, name: Sym, n: usize) -> u64 {
        let mut e = SymSend { serial: self.serial, class, name, argc: n as u32, func: NO_FUNC, owner: NO_CLASS, mid: name, cref: 0, cell: NO_CELL, frame: 0 };
        if let Some(Method::Func(id, owner, mid, cref)) = self.send_lookup(class, name) {
            if self.codes[id.0 as usize].is_deferred() {
                let _ = self.compile_deferred(id);
            }
            let callee = self.codes[id.0 as usize];
            if callee.simple
                && callee.nparams as usize + 1 == n
                && callee.frame as usize <= SMALL_FRAME
                && let Some(cell) = self.jit.cell(id.0, class.0)
            {
                // (as a native call's callee: `jit_sites`)
                if let Some(b) = self.jit.live.get(id.0 as usize).copied().flatten() && !self.jit.info[b as usize].native {
                    self.jit_retire(b as usize, Retired::Late);
                }
                self.jit_one_scope(id.0, cref);
                e = SymSend { func: id, owner, mid, cref, cell, frame: callee.frame, ..e };
            }
        }
        if self.jit.sym_sends.0.is_empty() {
            self.jit.sym_sends.0.resize(SYM_SENDS, SymSend { serial: 0, ..e });
        }
        self.jit.sym_sends.0[i] = e;
        0
    }

    /// `jit_yield` met a block whose function has no body that machine code may call (`entry`:
    /// the one it has): its next body is made to be called so (`Jit::yielded`).  0.
    #[cold]
    #[inline(never)]
    fn jit_yield_miss(&mut self, func: FuncId, entry: Option<usize>) -> u64 {
        let fi = func.0 as usize;
        if self.jit.yielded.len() <= fi {
            self.jit.yielded.resize(fi + 1, false);
        }
        if !std::mem::replace(&mut self.jit.yielded[fi], true) && let Some(e) = entry && !self.jit.info[e].native {
            self.jit_retire(e, Retired::Late);
        }
        0
    }

    /// `get_local`: the variable `p` (hops << 24 | index) from the environment `e`.
    #[inline(always)]
    pub(crate) fn jit_getlocal(&self, e: Value, p: u32) -> u64 {
        let e = Self::env_in(&self.heap, e, p >> 24);
        self.heap.env_var(e, (p & 0xff_ffff) as usize).raw()
    }

    /// `set_local`.
    #[inline(always)]
    pub(crate) fn jit_setlocal(&mut self, e: Value, p: u32, x: Value) -> u64 {
        let e = Self::env_in(&self.heap, e, p >> 24);
        self.heap.set_env_var(e, (p & 0xff_ffff) as usize, x);
        0
    }

    /// `jit_getlocal` of a variable of `e` itself (no hops): without the walk's set-up.
    #[inline(always)]
    pub(crate) fn jit_getlocal0(&self, e: Value, i: u32) -> u64 { self.heap.env_var(e, i as usize).raw() }

    /// `jit_setlocal`, as `jit_getlocal0`.
    #[inline(always)]
    pub(crate) fn jit_setlocal0(&mut self, e: Value, i: u32, x: Value) -> u64 {
        self.heap.set_env_var(e, i as usize, x);
        0
    }

    /// `run`'s case of `opt_aref`: an Array (not redefined) and a Fixnum, or two Fixnums.
    /// Else `MISS`.
    #[inline(always)]
    pub(crate) fn jit_aref(&self, x: Value, i: Value) -> u64 {
        let redefined = self.redefined[BinaryOp::Aref as usize];
        if i.is_fixnum() && x.is_object() {
            if redefined & ARRAY_FLAG == 0 && self.heap.class(x) == ClassId::ARRAY {
                let v = self.heap.elems(x);
                let i = i.as_fixnum();
                let i = if i < 0 { i.wrapping_add(v.len() as i64) } else { i };
                return v.get(i as usize).copied().unwrap_or(Value::NIL).raw();
            }
        } else if x.both_fixnum(i) && redefined & INTEGER_FLAG == 0 {
            return x.fix_aref(i).raw();
        }
        MISS
    }

    /// `opt_aset`'s case: an Array (not redefined, not frozen) and a Fixnum within it: 0.
    /// Else `MISS`.  A copy, as `jit_size`.
    #[inline(always)]
    pub(crate) fn jit_aset(&mut self, r: Value, i: Value, y: Value) -> u64 {
        if i.is_fixnum() && r.is_object() && self.redefined[BOP_ASET] & ARRAY_FLAG == 0 && self.heap.class(r) == ClassId::ARRAY && !crate::shape::is_frozen(self.heap.shape(r)) && let Some(elems) = self.heap.array_mut(r) {
            let i = i.as_fixnum();
            let i = if i < 0 { i.wrapping_add(elems.len() as i64) } else { i };
            if let Some(e) = elems.get_mut(i as usize) {
                *e = y;
                return 0;
            }
        }
        MISS
    }

    /// `opt_size`'s cases (`bop`: `BOP_SIZE` or `BOP_LENGTH`): an Array, a String, a Hash whose
    /// method is not redefined.  Else `MISS`.  A copy of them: `opt_size` calling this cost
    /// the interpreter 2 to 3 instructions an op (alloc_small +0.13 % with `jit_ltlt`).
    #[inline(always)]
    pub(crate) fn jit_size(&self, x: Value, bop: u32) -> u64 {
        if x.is_object() {
            let Some(n) = self.size_of_kind(x, self.redefined[bop as usize]) else { return MISS };
            return Value::fixnum(n as i64).expect("a length").raw();
        }
        MISS
    }

    /// `opt_ltlt`'s cases: an Array that is not frozen gets `x` (no collection: the growth
    /// is charged, and the next allocation sees it), or two Fixnums.  Else `MISS`.  A copy,
    /// as `jit_size`.
    #[inline(always)]
    pub(crate) fn jit_ltlt(&mut self, r: Value, x: Value) -> u64 {
        if r.is_object() && self.redefined[BinaryOp::Ltlt as usize] & ARRAY_FLAG == 0 {
            if self.heap.class(r) == ClassId::ARRAY && !crate::shape::is_frozen(self.heap.shape(r)) {
                self.heap.array_push(r, x);
                return r.raw();
            }
            if self.append_string(r, x) {
                return r.raw();
            }
        } else if r.both_fixnum(x) && self.redefined[BinaryOp::Ltlt as usize] & INTEGER_FLAG == 0 && let Some(v) = r.fix_shl(x) {
            return v.raw();
        }
        MISS
    }

    /// `GARUBY_JIT_CHECK=1`: machine code is about to use the instance variables of `r` without a
    /// test (docs/jit-opt.md 12).  Whether an op may change a shape is decided once, for the pass
    /// and for `kassan::verify` alike; this asks the object.
    pub(crate) fn jit_check_shape(&self, r: Value, shape: u32, class: u32) -> u64 {
        assert!(r.is_object(), "a shape test left out for what is no object: {:#x}", r.raw());
        let now = (self.heap.shape(r), self.heap.class(r).0);
        assert!(now.0 == shape && (class == u32::MAX || now.1 == class), "a shape test left out: shape {shape:#x} (class {class:#x}) is taken for granted, the object has {:#x} (class {:#x})", now.0, now.1);
        0
    }

    /// `opt_eqq`'s cases (`Vm::eqq`).  Else `MISS`.
    #[inline(always)]
    pub(crate) fn jit_eqq(&self, r: Value, x: Value, site: u32) -> u64 { self.eqq(r, x, site).map_or(MISS, |v| Value::bool(v).raw()) }

    /// `run`'s case of `get_instance_variable`: `self` has the shape.  Else `MISS`.
    #[inline(always)]
    pub(crate) fn jit_getivar(&self, s: Value, shape: u32, index: u32) -> u64 {
        if s.is_object() && self.heap.shape(s) == shape {
            return Self::ivar_hit(&self.heap, s, index).raw();
        }
        MISS
    }

    /// `run`'s case of `set_instance_variable`: 0, or `MISS`.
    #[inline(always)]
    pub(crate) fn jit_setivar(&mut self, s: Value, x: Value, shape: u32, index: u32) -> u64 {
        if s.is_object() && self.heap.shape(s) == shape {
            Self::ivar_store(&mut self.heap, s, index, x);
            return 0;
        }
        MISS
    }

    /// `jit_getivar` for the op `at` (function << 32 | pc), by the shape and the slot the op
    /// had when the body was made (immediates of the call); then by those it has now: the
    /// interpreter's code rewrites them when it meets another shape.
    #[inline(always)]
    pub(crate) fn jit_getivar_at(&self, s: Value, shape: u32, index: u32, at: u64) -> u64 {
        if s.is_object() {
            let now = self.heap.shape(s);
            if now == shape {
                return Self::ivar_hit(&self.heap, s, index).raw();
            }
            if let Op::GetInstanceVariable(_, shape, index) | Op::GetInstanceVariableBranch(_, shape, index) = self.codes[(at >> 32) as usize].ops[at as u32 as usize].get() && now == shape {
                return Self::ivar_hit(&self.heap, s, index).raw();
            }
        }
        MISS
    }

    /// `jit_setivar` for the op `at`, as `jit_getivar_at`.
    #[inline(always)]
    pub(crate) fn jit_setivar_at(&mut self, s: Value, x: Value, shape: u32, index: u32, at: u64) -> u64 {
        if self.jit_setivar(s, x, shape, index) == 0 {
            return 0;
        }
        match self.codes[(at >> 32) as usize].ops[at as u32 as usize].get() {
            Op::SetInstanceVariable(_, shape, index) => self.jit_setivar(s, x, shape, index),
            _ => MISS,
        }
    }

    /// `send_op_other`'s case of an `attr_reader` whose cache holds the receiver's class and
    /// shape: the instance variable.  Else `MISS`.
    #[inline(always)]
    pub(crate) fn jit_attr_get(&self, r: Value, site: u32) -> u64 {
        if r.is_object() {
            // All three before the cache: one address for the object (nbody --jit +0.9 % otherwise).
            let (class, shape) = (self.heap.class(r), self.heap.shape(r));
            let c = &self.caches[site as usize];
            if c.serial == self.serial && c.class == class && matches!(c.method, Method::AttrReader(_)) && shape == c.args {
                return Self::ivar_hit(&self.heap, r, c.nargs as i16 as u32).raw();
            }
        }
        MISS
    }

    /// `send_op_other`'s case of an `attr_writer` (the cache holds the class and the shape
    /// with the slot): 0, or `MISS`.
    #[inline(always)]
    pub(crate) fn jit_attr_set(&mut self, r: Value, x: Value, site: u32) -> u64 {
        if r.is_object() {
            let c = &self.caches[site as usize];
            let (serial, class, shape, slot, writer) = (c.serial, c.class, c.args, c.nargs as i16 as u32, matches!(c.method, Method::AttrWriter(_)));
            // Both before the tests, as `jit_attr_get`.
            let (class_now, shape_now) = (self.heap.class(r), self.heap.shape(r));
            if writer && serial == self.serial && class == class_now && shape_now == shape {
                Self::ivar_store(&mut self.heap, r, slot, x);
                return 0;
            }
        }
        MISS
    }

    /// `get_constant`'s case: the cache `ic` holds the constant's value for the lexical scope
    /// of the frame whose record is at `frame`.  Else `MISS`: also when the record is one
    /// machine code wrote and no helper has made (`COMPACT`: its `cref` is a descriptor's
    /// number).  The frame stack's length is brought up to the record first (`jit_len`): a
    /// record that the caller's machine code wrote whole is past the length until then.
    #[inline(always)]
    pub(crate) fn jit_const(&mut self, frame: u64, ic: u32) -> u64 {
        let depth = self.jit_len(frame as usize);
        let (c, f) = (&self.const_caches[ic as usize], &self.ec.frames[depth - 1]);
        if f.flags != COMPACT && c.cref == f.cref && c.serial == CONST_SERIAL.load(std::sync::atomic::Ordering::Relaxed) {
            return c.value.raw();
        }
        MISS
    }

    /// `to_array`, and `splat_array` of a value that nothing else reads, of an Array: itself.
    /// Else `MISS`.
    #[inline(always)]
    pub(crate) fn jit_to_array(&self, x: Value) -> u64 {
        if x.is_object() && self.heap.array(x).is_some() { x.raw() } else { MISS }
    }

    /// `array_element`: element `i` of the Array `x` (nil past its end).  Else `MISS`.
    #[inline(always)]
    pub(crate) fn jit_array_element(&self, x: Value, i: u32) -> u64 {
        if x.is_object() && let Some(v) = self.heap.array(x) {
            return v.get(i as usize).copied().unwrap_or(Value::NIL).raw();
        }
        MISS
    }

    /// The Float object of a double that has no flonum, for machine code in the frame whose
    /// record is at `frame`.  It may collect: the frame's registers are the roots.
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_new_float(&mut self, bits: u64, frame: u64) -> u64 {
        let depth = self.jit_sync(frame as usize);
        self.jit_sp(depth - 1);
        self.jit.floats_made += 1;
        self.new_float_object(f64::from_bits(bits)).raw()
    }

    /// `jit_new_float` in a body that makes no native calls and is not called natively:
    /// `frames` and `sp` are as the interpreter left them (`jit_op`).
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_new_float_top(&mut self, bits: u64, _frame: u64) -> u64 {
        self.jit.floats_made += 1;
        self.new_float_object(f64::from_bits(bits)).raw()
    }

    /// A side exit of the frame whose record is at `frame`: it goes on in the interpreter at
    /// the exit's pc, its registers as the exit's record says (`saved`: the machine registers
    /// and the native frame, `jissan::StubData`).  The `EXIT_EXC` exit: what `jit_op` (or a
    /// callee) said is passed on.  What the body returns: `jit_leave`.
    pub(crate) fn jit_exit(&mut self, id: usize, saved: &[u64], frame: usize) -> u64 {
        let e = self.jit.exits[id];
        if e.pc == crate::code::NO_PC {
            // `frames` is as the interpreter's code (or the callee's leaving) left it.
            return self.jit_leave((frame - self.ec.frames_base as usize) / size_of::<Frame>());
        }
        let depth = self.jit_sync(frame);
        if !e.leave {
            self.jit.exits[id].count = e.count.saturating_add(1);
        }
        let f = self.ec.frames.last_mut().expect("no frame");
        f.pc = e.pc;
        let (base, mut code) = (f.base as usize, f.func);
        // Every place is read before a register is written (a value may be in another's
        // register).  No allocation between: the words from machine registers are not roots.
        let mut vals = std::mem::take(&mut self.jit.exit_buf);
        vals.clear();
        let moves = e.moves as usize..e.moves as usize + e.len as usize;
        for &m in &self.jit.exit_moves[moves.clone()] {
            vals.push(self.jit.read_place(m, saved, |r| self.ec.regs[base + r as usize].raw()));
        }
        // (before the frames are made: a block's needs its environment)
        for (m, v) in self.jit.exit_moves[moves].iter().zip(&vals) {
            self.ec.regs[base + m.slot as usize] = Value::from_raw(*v);
        }
        self.jit.exit_buf = vals;
        // In a clone: its frames, over this one (`GuardRoom` saw to the room).
        let (mut top, mut inner) = (depth - 1, base);
        if e.chain != NO_CHAIN {
            self.jit_push_chain(e.chain, base);
            top = self.ec.frames.len() - 1;
            let f = &mut self.ec.frames[top];
            f.pc = e.pc;
            (inner, code) = (f.base as usize, f.func);
            self.jit.clone_exits += !e.leave as u64;
        }
        if e.doubles != 0 {
            self.jit_exit_box(&e, saved, base, top);
        }
        // The end of a loop's body, or an interrupt: nothing was assumed wrongly.  (Nor by the exits
        // for want of room while one is pending: the limit is 0 then.)  The interpreter comes to a check before it enters machine code again for this frame's loop.
        if e.leave || crate::interrupt::came() {
            self.int_exits += crate::interrupt::came() as u64;
            // (a guard of the entry of a loop's body: not entered again before a turn is done)
            let head = self.jit.entries[e.entry as usize].head;
            if !e.leave && e.chain == NO_CHAIN && head != 0 && e.pc == head {
                self.ec.frames[depth - 1].pc = head + 1;
            }
            if !e.leave {
                self.jit.exits[id].count = e.count;
            }
            return self.jit_leave_chain(e.chain, depth - 1);
        }
        let func = code.0;
        let code = self.code(code);
        // An object has another shape than the body was made for.  Too often: made again (the
        // caches have the shapes by now), then without ops that leave for it.
        if e.chain == NO_CHAIN && (e.shape || matches!(code.ops[e.pc as usize].get().unfused(), Op::GetInstanceVariable(..) | Op::SetInstanceVariable(..))) {
            self.jit.shape_exits += 1;
            let crate::jit::Entry { limit, func, .. } = self.jit.entries[e.entry as usize];
            if limit != 0 && e.count + 1 >= limit {
                *self.jit.shapes_left.entry(func).or_default() += 1;
                self.jit_retire(e.entry as usize, Retired::Late);
            }
            return self.jit_leave(depth - 1);
        }
        // The patch point of a constant, or a frame of another scope: nothing of types.
        if e.chain == NO_CHAIN && matches!(code.ops[e.pc as usize].get(), Op::GetConstant(..)) {
            let limit = self.jit.entries[e.entry as usize].limit;
            if limit != 0 && e.count + 1 >= limit {
                self.jit.no_consts.insert(func);
                self.jit_retire(e.entry as usize, Retired::Late);
            }
            return self.jit_leave(depth - 1);
        }
        // The way out before an inlined send, for its receiver, a method table or the room:
        // too often, it is a call again.
        if let Op::Send(_, _, site) = code.ops[e.pc as usize].get() && self.jit.inlined_sites.contains(&site) {
            self.jit.send_exits += 1;
            let near = self.ec.frames[top..].as_ptr() as usize + crate::jit::inline::MAX_DEPTH * size_of::<Frame>() >= crate::interrupt::jit_limit(&self.ints);
            if near {
                // no room: nothing is wrong with the clone
                self.jit.exits[id].count = e.count;
            } else if self.jit.entries[e.entry as usize].limit != 0 && e.count + 1 >= self.jit.entries[e.entry as usize].limit {
                self.jit_record(site, crate::jit::SAW_OTHER);
                self.jit_retire(e.entry as usize, Retired::Late);
            }
            return self.jit_leave_chain(e.chain, depth - 1);
        }
        let pre = self.jit_exit_learn(code, e.pc, inner, e.entry, func);
        if e.chain != NO_CHAIN {
            let limit = self.jit.entries[e.entry as usize].limit;
            if limit != 0 && e.count + 1 >= limit {
                // (a send done as instructions, as below)
                match code.ops[e.pc as usize].get().unfused() {
                    Op::Send(_, _, site) => self.jit_record(site, crate::jit::SAW_OTHER),
                    // (its helper is asked in the next body: `HeapOp::Size`, `Aref`)
                    Op::OptSize(.., site) => self.jit_record(site & !crate::code::OPT_LENGTH, crate::jit::SAW_OTHER),
                    Op::OptAref(.., site) => self.jit_record(site.get(), crate::jit::SAW_OTHER),
                    _ => {}
                }
                self.jit_clone_left(e.entry as usize, func, false);
            }
            return self.jit_leave_chain(e.chain, depth - 1);
        }
        let Entry { limit, head, .. } = self.jit.entries[e.entry as usize];
        // A guard before the body's own loop (in its entry block): the interpreter does a
        // turn first, or the `loop_head` would enter the body again with the same frame.
        if head != 0 && e.pc == head {
            self.ec.frames[depth - 1].pc = head + 1;
        }
        if limit != 0 && e.count + 1 >= limit {
            // A send done as instructions that keeps leaving: the send, in the next body.
            if let Op::Send(_, _, site) = code.ops[e.pc as usize].get() {
                self.jit_record(site, crate::jit::SAW_OTHER);
            }
            // Guards before a loop that fail and teach the profile nothing: at their ops next time.
            self.jit.no_hoist[self.jit.entries[e.entry as usize].func as usize] |= pre;
            self.jit_give_up(e.entry as usize);
        }
        self.jit_leave(depth - 1)
    }

    /// The registers of exit `e` whose values are doubles (in `saved`, not in registers of
    /// the frame, so they are read after the other stores): each gets the Float, a flonum or
    /// an object.  The frame's other registers are stored, so an allocation here finds every
    /// root in the frame (docs/jit.md 4.2), and each Float is in its register before the next
    /// one is made.  One Float is made of a double that several registers get.
    #[cold]
    #[inline(never)]
    fn jit_exit_box(&mut self, e: &crate::jit::ExitInfo, saved: &[u64], base: usize, at: usize) {
        let first = e.moves as usize + e.len as usize;
        for i in first..first + e.doubles as usize {
            let m = self.jit.exit_moves[i];
            // (a flonum allocates nothing: a checking build collects here for it too)
            #[cfg(any(debug_assertions, feature = "gc_check"))]
            self.gc_point_frame(at);
            // (a caller's value that is its callee's argument: one Float)
            if let Some(o) = self.jit.exit_moves[first..i].iter().find(|o| o.same_place(&m)) {
                self.ec.regs[base + m.slot as usize] = self.ec.regs[base + o.slot as usize];
                continue;
            }
            let d = f64::from_bits(self.jit.read_place(m, saved, |_| unreachable!("a double in a register of the frame")));
            let v = match Value::flonum(d) {
                Some(v) => {
                    self.jit.exit_boxed.0 += 1;
                    v
                }
                None => {
                    self.jit.exit_boxed.1 += 1;
                    self.jit_sp(at);
                    self.new_float_object(d)
                }
            };
            self.ec.regs[base + m.slot as usize] = v;
        }
    }

    /// The frame `at` leaves its machine code: the interpreter goes on with the frame on top
    /// (at its pc), or the exception in `jit_err` is on its way out of frame `at`.  What its
    /// body returns: `CONT` / `EXC` to the `enter_jit` under it; but if the body was entered
    /// by a native call (`NATIVE`) nothing under it can go on with the frame, so it is
    /// finished here, in a nested `run` (docs/jit.md 3.5), and the body returns the frame's
    /// value, or `EXC` with the frame gone.
    pub(super) fn jit_leave(&mut self, at: usize) -> u64 {
        if self.ec.frames.get(at).is_none_or(|f| f.flags & NATIVE == 0) {
            return if self.jit_err.is_some() { EXC } else { CONT };
        }
        self.jit_sp(at);
        if let Some(e) = self.jit_err.take() {
            debug_assert!(self.ec.frames.len() == at + 1, "an exception out of a frame that is not on top");
            // One step of `unwind`: the frame is `ENTRY`, so it stops there.
            match self.unwind(e) {
                // a handler of the frame: it goes on there
                Ok(()) => {}
                // the frame is what a `return` or a `break` leaves
                Err(Ok(v)) => return v.raw(),
                Err(Err(e)) => {
                    self.jit_err = Some(e);
                    return EXC;
                }
            }
        }
        // `run` under this may enter machine code for the frame again: then it is there to go on.
        self.ec.frames[at].flags &= !NATIVE;
        self.jit.ran[2] += 1;
        self.jit_finish(at)
    }

    /// `sp` for the frame `at`, before something allocates or `run` saves `sp` to put it back.
    /// Machine code keeps none: what is there is of the helper that ran last, maybe in a
    /// frame above that has returned since, and the registers between this frame's end and
    /// that were not roots of the collections in between.  (`jit_op` and `jit_direct` set it
    /// as they are entered.)
    #[inline]
    pub(super) fn jit_sp(&mut self, at: usize) {
        let f = &self.ec.frames[at];
        self.ec.sp = f.base as usize + self.codes[f.func.0 as usize].frame as usize;
    }

    /// Runs the frame on top (and the `ENTRY` frame `at` it returns to) in the interpreter.
    fn jit_finish(&mut self, at: usize) -> u64 {
        match self.run() {
            Ok(v) => v.raw(),
            Err(e) => {
                // (`run` that finds the native stack at its end pops one frame only)
                self.ec.frames.truncate(at);
                self.jit_err = Some(e);
                EXC
            }
        }
    }

    /// What a cell without machine code calls (`Jit::thunk`): machine code pushed the frame
    /// whose record is at `frame`, and the interpreter runs it (it counts its `Enter`, and may
    /// compile it).
    pub(crate) fn jit_run(&mut self, frame: usize) -> u64 {
        let depth = self.jit_sync(frame);
        self.jit_sp(depth - 1);
        self.ec.frames.last_mut().expect("no frame").flags &= !NATIVE;
        self.jit.ran[3] += 1;
        self.jit_finish(depth - 1)
    }

    /// A body one of whose exits is taken too often: its function counts again and gets
    /// another body, with what the profile has seen meanwhile, or (after `MAX_BODIES`) stays
    /// the interpreter's.  The frames in the body go on in it; its code stays (no code GC).
    #[cold]
    #[inline(never)]
    fn jit_give_up(&mut self, entry: usize) { self.jit_retire(entry, Retired::Exits) }

    /// `send_miss` filled the cache of `site` with a method that a send can call natively.
    /// If the function of the frame on top (the sender) has a body, the body was made before
    /// the site ran, and leaves the send to the interpreter: it is retired, so that the next
    /// one (after `threshold` more calls, which fill other caches) calls natively.  At most
    /// `MAX_RELINKED` times a function.
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_late(&mut self, site: u32) {
        let Some(fi) = self.ec.frames.last().map(|f| f.func.0 as usize) else { return };
        let entry = self.jit.live.get(fi).copied().flatten();
        let loops = self.jit_loops(fi as u32);
        if entry.is_none() && loops.is_empty() || self.jit.site_seen.get(site as usize).is_some_and(|s| *s) {
            return;
        }
        if self.jit.relinked[fi] < crate::jit::MAX_RELINKED {
            self.jit.relinked[fi] += 1;
            if let Some(entry) = entry {
                self.jit_retire(entry as usize, Retired::Late);
            }
            // The frame is in a loop's body, maybe: it leaves at a patch point, and the loop
            // is compiled again when it has counted.
            loops.into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::Late));
        } else {
            self.jit.see_site(site);
        }
    }

    /// The loops' bodies of `func` that their `loop_head` ops enter.
    fn jit_loops(&self, func: u32) -> Vec<u32> { self.jit.loops.iter().filter(|l| l.0 == func).map(|l| l.2).collect() }

    /// The word in register `r` of the frame on top.
    pub(crate) fn jit_reg_bits(&self, r: u32) -> u64 { self.ec.regs[self.cur().base as usize + r as usize].raw() }

    /// The body `entry` is no longer what its function is entered by: the `Enter` counts
    /// again, the cells that held the body hold the thunk.  Given up for its exits, it counts
    /// (after `MAX_BODIES` the function stays the interpreter's); retired for what it assumed
    /// of the world, or for the sends it could call natively by now, it does not.
    pub(super) fn jit_retire(&mut self, entry: usize, why: Retired) {
        let counted = why == Retired::Exits;
        let e = &mut self.jit.entries[entry];
        e.limit = 0;
        let (func, head) = (e.func as usize, e.head);
        if head != 0 {
            // A loop's body: its `loop_head` counts again, or the loop stays the interpreter's.
            let Some(at) = self.jit.loops.iter().position(|l| l.2 as usize == entry) else { return };
            self.jit.loops.swap_remove(at);
            let made = self.jit.loop_bodies.entry((func as u32, head)).or_insert(1);
            if !counted {
                *made -= 1;
            }
            let again = *made < crate::jit::MAX_BODIES;
            if why == Retired::World {
                self.jit.redone[func] = self.jit.redone[func].saturating_add(1);
            }
            if again {
                // Retired for a better body, the loop is compiled again at its next turn
                // (what the interpreter has seen is the same); else it counts first.
                let n = if why == Retired::Late { self.jit.opts.threshold - 1 } else { 0 };
                self.codes[func].ops[head as usize].set(Op::LoopHead(n));
            } else {
                crate::jit::loop_off(self.codes[func], head);
            }
            if counted {
                self.jit.given_up.0 += 1;
                self.jit.given_up.1 += !again as u32;
            }
            return;
        }
        // unless another body is (or none)
        if self.jit.live.get(func).copied().flatten() != Some(entry as u32) {
            return;
        }
        self.jit.live[func] = None;
        if !counted {
            self.jit.bodies[func] -= 1;
        }
        if why == Retired::World {
            self.jit.redone[func] = self.jit.redone[func].saturating_add(1);
        }
        let again = self.jit.bodies[func] < crate::jit::MAX_BODIES;
        self.codes[func].ops[0].set(if again { Op::Enter(0) } else { Op::Jump(1) });
        if counted {
            self.jit.given_up.0 += 1;
            self.jit.given_up.1 += !again as u32;
        }
        self.jit.refresh_cells(func as u32);
    }

    /// What the body `entry` assumed is no longer so: its patch points are made jumps to
    /// their exits, so that a frame in it leaves before its next native call (docs/jit.md
    /// 4.3), and the body is retired.
    #[cold]
    #[inline(never)]
    pub(super) fn jit_invalidate(&mut self, entry: usize, why: Retired) {
        if std::mem::replace(&mut self.jit.info[entry].patched, true) {
            return;
        }
        self.jit.patch(entry);
        self.jit.deps.retain(|d| d.0 as usize != entry);
        self.jit.redef_deps.retain(|d| d.0 as usize != entry);
        self.jit.alloc_deps.retain(|d| d.0 as usize != entry);
        self.jit.const_deps.retain(|d| d.0 as usize != entry);
        self.jit_retire(entry, why);
    }

    /// `Vm::redefined` was `before`: the bodies whose typed ops assumed an operator was not
    /// redefined that is now are invalid (their `GuardNotRedefined` is a patch point).
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_bops_redefined(&mut self, before: &[u16]) {
        let now = self.redefined;
        let mut hit: Vec<u32> = self.jit.redef_deps.iter().filter(|d| now[d.1 as usize] & !before[d.1 as usize] & d.2 != 0).map(|d| d.0).collect();
        hit.dedup();
        hit.into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::World));
    }

    /// The bit of `Vm::redefined` for the class of a typed op.
    pub(crate) fn jit_redef_bit(class: crate::jit::kassan::Num) -> u16 {
        if class == crate::jit::kassan::Num::Fix { INTEGER_FLAG } else { FLOAT_FLAG }
    }

    pub(crate) fn jit_is_redefined(&self, op: u8, bit: u16) -> bool { self.redefined[op as usize] & bit != 0 }

    /// A method table changed (the entry `mid`; None: any): the bodies with a native call of
    /// a method of that name are invalid.  Called where `Vm::serial` changes, so a body is
    /// valid as long as an inline cache filled when it was compiled would be.
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_methods_changed(&mut self, mid: Option<Sym>) {
        let mut hit: Vec<u32> = self.jit.deps.iter().filter(|d| mid.is_none_or(|m| d.2 == m.0)).map(|d| d.0).collect();
        hit.dedup();
        hit.into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::World));
    }

    /// Singleton classes were released (their numbers will be other classes'): the bodies
    /// that name one, for a call or as `self`'s, are invalid.
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_classes_released(&mut self, dead: &dyn Fn(ClassId) -> bool) {
        let mut hit: Vec<u32> = self.jit.deps.iter().filter(|d| dead(ClassId(d.1))).map(|d| d.0).collect();
        hit.extend(self.jit.info.iter().enumerate().filter(|(_, i)| !i.patched && i.self_class.is_some_and(|c| dead(ClassId(c)))).map(|(n, _)| n as u32));
        hit.dedup();
        hit.into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::World));
    }

    /// `enter_jit_calls` met a `self` of another class than the body `entry` assumes: the
    /// function is used with several, and its next body assumes none.  The body stays good
    /// for the frames in it.
    #[cold]
    #[inline(never)]
    fn jit_class_miss(&mut self, entry: usize) {
        let func = self.jit.entries[entry].func as usize;
        self.jit.poly[func] = true;
        self.jit_retire(entry, Retired::World);
    }

    /// The object `v`, of class `was`, has a singleton class from now on.  A body that assumes
    /// `self`'s class (`RecvGuard::SelfClass`) compares it only when it is entered, so the
    /// bodies that may be running with `v` as `self` leave at their next native call (their
    /// patch points), and the functions' next bodies assume no class: those of the frames of
    /// every fiber whose `self` is `v`.  Any other body meets `v` where the class is compared
    /// (for a builtin's loop over a block: see `block_call`).  Its other assumption, that
    /// `self` is a heap object (`self_heap`), still holds.  Nothing in machine code pays for
    /// this; making a singleton class looks at the frames if a body assumes the class at all.
    #[cold]
    #[inline(never)]
    pub(super) fn jit_class_changed(&mut self, v: Value, was: ClassId) {
        let assumes = |i: &crate::jit::BodyInfo| !i.patched && i.self_class == Some(was.0);
        if !self.jit.info.iter().any(assumes) {
            return;
        }
        let mut funcs: Vec<u32> = Vec::new();
        for ec in std::iter::once(&self.ec).chain(self.fibers.contexts()) {
            funcs.extend(ec.frames.iter().filter(|f| ec.regs.get(f.base as usize) == Some(&v)).map(|f| f.func.0));
        }
        // (retired bodies too: a frame may be in one)
        let hit: Vec<usize> = (0..self.jit.info.len()).filter(|&e| assumes(&self.jit.info[e]) && funcs.contains(&self.jit.entries[e].func)).collect();
        for e in hit {
            let func = self.jit.entries[e].func as usize;
            self.jit.poly[func] = true;
            self.jit_invalidate(e, Retired::World);
        }
    }

    /// The profile of a send site's receivers (docs/jit-survey.md 1.9): the site's cache
    /// missed for a receiver of `class`.  JIT mode only.
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_saw_class(&mut self, site: u32, class: ClassId) {
        let p = &mut self.jit.recv;
        if p.len() <= site as usize {
            p.resize(site as usize + 1, Default::default());
        }
        let r = &mut p[site as usize];
        r.misses = r.misses.saturating_add(1);
        if !r.classes[..r.n as usize].contains(&class.0) {
            match r.classes.get_mut(r.n as usize) {
                Some(c) => {
                    *c = class.0;
                    r.n += 1;
                }
                None => r.more = true,
            }
        }
    }

    /// The name of the method the send site calls (`jit_stats`).
    pub(crate) fn jit_site_name(&self, site: usize) -> String { self.sites[site].mid.name() }

    /// `jit_op` in the frame on top.
    pub(crate) fn jit_op_top(&mut self, pc: usize) -> u64 {
        let (func, base) = self.ec.frames.last_mut().expect("no frame").jit_at((pc & !crate::jit::STEP) as u32);
        self.jit_op(pc, func, base, None)
    }

    /// What the sends of `code` may call natively, by the inline caches as they are now
    /// (`send_op`'s fast call: a method of required parameters only, called with as many
    /// plain arguments and no block, whose frame is small), and the class of `self` in the
    /// frame on top if the body may assume it.  None: no native calls in this body.
    pub(crate) fn jit_sites(&mut self, func: FuncId, code: &Code) -> Option<crate::jit::build::Sites> {
        let fi = func.0 as usize;
        if self.jit.redone[fi] >= crate::jit::MAX_REDONE {
            return None;
        }
        let (mut callees, mut twice) = (std::collections::HashMap::new(), Vec::new());
        let mut bound = std::collections::HashMap::new();
        let mut attrs = std::collections::HashMap::new();
        let mut attr_sites = std::collections::HashMap::new();
        let mut builtins = std::collections::HashSet::new();
        let mut leaves = std::collections::HashMap::new();
        let mut sym_sends = std::collections::HashMap::new();
        let mut known = std::collections::HashMap::new();
        let base = self.cur().base as usize;
        let class = self.class_of(self.ec.regs[base]);
        for (pc, op) in code.ops.iter().enumerate() {
            let Op::Send(dst, recv, site) = op.get() else { continue };
            // A send to `self` that has not run (the second call of `fib` when the first
            // has not returned yet): its cache is filled as the send would fill it.
            if recv == 0 && self.caches[site as usize].serial != self.serial {
                self.send_miss(class, site, base);
            }
            let c = self.caches[site as usize];
            if c.serial == self.serial && c.fast == 0 && let Some(callee) = self.jit_block_callee(&c, site, pc as u32, dst, true) {
                if callees.insert(site, callee).is_some() {
                    twice.push(site);
                }
                continue;
            }
            let args = self.sites[site as usize].args.get(&code.pool);
            if c.serial == self.serial && let Method::Func(id, owner, mid, cref) = c.method && let Some((frame, list)) = self.site_call(&c, args) {
                // Decided by this body, one way or the other (`jit_late`).
                self.jit.see_site(site);
                if frame as usize > SMALL_FRAME {
                    continue;
                }
                self.jit_one_scope(id.0, cref);
                let Some(cell) = self.jit.cell(id.0, c.class.0) else { continue };
                // The callee's body was made when nothing called it natively (`BodyInfo::native`):
                // its next one can be.
                if let Some(e) = self.jit.live.get(id.0 as usize).copied().flatten() && !self.jit.info[e as usize].native {
                    self.jit_retire(e as usize, Retired::Late);
                }
                let guard = if c.class == ClassId::INTEGER {
                    RecvGuard::Fixnum
                } else if self.jit.opts.heap && self.jit_heap_class(c.class) {
                    RecvGuard::Heap
                } else {
                    RecvGuard::Class
                };
                // the caller's pc while the callee runs: past the send
                let desc = self.jit.desc(crate::jit::Desc { func: id.0, owner: owner.0, mid: mid.0, cref, frame: code.frame, pc: pc as u32 + 1, block: false });
                if let Some(b) = list {
                    bound.insert(site, b);
                }
                // One op a site: the descriptor has the op's pc.
                if callees.insert(site, Callee { func: id.0, owner: owner.0, mid: mid.0, name: self.sites[site as usize].mid.0, cref, frame, class: c.class.0, cell, site, pc: pc as u32, dst, desc, full: self.jit.full.get(id.0 as usize).is_some_and(|f| *f), guard, alloc: None, block: crate::jit::kassan::BlockUse::None }).is_some() {
                    twice.push(site);
                }
            } else if c.serial == self.serial && c.fast != 0 && matches!(c.method, Method::Builtin(..)) {
                // `send` of a Symbol (`SEND_SYMBOL`): `jit_send_sym`; `send_op_other`'s plain
                // call of a builtin: `send_builtin`.
                if c.fast == SEND_SYMBOL {
                    let s = &self.sites[site as usize];
                    sym_sends.insert(site, (s.splat.any(), s.args.start, s.args.len));
                } else {
                    builtins.insert(site);
                    if let Some(l) = self.jit_leaf(site, &c) {
                        leaves.insert(site, (l, c.args));
                    }
                    if let Some(k) = self.jit_known(site, &c, code) {
                        known.insert(site, k);
                    }
                }
                // `Class#new` of a class whose objects are made in line (docs/jit.md 5.15).
                if self.jit.opts.heap && self.is_class_new(c.method) {
                    self.jit.see_site(site);
                    if let Some((callee, list)) = self.jit_new_site(code, pc, recv, site) {
                        list.map(|b| bound.insert(site, b));
                        if callees.insert(site, callee).is_some() {
                            twice.push(site);
                        }
                    }
                }
            } else if c.serial == self.serial && self.is_class_new(c.method) && matches!(self.sites[site as usize].kw.get(), crate::insn::Keywords::Names(_)) {
                // `C.new(k: 1)` (`Vm::new_names`).
                self.jit.see_site(site);
                if self.jit.opts.heap && let Some((callee, list)) = self.jit_new_site(code, pc, recv, site) {
                    list.map(|b| bound.insert(site, b));
                    if callees.insert(site, callee).is_some() {
                        twice.push(site);
                    }
                }
            } else if c.serial == self.serial && matches!(c.method, Method::AttrReader(_) | Method::AttrWriter(_)) {
                // `send_slow`'s plain call of an `attr_*` method.
                if let Some((writer, arg, a)) = self.jit_attr_site(site, &c, code) {
                    attrs.insert(site, (writer, arg));
                    a.map(|a| attr_sites.insert(site, a));
                }
            }
        }
        callees.retain(|s, _| !twice.contains(s));
        let (yield_to, yields) = self.jit_yield_sites(code);
        // (after the callees: their scopes are known)
        let same = Some(self.redefined[BinaryOp::Eqq as usize]);
        let scope = (self.cur().cref, code.block_level > 0);
        let consts = if scope.1 || self.jit_one_scope(func.0, scope.0) { self.jit_const_sites(func.0, scope.0, code) } else { Default::default() };
        let self_class = (!self.jit.poly[fi]).then_some(class.0);
        // (the classes of immediates: of numbers, of nil, true, false and Symbols, and those of classes)
        let this = self.ec.regs[base];
        let self_heap = this.is_object() && self.jit_heap_class(class);
        let heap = if self.jit.opts.heap { self.jit_heap_sites(code) } else { Default::default() };
        // (a `self` whose slots are out of line has another shape after the next collection)
        let ext = this.is_object() && self.heap.shape(this) & crate::heap::SHAPE_EXT != 0;
        self.jit.out_of_line = ext && self.jit.opts.heap && self.jit.opts.opt;
        let ivars = (self.jit.opts.heap && self.jit.opts.opt && !ext && self.jit.shapes_left.get(&func.0).is_none_or(|n| *n < crate::jit::MAX_SHAPES_LEFT)).then(|| Self::jit_heap(true));
        Some(crate::jit::build::Sites { callees, bound, self_class, self_heap, attr_sites, attrs, builtins, leaves, known, yield_to, yields, sym_sends, heap, consts, scope: Some(scope), same, ivars, clone: None, not: false, yield_calls: Default::default(), block_given: None, block: false })
    }

    /// The helper that the plain send at `site` of a builtin of Array has, by its cache `c`.
    fn jit_leaf(&self, site: u32, c: &Cache) -> Option<Leaf> {
        if c.fast != 1 || !self.jit_own_builtin(site, ClassId::ARRAY) {
            return None;
        }
        match (&*self.sites[site as usize].mid.name(), c.nargs) {
            ("rotate!", 1) => Some(Leaf::Rotate),
            ("[]=", 3) => Some(Leaf::AsetPart),
            _ => None,
        }
    }

    /// Does the cache of `site` hold, for receivers of `class`, the builtin that the class
    /// defines under the name the site sends?
    #[inline(always)]
    fn jit_own_builtin(&self, site: u32, class: ClassId) -> bool {
        let c = &self.caches[site as usize];
        c.class == class && c.serial == self.serial && matches!(c.method, Method::Builtin(_, _, owner, mid) if owner == class && mid == self.sites[site as usize].mid)
    }

    /// `r` is an Array that is not frozen, and the send at `site` calls Array's own builtin.
    #[inline(always)]
    fn jit_leaf_array(&self, r: Value, site: u32) -> bool {
        r.is_object() && self.heap.class(r) == ClassId::ARRAY && !crate::shape::is_frozen(self.heap.shape(r)) && self.jit_own_builtin(site, ClassId::ARRAY)
    }

    /// `rotate!(n)` of an Array that may be changed: itself.  Else `MISS`.
    #[inline(always)]
    pub(crate) fn jit_rotate(&mut self, r: Value, n: Value, site: u32) -> u64 {
        if !n.is_fixnum() || !self.jit_leaf_array(r, site) {
            return MISS;
        }
        crate::array::rotate(self.heap.elems_mut(r), n.as_fixnum());
        r.raw()
    }

    /// `r[at, n] = with` of an Array that may be changed, a place in it and another Array:
    /// `with`.  Else `MISS`.  No collection (a growth is charged).
    #[inline(always)]
    pub(crate) fn jit_aset_part(&mut self, r: Value, at: Value, n: Value, with: Value, site: u32) -> u64 {
        if !at.both_fixnum(n) || r == with || !self.jit_leaf_array(r, site) || !with.is_object() || self.heap.array(with).is_none() {
            return MISS;
        }
        let (at, n, len) = (at.as_fixnum(), n.as_fixnum(), self.heap.elems(r).len());
        if at < 0 || n < 0 || at as usize > len {
            return MISS;
        }
        let at = at as usize;
        self.heap.array_splice(r, at..at + (n as usize).min(len - at), with);
        with.raw()
    }

    /// The builtin of the plain send at `site` that a body does with its own instructions
    /// (docs/jit-opt.md 10), by the site's cache `c`: the method as `Vm::def` made it (an
    /// alias has the name it was made under), for a receiver of the class it is defined in.
    /// With the class and the name it is found by: the body's dependency.
    pub(super) fn jit_known(&self, site: u32, c: &Cache, code: &Code) -> Option<(crate::jit::build::Known, u32, u32)> {
        use crate::jit::build::Known;
        use crate::jit::kassan::{Arith, Unary};
        let st = self.sites[site as usize];
        let Method::Builtin(_, _, owner, name) = c.method else { return None };
        if c.fast != 1 || owner != c.class || name != st.mid || !matches!(st.block, SiteBlock::None) || st.splat.any() || st.kw.any() {
            return None;
        }
        let nargs = st.args.get(&code.pool).len();
        let k = match (&*name.name(), nargs) {
            ("sqrt", 1) if self.math.made() && self.classes[self.math.module.0 as usize].meta == Some(owner) => {
                let to_f = crate::insn::intern("to_f");
                let ints = matches!(self.lookup_entry(ClassId::INTEGER, to_f), Some((Method::Builtin(_, _, ClassId::INTEGER, m), _, _)) if m == to_f);
                Known::Sqrt(Value::class(self.math.module).raw(), ints)
            }
            ("abs", 0) if owner == ClassId::FLOAT => Known::Float(Unary::Abs),
            ("-@", 0) if owner == ClassId::FLOAT => Known::Float(Unary::Neg),
            ("to_f", 0) if owner == ClassId::FLOAT => Known::Float(Unary::Same),
            ("to_i", 0) if owner == ClassId::FLOAT => Known::FloatToI,
            ("to_f", 0) if owner == ClassId::INTEGER => Known::IntToF,
            ("^", 1) if owner == ClassId::INTEGER => Known::Xor,
            ("even?", 0) if owner == ClassId::INTEGER => Known::Parity(true),
            ("odd?", 0) if owner == ClassId::INTEGER => Known::Parity(false),
            ("zero?", 0) if owner == ClassId::INTEGER => Known::Zero,
            ("-@", 0) if owner == ClassId::INTEGER => Known::Int(Arith::Sub, 0),
            ("~", 0) if owner == ClassId::INTEGER => Known::Int(Arith::Xor, -1),
            ("succ" | "next", 0) if owner == ClassId::INTEGER => Known::Int(Arith::Add, 1),
            ("pred", 0) if owner == ClassId::INTEGER => Known::Int(Arith::Sub, 1),
            _ => return None,
        };
        Some((k, c.class.0, name.0))
    }

    /// What the plain `yield`s of `code` may call natively without asking (docs/jit.md 5.10):
    /// the block of the frame on top (the one the body is made in), if it is one that
    /// `enter_block_fast` takes; and for each `yield` whose arguments that block takes, its
    /// descriptor.  The block's function gets a cell for a `self` of any class: its body is
    /// retired if machine code may not call it, or if it assumes a class.
    fn jit_yield_sites(&mut self, code: &Code) -> (Option<crate::jit::kassan::YieldTo>, std::collections::HashMap<u32, u32>) {
        let mut yields = std::collections::HashMap::new();
        let Some(br) = self.ec.blocks.get(self.cur().blk as usize).copied() else { return (None, yields) };
        if br.sym.is_some() || br.lambda {
            return (None, yields);
        }
        let bc = self.codes[br.func.0 as usize];
        if !bc.fast_block || bc.nregs as usize >= SMALL_FRAME || bc.frame as usize > SMALL_FRAME {
            return (None, yields);
        }
        let takes = |len: u32| len >= bc.fast_lo && len - bc.fast_lo <= bc.fast_span && (len as usize) < SMALL_FRAME;
        if !code.ops.iter().any(|op| matches!(op.get(), Op::InvokeBlock(_, _, len, _, false) if takes(len))) {
            return (None, yields);
        }
        let Some(cell) = self.jit.cell(br.func.0, crate::jit::ANY_CLASS) else { return (None, yields) };
        for (pc, op) in code.ops.iter().enumerate() {
            if let Op::InvokeBlock(_, _, len, _, false) = op.get() && takes(len) {
                let desc = self.jit.desc(crate::jit::Desc { func: br.func.0, owner: 0, mid: 0, cref: 0, frame: code.frame, pc: pc as u32 + 1, block: true });
                yields.insert(pc as u32, desc);
            }
        }
        // The block's next body assumes no class of `self` (the site does not compare it).
        let bf = br.func.0 as usize;
        self.jit.room(bf);
        self.jit.poly[bf] = true;
        if let Some(e) = self.jit.live[bf] && (!self.jit.info[e as usize].native || self.jit.info[e as usize].self_class.is_some()) {
            self.jit_retire(e as usize, Retired::Late);
        }
        (Some(crate::jit::kassan::YieldTo { func: br.func.0, frame: bc.frame, nregs: bc.nregs, lo: bc.fast_lo, span: bc.fast_span, cell }), yields)
    }

    /// Where machine code finds what a native call reads and writes.
    pub(crate) fn jit_layout() -> Layout {
        use std::mem::offset_of;
        let at = |n: usize| n as i32;
        // `lower::frame_record` writes each pair with one store (the descriptor and `COMPACT` too).
        const _: () = assert!(offset_of!(Frame, dst) == offset_of!(Frame, pc) + 4 && offset_of!(Frame, own) == offset_of!(Frame, blk) + 4);
        const _: () = assert!(offset_of!(Frame, flags) == offset_of!(Frame, cref) + 4);
        Layout {
            frame_size: at(size_of::<Frame>()),
            f_func: at(offset_of!(Frame, func)),
            f_base: at(offset_of!(Frame, base)),
            f_pc: at(offset_of!(Frame, pc)),
            f_blk: at(offset_of!(Frame, blk)),
            f_own: at(offset_of!(Frame, own)),
            f_cref: at(offset_of!(Frame, cref)),
            f_flags: at(offset_of!(Frame, flags)),
            f_owner: at(offset_of!(Frame, method.0)),
            f_mid: at(offset_of!(Frame, method.1)),
            f_home: at(offset_of!(Frame, home)),
            native_flags: ENTRY | IS_HOME | NATIVE,
            no_block: NO_BLOCK,
            vm_frame_serial: at(offset_of!(Vm, frame_serial)),
            vm_limit: at(offset_of!(Vm, ints) + offset_of!(crate::interrupt::Words, jit_limit)),
            vm_int_flag: at(offset_of!(Vm, ints) + offset_of!(crate::interrupt::Words, flag)),
            vm_cells: at(offset_of!(Vm, jit) + crate::jit::Jit::cells_offset()),
            vm_clone_runs: at(offset_of!(Vm, jit) + crate::jit::Jit::clone_runs_offset()),
            b_size: at(size_of::<BlockRef>()),
            b_func: at(offset_of!(BlockRef, func)),
            b_lambda: at(offset_of!(BlockRef, lambda)),
            b_self: at(offset_of!(BlockRef, self_v)),
            b_env: at(offset_of!(BlockRef, env)),
            vm_blocks: at(offset_of!(Vm, ec) + offset_of!(Ctx, blocks_base)),
            vm_consts: at(offset_of!(Vm, jit) + crate::jit::Jit::const_vals_offset()),
        }
    }

    /// The profile of a binary `opt_*` op (docs/jit.md 5.4): its send ran, on these operands.
    /// The op's own case in `run` records nothing.  Two flonums are `SAW_FLONUM` only where the
    /// op has no Float case but the send (`==`, `!=`): elsewhere their send ran because the
    /// result has no flonum, or the operator is redefined, and the op is not to be typed.
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_profile(&mut self, op: Op, site: u32, x: Value, y: Value) {
        use crate::jit::{SAW_FIXNUM, SAW_FLOAT, SAW_FLONUM, SAW_OTHER};
        let imm = |v: Value| v.is_fixnum() || v.is_flonum();
        let num = |v: Value| imm(v) || v.is_object() && self.class_of(v) == ClassId::FLOAT;
        let saw = match () {
            _ if x.both_fixnum(y) => SAW_FIXNUM,
            _ if x.both_flonum(y) && matches!(op.binary_op(), Some(BinaryOp::Eq | BinaryOp::Neq)) => SAW_FLONUM,
            // (a tail call: nothing more is alive across `class_of` below for it)
            _ if imm(x) && imm(y) => return self.jit_profile_mixed(op, site, x, y),
            _ if num(x) && num(y) => SAW_FLOAT,
            _ => SAW_OTHER,
        };
        self.jit_record(site, saw);
    }

    /// `jit_profile` of an op on two Strings that `opt_str` did without its send.
    #[inline(always)]
    pub(crate) fn jit_saw_other(&mut self, site: u32) { self.jit_record(site, crate::jit::SAW_OTHER) }

    /// `jit_profile` of a Fixnum and a flonum (or two flonums, for an operator that is not
    /// `==` or `!=`): for `==` and `!=`, a Fixnum that a double holds (comparing the doubles
    /// is exact) and a flonum are told apart, as `Vm::opt_float` does for the other
    /// operators.  Apart from `jit_profile`: what is no number pays nothing for it (the
    /// `+` of a String comes there; alloc_small, 11 instructions an op when it was inside).
    #[cold]
    #[inline(never)]
    fn jit_profile_mixed(&mut self, op: Op, site: u32, x: Value, y: Value) {
        use crate::jit::{SAW_FIX_FLO, SAW_FLO_FIX, SAW_FLOAT};
        let small = |v: Value| v.is_fixnum() && v.as_fixnum().unsigned_abs() <= 1 << 53;
        let saw = match () {
            _ if !matches!(op.binary_op(), Some(BinaryOp::Eq | BinaryOp::Neq)) => SAW_FLOAT,
            _ if small(x) && y.is_flonum() => SAW_FIX_FLO,
            _ if x.is_flonum() && small(y) => SAW_FLO_FIX,
            _ => SAW_FLOAT,
        };
        self.jit_record(site, saw);
    }

    /// may be a type the profile had not seen (`jit_exit`), the body is given up at once.
    #[inline(always)]
    fn jit_record(&mut self, site: u32, saw: u8) {
        if self.jit.profile.get(site as usize).is_none_or(|p| p & saw == 0) {
            self.jit_record_new(site, saw);
        }
    }

    #[cold]
    #[inline(never)]
    fn jit_record_new(&mut self, site: u32, saw: u8) {
        let p = &mut self.jit.profile;
        if p.len() <= site as usize {
            p.resize(site as usize + 1, 0);
        }
        p[site as usize] |= saw;
        if let Some((entry, func)) = self.jit.learn_for && func == self.cur_func().0 {
            self.jit.learn_for = None;
            let j = &mut self.jit;
            // (not the bit that was seen just now)
            j.assumed.iter().filter(|a| a.0 == entry).for_each(|a| j.profile[a.1 as usize] &= !a.2 | if a.1 == site { saw } else { 0 });
            j.assumed.retain(|a| a.0 != entry);
            if self.jit.entries[entry as usize].func == func {
                self.jit_give_up(entry as usize);
            } else {
                self.jit_clone_left(entry as usize, func, true);
            }
        }
    }

    /// A Float op that `opt_float` did without its send, in JIT mode: `saw` at its site, and
    /// one op less to learn from.
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_saw(&mut self, op: Op, saw: u8) {
        if self.jit.learn != 0 {
            self.jit.learn -= 1;
            if self.jit.learn == 0 {
                self.jit_learn(false);
            }
        }
        if let Some(site) = op.binary_site() {
            self.jit_record(site, saw);
        }
    }

    /// Learning: `run` leaves its flonum ops to `opt_float`, which records them
    /// (`FLOAT_PROFILE_FLAG`), for the next `LEARN_OPS` of them.  Otherwise `run` does two
    /// flonums itself and the profile does not see them.
    fn jit_learn(&mut self, on: bool) {
        for op in FLONUM_OPS {
            let r = &mut self.redefined[op as usize];
            *r = if on { *r | FLOAT_PROFILE_FLAG } else { *r & !FLOAT_PROFILE_FLAG };
        }
        crate::interrupt::set_ops(&self.redefined);
        self.jit.learn = if on { crate::jit::LEARN_OPS } else { 0 };
    }

    /// A side exit was taken at `pc`, by a body of `entry`: was it for a class of operands
    /// that the interpreter's redoing the op will not record?  Two flonums where none were
    /// seen: the interpreter learns for a while (the frame goes on in it, and the function's
    /// next body is built from what that sees).  Two Fixnums where flonums were seen: recorded
    /// here.  Before a loop (`Pre`): the guards are of the loop's ops, so it learns as well.
    /// Where flonums were seen and these are not two Fixnums (a Float that is no flonum, or
    /// the result is none): the interpreter's send records that, and the body is given up for
    /// one whose op there does not leave (`FloatOrInterp`).  True: the exit was before a loop.
    fn jit_exit_learn(&mut self, code: &Code, pc: u32, base: usize, entry: u32, func: u32) -> bool {
        use crate::jit::{SAW_FIX_FLO, SAW_FIXNUM, SAW_FLO_FIX, SAW_FLONUM};
        // (typed as flonum ops: two flonums, or a Fixnum and a flonum)
        const FLO: u8 = SAW_FLONUM | SAW_FIX_FLO | SAW_FLO_FIX;
        let op = code.ops[pc as usize].get().unfused();
        self.jit.learn_for = None;
        let reg = |v: u32| self.ec.regs[base + v as usize];
        let (x, y) = match op {
            Op::OptPlus(_, a, b, _) | Op::OptMinus(_, a, b, _) | Op::OptMult(_, a, b, _) | Op::OptDiv(_, a, b, _) | Op::OptMod(_, a, b, _) => (reg(a), reg(b)),
            Op::OptLt(_, a, b, _) | Op::OptLe(_, a, b, _) | Op::OptGt(_, a, b, _) | Op::OptGe(_, a, b, _) | Op::OptEq(_, a, b, _) | Op::OptNeq(_, a, b, _) => (reg(a), reg(b)),
            Op::OptAnd(_, a, b, _) | Op::OptOr(_, a, b, _) | Op::OptGtgt(_, a, b, _) | Op::OptEqq(_, a, b, _) => (reg(a), reg(b)),
            Op::OptPlusImm(_, a, i, _) | Op::OptMinusImm(_, a, i, _) | Op::OptLtImm(_, a, i, _) | Op::OptLeImm(_, a, i, _) | Op::OptGtImm(_, a, i, _) | Op::OptGeImm(_, a, i, _) => (reg(a), Value::from_i32(i)),
            Op::OptEqImm(_, a, i, _) | Op::OptNeqImm(_, a, i, _) | Op::OptAndImm(_, a, i, _) | Op::OptModImm(_, a, i, _) | Op::OptOrImm(_, a, i, _) => (reg(a), Value::from_i32(i)),
            // a patch point: nothing of types
            Op::Send(..) => return false,
            // an op on the heap in a clone (guards before a loop are the body's own)
            _ if self.jit.entries[entry as usize].func != func => return false,
            _ => {
                self.jit.learn_for = Some((entry, func));
                self.jit_learn(true);
                return true;
            }
        };
        let Some(site) = op.binary_site() else { return false };
        let saw = self.jit.profile.get(site as usize).copied().unwrap_or(0);
        if x.both_flonum(y) && saw & SAW_FLONUM == 0 {
            self.jit.learn_for = Some((entry, func));
            self.jit_learn(true);
        } else if x.both_fixnum(y) && saw & SAW_FIXNUM == 0 && saw & FLO != 0 {
            self.jit.learn_for = Some((entry, func));
            self.jit_record(site, SAW_FIXNUM);
        } else if saw & FLO != 0 {
            self.jit.learn_for = Some((entry, func));
        }
        false
    }

    /// `GARUBY_JIT_EXIT_STRESS=N`: 1 at every N-th guard run.
    pub(crate) fn jit_stress(&mut self) -> u64 {
        self.jit.guards += 1;
        self.jit.guards.is_multiple_of(self.jit.opts.exit_stress.max(1) as u64) as u64
    }

    /// `jit_size`'s operand for `opt_size` and for `opt_length`.
    pub(crate) fn jit_size_bops() -> (u32, u32) { (BOP_SIZE as u32, BOP_LENGTH as u32) }

    /// The instance variable ops of `code` that have not run get the cache their first run
    /// would fill for the `self` of the frame on top (a set: if it has the variable and is
    /// not frozen), so that the body is made for it (docs/jit.md 5.14).
    pub(crate) fn jit_ivar_caches(&mut self, code: &Code) {
        let this = self.ec.regs[self.cur().base as usize];
        if !this.is_object() {
            return;
        }
        let shape = self.heap.shape(this);
        // Not filled, or by an object that had fewer variables than this one: so had this one,
        // mostly, and another op of the body is made for what it has now.
        let old = |s: &Self, was: u32| was == crate::shape::NO_SHAPE || (was | shape) & crate::heap::SHAPE_SIDE == 0 && s.shapes.before(was & !crate::shape::BITS, shape & !crate::shape::BITS);
        for (pc, at) in code.ops.iter().enumerate() {
            let slot = |s: &Self| s.shapes.index(shape, code.ivar_name(pc).0);
            match at.get() {
                Op::GetInstanceVariable(d, was, _) if old(self, was) => at.set(Op::GetInstanceVariable(d, shape, Self::ivar_slot(shape, slot(self)))),
                Op::GetInstanceVariableBranch(d, was, _) if old(self, was) => at.set(Op::GetInstanceVariableBranch(d, shape, Self::ivar_slot(shape, slot(self)))),
                Op::SetInstanceVariable(v, was, _) if !crate::shape::is_frozen(shape) && old(self, was) => {
                    if let Some(i) = slot(self) {
                        at.set(Op::SetInstanceVariable(v, shape, Self::ivar_slot(shape, Some(i))));
                    }
                }
                _ => {}
            }
        }
    }

    /// The bodies made while the slots of their `self` were out of line: after a collection
    /// that put some in line they are made again (`Sites::ivars`).
    #[cold]
    #[inline(never)]
    pub(crate) fn jit_slots_in_line(&mut self) {
        for e in std::mem::take(&mut self.jit.made_out_of_line) {
            self.jit.remade_in_line += 1;
            self.jit_retire(e as usize, Retired::Late);
        }
    }

    /// What machine code that reads the heap in line knows of the VM (jit/lower/heap.rs).
    pub(crate) fn jit_heap(on: bool) -> crate::jit::HeapInfo {
        // `Vm` holds the `Heap` by value: `top` and `limit` are at fixed places from the VM (docs/heap2.md 6.4.5).
        let heap = std::mem::offset_of!(Vm, heap);
        crate::jit::HeapInfo { on, array_flag: ARRAY_FLAG as i64, aset: BOP_ASET as u32, no_slot: NO_SLOT, slow_slot: SLOW_SLOT, top: (heap + crate::heap::HEAP_TOP) as i32, limit: (heap + crate::heap::HEAP_LIMIT) as i32 }
    }

    /// Where machine code finds `redefined[0]` in the VM, and the bits of Integer and Float.
    pub(crate) fn jit_redefined() -> (usize, i64, i64) { (std::mem::offset_of!(Vm, redefined), INTEGER_FLAG as i64, FLOAT_FLAG as i64) }
}

/// Why a body is retired (`Vm::jit_retire`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Retired {
    /// One of its exits was taken too often.
    Exits,
    /// What it assumed of the method tables or of `self`'s class is gone.
    World,
    /// Sends it left to the interpreter could be native calls by now.
    Late,
}

/// `enter_jit_calls` asks for this many registers past the frame, so that native calls have
/// room (`Ctx::jit_limit`); where there is less, calls go through the interpreter, which grows them.
const NATIVE_ROOM: usize = 4096;

/// `run`'s Fixnum case of a binary `opt_*` op; None: not this way (overflow, a zero divisor).
fn fix_op(op: BinaryOp, x: Value, y: Value) -> Option<Value> {
    Some(match op {
        BinaryOp::Plus => x.fix_add(y)?,
        BinaryOp::Minus => x.fix_sub(y)?,
        BinaryOp::Mult => x.fix_mul(y)?,
        BinaryOp::Div => x.fix_div(y)?,
        BinaryOp::Mod => x.fix_mod(y)?,
        BinaryOp::Lt => Value::bool(x.fix_cmp(y).is_lt()),
        BinaryOp::Le => Value::bool(x.fix_cmp(y).is_le()),
        BinaryOp::Gt => Value::bool(x.fix_cmp(y).is_gt()),
        BinaryOp::Ge => Value::bool(x.fix_cmp(y).is_ge()),
        BinaryOp::Eq => Value::bool(x == y),
        BinaryOp::Neq => Value::bool(x != y),
        BinaryOp::And => x.fix_and(y),
        BinaryOp::Or => x.fix_or(y),
        BinaryOp::Gtgt => x.fix_shr(y)?,
        _ => return None,
    })
}
