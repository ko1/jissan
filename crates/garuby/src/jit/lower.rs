//! KASSAN -> TOSSAN (docs/jit.md 2.3, 3).
//!
//! A value with a register is a TOSSAN value whose home is that register; a constant is an
//! immediate.  An `Interp` is a call of `jit_op`: before it the values it reads are stored to
//! their registers (jissan drops a store of a value that is there), after it the result is
//! loaded.  A flonum op works on doubles: an operand is unboxed where it is first needed (the
//! double is kept for the blocks that dominates), the result is boxed at once, so that every
//! KASSAN value is a tagged word.  A snapshot is a TOSSAN exit: its stores, and (`arg`) its number here, for the pc
//! of the records of its stubs (`Jit::exits`).  The body returns the frame's value, `CONT` (the interpreter goes on
//! with the frame on top, at its pc) or `EXC`.

use super::kassan::{Arith, Callee, Cmp, FloatOp, Kassan, Kfunc, Leaf, Num, Place, RecvGuard, Repr, Unary};
use super::{DIRECT_BINARY, EXC, EXIT_EXC, Helpers, MISS, STEP};
use crate::code::{Code, LowerMap, NO_REG};
use crate::value::Value as V;
use bassan::{Term as KTerm, Value};
use jissan::tossan::{BinOp, Block, Class, Cond, Edge, Exit, ExitId, FBinOp, FCond, Func, Mem, Op, Opnd, Pin, Term, Test, UnOp, Val, Width};

mod alloc;
mod heap;

pub struct Lowered {
    pub f: Func,
    /// The snapshot (`Kfunc::snaps`), by an exit's `arg` less 1 (`EXIT_EXC` has none).
    pub exits: Vec<u32>,
    /// `GARUBY_JIT_STATS`: the pcs of the calls of `jit_op`, each counted (`Jit::counted`).
    pub counted: Vec<u32>,
    /// By an exit's `arg` less 1: a `Leave` goes by it.
    pub leaves: Vec<bool>,
    /// By an exit's `arg` less 1: it is a `GuardShape`'s.
    pub shapes: Vec<bool>,
    /// The `Finish`es, in the order of their numbers: (snapshot, counter).
    pub finishes: Vec<(u32, u32)>,
}

struct Lower<'a> {
    k: &'a Kfunc,
    map: &'a LowerMap,
    h: &'a Helpers,
    f: Func,
    /// The operand of each KASSAN value (None: not made, nothing reads it).
    opnd: Vec<Option<Opnd>>,
    uses: Vec<u32>,
    /// The values that a variable of the program has until it is assigned again (`stays`): each is stored to its
    /// register when it is made, as what reads it may all be before the next collection.
    stay: Vec<bool>,
    /// The TOSSAN exit of each snapshot value.
    exit_of: Vec<Option<ExitId>>,
    exits: Vec<u32>,
    exc: ExitId,
    /// `GARUBY_JIT_EXIT_STRESS`: a call before each guard that says whether to leave.
    stress: bool,
    /// The function compiled.
    func: u32,
    /// `GuardNotRedefined` is a patch point (none of the operators is redefined now).
    patch_redef: bool,
    /// (block, value): the value is not the Fixnum 0 there (the branch into it tested that).
    nonzero: Vec<(Block, Opnd)>,
    /// By KASSAN block: the edges into it.
    preds: Vec<u32>,
    /// The block being filled: a KASSAN block's own, or one that continues it.
    cur: Block,
    /// (block, index of the call, the stores it needs before it): checked at the end.
    interps: Vec<(Block, usize, Vec<(u32, Opnd)>)>,
    /// The native calls (`native_call`): (block, index), checked at the end.
    natives: Vec<(Block, usize)>,
    /// The op being lowered is a `Try`'s: its `uses` are what the handler's path reads too.
    in_try: bool,
    cfg: bassan::Cfg,
    /// The KASSAN block being lowered.
    kb: bassan::Block,
    /// By KASSAN value: its doubles, each with the KASSAN block it was made in.
    dbl: Vec<Vec<(bassan::Block, Val)>>,
    /// On a path that not all of the KASSAN block takes: a double made here is not kept.
    aside: bool,
    /// By KASSAN value, a `Repr::Double`: the block where its word was made (`word`).
    boxed: Vec<Option<bassan::Block>>,
    /// `Lowered::counted`, and the number of its first.
    counted: Vec<u32>,
    count_base: u32,
    /// The function's ops: an `Interp` is lowered by the op it is.
    code: &'a Code,
    /// `self` (register 0), if an op with a helper of its own reads it.
    this: Option<Opnd>,
    /// The exit of the `Leave` that ends the block being lowered.
    leave: Option<ExitId>,
    leaves: Vec<bool>,
    shapes: Vec<bool>,
    /// The `GuardShape`s after the op being lowered, and whether they were made (`again`).
    after: Vec<Again>,
    again: bool,
    /// `Lowered::finishes`, and the number of its first.
    finishes: Vec<(u32, u32)>,
    finish_base: u32,
    /// `Sites::heap`.
    hs: &'a super::build::HeapSites,
}

/// A `GuardShape`, with its snapshot.
#[derive(Clone, Copy)]
struct Again {
    v: Value,
    shape: u32,
    class: Option<u32>,
    snap: u32,
    vals: bassan::ArgList,
}

/// What the helper of an op gives (`Lower::fast_op`).
enum Fast {
    /// The op's value, or `MISS`.
    Get,
    /// 0, or `MISS`; the op has no value.
    Set,
    /// 0, or `MISS`; the op's value is this operand.
    SetVal(Opnd),
    /// The op's value.
    Val,
    /// Nothing.
    Effect,
}

/// Is `op` one that `Vm::jit_step` may do (so that `jit_op` tries)?
fn steps(op: crate::code::Op) -> bool {
    use crate::code::Op as C;
    !matches!(op, C::OptEqq(..)) && (matches!(op, C::Lit(..) | C::GetLocal(..) | C::SetLocal(..) | C::OuterEnv(_) | C::ArgumentMissing(..) | C::OptAref(..) | C::OptSize(..) | C::GetInstanceVariable(..) | C::SetInstanceVariable(..)) || op.binary_site().is_some())
}

/// The function that does `op` when `jit_step` does not (`DIRECT_*`), as `Vm::opt_op` finds it.
fn direct(op: crate::code::Op) -> u8 {
    use crate::code::Op as C;
    match op {
        C::Send(..) => super::DIRECT_SEND,
        C::OptLtlt(..) => super::DIRECT_LTLT,
        C::OptAref(..) => super::DIRECT_PLAIN,
        C::OptAset(..) => super::DIRECT_ASET,
        C::OptSize(..) => super::DIRECT_SIZE,
        C::GetConstant(..) => super::DIRECT_CONST,
        C::InvokeBlock(.., false) => super::DIRECT_YIELD,
        _ => super::DIRECT_OTHER,
    }
}

/// Does `op` read `self` through a helper (`Lower::this`)?
fn reads_self(op: crate::code::Op) -> bool { matches!(op, crate::code::Op::GetInstanceVariable(..) | crate::code::Op::SetInstanceVariable(..)) }

/// Where a flonum op goes when it is not for flonums: out by an exit, or to a block (the
/// interpreter's op, `FloatOrInterp`).
#[derive(Clone, Copy)]
enum Fail {
    Exit(ExitId),
    To(Block),
}

const FIXNUM: Opnd = Opnd::Imm(1);
/// The flonum 0.0: the one whose bits are not the rotation of the double's.
const ZERO: Opnd = Opnd::Imm(0x8000_0000_0000_0002u64 as i64);

