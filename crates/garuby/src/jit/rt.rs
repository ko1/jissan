//! What machine code calls, and the way into it (docs/jit.md 3.3–3.5).  Safe bodies: the
//! `extern` entries that take the VM as a raw pointer are in `jit/enter.rs`.
//!
//! A submodule of `vm` (not of `jit`): `jit_op` is the interpreter's code for one op.
//!
//! A body returns the value its frame returns, or `CONT`: the interpreter goes on with the
//! frame on top of `frames`, at its pc (a side exit set it), or `EXC`: `Vm::jit_err` is on its
//! way, the frame's pc is after the op that raised.

use super::*;
use crate::jit::{CONT, EXC, enter};

impl<'p> Vm<'p> {
    /// `Op::Enter` of a compiled function: runs the frame on top in its machine code.  As `slow_op`: true, `run`
    /// continues with the frame on top.
    #[inline(never)]
    pub(crate) fn enter_jit(&mut self, entry: usize) -> Result<bool> {
        let entry = self.jit.entries[entry];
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

    /// The op `code.ops[pc - 1]` of the frame on top, as `run` does it: its registers are in
    /// memory, and so is its result afterwards.  0, or not 0: leave by the `EXIT_EXC` exit.
    pub(crate) fn jit_op(&mut self, pc: usize) -> u64 {
        let depth = self.ec.frames.len();
        let f = &mut self.ec.frames[depth - 1];
        // For backtraces, a handler's lookup, and the call's return.
        f.pc = pc as u32;
        let (code, base) = (f.func, f.base as usize);
        let code = self.code(code);
        match self.jit_step(code, base, pc) {
            Ok(false) => 0,
            // It pushed a frame: that runs here, as a call from Rust (`invoke`).
            Ok(true) if self.ec.frames.len() == depth + 1 => {
                let f = &mut self.ec.frames[depth];
                f.flags |= ENTRY;
                let dst = f.dst as usize;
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

    /// One op: the cases `run` has in its loop, then `slow_op`.
    fn jit_step(&mut self, code: &Code, base: usize, pc: usize) -> Result<bool> {
        let op = code.ops[pc - 1].get().unfused();
        macro_rules! reg {
            ($v:expr) => {
                self.ec.regs[base + $v as usize]
            };
        }
        match op {
            Op::Lit(d, v) => reg!(d) = v,
            Op::GetLocal(d, e, p) => {
                let e = Self::env_in(&self.heap, reg!(e), p >> 24);
                reg!(d) = match &self.heap.get(e).body {
                    Body::Env { vars, .. } => vars[(p & 0xff_ffff) as usize],
                    _ => unreachable!("not an environment"),
                };
            }
            Op::SetLocal(e, p, v) => {
                let e = Self::env_in(&self.heap, reg!(e), p >> 24);
                let x = reg!(v);
                match &mut self.heap.get_mut(e).body {
                    Body::Env { vars, .. } => vars[(p & 0xff_ffff) as usize] = x,
                    _ => unreachable!("not an environment"),
                }
            }
            Op::OuterEnv(d) => reg!(d) = reg!(code.nregs),
            Op::ArgumentMissing(d, v) => reg!(d) = Value::bool(reg!(v) == Value::UNDEF),
            Op::OptAref(d, a, b, _) => {
                let (x, i) = (reg!(a), reg!(b));
                let redefined = self.redefined[BinaryOp::Aref as usize];
                if i.is_fixnum() && x.is_object() {
                    let o = self.heap.get(x);
                    if redefined & ARRAY_FLAG == 0 && o.class == ClassId::ARRAY && let Body::Array(v) = &o.body {
                        let i = i.as_fixnum();
                        let i = if i < 0 { i.wrapping_add(v.len() as i64) } else { i };
                        reg!(d) = v.get(i as usize).copied().unwrap_or(Value::NIL);
                        return Ok(false);
                    }
                } else if x.both_fixnum(i) && redefined & INTEGER_FLAG == 0 {
                    reg!(d) = x.fix_aref(i);
                    return Ok(false);
                }
                return self.slow_op(code, base, pc);
            }
            Op::OptSize(d, a, _) => {
                let x = reg!(a);
                if x.is_object() {
                    let o = self.heap.get(x);
                    if (self.redefined[BOP_SIZE] | self.redefined[BOP_LENGTH]) & ARRAY_FLAG == 0 && o.class == ClassId::ARRAY && let Body::Array(v) = &o.body {
                        reg!(d) = Value::fixnum(v.len() as i64).expect("a length");
                        return Ok(false);
                    }
                }
                return self.slow_op(code, base, pc);
            }
            Op::GetInstanceVariable(d, shape, index) => {
                let s = reg!(0);
                if s.is_object() && let o = self.heap.get(s) && o.shape == shape {
                    reg!(d) = o.ivars.get(index as usize).copied().unwrap_or(Value::NIL);
                    return Ok(false);
                }
                return self.slow_op(code, base, pc);
            }
            Op::SetInstanceVariable(v, shape, index) => {
                let (s, x) = (reg!(0), reg!(v));
                if s.is_object() && let o = self.heap.get_mut(s) && o.shape == shape {
                    o.ivars[index as usize] = x;
                    return Ok(false);
                }
                return self.slow_op(code, base, pc);
            }
            _ => {
                let Some((bop, d, x, y)) = (match op {
                    Op::OptPlus(d, a, b, _) | Op::OptMinus(d, a, b, _) | Op::OptMult(d, a, b, _) | Op::OptDiv(d, a, b, _) | Op::OptMod(d, a, b, _) => op.binary_op().map(|o| (o, d, reg!(a), reg!(b))),
                    Op::OptLt(d, a, b, _) | Op::OptLe(d, a, b, _) | Op::OptGt(d, a, b, _) | Op::OptGe(d, a, b, _) | Op::OptEq(d, a, b, _) | Op::OptNeq(d, a, b, _) => op.binary_op().map(|o| (o, d, reg!(a), reg!(b))),
                    Op::OptAnd(d, a, b, _) | Op::OptOr(d, a, b, _) | Op::OptGtgt(d, a, b, _) => op.binary_op().map(|o| (o, d, reg!(a), reg!(b))),
                    Op::OptPlusImm(d, a, i, _) | Op::OptMinusImm(d, a, i, _) | Op::OptLtImm(d, a, i, _) | Op::OptLeImm(d, a, i, _) | Op::OptGtImm(d, a, i, _) | Op::OptGeImm(d, a, i, _) => op.binary_op().map(|o| (o, d, reg!(a), Value::from_i32(i))),
                    Op::OptEqImm(d, a, i, _) | Op::OptNeqImm(d, a, i, _) | Op::OptAndImm(d, a, i, _) | Op::OptModImm(d, a, i, _) | Op::OptOrImm(d, a, i, _) => op.binary_op().map(|o| (o, d, reg!(a), Value::from_i32(i))),
                    _ => None,
                }) else {
                    return self.slow_op(code, base, pc);
                };
                if x.both_fixnum(y) {
                    if self.redefined[bop as usize] & INTEGER_FLAG == 0 && let Some(v) = fix_op(bop, x, y) {
                        reg!(d) = v;
                        return Ok(false);
                    }
                } else if x.both_flonum(y) && self.redefined[bop as usize] & FLOAT_FLAG == 0 && let Some(v) = flo_op(bop, x.as_flonum(), y.as_flonum()) {
                    // No profile: an op that comes here was not typed.
                    reg!(d) = v;
                    return Ok(false);
                }
                return self.slow_op(code, base, pc);
            }
        }
        Ok(false)
    }

    /// A side exit: the frame on top goes on in the interpreter at the exit's pc, its
    /// registers as the exit's record says (`saved`: the machine registers and the native
    /// frame, `jissan::StubData`).  The `EXIT_EXC` exit: what `jit_op` said is passed on.
    pub(crate) fn jit_exit(&mut self, id: usize, saved: &[u64]) -> u64 {
        let e = self.jit.exits[id];
        if e.pc == crate::code::NO_PC {
            return if self.jit_err.is_some() { EXC } else { CONT };
        }
        self.jit.exits[id].count = e.count.saturating_add(1);
        let f = self.ec.frames.last_mut().expect("no frame");
        f.pc = e.pc;
        let (base, code) = (f.base as usize, f.func);
        // Every place is read before a register is written (a value may be in another's
        // register).  No allocation between: the words from machine registers are not roots.
        let mut vals = std::mem::take(&mut self.jit.exit_buf);
        vals.clear();
        let moves = e.moves as usize..e.moves as usize + e.len as usize;
        for &m in &self.jit.exit_moves[moves.clone()] {
            vals.push(self.jit.read_place(m, saved, |r| self.ec.regs[base + r as usize].raw()));
        }
        for (m, v) in self.jit.exit_moves[moves].iter().zip(&vals) {
            self.ec.regs[base + m.slot as usize] = Value::from_raw(*v);
        }
        self.jit.exit_buf = vals;
        let code = self.code(code);
        let pre = self.jit_exit_learn(code, e.pc, base, e.entry);
        let limit = self.jit.entries[e.entry as usize].limit;
        if limit != 0 && e.count + 1 >= limit {
            // Guards before a loop that fail and teach the profile nothing: at their ops next time.
            self.jit.no_hoist[self.jit.entries[e.entry as usize].func as usize] |= pre;
            self.jit_give_up(e.entry as usize);
        }
        CONT
    }

    /// A body one of whose exits is taken too often: its function counts again and gets
    /// another body, with what the profile has seen meanwhile, or (after `MAX_BODIES`) stays
    /// the interpreter's.  The frames in the body go on in it; its code stays (no code GC).
    #[cold]
    #[inline(never)]
    fn jit_give_up(&mut self, entry: usize) {
        let e = &mut self.jit.entries[entry];
        e.limit = 0;
        let func = e.func as usize;
        let enter = &self.codes[func].ops[0];
        // unless the op was replaced already
        if matches!(enter.get(), Op::Enter(n) if n == crate::code::ENTER_JIT + entry as u32) {
            let again = self.jit.bodies[func] < crate::jit::MAX_BODIES;
            enter.set(if again { Op::Enter(0) } else { Op::Jump(1) });
            self.jit.given_up.0 += 1;
            self.jit.given_up.1 += !again as u32;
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
        let num = |v: Value| v.is_fixnum() || v.is_flonum() || v.is_object() && self.class_of(v) == ClassId::FLOAT;
        let saw = match () {
            _ if x.both_fixnum(y) => SAW_FIXNUM,
            _ if x.both_flonum(y) && matches!(op.binary_op(), Some(BinaryOp::Eq | BinaryOp::Neq)) => SAW_FLONUM,
            _ if num(x) && num(y) => SAW_FLOAT,
            _ => SAW_OTHER,
        };
        self.jit_record(site, saw);
    }

    /// `saw` at `site`.  If that is new to a function one of whose bodies just left for what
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
        if let Some(entry) = self.jit.learn_for && self.jit.entries[entry as usize].func == self.cur_func().0 {
            self.jit.learn_for = None;
            self.jit_give_up(entry as usize);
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
    fn jit_exit_learn(&mut self, code: &Code, pc: u32, base: usize, entry: u32) -> bool {
        use crate::jit::{SAW_FIXNUM, SAW_FLONUM};
        let op = code.ops[pc as usize].get().unfused();
        self.jit.learn_for = None;
        let reg = |v: u32| self.ec.regs[base + v as usize];
        let (x, y) = match op {
            Op::OptPlus(_, a, b, _) | Op::OptMinus(_, a, b, _) | Op::OptMult(_, a, b, _) | Op::OptDiv(_, a, b, _) | Op::OptMod(_, a, b, _) => (reg(a), reg(b)),
            Op::OptLt(_, a, b, _) | Op::OptLe(_, a, b, _) | Op::OptGt(_, a, b, _) | Op::OptGe(_, a, b, _) | Op::OptEq(_, a, b, _) | Op::OptNeq(_, a, b, _) => (reg(a), reg(b)),
            Op::OptAnd(_, a, b, _) | Op::OptOr(_, a, b, _) => (reg(a), reg(b)),
            Op::OptPlusImm(_, a, i, _) | Op::OptMinusImm(_, a, i, _) | Op::OptLtImm(_, a, i, _) | Op::OptLeImm(_, a, i, _) | Op::OptGtImm(_, a, i, _) | Op::OptGeImm(_, a, i, _) => (reg(a), Value::from_i32(i)),
            Op::OptEqImm(_, a, i, _) | Op::OptNeqImm(_, a, i, _) | Op::OptAndImm(_, a, i, _) | Op::OptModImm(_, a, i, _) | Op::OptOrImm(_, a, i, _) => (reg(a), Value::from_i32(i)),
            _ => {
                self.jit.learn_for = Some(entry);
                self.jit_learn(true);
                return true;
            }
        };
        let Some(site) = op.binary_site() else { return false };
        let saw = self.jit.profile.get(site as usize).copied().unwrap_or(0);
        if x.both_flonum(y) && saw & SAW_FLONUM == 0 {
            self.jit.learn_for = Some(entry);
            self.jit_learn(true);
        } else if x.both_fixnum(y) && saw & (SAW_FLONUM | SAW_FIXNUM) == SAW_FLONUM {
            self.jit.learn_for = Some(entry);
            self.jit_record(site, SAW_FIXNUM);
        } else if saw & SAW_FLONUM != 0 {
            self.jit.learn_for = Some(entry);
        }
        false
    }

    /// `GARUBY_JIT_EXIT_STRESS=N`: 1 at every N-th guard run.
    pub(crate) fn jit_stress(&mut self) -> u64 {
        self.jit.guards += 1;
        self.jit.guards.is_multiple_of(self.jit.opts.exit_stress.max(1) as u64) as u64
    }

    /// Where machine code finds `redefined[0]` in the VM, and the bits of Integer and Float.
    pub(crate) fn jit_redefined() -> (usize, i64, i64) { (std::mem::offset_of!(Vm, redefined), INTEGER_FLAG as i64, FLOAT_FLAG as i64) }
}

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
