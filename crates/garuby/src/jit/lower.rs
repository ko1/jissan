//! KASSAN -> TOSSAN (docs/jit.md 2.3, 3).
//!
//! A value with a register is a TOSSAN value whose home is that register; a constant is an
//! immediate.  An `Interp` is a call of `jit_op`: before it the values it reads are stored to
//! their registers (jissan drops a store of a value that is there), after it the result is
//! loaded.  A snapshot is a TOSSAN exit: its stores, and the number of its record in
//! `Jit::exits` (the pc).  The body returns the frame's value, `CONT` (the interpreter goes on
//! with the frame on top, at its pc) or `EXC`.

use super::kassan::{Arith, Cmp, Kassan, Kfunc, Place};
use super::{EXIT_EXC, ExitInfo, Helpers};
use crate::code::{LowerMap, NO_REG};
use crate::value::Value as V;
use bassan::{Term as KTerm, Value};
use jissan::tossan::{BinOp, Block, Class, Cond, Edge, Exit, ExitId, Func, Mem, Op, Opnd, Pin, Term, Test, UnOp, Val, Width};

pub struct Lowered {
    pub f: Func,
    /// The records of the exits made, to follow `Jit::exits` (their numbers are in the code).
    pub exits: Vec<ExitInfo>,
}

struct Lower<'a> {
    k: &'a Kfunc,
    map: &'a LowerMap,
    h: &'a Helpers,
    f: Func,
    /// The operand of each KASSAN value (None: not made, nothing reads it).
    opnd: Vec<Option<Opnd>>,
    uses: Vec<u32>,
    /// The TOSSAN exit of each snapshot value.
    exit_of: Vec<Option<ExitId>>,
    exits: Vec<ExitInfo>,
    /// The number of the first record in `exits`.
    exit_base: usize,
    exc: ExitId,
    /// `GARUBY_JIT_EXIT_STRESS`: a call before each guard that says whether to leave.
    stress: bool,
    /// (block, value): the value is not the Fixnum 0 there (the branch into it tested that).
    nonzero: Vec<(Block, Opnd)>,
    /// By KASSAN block: the edges into it.
    preds: Vec<u32>,
    /// The block being filled: a KASSAN block's own, or one that continues it.
    cur: Block,
    /// (block, index of the call, the stores it needs before it): checked at the end.
    interps: Vec<(Block, usize, Vec<(u32, Opnd)>)>,
}