impl Lower<'_> {
    fn reg(&self, v: Value) -> u32 { self.k.reg[v.index()] }

    fn opnd(&self, v: Value) -> Result<Opnd, String> { self.opnd[v.index()].ok_or_else(|| format!("{v} is read and was not made")) }

    /// The TOSSAN value of the KASSAN value `v`, to be defined: at home in its register, or
    /// (`raw`: it is no heap reference) nowhere.
    fn new_val(&mut self, v: Value, raw: bool) -> Result<Val, String> {
        let t = match self.reg(v) {
            NO_REG if raw => self.f.val(Class::I64),
            NO_REG => return Err(format!("{v} may be a heap reference and has no register")),
            r => self.f.homed(r),
        };
        self.opnd[v.index()] = Some(Opnd::Val(t));
        Ok(t)
    }

    fn keep(&mut self, v: Value) -> Result<(), String> {
        if self.stay[v.index()] && let Some(o) = self.opnd[v.index()] {
            self.f.effect(self.cur, Op::StoreSlot(self.reg(v), o));
        }
        Ok(())
    }

    fn exit(&self, state: Value) -> Result<ExitId, String> { self.exit_of[state.index()].ok_or_else(|| format!("{state} is no snapshot")) }

    /// Exit stress: before a guard, a call that says whether to leave by it this time.
    fn stress(&mut self, b: Block, e: ExitId) {
        if self.stress {
            let r = self.f.ins(b, Op::CallRt { helper: self.h.stress, args: vec![Pin::Vm.into()] });
            self.f.effect(b, Op::Guard(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), e));
        }
    }

    /// Leaves by `e` if an interrupt is pending.
    fn poll(&mut self, b: Block, e: ExitId) {
        let flag = Mem::new(Pin::Vm, self.h.layout.vm_int_flag);
        self.f.effect(b, Op::Guard(Test::CmpMem(Cond::Eq, Opnd::Imm(0), flag), e));
        if self.h.int_stress != 0 {
            self.f.effect(b, Op::CallRt { helper: self.h.int_stress, args: vec![Pin::Vm.into()] });
        }
    }

    /// A block that leaves by `e`.
    fn leaving(&mut self, e: ExitId) -> Block {
        let b = self.f.block();
        self.f.set_cold(b);
        self.f.term(b, Term::Exit(e));
        b
    }

    fn guard(&mut self, b: Block, t: Test, e: ExitId) {
        self.stress(b, e);
        self.f.effect(b, Op::Guard(t, e));
    }

    /// The call of `jit_op` for the op at `pc`, after the stores of `uses`; then the result.
    /// An op with a helper of its own: that (`fast_op`), which may go on in another block.
    fn interp(&mut self, b: Block, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<(), String> {
        debug_assert!(b == self.cur);
        self.words(uses)?;
        if self.heap_op(dst, inst, uses)? {
            return Ok(());
        }
        self.interp_plain(self.cur, dst, inst, uses)
    }

    /// `interp` without the heap reads in line (`heap_op`, whose other path this is).
    fn interp_plain(&mut self, b: Block, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<(), String> {
        if self.fast_op(dst, inst, uses)? || self.yield_op(dst, inst, uses)? || self.send_sym_op(dst, inst, uses)? {
            return Ok(());
        }
        let op = self.code.ops[self.map.inst_pc[inst as usize] as usize].get().unfused();
        // (the `Poll` before it is the check)
        if matches!(op, crate::code::Op::CheckInts(_)) {
            return Ok(());
        }
        self.interp_call(b, inst, uses, steps(op))?;
        if let Some(d) = dst && self.uses[d.index()] > 0 {
            let t = self.new_val(d, false)?;
            self.f.ins_to(b, t, Op::LoadSlot(self.reg(d)));
        }
        self.guards_after(b)
    }

    /// The `GuardShape`s after the op being lowered, at the end of the path (`b`) that ran the
    /// interpreter's code for it: the other paths change no shape.  Its value is made.
    fn guards_after(&mut self, b: Block) -> Result<(), String> {
        self.again = true;
        let mut made: Option<(u32, ExitId)> = None;
        for g in std::mem::take(&mut self.after) {
            let e = match made {
                Some((s, e)) if s == g.snap => e,
                _ => self.snapshot(g.snap, g.vals)?,
            };
            made = Some((g.snap, e));
            self.shapes[self.f.exits[e.0 as usize].arg as usize - 1] = true;
            self.guard_shape(b, g.v, g.shape, g.class, e)?;
        }
        Ok(())
    }

    fn guard_shape(&mut self, b: Block, v: Value, shape: u32, class: Option<u32>, e: ExitId) -> Result<(), String> {
        use crate::heap::{OFF_CLASS, OFF_SHAPE};
        const _: () = assert!(OFF_CLASS == 0 && OFF_SHAPE == 4);
        let v = self.opnd(v)?;
        // (it is a heap object: it had the shape)
        let (now, want) = match class {
            Some(c) => (self.f.ins(b, Op::Load(Mem::new(v, 0), Width::W64)), ((shape as u64) << 32 | c as u64) as i64),
            None => (self.f.ins(b, Op::Load(Mem::new(v, OFF_SHAPE as i32), Width::W32)), shape as i64),
        };
        self.guard(b, Test::Cmp(Cond::Eq, now.into(), Opnd::Imm(want)), e);
        Ok(())
    }

    /// The exit of a snapshot.
    fn snapshot(&mut self, id: u32, vals: bassan::ArgList) -> Result<ExitId, String> {
        let s = &self.k.snaps[id as usize];
        let vals = vals.get(&self.k.f.pool);
        let mut stores = Vec::new();
        for e in &s.entries {
            stores.push((
                s.slot(e),
                match e.place {
                    Place::Val(n) => self.opnd(vals[n as usize])?,
                    Place::Const(bits) => Opnd::Imm(bits as i64),
                    Place::Double(n) => Opnd::Val(self.double(vals[n as usize])?),
                },
            ));
        }
        self.exits.push(id);
        self.leaves.push(false);
        self.shapes.push(false);
        let arg = self.exits.len() as i64;
        Ok(self.f.exit(Exit { helper: self.h.exit, arg, stores }))
    }

    /// An `Interp` whose op is one of `run`'s loop, or a send of an `attr_*` method: the call
    /// of its helper with the op's operands, which are not stored for it (it reads no
    /// register; docs/jit.md 5.9).  What the helper does not do (`MISS`) goes to the call of
    /// `jit_op`.  False: not such an op, nothing is made.
    fn fast_op(&mut self, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<bool, String> {
        use crate::code::Op as C;
        let pc = self.map.inst_pc[inst as usize];
        let op = self.code.ops[pc as usize].get().unfused();
        // the operand in a register the op reads
        let by_reg = |s: &Self, r: u32| uses.iter().find(|u| s.reg(**u) == r).and_then(|u| s.opnd[u.index()]);
        let (vm, imm): (Opnd, fn(u32) -> Opnd) = (Pin::Vm.into(), |n| Opnd::Imm(n as i64));
        let used = dst.is_some_and(|d| self.uses[d.index()] > 0);
        let at = Opnd::Imm((self.func as i64) << 32 | pc as i64);
        let h = self.h;
        let (helper, args, kind) = match op {
            // the slot past the registers, which nothing writes after the frame is pushed
            C::OuterEnv(_) => {
                if let Some(d) = dst.filter(|_| used) {
                    let t = self.new_val(d, false)?;
                    self.f.ins_to(self.cur, t, Op::LoadSlot(self.k.nregs));
                }
                return Ok(true);
            }
            C::GetLocal(_, e, p) => match by_reg(self, e) {
                Some(e) => (if p >> 24 == 0 { h.getlocal0 } else { h.getlocal }, vec![vm, e, imm(p)], Fast::Val),
                None => return Ok(false),
            },
            C::SetLocal(e, p, v) => match (by_reg(self, e), by_reg(self, v)) {
                (Some(e), Some(v)) => (if p >> 24 == 0 { h.setlocal0 } else { h.setlocal }, vec![vm, e, imm(p), v], Fast::Effect),
                _ => return Ok(false),
            },
            C::OptAref(_, a, i, _) => match (by_reg(self, a), by_reg(self, i)) {
                (Some(a), Some(i)) => (h.aref, vec![vm, a, i], Fast::Get),
                _ => return Ok(false),
            },
            C::OptAset(a, i, v, _) => match (by_reg(self, a), by_reg(self, i), by_reg(self, v)) {
                (Some(a), Some(i), Some(v)) => (h.aset, vec![vm, a, i, v], Fast::Set),
                _ => return Ok(false),
            },
            C::OptSize(_, a, site) => match by_reg(self, a) {
                Some(a) => (h.size, vec![vm, a, imm(if site & crate::code::OPT_LENGTH != 0 { h.bops.1 } else { h.bops.0 })], Fast::Get),
                None => return Ok(false),
            },
            C::OptEqq(_, a, x, site) => match (by_reg(self, a), by_reg(self, x)) {
                (Some(a), Some(x)) => (h.eqq, vec![vm, a, x, imm(site.get())], Fast::Get),
                _ => return Ok(false),
            },
            C::OptLtlt(_, a, x, _) => match (by_reg(self, a), by_reg(self, x)) {
                (Some(a), Some(x)) => (h.ltlt, vec![vm, a, x], Fast::Get),
                _ => return Ok(false),
            },
            // (the shape and the slot as they are now, and the op: the interpreter's code
            // rewrites them)
            C::GetInstanceVariable(_, shape, index) => match self.this {
                Some(s) => (h.getivar, vec![vm, s, imm(shape), imm(index), at], Fast::Get),
                None => return Ok(false),
            },
            C::SetInstanceVariable(v, shape, index) => match (self.this, by_reg(self, v)) {
                (Some(s), Some(v)) => (h.setivar, vec![vm, s, v, imm(shape), imm(index), at], Fast::Set),
                _ => return Ok(false),
            },
            C::ToArray(_, v) | C::SplatArray(_, v, 1) => match by_reg(self, v) {
                Some(v) => (h.to_array, vec![vm, v], Fast::Get),
                None => return Ok(false),
            },
            C::ArrayElement(_, v, i) => match by_reg(self, v) {
                Some(v) => (h.array_element, vec![vm, v, imm(i)], Fast::Get),
                None => return Ok(false),
            },
            C::Send(_, recv, site) if let Some(&(leaf, start)) = self.k.leaves.get(&site) => {
                let n = match leaf {
                    Leaf::Rotate => 1,
                    Leaf::AsetPart => 3,
                };
                let regs = self.code.pool[start as usize..start as usize + n].iter().map(|r| r.index() as u32);
                let Some(opnds) = std::iter::once(recv).chain(regs).map(|r| by_reg(self, r)).collect::<Option<Vec<_>>>() else { return Ok(false) };
                (h.leaf[leaf as usize], [vec![vm], opnds, vec![imm(site)]].concat(), Fast::Get)
            }
            C::GetConstant(_, _, ic) => (h.constant, vec![vm, Pin::Frame.into(), imm(ic)], Fast::Get),
            C::Send(_, recv, site) => match (self.k.attrs.get(&site), by_reg(self, recv).or(self.this.filter(|_| recv == 0))) {
                (Some(&(false, _)), Some(r)) => (h.attr_get, vec![vm, r, imm(site)], Fast::Get),
                (Some(&(true, arg)), Some(r)) => match by_reg(self, arg) {
                    Some(x) => (h.attr_set, vec![vm, r, x, imm(site)], Fast::SetVal(x)),
                    None => return Ok(false),
                },
                _ => return Ok(false),
            },
            _ => return Ok(false),
        };
        let b = self.cur;
        let call = Op::CallRt { helper, args };
        let (test, fast) = match kind {
            Fast::Val => {
                match dst.filter(|_| used) {
                    Some(d) => {
                        let t = self.new_val(d, false)?;
                        self.f.ins_to(b, t, call);
                    }
                    None => drop(self.f.ins(b, call)),
                }
                return Ok(true);
            }
            Fast::Effect => {
                self.f.ins(b, call);
                return Ok(true);
            }
            Fast::Get => {
                let r = self.f.ins(b, call);
                (Test::Cmp(Cond::Ne, r.into(), Opnd::Imm(MISS as i64)), Some(Opnd::Val(r)))
            }
            Fast::Set | Fast::SetVal(_) => {
                let r = self.f.ins(b, call);
                let x = match kind {
                    Fast::SetVal(x) => Some(x),
                    _ => None,
                };
                (Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), x)
            }
        };
        let (slow, join) = (self.f.block(), self.f.block());
        match dst.filter(|_| used) {
            Some(d) => {
                let fast = fast.ok_or("an op with a value whose helper gives none")?;
                self.f.term(b, Term::Br(test, Edge::new(join, &[fast]), slow.into()));
                self.interp_call(slow, inst, uses, false)?;
                let t = self.new_val(d, false)?;
                self.f.ins_to(slow, t, Op::LoadSlot(self.reg(d)));
                self.guards_after(slow)?;
                self.f.term(slow, Term::Jmp(Edge::new(join, &[t.into()])));
                let d = self.new_val(d, false)?;
                self.f.param(join, d);
            }
            None => {
                self.f.term(b, Term::Br(test, join.into(), slow.into()));
                self.interp_call(slow, inst, uses, false)?;
                self.guards_after(slow)?;
                self.f.term(slow, Term::Jmp(join.into()));
            }
        }
        self.cur = join;
        Ok(true)
    }

    /// An `Interp` whose op is a `yield` of plain arguments (docs/jit.md 5.10): the block's
    /// body is called as a native callee (its value, or `EXC`), below the limit of native
    /// calls.  If the frame's block is of the function the body expects (`Kfunc::yield_to`)
    /// and no lambda, all is done here: `self` and the environment from the block (on
    /// `Ctx::blocks`, by the handle in the frame's record), the arguments and nil in the
    /// block's registers, one word for its record (`frame_record`), the call of its cell.
    /// Any other block: the helper (`Vm::jit_yield`) pushes its frame and gives the address
    /// of its body, or 0 (no block, one that `enter_block_fast` does not take, no body to
    /// call): then the op is the interpreter's, as before.  False: not such an op, nothing
    /// is made.
    fn yield_op(&mut self, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<bool, String> {
        let pc = self.map.inst_pc[inst as usize];
        let crate::code::Op::InvokeBlock(_, start, len, _, false) = self.code.ops[pc as usize].get() else { return Ok(false) };
        if !self.h.native || len as usize >= crate::vm::SMALL_FRAME {
            return Ok(false);
        }
        let mut args = Vec::new();
        for a in &self.code.pool[start as usize..(start + len) as usize] {
            match uses.iter().find(|u| self.reg(**u) == a.index() as u32).and_then(|u| self.opnd[u.index()]) {
                Some(o) => args.push(o),
                None => return Ok(false),
            }
        }
        let l = self.h.layout;
        let (slow, join, exc) = (self.f.block(), self.f.block(), self.f.block());
        self.f.term(exc, Term::Exit(self.exc));
        let used = dst.filter(|d| self.uses[d.index()] > 0);
        if self.stress {
            // exit stress: the interpreter's `yield` at some of them
            let r = self.f.ins(self.cur, Op::CallRt { helper: self.h.stress, args: vec![Pin::Vm.into()] });
            self.must(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), Fail::To(slow));
        }
        self.must(Test::CmpMem(Cond::Ult, Pin::Frame.into(), Mem::new(Pin::Vm, l.vm_limit)), Fail::To(slow));
        let base = 8 * self.k.frame as i32;
        let reg = |i: u32| Mem::new(Pin::Regs, base + 8 * i as i32);
        // the callee's value, or `EXC`
        let done = |s: &mut Self, b: Block, r: Val| {
            let out: &[Opnd] = if used.is_some() { &[Opnd::Val(r)] } else { &[] };
            s.f.term(b, Term::Br(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(EXC as i64)), exc.into(), Edge::new(join, out)));
        };
        let other = self.f.block();
        match (self.k.yield_to, self.k.yields.get(&pc)) {
            (Some(y), Some(&desc)) => {
                // This frame's record is made (else it is a native callee's: no block), and
                // has a block.
                self.must(Test::CmpMem(Cond::Le, Opnd::Imm(0), Mem::new(Pin::Frame, l.f_cref)), Fail::To(slow));
                let h = self.f.ins(self.cur, Op::Load(Mem::new(Pin::Frame, l.f_blk), Width::W32));
                self.must(Test::Cmp(Cond::Ult, h.into(), Opnd::Imm(i32::MAX as i64)), Fail::To(slow));
                let at = self.f.ins(self.cur, Op::Bin(BinOp::Mul, h.into(), Opnd::Imm(l.b_size as i64)));
                let first = self.f.ins(self.cur, Op::Load(Mem::new(Pin::Vm, l.vm_blocks), Width::W64));
                let br = self.f.ins(self.cur, Op::Bin(BinOp::Add, at.into(), first.into()));
                let func = self.f.ins(self.cur, Op::Load(Mem::new(br, l.b_func), Width::W32));
                self.must(Test::Cmp(Cond::Eq, func.into(), Opnd::Imm(y.func as i64)), Fail::To(other));
                let lambda = self.f.ins(self.cur, Op::Load(Mem::new(br, l.b_lambda), Width::W8));
                self.must(Test::Cmp(Cond::Eq, lambda.into(), Opnd::Imm(0)), Fail::To(other));
                let b = self.cur;
                let this = self.f.ins(b, Op::Load(Mem::new(br, l.b_self), Width::W64));
                self.f.effect(b, Op::Store(reg(0), this.into(), Width::W64));
                let env = self.f.ins(b, Op::Load(Mem::new(br, l.b_env), Width::W64));
                for i in 1..y.frame {
                    let o = match args.get(i as usize - 1) {
                        _ if i == y.nregs => continue,
                        Some(a) if i <= y.lo => *a,
                        _ => Opnd::Imm(V::NIL.raw() as i64),
                    };
                    self.f.effect(b, Op::Store(reg(i), o, Width::W64));
                }
                self.f.effect(b, Op::Store(reg(y.nregs), env.into(), Width::W64));
                // (as `frame_record`: the descriptor and `COMPACT`)
                let word = (0x8000_0000u32 | desc) as i32 as i64;
                self.f.effect(b, Op::Store(Mem::new(Pin::Frame, l.frame_size + l.f_cref), Opnd::Imm(word), Width::W64));
                let r = self.native_call(b, Op::CallJitMem { cell: Mem::new(Pin::Vm, l.vm_cells + 8 * y.cell as i32), regs_adv: base, frame_adv: l.frame_size }, uses)?;
                done(self, b, r);
            }
            _ => self.f.term(self.cur, Term::Jmp(other.into())),
        }
        for (i, o) in args.iter().enumerate() {
            self.f.effect(other, Op::Store(reg(i as u32 + 1), *o, Width::W64));
        }
        let at = (self.k.frame as i64) << 32 | (pc as i64 + 1);
        let body = self.f.ins(other, Op::CallRt { helper: self.h.yield_block, args: vec![Pin::Vm.into(), Pin::Frame.into(), Pin::Regs.into(), Opnd::Imm(at), Opnd::Imm(len as i64)] });
        let call = self.f.block();
        self.f.term(other, Term::Br(Test::Cmp(Cond::Ne, body.into(), Opnd::Imm(0)), call.into(), slow.into()));
        let r = self.native_call(call, Op::CallJit { target: body.into(), regs_adv: base, frame_adv: l.frame_size }, uses)?;
        done(self, call, r);
        self.interp_call(slow, inst, uses, false)?;
        match used {
            Some(d) => {
                let t = self.f.homed(self.reg(d));
                self.f.ins_to(slow, t, Op::LoadSlot(self.reg(d)));
                self.f.term(slow, Term::Jmp(Edge::new(join, &[t.into()])));
                let d = self.new_val(d, false)?;
                self.f.param(join, d);
            }
            None => self.f.term(slow, Term::Jmp(join.into())),
        }
        self.cur = join;
        Ok(true)
    }

    /// An `Interp` whose op is `send` / `__send__` at a site whose cache held the builtin when
    /// the body was made (`Kfunc::sym_sends`, docs/jit.md 5.16): below the limit of native
    /// calls, the receiver and the arguments after the Symbol go to the registers after the
    /// frame's (a splat's elements: the helper puts them there), the helper
    /// (`Vm::jit_send_sym`) finds the method by the receiver's class and the Symbol, pushes
    /// its frame and gives what its cell holds, which is called as a native callee (its
    /// value, or `EXC`).  0 from the helper: the op is the interpreter's, as before.  False:
    /// not such an op, nothing is made.
    fn send_sym_op(&mut self, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<bool, String> {
        let pc = self.map.inst_pc[inst as usize];
        let crate::code::Op::Send(_, recv, site) = self.code.ops[pc as usize].get() else { return Ok(false) };
        let Some(&(splat, start, len)) = self.k.sym_sends.get(&site) else { return Ok(false) };
        if !self.h.native || len == 0 || len as usize > crate::vm::SMALL_FRAME {
            return Ok(false);
        }
        let by_reg = |s: &Self, r: u32| uses.iter().find(|u| s.reg(**u) == r).and_then(|u| s.opnd[u.index()]);
        let Some(r) = by_reg(self, recv).or(self.this.filter(|_| recv == 0)) else { return Ok(false) };
        let mut args = Vec::new();
        for a in &self.code.pool[start as usize..(start + len) as usize] {
            match by_reg(self, a.index() as u32) {
                Some(o) => args.push(o),
                None => return Ok(false),
            }
        }
        let l = self.h.layout;
        let (slow, join, exc) = (self.f.block(), self.f.block(), self.f.block());
        self.f.term(exc, Term::Exit(self.exc));
        let used = dst.filter(|d| self.uses[d.index()] > 0);
        if self.stress {
            // exit stress: the interpreter's send at some of them
            let r = self.f.ins(self.cur, Op::CallRt { helper: self.h.stress, args: vec![Pin::Vm.into()] });
            self.must(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), Fail::To(slow));
        }
        self.must(Test::CmpMem(Cond::Ult, Pin::Frame.into(), Mem::new(Pin::Vm, l.vm_limit)), Fail::To(slow));
        let b = self.cur;
        let base = 8 * self.k.frame as i32;
        self.f.effect(b, Op::Store(Mem::new(Pin::Regs, base), r, Width::W64));
        if !splat {
            for (i, o) in args.iter().enumerate().skip(1) {
                self.f.effect(b, Op::Store(Mem::new(Pin::Regs, base + 8 * i as i32), *o, Width::W64));
            }
        }
        let at = (self.k.frame as i64) << 32 | (pc as i64 + 1);
        let sn = (site as i64) << 32 | if splat { 0 } else { len as i64 };
        let body = self.f.ins(b, Op::CallRt { helper: self.h.send_sym, args: vec![Pin::Vm.into(), Pin::Frame.into(), Pin::Regs.into(), Opnd::Imm(at), args[0], Opnd::Imm(sn)] });
        let call = self.f.block();
        self.f.term(b, Term::Br(Test::Cmp(Cond::Ne, body.into(), Opnd::Imm(0)), call.into(), slow.into()));
        let v = self.native_call(call, Op::CallJit { target: body.into(), regs_adv: base, frame_adv: l.frame_size }, uses)?;
        let out: &[Opnd] = if used.is_some() { &[Opnd::Val(v)] } else { &[] };
        self.f.term(call, Term::Br(Test::Cmp(Cond::Eq, v.into(), Opnd::Imm(EXC as i64)), exc.into(), Edge::new(join, out)));
        self.interp_call(slow, inst, uses, false)?;
        match used {
            Some(d) => {
                let t = self.f.homed(self.reg(d));
                self.f.ins_to(slow, t, Op::LoadSlot(self.reg(d)));
                self.f.term(slow, Term::Jmp(Edge::new(join, &[t.into()])));
                let d = self.new_val(d, false)?;
                self.f.param(join, d);
            }
            None => self.f.term(slow, Term::Jmp(join.into())),
        }
        self.cur = join;
        Ok(true)
    }

    /// The one place that calls a body (`op`: `CallJit`, `CallJitMem`).  An exception out of
    /// the callee goes to the handler of a `Try`, which the interpreter runs: it reads
    /// registers, and machine code never enters it, so to the backend a value that only the
    /// handler reads is dead at the call, and a constant has no register at all.  So the
    /// call of a `Try` stores what `interp_call` stores: `uses`, the op's and the handler's.
    fn native_call(&mut self, b: Block, op: Op, uses: &[Value]) -> Result<Val, String> {
        if self.in_try {
            let stores = self.store_uses(b, uses)?;
            self.interps.push((b, self.f.bd(b).insts.len(), stores));
        }
        self.natives.push((b, self.f.bd(b).insts.len()));
        Ok(self.f.ins(b, op))
    }

    /// Stores `uses` to their registers.
    fn store_uses(&mut self, b: Block, uses: &[Value]) -> Result<Vec<(u32, Opnd)>, String> {
        let mut stores = Vec::new();
        for &u in uses {
            let (r, o) = (self.reg(u), self.opnd(u)?);
            // (a parameter that the send does not give)
            if r == NO_REG && matches!(o, Opnd::Imm(bits) if bits as u64 == V::UNDEF.raw()) {
                continue;
            }
            self.f.effect(b, Op::StoreSlot(r, o));
            stores.push((r, o));
        }
        Ok(stores)
    }

    /// `step`: the op may be one of `Vm::jit_step`'s.
    fn interp_call(&mut self, b: Block, inst: u32, uses: &[Value], step: bool) -> Result<(), String> {
        let pc = self.map.inst_pc[inst as usize];
        if self.h.count != 0 {
            let n = self.count_base as i64 + self.counted.len() as i64;
            self.counted.push(pc);
            self.f.ins(b, Op::CallRt { helper: self.h.count, args: vec![Pin::Vm.into(), Opnd::Imm(n)] });
        }
        let stores = self.store_uses(b, uses)?;
        self.interps.push((b, self.f.bd(b).insts.len(), stores));
        // `jit_op` (the pc, `r13`, `rbx`, the function) or `jit_op_top` (the pc); an op that
        // is none of `jit_step`'s: the function that does it (`Vm::jit_direct`)
        let full = |at: i64| vec![Pin::Vm.into(), Opnd::Imm(at), Pin::Frame.into(), Pin::Regs.into(), Opnd::Imm(self.func as i64)];
        let op = self.code.ops[pc as usize].get().unfused();
        let (helper, args) = if step && op.binary_site().is_some() {
            (self.h.direct[DIRECT_BINARY as usize], full(pc as i64 + 1))
        } else if !step {
            let k = match op {
                crate::code::Op::Send(_, _, site) if self.k.builtins.contains(&site) => super::DIRECT_BUILTIN,
                _ => direct(op),
            };
            (self.h.direct[k as usize], full(pc as i64 + 1))
        } else if self.h.native {
            (self.h.op, full(pc as i64 + 1 | STEP as i64))
        } else {
            (self.h.op, vec![Pin::Vm.into(), Opnd::Imm(pc as i64 + 1 | STEP as i64)])
        };
        let r = self.f.ins(b, Op::CallRt { helper, args });
        self.f.effect(b, Op::Guard(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), self.exc));
        Ok(())
    }

    fn arith(&mut self, b: Block, op: Arith, dst: Value, x: Opnd, y: Opnd, e: ExitId) -> Result<(), String> {
        let imm = |o: Opnd| match o {
            Opnd::Imm(i) => Some(i),
            _ => None,
        };
        // Tagged words: 2n + 1.  No value with a home is defined before the last guard: its
        // register may be an operand's, which the exit still reads.
        match op {
            Arith::Add => {
                let (x, y) = if imm(x).is_some() { (y, x) } else { (x, y) };
                let t = match imm(y) {
                    Some(i) => (x, Opnd::Imm(i - 1)),
                    None => (self.f.ins(b, Op::Bin(BinOp::Sub, x, Opnd::Imm(1))).into(), y),
                };
                self.stress(b, e);
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::BinOvf(BinOp::Add, t.0, t.1, e));
            }
            Arith::Sub | Arith::Mul => {
                let (bop, x, y) = match (op, imm(y)) {
                    (Arith::Sub, _) => (BinOp::Sub, x, y),
                    (_, Some(i)) => (BinOp::Mul, self.f.ins(b, Op::Bin(BinOp::Sar, x, Opnd::Imm(1))).into(), Opnd::Imm(i - 1)),
                    (_, None) => {
                        let n = self.f.ins(b, Op::Bin(BinOp::Sar, x, Opnd::Imm(1)));
                        (BinOp::Mul, n.into(), self.f.ins(b, Op::Bin(BinOp::Sub, y, Opnd::Imm(1))).into())
                    }
                };
                self.stress(b, e);
                let t = self.f.ins(b, Op::BinOvf(bop, x, y, e));
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::Add, t.into(), Opnd::Imm(1)));
            }
            Arith::And | Arith::Or => {
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(if op == Arith::And { BinOp::And } else { BinOp::Or }, x, y));
            }
            Arith::Xor => {
                // (the two tags are gone)
                let t = self.f.ins(b, Op::Bin(BinOp::Xor, x, y));
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::Add, t.into(), Opnd::Imm(1)));
            }
            Arith::Shr => {
                let count: Opnd = match y {
                    Opnd::Imm(k) if (1..=125).contains(&k) => Opnd::Imm(k >> 1),
                    y => {
                        // tagged, unsigned: a negative width is above
                        let y = match y {
                            Opnd::Imm(_) => self.f.ins(b, Op::Mov(y)).into(),
                            y => y,
                        };
                        self.guard(b, Test::Cmp(Cond::Ult, y, Opnd::Imm(127)), e);
                        self.f.ins(b, Op::Bin(BinOp::Shr, y, Opnd::Imm(1))).into()
                    }
                };
                // 2n + 1 shifted has the bits of n >> k above bit 0
                let t = self.f.ins(b, Op::Bin(BinOp::Sar, x, count));
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::Or, t.into(), Opnd::Imm(1)));
            }
            // By 2^k, on the tagged word: Ruby rounds down, so the remainder is the low k bits
            // of n, negative or not, and the quotient n shifted.
            Arith::Mod if let Opnd::Imm(i) = y && i > 1 && (i >> 1).count_ones() == 1 => {
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::And, x, Opnd::Imm(i - 2)));
            }
            Arith::Div if let Opnd::Imm(i) = y && i > 1 && (i >> 1).count_ones() == 1 => {
                let t = self.f.ins(b, Op::Bin(BinOp::Sar, x, Opnd::Imm((i >> 1).trailing_zeros() as i64)));
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::Or, t.into(), Opnd::Imm(1)));
            }
            Arith::Div | Arith::Mod => {
                // On 2n and 2m: the quotient is n / m, the remainder twice that of n by m.  2m
                // is not -1, so the division does not trap once m is not 0.
                if !self.nonzero.contains(&(b, y)) {
                    self.guard(b, Test::Cmp(Cond::Ne, y, FIXNUM), e);
                }
                let untag = |s: &mut Self, o: Opnd| match imm(o) {
                    Some(i) => Opnd::Imm(i - 1),
                    None => s.f.ins(b, Op::Bin(BinOp::Sub, o, Opnd::Imm(1))).into(),
                };
                let (x, y) = (untag(self, x), untag(self, y));
                // Ruby rounds down.  With signs that differ (a remainder's is the dividend's) the
                // machine's result may be one off: a path of its own, rarely taken.
                let (res, t) = if op == Arith::Mod {
                    let r = self.f.ins(b, Op::Bin(BinOp::Rem, x, y));
                    (r, self.f.ins(b, Op::Bin(BinOp::Xor, r.into(), y)))
                } else {
                    (self.f.ins(b, Op::Bin(BinOp::Div, x, y)), self.f.ins(b, Op::Bin(BinOp::Xor, x, y)))
                };
                let (fix, join) = (self.f.block(), self.f.block());
                let out = self.f.val(Class::I64);
                self.f.param(join, out);
                self.f.term(b, Term::Br(Test::Cmp(Cond::Ge, t.into(), Opnd::Imm(0)), Edge::new(join, &[res.into()]), fix.into()));
                let fixed = if op == Arith::Mod {
                    // + m unless it is 0
                    let nz = self.f.ins(fix, Op::Set(Test::Cmp(Cond::Ne, res.into(), Opnd::Imm(0))));
                    let m = self.f.ins(fix, Op::Un(UnOp::Neg, nz.into()));
                    let a = self.f.ins(fix, Op::Bin(BinOp::And, m.into(), y));
                    self.f.ins(fix, Op::Bin(BinOp::Add, res.into(), a.into()))
                } else {
                    // - 1 unless the division is exact
                    let p = self.f.ins(fix, Op::Bin(BinOp::Mul, res.into(), y));
                    let nz = self.f.ins(fix, Op::Set(Test::Cmp(Cond::Ne, p.into(), x)));
                    self.f.ins(fix, Op::Bin(BinOp::Sub, res.into(), nz.into()))
                };
                self.f.term(fix, Term::Jmp(Edge::new(join, &[fixed.into()])));
                self.cur = join;
                let mut out: Opnd = out.into();
                if op == Arith::Div {
                    // -2^62 / -1 is no Fixnum
                    self.stress(join, e);
                    let q = self.f.ins(join, Op::BinOvf(BinOp::Add, out, out, e));
                    out = q.into();
                }
                let d = self.new_val(dst, true)?;
                self.f.ins_to(join, d, Op::Bin(BinOp::Add, out, Opnd::Imm(1)));
            }
        }
        Ok(())
    }

    /// The double of the flonum `v` (CRuby's rb_float_flonum_value): the word less its sign
    /// bit, rotated right by 3; 0.0 is apart.
    fn unbox(&mut self, v: Value) -> Result<Val, String> {
        let kb = self.kb;
        if let Ok(d) = self.double(v) {
            return Ok(d);
        }
        let b = self.cur;
        let d = match self.opnd(v)? {
            Opnd::Imm(bits) => self.f.ins(b, Op::Fconst(V::from_raw(bits as u64).as_flonum().to_bits())),
            o => {
                let s = self.f.ins(b, Op::Bin(BinOp::Sar, o, Opnd::Imm(63)));
                let p = self.f.ins(b, Op::Bin(BinOp::Add, o, s.into()));
                let r = self.f.ins(b, Op::Bin(BinOp::Ror, p.into(), Opnd::Imm(3)));
                let join = self.f.block();
                let bits = self.f.val(Class::I64);
                self.f.param(join, bits);
                self.f.term(b, Term::Br(Test::Cmp(Cond::Eq, o, ZERO), Edge::new(join, &[Opnd::Imm(0)]), Edge::new(join, &[r.into()])));
                self.cur = join;
                self.f.ins(join, Op::BitsToFloat(bits.into()))
            }
        };
        if !self.aside {
            self.dbl[v.index()].push((kb, d));
        }
        Ok(d)
    }

    /// The word of a `Repr::Double` that the interpreter reads here: made now (a flonum, or
    /// a Float object), for this instruction, which is the last that reads the value
    /// (`kassan::Doubles`).
    fn word(&mut self, v: Value) -> Result<(), String> {
        if self.k.repr[v.index()] == Repr::Double && self.boxed[v.index()] != Some(self.kb) {
            let d = self.double(v)?;
            let w = self.box_alloc(d, self.reg(v));
            self.opnd[v.index()] = Some(Opnd::Val(w));
            self.boxed[v.index()] = Some(self.kb);
        }
        Ok(())
    }

    fn words(&mut self, vs: &[Value]) -> Result<(), String> { vs.iter().try_for_each(|v| self.word(*v)) }

    /// `box_float` that does not fail: a double with no flonum gets a Float object
    /// (`Vm::jit_new_float`).  The call may collect: what is live across it is in its
    /// register of the frame (jissan's rule of homes) or is no reference.
    fn box_alloc(&mut self, r: Val, home: u32) -> Val {
        let alloc = self.f.block();
        let d = self.box_float(r, home, Fail::To(alloc));
        let bits = self.f.ins(alloc, Op::FloatToBits(r));
        let w = self.f.ins(alloc, Op::CallRt { helper: self.h.new_float, args: vec![Pin::Vm.into(), bits.into(), Pin::Frame.into()] });
        self.f.term(alloc, Term::Jmp(Edge::new(self.cur, &[w.into()])));
        d
    }

    /// The double of `v` that a typed op made before (in a block that dominates this one).
    fn double(&self, v: Value) -> Result<Val, String> {
        let kb = self.kb;
        self.dbl[v.index()].iter().find(|(b, _)| *b == kb || self.cfg.dominates(*b, kb)).map(|&(_, d)| d).ok_or_else(|| format!("{v} has no double here"))
    }

    /// Goes on in the block being filled if the test holds; else `fail`.
    fn must(&mut self, t: Test, fail: Fail) {
        match fail {
            Fail::Exit(e) => self.guard(self.cur, t, e),
            Fail::To(b) => {
                let next = self.f.block();
                self.f.term(self.cur, Term::Br(t, next.into(), b.into()));
                self.cur = next;
            }
        }
    }

    /// The flonum of the double `r` (CRuby's rb_float_new_inline), or `fail`: the bits rotated
    /// left by 3 are a flonum's, with the tag for their two low bits, if those are 01 under a
    /// sign bit of 1 or 10 under 0.  The block that goes on has one parameter, the flonum;
    /// `home`: of this register.
    fn box_float(&mut self, r: Val, home: u32, fail: Fail) -> Val {
        let b = self.cur;
        let bits = self.f.ins(b, Op::FloatToBits(r));
        let v = self.f.ins(b, Op::Bin(BinOp::Rol, bits.into(), Opnd::Imm(3)));
        let s = self.f.ins(b, Op::Bin(BinOp::Shr, v.into(), Opnd::Imm(63)));
        let w = self.f.ins(b, Op::Bin(BinOp::Add, v.into(), s.into()));
        // 2^-255 has the word that stands for 0.0
        self.must(Test::Cmp(Cond::Ne, w.into(), ZERO), fail);
        let b = self.cur;
        let low = self.f.ins(b, Op::Bin(BinOp::Sub, w.into(), Opnd::Imm(2)));
        let (zero, join) = (self.f.block(), self.f.block());
        // No value with a home is defined before the last guard (`arith`).
        let d = match home {
            NO_REG => self.f.val(Class::I64),
            r => self.f.homed(r),
        };
        self.f.param(join, d);
        self.f.term(b, Term::Br(Test::Bits(false, low.into(), Opnd::Imm(3)), Edge::new(join, &[w.into()]), zero.into()));
        self.cur = zero;
        self.must(Test::Cmp(Cond::Eq, bits.into(), Opnd::Imm(0)), fail);
        self.f.term(self.cur, Term::Jmp(Edge::new(join, &[ZERO])));
        self.cur = join;
        d
    }

    fn fbin(op: Arith) -> Result<FBinOp, String> {
        Ok(match op {
            Arith::Add => FBinOp::Add,
            Arith::Sub => FBinOp::Sub,
            Arith::Mul => FBinOp::Mul,
            Arith::Div => FBinOp::Div,
            _ => return Err(format!("no Float {op:?}")),
        })
    }

    fn fcond(op: Cmp) -> FCond {
        match op {
            Cmp::Lt => FCond::Lt,
            Cmp::Le => FCond::Le,
            Cmp::Gt => FCond::Gt,
            Cmp::Ge => FCond::Ge,
            Cmp::Eq => FCond::Eq,
            Cmp::Neq => FCond::Ne,
        }
    }

    /// `FloatOrInterp`: one test for "both flonums and Float's operator not redefined" (the
    /// tags are 10 and Float's bit is 2: nothing of the three words less 2 is left under 3),
    /// the op on doubles, the result boxed; whatever fails goes to the call of `jit_op`.
    fn float_or_interp(&mut self, op: FloatOp, bop: crate::insn::BinaryOp, dst: Value, a: Value, y: Value, inst: u32, uses: &[Value]) -> Result<(), String> {
        if self.uses[dst.index()] == 0 || self.reg(dst) == NO_REG {
            return self.interp(self.cur, Some(dst), inst, uses);
        }
        self.words(uses)?;
        self.words(&[a, y])?;
        let b = self.cur;
        let (slow, join) = (self.f.block(), self.f.block());
        let (disp, _, flo) = self.h.redefined;
        let t = self.f.ins(b, Op::Load(Mem::new(Pin::Vm, (disp + 2 * bop as usize) as i32), Width::W8));
        let mut bad = self.f.ins(b, Op::Bin(BinOp::And, t.into(), Opnd::Imm(flo)));
        for v in [a, y] {
            match self.opnd(v)? {
                Opnd::Imm(bits) if Num::Flo.is(bits as u64) => {}
                o => {
                    let low = self.f.ins(b, Op::Bin(BinOp::Sub, o, Opnd::Imm(2)));
                    bad = self.f.ins(b, Op::Bin(BinOp::Or, bad.into(), low.into()));
                }
            }
        }
        let fast = self.f.block();
        self.f.term(b, Term::Br(Test::Bits(false, bad.into(), Opnd::Imm(3)), fast.into(), slow.into()));
        self.cur = fast;
        self.aside = true;
        let (x, y) = (self.unbox(a)?, self.unbox(y)?);
        let r = match op {
            FloatOp::Arith(op) => {
                let r = self.f.ins(self.cur, Op::FBin(Self::fbin(op)?, x, y));
                self.box_float(r, NO_REG, Fail::To(slow))
            }
            FloatOp::Cmp(op) => {
                let s = self.f.ins(self.cur, Op::Set(Test::FCmp(Self::fcond(op), x, y)));
                self.f.ins(self.cur, Op::Bin(BinOp::Mul, s.into(), Opnd::Imm(V::TRUE.raw() as i64)))
            }
        };
        self.aside = false;
        self.f.term(self.cur, Term::Jmp(Edge::new(join, &[r.into()])));
        self.interp_call(slow, inst, uses, true)?;
        let t = self.new_val(dst, false)?;
        self.f.ins_to(slow, t, Op::LoadSlot(self.reg(dst)));
        self.guards_after(slow)?;
        self.f.term(slow, Term::Jmp(Edge::new(join, &[t.into()])));
        let d = self.new_val(dst, false)?;
        self.f.param(join, d);
        self.cur = join;
        Ok(())
    }

    /// The callee's frame record.  One store: the word of `cref` and `flags` gets the call
    /// site's descriptor and `COMPACT`, and a helper that is entered with the frame live makes
    /// the record from the descriptor (`Vm::jit_fill`); a callee that never enters one returns
    /// with nothing else written.  For a callee whose frames were seen to need it
    /// (`Callee::full`), the whole record and the caller's pc.  The only place that writes one.
    fn frame_record(&mut self, b: Block, c: &Callee, pc: u32) {
        let l = self.h.layout;
        let at = |d: i32| Mem::new(Pin::Frame, l.frame_size + d);
        if !c.full {
            // sign-extended: the high word (`flags`) is all ones, `COMPACT`
            let word = (0x8000_0000u32 | c.desc) as i32 as i64;
            self.f.effect(b, Op::Store(at(l.f_cref), Opnd::Imm(word), Width::W64));
            return;
        }
        self.f.effect(b, Op::Store(Mem::new(Pin::Frame, l.f_pc), Opnd::Imm(pc as i64 + 1), Width::W32));
        let base = self.f.ins(b, Op::Load(Mem::new(Pin::Frame, l.f_base), Width::W32));
        let base = self.f.ins(b, Op::Bin(BinOp::Add, base.into(), Opnd::Imm(self.k.frame as i64)));
        self.f.effect(b, Op::Store(at(l.f_base), base.into(), Width::W32));
        for (d, v) in [(l.f_func, c.func), (l.f_cref, c.cref), (l.f_flags, l.native_flags), (l.f_owner, c.owner), (l.f_mid, c.mid)] {
            self.f.effect(b, Op::Store(at(d), Opnd::Imm(v as i64), Width::W32));
        }
        // two fields a store: pc 0 and `dst` (not read of an `ENTRY` frame), no blocks
        self.f.effect(b, Op::Store(at(l.f_pc), Opnd::Imm(0), Width::W64));
        self.f.effect(b, Op::Store(at(l.f_blk), Opnd::Imm(-1), Width::W64));
        // `home`: the next frame serial
        let h = self.f.ins(b, Op::Load(Mem::new(Pin::Vm, l.vm_frame_serial), Width::W64));
        let h = self.f.ins(b, Op::Bin(BinOp::Add, h.into(), Opnd::Imm(1)));
        self.f.effect(b, Op::Store(Mem::new(Pin::Vm, l.vm_frame_serial), h.into(), Width::W64));
        self.f.effect(b, Op::Store(at(l.f_home), h.into(), Width::W64));
    }

    /// `Call`: the patch point, the receiver's guard, the depth check; then the receiver and
    /// the arguments in the callee's registers (which start where this frame ends), nil in
    /// its others, its record, and the call of what its cell holds, with `rbx` and `r13`
    /// moved to its frame.  Whatever fails goes to the call of `jit_op`, as `Interp`.  The
    /// callee returns its value or `EXC` (never `CONT`: `Vm::jit_leave`).
    fn call(&mut self, dst: Value, call: u32, inst: u32, uses: &[Value], state: Value) -> Result<(), String> {
        let c = self.k.calls[call as usize];
        if let Some(a) = c.alloc {
            return self.new_call(dst, &c, a, inst, uses, state);
        }
        let (e, l) = (self.exit(state)?, self.h.layout);
        self.stress(self.cur, e);
        self.f.effect(self.cur, Op::PatchPoint(e));
        // (after the way out: one Float is made of a double)
        self.words(uses)?;
        let (slow, join) = (self.f.block(), self.f.block());
        let recv = self.opnd(uses[0])?;
        match c.guard {
            RecvGuard::SelfClass => {}
            RecvGuard::Fixnum if matches!(recv, Opnd::Imm(bits) if Num::Fix.is(bits as u64)) => {}
            RecvGuard::Fixnum => self.must(Test::Bits(true, recv, FIXNUM), Fail::To(slow)),
            RecvGuard::Heap if matches!(recv, Opnd::Val(_)) => self.must_class(recv, c.class, slow),
            RecvGuard::Class | RecvGuard::Heap => {
                let k = self.f.ins(self.cur, Op::CallRt { helper: self.h.class_of, args: vec![Pin::Vm.into(), recv] });
                self.must(Test::Cmp(Cond::Eq, k.into(), Opnd::Imm(c.class as i64)), Fail::To(slow));
            }
        }
        self.must(Test::CmpMem(Cond::Ult, Pin::Frame.into(), Mem::new(Pin::Vm, l.vm_limit)), Fail::To(slow));
        if c.full {
            // Under a whole record every record is made (`Vm::jit_sync` looks at the top one):
            // if this frame's is not (the sign of the word is `COMPACT`'s), `jit_op` makes it.
            self.must(Test::CmpMem(Cond::Le, Opnd::Imm(0), Mem::new(Pin::Frame, l.f_cref)), Fail::To(slow));
        }
        let b = self.cur;
        let base = 8 * self.k.frame as i32;
        for i in 0..c.frame as usize {
            let o = match uses.get(i) {
                Some(u) => self.opnd(*u)?,
                None => Opnd::Imm(V::NIL.raw() as i64),
            };
            self.f.effect(b, Op::Store(Mem::new(Pin::Regs, base + 8 * i as i32), o, Width::W64));
        }
        self.frame_record(b, &c, self.map.inst_pc[inst as usize]);
        let r = self.native_call(b, Op::CallJitMem { cell: Mem::new(Pin::Vm, l.vm_cells + 8 * c.cell as i32), regs_adv: base, frame_adv: l.frame_size }, uses)?;
        let exc = self.f.block();
        self.f.term(exc, Term::Exit(self.exc));
        let used = self.uses[dst.index()] > 0;
        let args: &[Opnd] = if used { &[Opnd::Val(r)] } else { &[] };
        self.f.term(b, Term::Br(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(EXC as i64)), exc.into(), Edge::new(join, args)));
        self.interp_call(slow, inst, uses, false)?;
        if used {
            let t = self.f.homed(self.reg(dst));
            self.f.ins_to(slow, t, Op::LoadSlot(self.reg(dst)));
            self.f.term(slow, Term::Jmp(Edge::new(join, &[t.into()])));
            let d = self.new_val(dst, false)?;
            self.f.param(join, d);
        } else {
            self.f.term(slow, Term::Jmp(join.into()));
        }
        self.cur = join;
        Ok(())
    }

    fn test(op: Cmp, x: Opnd, y: Opnd) -> Test {
        let c = match op {
            Cmp::Lt => Cond::Lt,
            Cmp::Le => Cond::Le,
            Cmp::Gt => Cond::Gt,
            Cmp::Ge => Cond::Ge,
            Cmp::Eq => Cond::Eq,
            Cmp::Neq => Cond::Ne,
        };
        Test::Cmp(c, x, y)
    }

    /// Returns the test of a comparison that only the block's `branch` reads: the branch does it.
    fn inst(&mut self, b: Block, inst: &Kassan, last: bool, term: &KTerm<Kassan>) -> Result<Option<Test>, String> {
        match *inst {
            Kassan::Const(d, bits) => self.opnd[d.index()] = Some(Opnd::Imm(bits as i64)),
            Kassan::Snapshot { dst, id, vals } => {
                let e = self.snapshot(id, vals)?;
                self.exit_of[dst.index()] = Some(e);
            }
            Kassan::Leave { state } => {
                let e = self.exit(state)?;
                self.leaves[self.f.exits[e.0 as usize].arg as usize - 1] = true;
                self.leave = Some(e);
            }
            Kassan::Poll { state } => {
                let e = self.exit(state)?;
                self.leaves[self.f.exits[e.0 as usize].arg as usize - 1] = true;
                self.poll(b, e);
            }
            Kassan::GuardFixnum { v, state } => {
                let (o, e) = (self.opnd(v)?, self.exit(state)?);
                self.guard(b, Test::Bits(true, o, FIXNUM), e);
            }
            Kassan::GuardFlonum { v, state } => {
                // the tag is 10
                let (o, e) = (self.opnd(v)?, self.exit(state)?);
                let low = self.f.ins(b, Op::Bin(BinOp::Sub, o, Opnd::Imm(2)));
                self.guard(b, Test::Bits(false, low.into(), Opnd::Imm(3)), e);
            }
            Kassan::GuardNotRedefined { state, .. } if self.patch_redef => {
                // Not redefined when the body was made: `Vm::jit_bops_redefined` patches it.
                let e = self.exit(state)?;
                self.stress(b, e);
                self.f.effect(b, Op::PatchPoint(e));
            }
            Kassan::GuardNotRedefined { op, class, state } => {
                let e = self.exit(state)?;
                let (disp, fix, flo) = self.h.redefined;
                let flag = if class == Num::Fix { fix } else { flo };
                let t = self.f.ins(b, Op::Load(Mem::new(Pin::Vm, (disp + 2 * op as usize) as i32), Width::W8));
                self.guard(b, Test::Bits(false, t.into(), Opnd::Imm(flag)), e);
            }
            Kassan::FixnumArith { op, dst, a, b: y, state } => {
                let (x, y, e) = (self.opnd(a)?, self.opnd(y)?, self.exit(state)?);
                self.arith(b, op, dst, x, y, e)?;
            }
            Kassan::FixnumCmp { op, dst, a, b: y } => {
                let t = Self::test(op, self.opnd(a)?, self.opnd(y)?);
                if last && self.uses[dst.index()] == 1 && matches!(term, KTerm::Branch { cond, .. } if *cond == dst) {
                    return Ok(Some(t));
                }
                // false is 0, true is 0x14
                let s = self.f.ins(b, Op::Set(t));
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::Mul, s.into(), Opnd::Imm(V::TRUE.raw() as i64)));
            }
            Kassan::FloatArith { op, dst, a, b: y, state } => {
                let e = self.exit(state)?;
                let (x, y) = (self.unbox(a)?, self.unbox(y)?);
                let r = self.f.ins(self.cur, Op::FBin(Self::fbin(op)?, x, y));
                // (a double: no word, so nothing to leave for)
                if self.k.repr[dst.index()] == Repr::Word {
                    let d = self.box_float(r, self.reg(dst), Fail::Exit(e));
                    self.opnd[dst.index()] = Some(Opnd::Val(d));
                }
                self.dbl[dst.index()].push((self.kb, r));
            }
            Kassan::IntToFloat { dst, v, state } => {
                let d = match self.opnd(v)? {
                    Opnd::Imm(bits) => {
                        let n = V::from_raw(bits as u64).as_fixnum();
                        if n.unsigned_abs() > 1 << 53 {
                            return Err(format!("int_to_float of the constant {n}"));
                        }
                        self.f.ins(b, Op::Fconst((n as f64).to_bits()))
                    }
                    o => {
                        let e = self.exit(state)?;
                        // |n| <= 2^53: n + 2^53 is at most 2^54, as an unsigned number
                        let n = self.f.ins(b, Op::Bin(BinOp::Sar, o, Opnd::Imm(1)));
                        let t = self.f.ins(b, Op::Bin(BinOp::Add, n.into(), Opnd::Imm(1 << 53)));
                        self.guard(b, Test::Cmp(Cond::Ule, t.into(), Opnd::Imm(1 << 54)), e);
                        self.f.ins(b, Op::IntToFloat(n.into()))
                    }
                };
                self.dbl[dst.index()].push((self.kb, d));
            }
            Kassan::NumToFloat { dst, v, state } => {
                let d = match (self.double(v), self.opnd[v.index()]) {
                    (Ok(d), _) => d,
                    (_, None) => return Err(format!("{v} is read and was not made")),
                    (_, Some(Opnd::Imm(bits))) => match V::from_raw(bits as u64) {
                        x if x.is_flonum() => self.f.ins(b, Op::Fconst(x.as_flonum().to_bits())),
                        x if x.is_fixnum() && x.as_fixnum().unsigned_abs() <= 1 << 53 => self.f.ins(b, Op::Fconst((x.as_fixnum() as f64).to_bits())),
                        _ => return Err(format!("num_to_float of the constant {bits:#x}")),
                    },
                    (_, Some(o)) => {
                        let e = self.exit(state)?;
                        let (fix, flo, join) = (self.f.block(), self.f.block(), self.f.block());
                        let d = self.f.val(Class::F64);
                        self.f.param(join, d);
                        self.f.term(b, Term::Br(Test::Bits(true, o, FIXNUM), fix.into(), flo.into()));
                        // as `IntToFloat`
                        let n = self.f.ins(fix, Op::Bin(BinOp::Sar, o, Opnd::Imm(1)));
                        let t = self.f.ins(fix, Op::Bin(BinOp::Add, n.into(), Opnd::Imm(1 << 53)));
                        self.guard(fix, Test::Cmp(Cond::Ule, t.into(), Opnd::Imm(1 << 54)), e);
                        let x = self.f.ins(fix, Op::IntToFloat(n.into()));
                        self.f.term(fix, Term::Jmp(Edge::new(join, &[x.into()])));
                        let low = self.f.ins(flo, Op::Bin(BinOp::Sub, o, Opnd::Imm(2)));
                        self.guard(flo, Test::Bits(false, low.into(), Opnd::Imm(3)), e);
                        // (the double is of this branch only: `v`'s is not kept)
                        self.cur = flo;
                        self.aside = true;
                        let y = self.unbox(v)?;
                        self.aside = false;
                        self.f.term(self.cur, Term::Jmp(Edge::new(join, &[y.into()])));
                        self.cur = join;
                        d
                    }
                };
                self.dbl[dst.index()].push((self.kb, d));
            }
            Kassan::GuardIs { v, bits, state } => match self.opnd(v)? {
                Opnd::Imm(i) if i as u64 == bits => {}
                Opnd::Imm(i) => return Err(format!("guard_is of the constant {i:#x}")),
                o => {
                    let e = self.exit(state)?;
                    self.guard(b, Test::Cmp(Cond::Eq, o, Opnd::Imm(bits as i64)), e);
                }
            },
            Kassan::GuardMethod { state, .. } => {
                // The builtin when the body was made: `Vm::jit_methods_changed` patches it.
                let e = self.exit(state)?;
                self.stress(b, e);
                self.f.effect(b, Op::PatchPoint(e));
            }
            Kassan::GuardCref { cref, block, state } => {
                let e = self.exit(state)?;
                self.stress(b, e);
                let t = self.f.ins(b, Op::Load(Mem::new(Pin::Frame, self.h.layout.f_cref), Width::W32));
                let (ok, other) = (self.f.block(), self.f.block());
                self.f.set_cold(other);
                self.f.term(b, Term::Br(Test::Cmp(Cond::Eq, t.into(), Opnd::Imm(cref as i64)), ok.into(), other.into()));
                // A record that machine code wrote has its descriptor there, under the sign bit.
                let t = if block { self.f.ins(other, Op::CallRt { helper: self.h.cref, args: vec![Pin::Vm.into(), Pin::Frame.into()] }) } else { t };
                let (c, x) = if block { (Cond::Eq, cref as i64) } else { (Cond::Ugt, i32::MAX as i64) };
                self.f.effect(other, Op::Guard(Test::Cmp(c, t.into(), Opnd::Imm(x)), e));
                self.f.term(other, Term::Jmp(ok.into()));
                self.cur = ok;
            }
            Kassan::LoadConst { dst, key } => {
                if self.uses[dst.index()] > 0 {
                    let d = self.new_val(dst, false)?;
                    self.f.ins_to(b, d, Op::Load(Mem::new(Pin::Vm, self.h.layout.vm_consts + 8 * key as i32), Width::W64));
                }
            }
            Kassan::FloatUn { op: Unary::Same, dst, a, .. } if self.k.repr[dst.index()] == Repr::Word && self.reg(dst) != NO_REG && self.k.repr[a.index()] == Repr::Word && self.opnd[a.index()].is_some() => {
                // a flonum: its word is the result's
                let o = self.opnd(a)?;
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Mov(o));
            }
            Kassan::FloatUn { op, dst, a, state } => {
                let e = self.exit(state)?;
                let x = self.unbox(a)?;
                let c = self.cur;
                let r = match op {
                    Unary::Same => x,
                    Unary::Sqrt => {
                        // (NaN leaves too)
                        let zero = self.f.ins(c, Op::Fconst(0));
                        self.guard(c, Test::FCmp(FCond::Ge, x, zero), e);
                        // 0.0 of -0.0, as the builtin gives
                        let p = self.f.ins(c, Op::FBin(FBinOp::Add, x, zero));
                        self.f.ins(c, Op::FSqrt(p))
                    }
                    Unary::Abs => {
                        let bits = self.f.ins(c, Op::FloatToBits(x));
                        let t = self.f.ins(c, Op::Bin(BinOp::Shl, bits.into(), Opnd::Imm(1)));
                        let t = self.f.ins(c, Op::Bin(BinOp::Shr, t.into(), Opnd::Imm(1)));
                        self.f.ins(c, Op::BitsToFloat(t.into()))
                    }
                    Unary::Neg => {
                        // the sign bit, as bit 0
                        let bits = self.f.ins(c, Op::FloatToBits(x));
                        let t = self.f.ins(c, Op::Bin(BinOp::Rol, bits.into(), Opnd::Imm(1)));
                        let t = self.f.ins(c, Op::Bin(BinOp::Xor, t.into(), Opnd::Imm(1)));
                        let t = self.f.ins(c, Op::Bin(BinOp::Ror, t.into(), Opnd::Imm(1)));
                        self.f.ins(c, Op::BitsToFloat(t.into()))
                    }
                };
                if self.k.repr[dst.index()] == Repr::Word && self.reg(dst) != NO_REG {
                    let d = self.box_float(r, self.reg(dst), Fail::Exit(e));
                    self.opnd[dst.index()] = Some(Opnd::Val(d));
                }
                self.dbl[dst.index()].push((self.kb, r));
            }
            Kassan::FloatToInt { dst, a, state } => {
                let e = self.exit(state)?;
                let x = self.unbox(a)?;
                let c = self.cur;
                // `i64::MIN` for what has no i64: twice it overflows, as a number past a Fixnum.
                let n = self.f.ins(c, Op::FloatToInt(x));
                self.stress(c, e);
                let t = self.f.ins(c, Op::BinOvf(BinOp::Add, n.into(), n.into(), e));
                let d = self.new_val(dst, true)?;
                self.f.ins_to(c, d, Op::Bin(BinOp::Add, t.into(), Opnd::Imm(1)));
            }
            Kassan::FloatCmp { op, dst, a, b: y } => {
                let (x, y) = (self.unbox(a)?, self.unbox(y)?);
                let t = Test::FCmp(Self::fcond(op), x, y);
                if last && self.uses[dst.index()] == 1 && matches!(term, KTerm::Branch { cond, .. } if *cond == dst) {
                    return Ok(Some(t));
                }
                let b = self.cur;
                let s = self.f.ins(b, Op::Set(t));
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::Mul, s.into(), Opnd::Imm(V::TRUE.raw() as i64)));
            }
            Kassan::FloatOrInterp { op, bop, dst, a, b: y, inst, uses } => self.float_or_interp(op, bop, dst, a, y, inst, uses.get(&self.k.f.pool))?,
            Kassan::GuardClass { v, class, guard, state } => {
                let e = self.exit(state)?;
                self.stress(self.cur, e);
                let slow = self.leaving(e);
                match (guard, self.opnd(v)?) {
                    (RecvGuard::SelfClass, _) => {}
                    (RecvGuard::Fixnum, o) => self.must(Test::Bits(true, o, FIXNUM), Fail::To(slow)),
                    (RecvGuard::Heap, o @ Opnd::Val(_)) => self.must_class(o, class, slow),
                    (RecvGuard::Class | RecvGuard::Heap, o) => {
                        // (a look at the class: no collection, no frame)
                        let k = self.f.ins(self.cur, Op::CallRt { helper: self.h.class_of, args: vec![Pin::Vm.into(), o] });
                        self.must(Test::Cmp(Cond::Eq, k.into(), Opnd::Imm(class as i64)), Fail::To(slow));
                    }
                }
            }
            Kassan::GuardRoom { depth, state } => {
                // The frame `depth - 1` above this one could make a native call (`call`).
                let (e, l) = (self.exit(state)?, self.h.layout);
                let mut at: Opnd = Pin::Frame.into();
                if depth > 1 {
                    at = self.f.ins(b, Op::Lea(Mem::new(Pin::Frame, (depth as i32 - 1) * l.frame_size))).into();
                }
                self.guard(b, Test::CmpMem(Cond::Ult, at, Mem::new(Pin::Vm, l.vm_limit)), e);
            }
            Kassan::CountRun { counter } => self.f.effect(b, Op::AddMem(Mem::new(Pin::Vm, self.h.layout.vm_clone_runs + 8 * counter as i32), 1)),
            Kassan::Heap { op, dst, uses, state } => self.heap_in_clone(op, dst, uses.get(&self.k.f.pool), state)?,
            Kassan::IterMore { dst, recv, i } => {
                let t = Test::CmpMem(Cond::Ult, self.opnd(i)?, Mem::new(self.opnd(recv)?, crate::heap::INDEXED_LEN as i32));
                if last && self.uses[dst.index()] == 1 && matches!(term, KTerm::Branch { cond, .. } if *cond == dst) {
                    return Ok(Some(t));
                }
                return Err("an iter_more that is not its block's branch".to_string());
            }
            Kassan::IterElem { dst, recv, i } => self.iter_elem(dst, recv, i)?,
            Kassan::IterNext { dst, a } => {
                let a = self.opnd(a)?;
                let d = self.new_val(dst, true)?;
                self.f.ins_to(b, d, Op::Bin(BinOp::Add, a, Opnd::Imm(2)));
            }
            Kassan::IterNew { dst, recv } => {
                // (it may collect: as `box_alloc`)
                let r = self.opnd(recv)?;
                let r = self.f.ins(b, Op::CallRt { helper: self.h.iter_new, args: vec![Pin::Vm.into(), r, Pin::Frame.into()] });
                let d = self.new_val(dst, false)?;
                self.f.ins_to(b, d, Op::Mov(r.into()));
            }
            Kassan::IterPush { arr, v } => self.iter_push(arr, v)?,
            Kassan::GuardShape { v, shape, class, state } => {
                let e = self.exit(state)?;
                self.shapes[self.f.exits[e.0 as usize].arg as usize - 1] = true;
                self.guard_shape(b, v, shape, class, e)?;
            }
            Kassan::Ivar { .. } | Kassan::Keep { .. } => return Err("an instruction that opt::shapes replaces".to_string()),
            Kassan::Bail { .. } => return Err("a bail that was not made a finish".to_string()),
            Kassan::Finish { dst, id, vals, counter } => {
                let (s, vals) = (&self.k.snaps[id as usize], vals.get(&self.k.f.pool));
                for e in &s.entries {
                    let o = match e.place {
                        Place::Val(n) => self.opnd(vals[n as usize])?,
                        Place::Const(bits) => Opnd::Imm(bits as i64),
                        Place::Double(_) => return Err("a finish that takes a double".to_string()),
                    };
                    self.f.effect(b, Op::Store(Mem::new(Pin::Regs, 8 * s.slot(e) as i32), o, Width::W64));
                }
                let n = self.finish_base as i64 + self.finishes.len() as i64;
                self.finishes.push((id, counter));
                let r = self.f.ins(b, Op::CallRt { helper: self.h.finish, args: vec![Pin::Vm.into(), Opnd::Imm(n), Pin::Frame.into()] });
                self.f.effect(b, Op::Guard(Test::Cmp(Cond::Ne, r.into(), Opnd::Imm(EXC as i64)), self.exc));
                self.f.set_cold(b);
                if self.uses[dst.index()] > 0 {
                    let d = self.new_val(dst, false)?;
                    self.f.ins_to(b, d, Op::Mov(r.into()));
                }
            }
            Kassan::Call { dst, call, inst, uses, state } => self.call(dst, call, inst, uses.get(&self.k.f.pool), state)?,
            Kassan::Attr { dst, recv, arg, site, inst, uses, state } => self.attr(dst, recv, arg, site, inst, uses.get(&self.k.f.pool), state)?,
            Kassan::Interp { dst, inst, uses } => self.interp(b, dst, inst, uses.get(&self.k.f.pool))?,
        }
        Ok(None)
    }

    /// The edge, in the block being filled: a parameter that is a double takes the double
    /// of its argument (a constant's, a flonum's, or the one it is).
    fn edge(&mut self, e: &bassan::Edge) -> Result<Edge, String> {
        let k = self.k;
        let (params, list) = (&k.f.blocks[e.block.index()].params, e.args.get(&k.f.pool));
        let fixed = params.len().checked_sub(list.len()).ok_or("more arguments than parameters")?;
        let mut args = Vec::with_capacity(list.len());
        for (p, a) in params[fixed..].iter().zip(list) {
            args.push(if k.repr[p.index()] == Repr::Double { Opnd::Val(self.unbox(*a)?) } else { self.opnd(*a)? });
        }
        Ok(Edge { to: Block(e.block.0), args })
    }

    /// Notes the `GuardShape`s after `insts[0]` for `guards_after`, if that is an op of the
    /// interpreter's.  How many instructions they are, with their snapshots.
    fn guards_of(&mut self, insts: &[Kassan]) -> usize {
        self.after.clear();
        if !matches!(insts[0], Kassan::Interp { .. } | Kassan::Attr { .. } | Kassan::FloatOrInterp { .. }) {
            return 0;
        }
        let (Some(&Kassan::Snapshot { dst, id, vals }), Some(Kassan::GuardShape { .. })) = (insts.get(1), insts.get(2)) else { return 0 };
        let mut n = 1;
        while let Some(&Kassan::GuardShape { v, shape, class, state }) = insts.get(1 + n) && state == dst {
            self.after.push(Again { v, shape, class, snap: id, vals });
            n += 1;
        }
        if self.after.is_empty() { 0 } else { n }
    }

    fn block(&mut self, bi: usize) -> Result<(), String> {
        let bd = &self.k.f.blocks[bi];
        self.cur = Block(bi as u32);
        self.kb = bassan::Block(bi as u32);
        let mut fused = None;
        let mut made = 0;
        if bi != 0 {
            for &p in &bd.params {
                self.keep(p)?;
            }
        }
        if bi == 0 && self.h.int_stress != 0 {
            self.f.effect(self.cur, Op::CallRt { helper: self.h.int_stress, args: vec![Pin::Vm.into()] });
        }
        for (i, inst) in bd.insts.iter().enumerate() {
            if i < made {
                continue;
            }
            // The guards after an op are made on its slow path, if it has one.
            let after = i + 1 + self.guards_of(&bd.insts[i..]);
            self.again = false;
            fused = self.inst(self.cur, inst, i + 1 == bd.insts.len(), &bd.term)?;
            if let Some(d) = bassan::Inst::def(inst) {
                self.keep(d)?;
            }
            self.after.clear();
            if self.again {
                made = after;
            }
        }
        let b = self.cur;
        let two = |s: &mut Self, t: Test, to: &[bassan::Edge; 2]| -> Result<Term, String> { Ok(Term::Br(t, s.edge(&to[0])?, s.edge(&to[1])?)) };
        let term = match &bd.term {
            KTerm::Jump(e) => Term::Jmp(self.edge(e)?),
            KTerm::Branch { cond, to } => match fused {
                Some(t) => {
                    // `while b != 0`: b is not 0 in the block only this arm enters
                    if let Test::Cmp(c @ (Cond::Ne | Cond::Eq), x, FIXNUM) = t {
                        let arm = to[(c == Cond::Eq) as usize].block;
                        if self.preds[arm.index()] == 1 {
                            self.nonzero.push((Block(arm.0), x));
                        }
                    }
                    two(self, t, to)?
                }
                // everything but nil (4) and false (0)
                None => {
                    let t = Test::Bits(true, self.opnd(*cond)?, Opnd::Imm(!(V::NIL.raw() as i64)));
                    two(self, t, to)?
                }
            },
            KTerm::BranchNil { cond, to } => {
                let t = Test::Cmp(Cond::Eq, self.opnd(*cond)?, Opnd::Imm(V::NIL.raw() as i64));
                two(self, t, to)?
            }
            KTerm::Return(v) => {
                self.word(*v)?;
                Term::Ret(self.opnd(*v)?)
            }
            KTerm::Try { inst: Kassan::Interp { dst, inst, uses }, to } => {
                self.in_try = true;
                self.interp(b, *dst, *inst, uses.get(&self.k.f.pool))?;
                self.in_try = false;
                if let Some(d) = dst {
                    self.keep(*d)?;
                }
                Term::Jmp(self.edge(&to[0])?)
            }
            KTerm::Try { .. } => return Err("a try of what is not an interp".to_string()),
            // After an op that does not come back: `jit_op` said so and the guard left.
            // (or after a `Leave`: by its exit)
            KTerm::Unreachable => Term::Exit(self.leave.take().unwrap_or(self.exc)),
        };
        // (an op with a helper went on in another block)
        self.f.term(self.cur, term);
        Ok(())
    }

    /// The two rules the collector and the interpreter rely on (docs/jit.md 3.1, jissan's
    /// rules of homes): before a call of `jit_op`, and before a native call of a `Try`, every
    /// register the interpreter reads after it was stored, and no value that may be a heap reference is without a home (it would live in the native frame).
    fn check(&self) -> Result<(), String> {
        for (b, at, stores) in &self.interps {
            let insts = &self.f.bd(*b).insts;
            let before: Vec<(u32, Opnd)> = insts[..*at]
                .iter()
                .rev()
                .map_while(|i| match i.op {
                    Op::StoreSlot(s, o) => Some((s, o)),
                    _ => None,
                })
                .collect();
            if !insts[*at].op.is_call() || stores.iter().any(|s| !before.contains(s)) {
                return Err(format!("b{} #{at}: a register the interpreter reads is not stored before its call", b.0));
            }
        }
        for (bi, bd) in self.f.blocks.iter().enumerate() {
            if let Some(at) = (0..bd.insts.len()).find(|&i| matches!(bd.insts[i].op, Op::CallJit { .. } | Op::CallJitMem { .. }) && !self.natives.contains(&(Block(bi as u32), i))) {
                return Err(format!("b{bi} #{at}: a native call that `native_call` did not make"));
            }
            // (a block made here takes raw integers)
            if bi < self.k.f.blocks.len() && bd.params.iter().any(|p| self.f.info(*p).home.is_none() && self.f.info(*p).class != Class::F64) {
                return Err("a block parameter without a home".to_string());
            }
            for i in &bd.insts {
                if let Some(d) = i.dst && self.f.info(d).home.is_none() && matches!(i.op, Op::LoadSlot(_) | Op::Mov(Opnd::Val(_))) {
                    return Err(format!("v{} may be a heap reference and has no home", d.0));
                }
            }
        }
        Ok(())
    }
}

/// May it collect?
fn acts(i: &Kassan) -> bool { matches!(i, Kassan::Interp { .. } | Kassan::Call { .. } | Kassan::Attr { .. } | Kassan::FloatOrInterp { .. } | Kassan::Finish { .. } | Kassan::IterNew { .. } | Kassan::IterPush { .. }) }

/// By value: it may be a reference: not the results of arithmetic, what a guard after it in its block tests, and the
/// parameters that get only those.
pub fn references(kf: &bassan::Func<Kassan>) -> Vec<bool> {
    let mut word = vec![true; kf.num_values as usize];
    for b in &kf.blocks {
        let mut fresh: Vec<Value> = Vec::new();
        for i in &b.insts {
            match i {
                Kassan::GuardFixnum { v, .. } | Kassan::GuardFlonum { v, .. } if fresh.contains(v) => word[v.index()] = false,
                Kassan::Const(d, _) | Kassan::FixnumArith { dst: d, .. } | Kassan::FixnumCmp { dst: d, .. } | Kassan::FloatCmp { dst: d, .. } | Kassan::FloatArith { dst: d, .. } | Kassan::FloatUn { dst: d, .. } | Kassan::FloatToInt { dst: d, .. } | Kassan::LoadConst { dst: d, .. } => word[d.index()] = false,
                i if acts(i) => fresh.clear(),
                _ => {}
            }
            fresh.extend(bassan::Inst::def(i));
        }
    }
    let par = arguments(kf);
    let params: Vec<usize> = kf.blocks.iter().skip(1).flat_map(|b| b.params.iter().map(|p| p.index())).collect();
    params.iter().for_each(|&p| word[p] = false);
    let mut changed = true;
    while changed {
        changed = false;
        for &p in &params {
            if !word[p] && par[p].iter().any(|a| word[a.index()]) {
                word[p] = true;
                changed = true;
            }
        }
    }
    word
}