const FIXNUM: Opnd = Opnd::Imm(1);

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

    fn exit(&self, state: Value) -> Result<ExitId, String> { self.exit_of[state.index()].ok_or_else(|| format!("{state} is no snapshot")) }

    /// Exit stress: before a guard, a call that says whether to leave by it this time.
    fn stress(&mut self, b: Block, e: ExitId) {
        if self.stress {
            let r = self.f.ins(b, Op::CallRt { helper: self.h.stress, args: vec![Pin::Vm.into()] });
            self.f.effect(b, Op::Guard(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), e));
        }
    }

    fn guard(&mut self, b: Block, t: Test, e: ExitId) {
        self.stress(b, e);
        self.f.effect(b, Op::Guard(t, e));
    }

    /// The call of `jit_op` for the op at `pc`, after the stores of `uses`.
    fn interp(&mut self, b: Block, dst: Option<Value>, inst: u32, uses: &[Value]) -> Result<(), String> {
        let pc = self.map.inst_pc[inst as usize];
        let mut stores = Vec::new();
        for &u in uses {
            let (r, o) = (self.reg(u), self.opnd(u)?);
            self.f.effect(b, Op::StoreSlot(r, o));
            stores.push((r, o));
        }
        self.interps.push((b, self.f.bd(b).insts.len(), stores));
        let r = self.f.ins(b, Op::CallRt { helper: self.h.op, args: vec![Pin::Vm.into(), Opnd::Imm(pc as i64 + 1)] });
        self.f.effect(b, Op::Guard(Test::Cmp(Cond::Eq, r.into(), Opnd::Imm(0)), self.exc));
        if let Some(d) = dst && self.uses[d.index()] > 0 {
            let t = self.new_val(d, false)?;
            self.f.ins_to(b, t, Op::LoadSlot(self.reg(d)));
        }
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
                let s = &self.k.snaps[id as usize];
                let vals = vals.get(&self.k.f.pool);
                let mut stores = Vec::new();
                for e in &s.entries {
                    if e.frame != 0 {
                        return Err("a snapshot of an inlined frame".to_string());
                    }
                    stores.push((
                        e.slot,
                        match e.place {
                            Place::Val(n) => self.opnd(vals[n as usize])?,
                            Place::Const(bits) => Opnd::Imm(bits as i64),
                        },
                    ));
                }
                self.exits.push(ExitInfo { pc: s.pc, count: 0 });
                let arg = (self.exit_base + self.exits.len() - 1) as i64;
                self.exit_of[dst.index()] = Some(self.f.exit(Exit { helper: self.h.exit, arg, stores }));
            }
            Kassan::GuardFixnum { v, state } => {
                let (o, e) = (self.opnd(v)?, self.exit(state)?);
                self.guard(b, Test::Bits(true, o, FIXNUM), e);
            }
            Kassan::GuardNotRedefined { op, state } => {
                let e = self.exit(state)?;
                let (disp, flag) = self.h.redefined;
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
            Kassan::Interp { dst, inst, uses } => self.interp(b, dst, inst, uses.get(&self.k.f.pool))?,
        }
        Ok(None)
    }

    fn edge(&self, e: &bassan::Edge) -> Result<Edge, String> {
        let args = e.args.get(&self.k.f.pool).iter().map(|a| self.opnd(*a)).collect::<Result<Vec<_>, _>>()?;
        Ok(Edge { to: Block(e.block.0), args })
    }

    fn block(&mut self, bi: usize) -> Result<(), String> {
        let bd = &self.k.f.blocks[bi];
        self.cur = Block(bi as u32);
        let mut fused = None;
        for (i, inst) in bd.insts.iter().enumerate() {
            fused = self.inst(self.cur, inst, i + 1 == bd.insts.len(), &bd.term)?;
        }
        let b = self.cur;
        let two = |s: &Self, t: Test, to: &[bassan::Edge; 2]| -> Result<Term, String> { Ok(Term::Br(t, s.edge(&to[0])?, s.edge(&to[1])?)) };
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
                None => two(self, Test::Bits(true, self.opnd(*cond)?, Opnd::Imm(!(V::NIL.raw() as i64))), to)?,
            },
            KTerm::BranchNil { cond, to } => two(self, Test::Cmp(Cond::Eq, self.opnd(*cond)?, Opnd::Imm(V::NIL.raw() as i64)), to)?,
            KTerm::Return(v) => Term::Ret(self.opnd(*v)?),
            KTerm::Try { inst: Kassan::Interp { dst, inst, uses }, to } => {
                self.interp(b, *dst, *inst, uses.get(&self.k.f.pool))?;
                Term::Jmp(self.edge(&to[0])?)
            }
            KTerm::Try { .. } => return Err("a try of what is not an interp".to_string()),
            // After an op that does not come back: `jit_op` said so and the guard left.
            KTerm::Unreachable => Term::Exit(self.exc),
        };
        self.f.term(b, term);
        Ok(())
    }

    /// The two rules the collector and the interpreter rely on (docs/jit.md 3.1, jissan's
    /// rules of homes): before a call of `jit_op` every register it reads was stored, and no
    /// value that may be a heap reference is without a home (it would live in the native frame).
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
            if !matches!(insts[*at].op, Op::CallRt { .. }) || stores.iter().any(|s| !before.contains(s)) {
                return Err(format!("b{} #{at}: a register the interpreter reads is not stored before its call", b.0));
            }
        }
        for (bi, bd) in self.f.blocks.iter().enumerate() {
            // (a block made here takes raw integers)
            if bi < self.k.f.blocks.len() && bd.params.iter().any(|p| self.f.info(*p).home.is_none()) {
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

/// The TOSSAN of `k`.  `exit_base`: the number its first exit record gets.
pub fn lower(k: &Kfunc, map: &LowerMap, h: &Helpers, exit_base: usize, stress: bool) -> Result<Lowered, String> {
    let kf = &k.f;
    let nv = kf.num_values as usize;
    let mut uses = vec![0u32; nv];
    for b in &kf.blocks {
        for inst in &b.insts {
            kf.inst_uses(inst, &mut |v| uses[v.index()] += 1);
        }
        kf.term_uses(&b.term, &mut |v| uses[v.index()] += 1);
    }
    let mut f = Func::new(&kf.name, k.nregs);
    for _ in &kf.blocks {
        f.block();
    }
    let exc = f.exit(Exit { helper: h.exit, arg: EXIT_EXC as i64, stores: Vec::new() });
    let mut preds = vec![0u32; kf.blocks.len()];
    kf.blocks.iter().flat_map(|b| b.term.edges()).for_each(|e| preds[e.block.index()] += 1);
    let mut l = Lower { k, map, h, f, opnd: vec![None; nv], uses, exit_of: vec![None; nv], exits: Vec::new(), exit_base, exc, stress, nonzero: Vec::new(), preds, cur: Block(0), interps: Vec::new() };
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
    for &bi in &order {
        for &p in &kf.blocks[bi].params {
            if bi == 0 {
                // the frame as the interpreter pushed it
                if l.uses[p.index()] > 0 {
                    let t = l.new_val(p, false)?;
                    l.f.ins_to(Block(0), t, Op::LoadSlot(l.reg(p)));
                }
            } else {
                let t = l.new_val(p, false)?;
                l.f.param(Block(bi as u32), t);
            }
        }
    }
    // Reverse postorder: every definition is lowered before its uses.
    let cfg = bassan::Cfg::new(kf);
    for &blk in &cfg.rpo {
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
    Ok(Lowered { f: l.f, exits: l.exits })
}