/// By parameter: what the edges give it.
fn arguments(kf: &bassan::Func<Kassan>) -> Vec<Vec<Value>> {
    let mut par: Vec<Vec<Value>> = vec![Vec::new(); kf.num_values as usize];
    for b in &kf.blocks {
        for e in b.term.edges() {
            let to = &kf.blocks[e.block.index()].params;
            let args = e.args.get(&kf.pool);
            to[to.len() - args.len()..].iter().zip(args).for_each(|(p, a)| par[p.index()].push(*a));
        }
    }
    par
}

/// `Lower::stay`: the values of the program's variables, but for those that are no reference for sure, and parameters
/// whose values come in their register.
fn stays(k: &Kfunc, map: &LowerMap) -> Vec<bool> {
    let kf = &k.f;
    let nv = kf.num_values as usize;
    if !kf.blocks.iter().any(|b| b.insts.iter().any(acts) || matches!(b.term, KTerm::Try { .. })) {
        return vec![false; nv]; // nothing collects
    }
    let mut word = references(kf);
    let par = arguments(kf);
    // (an argument that no variable has may not be in its register: `c ? a : b`)
    let named = |v: usize| map.named.get(v) == Some(&true);
    let there: Vec<usize> = kf.blocks.iter().skip(1).flat_map(|b| b.params.iter().map(|p| p.index())).filter(|&p| par[p].iter().all(|a| k.reg[a.index()] == k.reg[p] && (named(a.index()) || !word[a.index()]))).collect();
    there.into_iter().for_each(|p| word[p] = false);
    // (what a variable had goes)
    kf.clears.iter().filter(|v| named(v.index()) && !par.get(v.index()).is_some_and(|a| !a.is_empty())).for_each(|v| word[v.index()] = true);
    (0..nv).map(|v| word[v] && k.reg[v] != NO_REG && k.repr[v] == Repr::Word && named(v)).collect()
}

/// The TOSSAN of `k`.
pub fn lower<'a>(k: &'a Kfunc, map: &'a LowerMap, code: &'a Code, h: &'a Helpers, func: u32, stress: bool, patch_redef: bool, (count_base, finish_base): (u32, u32), hs: &'a super::build::HeapSites) -> Result<Lowered, String> {
    let kf = &k.f;
    let nv = kf.num_values as usize;
    let mut uses = vec![0u32; nv];
    for b in &kf.blocks {
        for inst in &b.insts {
            kf.inst_uses(inst, &mut |v| uses[v.index()] += 1);
        }
        kf.term_uses(&b.term, &mut |v| uses[v.index()] += 1);
    }
    // (and the slot of the outer environment, past the registers, and the clones' registers)
    let mut f = Func::new(&kf.name, k.window);
    for _ in &kf.blocks {
        f.block();
    }
    let exc = f.exit(Exit { helper: h.exit, arg: EXIT_EXC as i64, stores: Vec::new() });
    let mut preds = vec![0u32; kf.blocks.len()];
    kf.blocks.iter().flat_map(|b| b.term.edges()).for_each(|e| preds[e.block.index()] += 1);
    let stay = stays(k, map);
    stay.iter().zip(&mut uses).filter(|(s, _)| **s).for_each(|(_, u)| *u += 1);
    let mut l = Lower { k, map, h, f, opnd: vec![None; nv], uses, stay, exit_of: vec![None; nv], exits: Vec::new(), exc, stress, func, patch_redef, nonzero: Vec::new(), preds, cur: Block(0), interps: Vec::new(), natives: Vec::new(), in_try: false, cfg: bassan::Cfg::new(kf), kb: bassan::Block(0), dbl: vec![Vec::new(); nv], aside: false, boxed: vec![None; nv], counted: Vec::new(), count_base, code, this: None, leave: None, leaves: Vec::new(), shapes: Vec::new(), after: Vec::new(), again: false, finishes: Vec::new(), finish_base, hs };
    // The blocks machine code reaches: a handler is entered by the interpreter only.
    let mut reach = vec![false; kf.blocks.len()];
    let mut order = Vec::new();
    let mut stack = vec![0usize];
    reach[0] = true;
    while let Some(bi) = stack.pop() {
        order.push(bi);
        let succ: Vec<usize> = match &kf.blocks[bi].term {
            KTerm::Try { to, .. } => vec![to[0].block.index()],
            t => t.edges().iter().map(|e| e.block.index()).collect(),
        };
        for s in succ {
            if !std::mem::replace(&mut reach[s], true) {
                stack.push(s);
            }
        }
    }
    // Definitions first: a block is lowered after its dominators here (depth first from the
    // entry does not give that), so parameters are made before any block.
    // `self` is made if an op with a helper reads it.
    let op_at = |inst: u32| code.ops[map.inst_pc[inst as usize] as usize].get().unfused();
    let wanted = |i: &Kassan| matches!(i, Kassan::Interp { inst, .. } if map.inst_pc[*inst as usize] != crate::code::NO_PC && (reads_self(op_at(*inst)) || matches!(op_at(*inst), crate::code::Op::Send(_, 0, site) if k.attrs.contains_key(&site))));
    let this = kf.blocks[0].params.first().copied().filter(|p| k.reg[p.index()] == 0);
    if let Some(p) = this && kf.blocks.iter().any(|b| b.insts.iter().any(wanted) || matches!(&b.term, KTerm::Try { inst, .. } if wanted(inst))) {
        l.uses[p.index()] += 1;
    }
    for &bi in &order {
        for &p in &kf.blocks[bi].params {
            if bi == 0 {
                // the frame as the interpreter pushed it
                if l.uses[p.index()] > 0 {
                    let t = l.new_val(p, false)?;
                    l.f.ins_to(Block(0), t, Op::LoadSlot(l.reg(p)));
                    if Some(p) == this {
                        l.this = Some(Opnd::Val(t));
                    }
                }
            } else if k.repr[p.index()] == Repr::Double {
                let t = l.f.val(Class::F64);
                l.f.param(Block(bi as u32), t);
                l.dbl[p.index()].push((bassan::Block(bi as u32), t));
            } else {
                let t = l.new_val(p, false)?;
                l.f.param(Block(bi as u32), t);
            }
        }
    }
    // Reverse postorder: every definition is lowered before its uses.
    for blk in l.cfg.rpo.clone() {
        if reach[blk.index()] {
            l.block(blk.index())?;
        }
    }
    for (bi, r) in reach.iter().enumerate() {
        if !r {
            l.f.term(Block(bi as u32), Term::Exit(l.exc));
        }
    }
    l.check()?;
    Ok(Lowered { f: l.f, exits: l.exits, counted: l.counted, leaves: l.leaves, shapes: l.shapes, finishes: l.finishes })
}
