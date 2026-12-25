//! BASSAN -> KASSAN, one to one (docs/jit.md 2.2, stage 2): an `opt_*` on two Fixnums or two
//! flonums becomes guards and a typed op under a snapshot, everything else is `Interp`.  Parameters that `lower` does not
//! keep (nothing reads them) are dropped with their arguments, so that a value is live here
//! where it is live for the interpreter.
//!
//! Guards that a loop of typed ops alone would run on every turn are run once, at the end of
//! each block that enters it (`Pre`, docs/jit.md 5.4).

use super::kassan::{After, Arith, BlockUse, Callee, Cmp, Entry, FloatOp, HeapOp, Iter, Kassan, Kfunc, Num, Place, RecvGuard, Snap, Unary};
use super::{SAW_FIXNUM, SAW_FIX_FLO, SAW_FLOAT, SAW_FLONUM, SAW_FLO_FIX, SAW_OTHER};
use crate::code::{Code, LowerMap, NO_PC, NO_REG, Op, live_values};
use crate::insn::{BinaryOp, Insn};
use bassan::{ArgList, BlockData, Cfg, Edge, Func, Inst, Liveness, Term, Value};

#[derive(Clone, Copy)]
enum Typed {
    Arith(Arith),
    Cmp(Cmp),
}

/// The bit of `op` of `class` in a set of operators.
fn redef_bit(op: BinaryOp, class: Num) -> u64 { 1 << (op as u32 + 32 * class as u32) }

/// The flonum of a Fixnum constant that a double holds exactly (|n| <= 2^53).
fn float_of(bits: u64) -> Option<u64> {
    let v = crate::value::Value::from_raw(bits);
    (v.is_fixnum() && v.as_fixnum().unsigned_abs() <= 1 << 53).then(|| crate::value::Value::flonum(v.as_fixnum() as f64)).flatten().map(|f| f.raw())
}

fn typed(op: BinaryOp, num: Num) -> Option<Typed> {
    // Float has `+ - * /` and the comparisons (`%` rounds as no machine instruction does).
    if num == Num::Flo && matches!(op, BinaryOp::Mod | BinaryOp::And | BinaryOp::Or | BinaryOp::Gtgt | BinaryOp::Eqq) {
        return None;
    }
    Some(match op {
        BinaryOp::Plus => Typed::Arith(Arith::Add),
        BinaryOp::Minus => Typed::Arith(Arith::Sub),
        BinaryOp::Mult => Typed::Arith(Arith::Mul),
        BinaryOp::Div => Typed::Arith(Arith::Div),
        BinaryOp::Mod => Typed::Arith(Arith::Mod),
        BinaryOp::And => Typed::Arith(Arith::And),
        BinaryOp::Or => Typed::Arith(Arith::Or),
        BinaryOp::Gtgt => Typed::Arith(Arith::Shr),
        BinaryOp::Lt => Typed::Cmp(Cmp::Lt),
        BinaryOp::Le => Typed::Cmp(Cmp::Le),
        BinaryOp::Gt => Typed::Cmp(Cmp::Gt),
        BinaryOp::Ge => Typed::Cmp(Cmp::Ge),
        BinaryOp::Eq | BinaryOp::Eqq => Typed::Cmp(Cmp::Eq),
        BinaryOp::Neq => Typed::Cmp(Cmp::Neq),
        _ => return None,
    })
}

/// A builtin that the body does with instructions of its own (docs/jit-opt.md 10).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Known {
    /// `Math.sqrt(x)`; the word of `Math`, and whether `Integer#to_f` is the builtin (the
    /// double of an Integer `x` is its result, as in CRuby).
    Sqrt(u64, bool),
    /// Of a Float: `abs`, `-@`, `to_f`.
    Float(Unary),
    /// `Float#to_i`.
    FloatToI,
    /// `Integer#to_f`.
    IntToF,
    /// `Integer#^` of two Fixnums.
    Xor,
    /// `Integer#even?` (true), `odd?`; `zero?`.
    Parity(bool),
    Zero,
    /// Of a Fixnum and the number: `-@` (0 - n), `~` (n ^ -1), `succ` and `pred`.
    Int(Arith, i64),
}

/// At the end of a block that jumps into a loop of typed ops alone: the guards of the loop,
/// under a snapshot of the frame as the header's `loop_head` op expects it.
struct Pre {
    header: usize,
    /// Of the header's `loop_head` op.
    pc: u32,
    /// The operators (`redef_bit`) that the loop needs not redefined.
    ops: u64,
    /// What the loop needs to be Fixnums or flonums: this edge's arguments, and values from outside.
    vals: Vec<(Value, Num)>,
}

struct Build<'a> {
    func: &'a Func<Insn>,
    map: &'a LowerMap,
    code: &'a Code,
    /// `Jit::profile`.
    profile: &'a [u8],
    /// Type no Fixnum op whose send ran; else what saw two Fixnums only stays typed (an overflow).
    strict: bool,
    /// No guards before loops: a body was given up for an exit there (`Jit::no_hoist`).
    no_hoist: bool,
    /// The function's last body: no flonum op leaves (all are `FloatOrInterp`).
    last: bool,
    /// By instruction: its typed form (`guess`); true: a flonum op that does not leave
    /// (`FloatOrInterp`).
    kinds: Vec<Option<(Typed, Num, bool)>>,
    /// By instruction: the send of a builtin done here, with the receiver's class and the
    /// name it is found by (`Sites::known`).
    sends: Vec<Option<(Known, u32, u32)>>,
    deps: Vec<(u32, u32)>,
    /// By instruction, a flonum op on a Fixnum and a flonum: the Fixnum is the receiver (1)
    /// or the argument (2).
    mixed: Vec<u8>,
    /// The sites typed as flonum ops that the profile has not seen, with what is assumed seen.
    assumed: Vec<(u32, u8)>,
    live: Vec<bool>,
    pool: Vec<Value>,
    snaps: Vec<Snap>,
    num_values: u32,
    /// The bits of a `Const`.
    consts: Vec<Option<u64>>,
    /// By `Num`: a typed op made it (or it is a loop's parameter, `hoist`): one wherever it is read.
    is: [Vec<bool>; 2],
    /// By `Num`: the blocks of the guards of the value (for a value guarded before a loop, its
    /// header): one wherever one of them dominates.
    proved: [Vec<Vec<bassan::Block>>; 2],
    /// The operators known not to be redefined here: guarded, and no `Interp` since.
    redef: u64,
    /// By block, at its end (None: not built yet).
    redef_out: Vec<Option<u64>>,
    /// By header: what the blocks that enter its loop guard.
    hoisted: Vec<u64>,
    pre: Vec<Vec<Pre>>,
    /// The snapshots of `Pre`s: (snapshot, header).
    edge_snaps: Vec<(u32, usize)>,
    /// What the sends may call natively.
    sites: &'a Sites,
    calls: Vec<Callee>,
    attr_sites: Vec<super::kassan::AttrSite>,
    /// A `Call` takes `self` to be of `Sites::self_class`.
    spec: bool,
    /// The body of a loop (docs/jit.md 5.11): what the entry's parameters are in the frame
    /// it is made for (None: neither a Fixnum nor a flonum).
    seeds: &'a [(Value, Option<Num>)],
    /// The snapshots of `Leave`s.  Until what is live is known they read all of their frame,
    /// constants too: every exit before must store those.
    leave_snaps: Vec<u32>,
    /// `Kfunc::outer`.
    outer: Vec<Value>,
    /// Some instruction may test a shape: `Keep`s are made.
    keep: bool,
    /// The instruction being built: (block, index); where each snapshot and each call is (for a snapshot, the instruction
    /// that the interpreter goes on at).
    at: (usize, usize),
    snap_at: Vec<(usize, usize)>,
    call_at: Vec<(usize, usize)>,
}

/// What the inline caches say of the function's sends, when it is compiled.
#[derive(Default)]
pub struct Sites {
    /// By send site: a method that can be called natively (`Vm::jit_callee`); its guard is
    /// for a receiver that is not known to be `self`.
    pub callees: std::collections::HashMap<u32, Callee>,
    /// Of those, the sites whose arguments are laid out by a list: of each parameter, the number
    /// of its argument (None: not given, UNDEF; docs/keywords.md).
    pub bound: std::collections::HashMap<u32, Vec<Option<u32>>>,
    /// The class of `self` in the frame that is compiled, if the body may assume it.
    pub self_class: Option<u32>,
    /// `self` in that frame is a heap object, and no value of its class is an immediate.
    pub self_heap: bool,
    /// By send site: what an `Attr` of it assumes (`Vm::jit_sites`).
    pub attr_sites: std::collections::HashMap<u32, super::kassan::AttrSite>,
    /// `Kfunc::attrs`.
    pub attrs: std::collections::HashMap<u32, (bool, u32)>,
    /// `Kfunc::builtins`.
    pub builtins: std::collections::HashSet<u32>,
    /// `Kfunc::leaves`.
    pub leaves: std::collections::HashMap<u32, (super::kassan::Leaf, u32)>,
    /// By send site: the cache held this builtin for a receiver of the class, under the
    /// name; the send is plain and has the builtin's arguments (`Vm::jit_known`).
    pub known: std::collections::HashMap<u32, (Known, u32, u32)>,
    /// By the pc of a `get_constant`: the constant's key (`Jit::const_keys`), and its bits if it
    /// is a Fixnum or a flonum; the scope they are found in, and is the function a block's
    /// (None for a method's clone: the call's method has the scope; a block's is of the frame
    /// that is compiled if its literal is in that function).
    pub consts: std::collections::HashMap<u32, (u32, Option<u64>)>,
    pub scope: Option<(u32, bool)>,
    /// `Vm::redefined` of `===`; None: not looked at (a function that is made without what its
    /// sends may be, `MAX_REDONE`).
    pub same: Option<u16>,
    /// (for a clone) `!` of nil, false and true is the builtin.
    pub not: bool,
    /// `Kfunc::yield_to`, `Kfunc::yields`.
    pub yield_to: Option<super::kassan::YieldTo>,
    pub yields: std::collections::HashMap<u32, u32>,
    /// `Kfunc::sym_sends`.
    pub sym_sends: std::collections::HashMap<u32, (bool, u32, u32)>,
    pub heap: HeapSites,
    /// The instance variables of `self` may be ops that leave (`Kassan::Ivar`).
    pub ivars: Option<super::HeapInfo>,
    /// The function is built to be spliced into another (`super::inline`): no instruction is
    /// left to the interpreter's code, but by a `Bail` before it.
    pub clone: Option<super::HeapInfo>,
    /// (for a clone) The block literal its method is given: by the pc of a `yield` that the
    /// block takes, the call of it.
    pub yield_calls: std::collections::HashMap<u32, Callee>,
    /// (for a clone) What `block_given?` gives, and the class it is found in, if that is the
    /// builtin.
    pub block_given: Option<(bool, u32)>,
    /// The clone is a block's: `outer_env` is its last parameter.
    pub block: bool,
}

/// A String literal of more bytes than this is not made in line.
pub const MAX_LITERAL_BYTES: usize = 24;

/// What the lowering of the heap's ops in line is told of the function (docs/jit.md 5.15).
#[derive(Default)]
pub struct HeapSites {
    /// By the pc of a `set_instance_variable` that adds its variable to an object of `self`'s
    /// shape here: (the shape before, the shape after, the slot) (`Vm::jit_ivar_adds`).
    pub ivar_adds: std::collections::HashMap<u32, (u32, u32, u32)>,
    /// By the pc of a `new_string` of a short literal that is not frozen: its bytes.
    pub strings: std::collections::HashMap<u32, (Vec<u8>, crate::enc::Tag)>,
}

impl Build<'_> {
    fn list(&mut self, vals: &[Value]) -> ArgList {
        let start = self.pool.len() as u32;
        self.pool.extend_from_slice(vals);
        ArgList { start, len: vals.len() as u32 }
    }

    /// The edge without the arguments of parameters nothing reads.  `fixed`: 1 for a handler
    /// edge (its first parameter is the exception).
    fn edge(&mut self, e: &Edge, fixed: usize) -> Edge {
        let params = &self.func.blocks[e.block.index()].params[fixed..];
        let args: Vec<Value> = params.iter().zip(e.args.get(&self.func.pool)).filter(|(p, _)| self.live[p.index()]).map(|(_, a)| *a).collect();
        Edge { block: e.block, args: self.list(&args) }
    }

    /// The values the interpreter reads from registers for `inst`.
    fn reads(&self, inst: &Insn) -> Vec<Value> {
        let mut v = Vec::new();
        self.func.inst_uses(inst, &mut |x| {
            if self.map.reg.get(x.index()).is_some_and(|r| *r != NO_REG) && !v.contains(&x) {
                v.push(x)
            }
        });
        v
    }

    fn interp(&mut self, inst: &Insn, n: usize) -> Result<Kassan, String> {
        if self.map.inst_pc[n] == NO_PC {
            return Err(format!("instruction {n} has no op"));
        }
        // it may redefine anything
        self.redef = 0;
        let uses = self.reads(inst);
        Ok(Kassan::Interp { dst: inst.def(), inst: n as u32, uses: self.list(&uses) })
    }

    /// The typed form of a binary instruction, if it has one: its op is the `opt_*` op, and
    /// the profile has seen two Fixnums only, or two flonums only, there (a guard that fails
    /// costs far more than the typed op saves, docs/jit-survey.md C8).  A site never seen (its
    /// op's own case in `run` records nothing): by what its operands are thought to be (`g`:
    /// the class, and whether that is sure), else Fixnums.  A site that saw Floats that were
    /// no two flonums with a flonum for the result (-0.0, 1e300, an Integer), and flonums
    /// too, or operands thought to be flonums: the flonum op that does not leave (true).
    fn typed_at(&mut self, inst: &Insn, n: usize, g: &[Option<(Num, bool)>]) -> Option<(Typed, Num, bool)> {
        let pc = self.map.inst_pc[n];
        let Insn::Binary { op, recv, arg, .. } = *inst else { return None };
        if pc == NO_PC || self.code.ops[pc as usize].get().binary_op() != Some(op) {
            return None;
        }
        // (of a `when` that has not run nothing is thought: only its number is known)
        if op == BinaryOp::Eqq && self.consts[recv.index()].is_none_or(|b| !Num::Fix.is(b)) {
            return None;
        }
        let site = self.code.ops[pc as usize].get().binary_site();
        let saw = site.and_then(|s| self.profile.get(s as usize)).copied().unwrap_or(0);
        let (ga, gb) = (g[recv.index()], g[arg.index()]);
        let sure = |n: Num| ga == Some((n, true)) || gb == Some((n, true));
        let thought = |n: Num| ga.is_some_and(|g| g.0 == n) || gb.is_some_and(|g| g.0 == n);
        let both = ga.is_some_and(|g| g.0 == Num::Flo) && gb.is_some_and(|g| g.0 == Num::Flo);
        // A Fixnum and a flonum, one way round only and nothing else (`Vm::opt_float`), or
        // never run and sure to be so: the flonum op on the Fixnum's double.
        let mixed = saw & (SAW_FIX_FLO | SAW_FLO_FIX);
        if !self.last && saw == mixed && matches!(op, BinaryOp::Plus | BinaryOp::Minus | BinaryOp::Mult | BinaryOp::Div | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge | BinaryOp::Eq | BinaryOp::Neq) {
            let (fix, flo) = (Some((Num::Fix, true)), Some((Num::Flo, true)));
            let m = match mixed {
                SAW_FIX_FLO if ga != flo && gb != fix => 1,
                SAW_FLO_FIX if ga != fix && gb != flo => 2,
                0 if ga == fix && gb == flo => 1,
                0 if ga == flo && gb == fix => 2,
                _ => 0,
            };
            let int = if m == 1 { recv } else { arg };
            if m != 0 && self.consts[int.index()].is_none_or(|b| float_of(b).is_some()) {
                self.mixed[n] = m;
                if saw == 0 && let Some(s) = site {
                    self.assumed.push((s, if m == 1 { SAW_FIX_FLO } else { SAW_FLO_FIX }));
                }
                return typed(op, Num::Flo).map(|t| (t, Num::Flo, false));
            }
        }
        let saw = saw & !mixed | if mixed != 0 { SAW_FLOAT } else { 0 };
        let (num, soft) = match saw {
            // one of each: the send
            _ if sure(Num::Fix) && sure(Num::Flo) => return None,
            SAW_FLONUM if !sure(Num::Fix) => (Num::Flo, false),
            0 if sure(Num::Flo) || thought(Num::Flo) && !thought(Num::Fix) => (Num::Flo, false),
            0 => (Num::Fix, false),
            SAW_FIXNUM if !self.strict && !sure(Num::Flo) => (Num::Fix, false),
            _ if saw & !SAW_FLONUM == SAW_FLOAT && !sure(Num::Fix) && (saw & SAW_FLONUM != 0 || both) => (Num::Flo, true),
            _ => return None,
        };
        let t = typed(op, num)?;
        if num == Num::Flo && saw == 0 && let Some(s) = site {
            self.assumed.push((s, SAW_FLONUM));
        }
        Some((t, num, soft || num == Num::Flo && self.last))
    }

    /// The builtin that the send `n` is done as: its site's cache held it when the body is
    /// made, and no body was given up for leaving there (`Vm::jit_exit` records
    /// `SAW_OTHER`).  Not in the last body: these instructions leave.
    fn known_at(&self, n: usize) -> Option<(Known, u32, u32)> {
        let pc = self.map.inst_pc[n];
        if pc == NO_PC || self.last {
            return None;
        }
        let Op::Send(_, _, site) = self.code.ops[pc as usize].get() else { return None };
        self.sites.known.get(&site).copied().filter(|_| self.profile.get(site as usize).is_none_or(|p| p & SAW_OTHER == 0))
    }

    /// What the `get_constant` at `n` gives without the interpreter (`Sites::consts`).  A
    /// number that a branch tests is read as any other value, as opt/fold.rs keeps it.
    fn constant_at(&self, n: usize, d: Value) -> Option<(u32, Option<u64>)> {
        let (key, bits) = *self.sites.consts.get(&self.map.inst_pc[n])?;
        let tested = |b: &BlockData<Insn>| matches!(b.term, Term::Branch { cond, .. } | Term::BranchNil { cond, .. } if cond == d);
        Some((key, bits.filter(|_| !self.func.blocks.iter().any(tested))))
    }

    /// The patch point for the builtin of `class` found by `name`.
    fn dep(&mut self, class: u32, name: u32, state: Value, out: &mut Vec<Kassan>) {
        let dep = self.deps.iter().position(|d| *d == (class, name)).unwrap_or_else(|| {
            self.deps.push((class, name));
            self.deps.len() - 1
        });
        out.push(Kassan::GuardMethod { dep: dep as u32, state });
    }

    /// The send `n` of a builtin as instructions, under one snapshot before it: the patch
    /// point of the method, the guards of the receiver and the argument, the op.
    fn known_send(&mut self, k: Known, class: u32, name: u32, dst: Value, recv: Value, args: &[Value], pc: u32, blk: bassan::Block, cfg: &Cfg, out: &mut Vec<Kassan>) {
        let state = self.snapshot(pc, out);
        self.dep(class, name, state, out);
        let flo = |s: &mut Self, out: &mut Vec<Kassan>| {
            if !s.known(recv, Num::Flo, blk, cfg) {
                s.guard(recv, Num::Flo, state, blk, out);
            }
        };
        match k {
            Known::Sqrt(bits, ints) => {
                out.push(Kassan::GuardIs { v: recv, bits, state });
                let x = args[0];
                let a = if self.known(x, Num::Flo, blk, cfg) {
                    x
                } else if !ints {
                    self.guard(x, Num::Flo, state, blk, out);
                    x
                } else {
                    // An Integer's double is the builtin `Integer#to_f`'s (CRuby asks too).
                    self.dep(crate::value::ClassId::INTEGER.0, crate::insn::intern("to_f").0, state, out);
                    if self.known(x, Num::Fix, blk, cfg) {
                        self.to_float(x, Some(state), out)
                    } else {
                        let c = self.fresh();
                        self.is[Num::Flo as usize][c.index()] = true;
                        out.push(Kassan::NumToFloat { dst: c, v: x, state });
                        c
                    }
                };
                out.push(Kassan::FloatUn { op: Unary::Sqrt, dst, a, state });
            }
            Known::Float(op) => {
                flo(self, out);
                out.push(Kassan::FloatUn { op, dst, a: recv, state });
            }
            Known::FloatToI => {
                flo(self, out);
                out.push(Kassan::FloatToInt { dst, a: recv, state });
            }
            Known::Xor => {
                for x in [recv, args[0]] {
                    if !self.known(x, Num::Fix, blk, cfg) {
                        self.guard(x, Num::Fix, state, blk, out);
                    }
                }
                out.push(Kassan::FixnumArith { op: Arith::Xor, dst, a: recv, b: args[0], state });
            }
            Known::Parity(_) | Known::Zero | Known::Int(..) => {
                if !self.known(recv, Num::Fix, blk, cfg) {
                    self.guard(recv, Num::Fix, state, blk, out);
                }
                let int = |s: &mut Self, n: i64, out: &mut Vec<Kassan>| {
                    let (c, bits) = (s.fresh(), crate::value::Value::fixnum(n).expect("a small number").raw());
                    s.consts[c.index()] = Some(bits);
                    out.push(Kassan::Const(c, bits));
                    c
                };
                match k {
                    Known::Int(Arith::Sub, 0) => {
                        let a = int(self, 0, out);
                        out.push(Kassan::FixnumArith { op: Arith::Sub, dst, a, b: recv, state });
                    }
                    Known::Int(op, n) => {
                        let b = int(self, n, out);
                        out.push(Kassan::FixnumArith { op, dst, a: recv, b, state });
                    }
                    _ => {
                        let (mut a, mut want) = (recv, 0);
                        if let Known::Parity(even) = k {
                            let b = int(self, 1, out);
                            a = self.fresh();
                            out.push(Kassan::FixnumArith { op: Arith::And, dst: a, a: recv, b, state });
                            want = !even as i64;
                        }
                        let b = int(self, want, out);
                        out.push(Kassan::FixnumCmp { op: Cmp::Eq, dst, a, b });
                    }
                }
            }
            Known::IntToF => {
                if !self.known(recv, Num::Fix, blk, cfg) {
                    self.guard(recv, Num::Fix, state, blk, out);
                }
                let a = self.to_float(recv, Some(state), out);
                out.push(Kassan::FloatUn { op: Unary::Same, dst, a, state });
            }
        }
    }

    /// Decides the typed ops (`kinds`), dominators first: a constant and a typed op's result
    /// are of their class for sure, a block's parameter is thought to be what the arguments
    /// decided so far are (a loop's: what it is entered with).
    fn guess(&mut self, cfg: &Cfg) {
        let (func, map) = (self.func, self.map);
        let mut g: Vec<Option<(Num, bool)>> = vec![None; func.num_values as usize];
        let mut done = vec![false; func.blocks.len()];
        for &blk in &cfg.rpo {
            let bi = blk.index();
            let bd = &func.blocks[bi];
            for (i, p) in bd.params.iter().enumerate() {
                let mut nums = cfg.preds[bi].iter().filter(|q| done[q.index()]).flat_map(|q| func.blocks[q.index()].term.edges()).filter(|e| e.block == blk).filter_map(|e| e.args.get(&func.pool).get(i).and_then(|a| g[a.index()])).map(|g| g.0);
                let first = nums.next();
                g[p.index()] = first.filter(|f| nums.all(|n| n == *f)).map(|n| (n, false));
            }
            if bi == 0 {
                self.seeds.iter().for_each(|&(v, n)| g[v.index()] = n.map(|n| (n, false)));
            }
            for (i, inst) in bd.insts.iter().enumerate() {
                let n = map.inst(bi, i);
                match *inst {
                    Insn::Lit(d, v) if !v.is_object() => {
                        self.consts[d.index()] = Some(v.raw());
                        g[d.index()] = [Num::Fix, Num::Flo].into_iter().find(|n| n.is(v.raw())).map(|n| (n, true));
                    }
                    Insn::GetConstant(d, _) if let Some((_, Some(bits))) = self.constant_at(n, d) => {
                        self.consts[d.index()] = Some(bits);
                        g[d.index()] = [Num::Fix, Num::Flo].into_iter().find(|n| n.is(bits)).map(|n| (n, true));
                    }
                    Insn::Binary { dst, .. } => {
                        self.kinds[n] = self.typed_at(inst, n, &g);
                        match self.kinds[n] {
                            Some((Typed::Arith(_), num, false)) => {
                                g[dst.index()] = Some((num, true));
                                self.is[num as usize][dst.index()] = true;
                            }
                            Some((Typed::Arith(_), num, true)) => g[dst.index()] = Some((num, false)),
                            _ => {}
                        }
                    }
                    Insn::Send { dst, recv, args, .. } => {
                        // (a constant that has no double: the send)
                        let no_double = |s: &Self, v: Value, ints: bool| s.consts[v.index()].is_some_and(|b| !Num::Flo.is(b) && (!ints || float_of(b).is_none()));
                        self.sends[n] = self.known_at(n).filter(|k| match k.0 {
                            Known::Sqrt(_, ints) => !args.get(&func.pool).first().is_none_or(|x| no_double(self, *x, ints)),
                            Known::Xor => [recv, args.get(&func.pool)[0]].iter().all(|v| self.consts[v.index()].is_none_or(|b| Num::Fix.is(b))),
                            Known::Parity(_) | Known::Zero | Known::Int(..) => self.consts[recv.index()].is_none_or(|b| Num::Fix.is(b)),
                            _ => !no_double(self, recv, true),
                        });
                        if let Some((k, ..)) = self.sends[n] && !matches!(k, Known::Parity(_) | Known::Zero) {
                            let num = if matches!(k, Known::FloatToI | Known::Xor | Known::Int(..)) { Num::Fix } else { Num::Flo };
                            g[dst.index()] = Some((num, true));
                            self.is[num as usize][dst.index()] = true;
                        }
                    }
                    _ => {}
                }
            }
            done[bi] = true;
        }
    }

    /// The classes of the operands of the typed instruction `n` of `num`.
    fn classes(&self, n: usize, num: Num) -> (Num, Num) {
        match self.mixed[n] {
            1 => (Num::Fix, Num::Flo),
            2 => (Num::Flo, Num::Fix),
            _ => (num, num),
        }
    }

    /// A value of the builder's own, with no register.
    fn fresh(&mut self) -> Value {
        let c = Value(self.num_values);
        self.num_values += 1;
        let nv = self.num_values as usize;
        self.consts.resize(nv, None);
        for k in 0..2 {
            self.is[k].resize(nv, false);
            self.proved[k].resize(nv, Vec::new());
        }
        c
    }

    /// The Float of the Fixnum `x`, for a flonum op: by `int_to_float` under the op's
    /// `state` (which reads `x`: the interpreter's op does, if the op leaves), or the
    /// constant's, for an op that cannot leave.
    fn to_float(&mut self, x: Value, state: Option<Value>, out: &mut Vec<Kassan>) -> Value {
        let c = self.fresh();
        match (state, self.consts[x.index()].and_then(float_of)) {
            (Some(state), _) => {
                self.is[Num::Flo as usize][c.index()] = true;
                out.push(Kassan::IntToFloat { dst: c, v: x, state });
            }
            (None, Some(bits)) => {
                self.consts[c.index()] = Some(bits);
                out.push(Kassan::Const(c, bits));
            }
            (None, None) => unreachable!("a Fixnum that is no constant has a snapshot"),
        }
        c
    }

    fn known(&self, x: Value, num: Num, blk: bassan::Block, cfg: &Cfg) -> bool {
        let (i, k) = (x.index(), num as usize);
        self.consts[i].is_some_and(|b| num.is(b)) || self.is[k][i] || self.proved[k][i].iter().any(|&p| p == blk || cfg.dominates(p, blk))
    }

    fn guard(&mut self, x: Value, num: Num, state: Value, blk: bassan::Block, out: &mut Vec<Kassan>) {
        out.push(match num {
            Num::Fix => Kassan::GuardFixnum { v: x, state },
            Num::Flo => Kassan::GuardFlonum { v: x, state },
        });
        self.proved[num as usize][x.index()].push(blk);
    }

    /// The callee of the send at `site` to `recv`, if the call can be native: its number.
    /// `self`'s class is the body's assumption (no guard, docs/jit.md 3.3); a `self` of
    /// another class than the cache's would never pass a guard.
    fn callee(&mut self, site: u32, recv: Value) -> Option<u32> {
        let mut c = *self.sites.callees.get(&site)?;
        if self.func.blocks[0].params.first() == Some(&recv) && self.map.reg[recv.index()] == 0 && let Some(class) = self.sites.self_class {
            if c.class != class {
                return None;
            }
            // (`times` counts to a Fixnum: of a `self` of class Integer that is not known)
            if !matches!(c.block, BlockUse::Iter(_, Iter::Times)) {
                c.guard = RecvGuard::SelfClass;
                self.spec = true;
            }
        }
        self.calls.push(c);
        Some(self.calls.len() as u32 - 1)
    }

    fn snapshot(&mut self, pc: u32, out: &mut Vec<Kassan>) -> Value {
        let state = Value(self.num_values);
        self.num_values += 1;
        out.push(Kassan::Snapshot { dst: state, id: self.snaps.len() as u32, vals: ArgList::default() });
        self.snaps.push(Snap { pc, frames: Vec::new(), entries: Vec::new() });
        self.snap_at.push(self.at);
        state
    }

    /// `inst`, but a binary instruction whose op takes its argument as a literal
    /// (`opt_*_imm`) gets a constant of its own for it, without a register: the op does not
    /// read the literal's register, which may hold another value by then (`lower` gives it
    /// away after the last op that reads it), so the literal's value must not be live here
    /// for the interpreter's list (`reads`) or for a snapshot.
    fn unfold(&mut self, inst: &Insn, n: usize, out: &mut Vec<Kassan>) -> Insn {
        let mut inst = inst.clone();
        let pc = self.map.inst_pc[n];
        if let Insn::Binary { arg, .. } = &mut inst && pc != NO_PC && self.code.ops[pc as usize].get().has_imm() && let Some(bits) = self.consts[arg.index()] {
            *arg = self.constant(bits, out);
        }
        inst
    }

    /// A new constant, without a register.
    fn constant(&mut self, bits: u64, out: &mut Vec<Kassan>) -> Value {
        let c = Value(self.num_values);
        self.num_values += 1;
        // (snapshots are values too, and have no entry)
        let nv = self.num_values as usize;
        self.consts.resize(nv, None);
        self.consts[c.index()] = Some(bits);
        for k in 0..2 {
            self.is[k].resize(nv, false);
            self.proved[k].resize(nv, Vec::new());
        }
        out.push(Kassan::Const(c, bits));
        c
    }

    fn inst(&mut self, inst: &Insn, n: usize, blk: bassan::Block, cfg: &Cfg, out: &mut Vec<Kassan>) -> Result<(), String> {
        let pc = self.map.inst_pc[n];
        let inst = &self.unfold(inst, n, out);
        match *inst {
            Insn::CheckInts(_) => {
                let state = self.snapshot(pc, out);
                out.push(Kassan::Poll { state });
            }
            Insn::Lit(d, v) if !v.is_object() => out.push(Kassan::Const(d, v.raw())),
            // An optional parameter: is its word UNDEF?
            Insn::ArgumentMissing(dst, v) => {
                let undef = self.constant(crate::value::Value::UNDEF.raw(), out);
                out.push(Kassan::FixnumCmp { op: Cmp::Eq, dst, a: v, b: undef });
            }
            // Nothing reads it (a heap literal has no immediate form).
            Insn::Lit(..) if pc == NO_PC => {}
            Insn::Binary { op, dst, recv, arg, .. } if self.sites.clone.is_none() && let Some((t, _, true)) = self.kinds[n] => {
                let Kassan::Interp { inst, uses, .. } = self.interp(inst, n)? else { unreachable!("an interp") };
                let fop = match t {
                    Typed::Arith(a) => FloatOp::Arith(a),
                    Typed::Cmp(c) => FloatOp::Cmp(c),
                };
                out.push(Kassan::FloatOrInterp { op: fop, bop: op, dst, a: recv, b: arg, inst, uses });
            }
            Insn::Binary { op, dst, recv, arg, .. } if let Some((t, num, false)) = self.kinds[n] => {
                // (the receiver's class is whose operator it is)
                let (ca, cb) = self.classes(n, num);
                let bit = redef_bit(op, ca);
                let guarded: Vec<(Value, Num)> = [(recv, ca), (arg, cb)].into_iter().filter(|&(x, c)| !self.known(x, c, blk, cfg)).collect();
                let int = match self.mixed[n] {
                    1 => Some(recv),
                    2 => Some(arg),
                    _ => None,
                };
                // (a constant too: `int_to_float` reads it, so that the exits before, after which the
                // interpreter does this op, store it)
                let convert = int.is_some();
                let (mut recv, mut arg, mut done) = (recv, arg, false);
                let mut floats = |s: &mut Self, state: Option<Value>, out: &mut Vec<Kassan>| {
                    if let Some(x) = int && !std::mem::replace(&mut done, true) {
                        let c = s.to_float(x, state, out);
                        if s.mixed[n] == 1 { recv = c } else { arg = c }
                    }
                    (recv, arg)
                };
                // A comparison that needs no guard cannot leave.
                if matches!(t, Typed::Arith(_)) || self.redef & bit == 0 || !guarded.is_empty() || convert {
                    let state = self.snapshot(pc, out);
                    if self.redef & bit == 0 {
                        out.push(Kassan::GuardNotRedefined { op, class: ca, state });
                        self.redef |= bit;
                    }
                    for (x, c) in guarded {
                        if !self.known(x, c, blk, cfg) {
                            self.guard(x, c, state, blk, out);
                        }
                    }
                    let (recv, arg) = floats(self, Some(state), out);
                    match (t, num) {
                        (Typed::Arith(op), Num::Fix) => out.push(Kassan::FixnumArith { op, dst, a: recv, b: arg, state }),
                        (Typed::Arith(op), Num::Flo) => out.push(Kassan::FloatArith { op, dst, a: recv, b: arg, state }),
                        (Typed::Cmp(_), _) => {}
                    }
                }
                let (recv, arg) = floats(self, None, out);
                match (t, num) {
                    (Typed::Cmp(op), Num::Fix) => out.push(Kassan::FixnumCmp { op, dst, a: recv, b: arg }),
                    (Typed::Cmp(op), Num::Flo) => out.push(Kassan::FloatCmp { op, dst, a: recv, b: arg }),
                    (Typed::Arith(_), _) => {}
                }
            }
            // `===` of a Symbol, nil, true or false: the same word.
            Insn::Binary { op: BinaryOp::Eqq, dst, recv, arg, .. } if pc != NO_PC && let Some(class) = self.consts[recv.index()].and_then(|b| crate::vm::word_class(b, self.sites.same?)) => {
                let state = self.snapshot(pc, out);
                for name in [BinaryOp::Eqq, BinaryOp::Eq] {
                    self.dep(class.0, name.sym().0, state, out);
                }
                out.push(Kassan::FixnumCmp { op: Cmp::Eq, dst, a: arg, b: recv });
            }
            Insn::Send { dst, recv, args, .. } if let Some((k, class, name)) = self.sends[n] => {
                let args = args.get(&self.func.pool).to_vec();
                self.known_send(k, class, name, dst, recv, &args, pc, blk, cfg, out);
            }
            // The site is the lowered op's (a unit's cache numbers are rebased when it is added).
            Insn::Send { dst, recv, args, block, .. } if pc != NO_PC && let Op::Send(_, _, site) = self.code.ops[pc as usize].get() && let Some(call) = self.callee(site, recv) => {
                let state = self.snapshot(pc, out);
                // the callee may redefine anything
                self.redef = 0;
                let args = args.get(&self.func.pool);
                let mut uses = vec![recv];
                match self.sites.bound.get(&site) {
                    None => uses.extend_from_slice(args),
                    Some(list) => {
                        for a in list {
                            uses.push(a.map_or_else(|| self.constant(crate::value::Value::UNDEF.raw(), out), |i| args[i as usize]));
                        }
                    }
                }
                if let crate::insn::BlockArg::Literal(_, env) = block {
                    uses.push(env);
                }
                out.push(Kassan::Call { dst, call, inst: n as u32, uses: self.list(&uses), state });
            }
            // An `attr_*` method with its variable in line; the interpreter's send otherwise.
            Insn::Send { dst, recv, args, .. } if self.sites.clone.is_none() && pc != NO_PC && let Op::Send(_, _, site) = self.code.ops[pc as usize].get() && let Some(a) = self.sites.attr_sites.get(&site).copied() => {
                let state = self.snapshot(pc, out);
                let Kassan::Interp { inst: i, uses, .. } = self.interp(inst, n)? else { unreachable!("an interp") };
                let arg = if a.writer { args.get(&self.func.pool)[0] } else { recv };
                self.attr_sites.push(a);
                out.push(Kassan::Attr { dst, recv, arg, site: self.attr_sites.len() as u32 - 1, inst: i, uses, state });
            }
            // The constant as it was found when the body is made, under a patch point.
            Insn::GetConstant(dst, _) if let Some((key, bits)) = self.constant_at(n, dst) => {
                let state = self.snapshot(pc, out);
                self.dep(super::kassan::CONST_DEP, key, state, out);
                if let Some((cref, block)) = self.sites.scope {
                    out.push(Kassan::GuardCref { cref, block, state });
                }
                out.push(match bits {
                    Some(bits) => Kassan::Const(dst, bits),
                    None => Kassan::LoadConst { dst, key },
                });
            }
            _ if let Some(hi) = self.sites.clone => self.clone_op(inst, n, hi, out)?,
            _ if pc != NO_PC && let Some((op, uses)) = self.sites.ivars.and_then(|hi| self.ivar(inst, pc, hi)) => {
                let state = self.snapshot(pc, out);
                // (it may be the interpreter's)
                self.redef = 0;
                out.push(Kassan::Ivar { op, dst: inst.def(), inst: n as u32, uses: self.list(&uses), state });
            }
            _ => out.push(self.interp(inst, n)?),
        }
        // The frame after an op that mostly changes nothing (`Kassan::Keep`).
        if self.keep && match out.last() {
            Some(Kassan::FloatOrInterp { .. } | Kassan::Attr { .. }) => true,
            Some(Kassan::Interp { .. }) => self.keeps(inst, pc),
            _ => false,
        } {
            let state = self.snapshot(pc + 1, out);
            self.snap_at.last_mut().expect("a snapshot").1 += 1;
            out.push(Kassan::Keep { state });
        }
        Ok(())
    }

    /// In a clone, an instruction that is `Interp` elsewhere: its usual case in line, which
    /// leaves in every other; or a `Bail`, and the instruction for the liveness of what is
    /// after it.
    fn clone_op(&mut self, inst: &Insn, n: usize, hi: super::HeapInfo, out: &mut Vec<Kassan>) -> Result<(), String> {
        let pc = self.map.inst_pc[n];
        if pc == NO_PC {
            return Err(format!("instruction {n} has no op"));
        }
        // (`splice` gives the clone the environment)
        if let Insn::OuterEnv(d) = *inst && self.sites.block {
            self.outer.push(d);
            return Ok(());
        }
        let state = self.snapshot(pc, out);
        if let Insn::InvokeBlock(dst, args, ..) = *inst && let Some(c) = self.sites.yield_calls.get(&pc) {
            self.calls.push(*c);
            self.redef = 0;
            let uses = args.get(&self.func.pool).to_vec();
            out.push(Kassan::Call { dst, call: self.calls.len() as u32 - 1, inst: n as u32, uses: self.list(&uses), state });
            return Ok(());
        }
        if let Insn::BlockGiven { dst, recv, .. } = *inst
            && let Some((given, class)) = self.sites.block_given
            && self.func.blocks[0].params.first() == Some(&recv)
        {
            self.dep(class, crate::insn::intern("block_given?").0, state, out);
            out.push(Kassan::Const(dst, crate::value::Value::bool(given).raw()));
            return Ok(());
        }
        if let Insn::Send { dst, recv, args, .. } = *inst
            && let Op::Send(_, _, site) = self.code.ops[pc as usize].get()
            && let Some(a) = self.sites.attr_sites.get(&site).copied()
        {
            self.dep(a.class, a.name, state, out);
            let (op, uses) = match a.slot {
                Some(slot) if a.writer => (HeapOp::AttrSet { class: a.class, shape: a.shape, slot, checked: false }, vec![recv, args.get(&self.func.pool)[0]]),
                slot => (HeapOp::AttrGet { class: a.class, shape: a.shape, slot, checked: false }, vec![recv]),
            };
            out.push(Kassan::Heap { op, dst: Some(dst), uses: self.list(&uses), state });
            return Ok(());
        }
        match self.leaf(inst, pc, hi, state, out) {
            Some((op, uses)) => out.push(Kassan::Heap { op, dst: inst.def(), uses: self.list(&uses), state }),
            None => {
                out.push(Kassan::Bail { state });
                out.push(self.interp(inst, n)?);
            }
        }
        Ok(())
    }

    /// `leaf` for an instance variable of `self`.
    fn ivar(&self, inst: &Insn, pc: u32, hi: super::HeapInfo) -> Option<(HeapOp, Vec<Value>)> {
        use crate::heap::{MAX_SLOTS, SHAPE_EXT, SHAPE_SIDE};
        use crate::shape::{FROZEN, NO_SHAPE};
        let this = *self.func.blocks[0].params.first().filter(|p| self.map.reg[p.index()] == 0)?;
        let known = self.sites.self_heap && self.sites.self_class.is_some();
        let slot_at = |slot: u32| (slot != hi.no_slot).then_some(slot & !hi.slow_slot).filter(|i| (*i as usize) < MAX_SLOTS);
        match (self.code.ops[pc as usize].get().unfused(), inst) {
            (Op::GetInstanceVariable(_, shape, slot), Insn::GetInstanceVariable(..)) if shape != NO_SHAPE && shape & SHAPE_SIDE == 0 => {
                let slot = if slot == hi.no_slot { None } else { Some(slot_at(slot)?) };
                Some((HeapOp::GetIvar { shape: shape & !SHAPE_EXT, slot, known, checked: false }, vec![this]))
            }
            (Op::SetInstanceVariable(_, shape, slot), Insn::SetInstanceVariable(_, v)) if shape != NO_SHAPE && shape & (FROZEN | SHAPE_SIDE) == 0 => Some((HeapOp::SetIvar { shape: shape & !SHAPE_EXT, slot: slot_at(slot)?, known, checked: false }, vec![this, *v])),
            _ => None,
        }
    }

    /// Has the op of `inst` a usual case in line (or in a helper) that runs no Ruby code and
    /// changes no object's shape?  Then `Lower::again` is on its other path.
    fn keeps(&self, inst: &Insn, pc: u32) -> bool {
        match *inst {
            Insn::Binary { op: BinaryOp::Aref | BinaryOp::Ltlt | BinaryOp::Eqq, .. } | Insn::Aset { .. } | Insn::Size { .. } | Insn::ToArray(..) | Insn::ArrayElement(..) | Insn::GetConstant(..) => true,
            Insn::Send { .. } => matches!(self.code.ops[pc as usize].get(), Op::Send(_, _, site) if self.sites.leaves.contains_key(&site)),
            _ => false,
        }
    }

    /// The form in line of the instruction whose op is at `pc`, with its operands (as
    /// `lower::heap_op` finds it for an `Interp`: the caches as they are now).
    fn leaf(&mut self, inst: &Insn, pc: u32, hi: super::HeapInfo, state: Value, out: &mut Vec<Kassan>) -> Option<(HeapOp, Vec<Value>)> {
        if !hi.on {
            return None;
        }
        if let Some(x) = self.ivar(inst, pc, hi) {
            return Some(x);
        }
        let left = |site: u32| self.profile.get(site as usize).is_some_and(|p| p & SAW_OTHER != 0);
        Some(match (self.code.ops[pc as usize].get().unfused(), inst) {
            (Op::OptAref(.., site), Insn::Binary { op: BinaryOp::Aref, recv, arg, .. }) => (HeapOp::Aref { any: left(site.get()) }, vec![*recv, *arg]),
            (Op::OptAset(..), Insn::Aset { recv, idx, val, .. }) => (HeapOp::Aset, vec![*recv, *idx, *val]),
            (Op::OptLtlt(..), Insn::Binary { op: BinaryOp::Ltlt, recv, arg, .. }) => (HeapOp::Ltlt, vec![*recv, *arg]),
            (Op::OptSize(.., site), Insn::Size { recv, length, .. }) => (HeapOp::Size { length: *length, any: left(site & !crate::code::OPT_LENGTH) }, vec![*recv]),
            (Op::ToArray(..), Insn::ToArray(_, v)) => (HeapOp::ToArray, vec![*v]),
            (Op::ArrayElement(..), Insn::ArrayElement(_, v, i)) if *i < 1 << 20 => (HeapOp::Element(*i), vec![*v]),
            (Op::GetLocal(_, _, p), Insn::GetLocal(_, e, ..)) => (HeapOp::GetLocal(p), vec![*e]),
            (Op::SetLocal(_, p, _), Insn::SetLocal(e, _, _, v)) => (HeapOp::SetLocal(p), vec![*e, *v]),
            // (the classes of nil, false and true: told of by the method's name)
            (Op::OptNot(..), Insn::Not { recv, .. }) if self.sites.not => {
                self.dep(crate::value::ClassId::OBJECT.0, crate::insn::intern("!").0, state, out);
                (HeapOp::Not, vec![*recv])
            }
            _ => return None,
        })
    }

    /// The guards of the loops that block `bi` enters, at its end.
    fn pre(&mut self, bi: usize, cfg: &Cfg, out: &mut Vec<Kassan>) {
        let blk = bassan::Block(bi as u32);
        for pre in std::mem::take(&mut self.pre[bi]) {
            let ops = pre.ops & !self.redef;
            if ops == 0 && pre.vals.iter().all(|&(x, n)| self.known(x, n, blk, cfg)) {
                continue;
            }
            let state = self.snapshot(pre.pc, out);
            self.edge_snaps.push((self.snaps.len() as u32 - 1, pre.header));
            for class in [Num::Fix, Num::Flo] {
                for op in BinaryOp::ALL {
                    if ops & redef_bit(op, class) != 0 {
                        out.push(Kassan::GuardNotRedefined { op, class, state });
                    }
                }
            }
            self.redef |= ops;
            for (x, n) in pre.vals {
                if !self.known(x, n, blk, cfg) {
                    self.guard(x, n, state, blk, out);
                }
            }
        }
    }

    /// Finds the loops whose guards can be run before them (`Pre`), and what is a Fixnum or a
    /// flonum for that: a loop whose instructions are all typed ops (nothing in it redefines
    /// an operator or has an effect that leaving early would repeat), entered by jumps only.
    fn hoist(&mut self, cfg: &Cfg) {
        let (func, map) = (self.func, self.map);
        let nb = func.blocks.len();
        const OUT: usize = usize::MAX;
        let mut def_block = vec![OUT; func.num_values as usize];
        for (bi, bd) in func.blocks.iter().enumerate() {
            bd.params.iter().for_each(|p| def_block[p.index()] = bi);
            let try_inst = match &bd.term {
                Term::Try { inst, .. } => Some(inst),
                _ => None,
            };
            bd.insts.iter().chain(try_inst).filter_map(|inst| inst.def()).for_each(|d| def_block[d.index()] = bi);
        }
        for &(h, pc) in &map.loop_heads {
            let h = h as usize;
            let hb = bassan::Block(h as u32);
            if h == 0 || !cfg.reachable(hb) {
                continue;
            }
            let preds: Vec<usize> = cfg.preds[h].iter().filter(|p| cfg.reachable(**p)).map(|p| p.index()).collect();
            let (back, enter): (Vec<usize>, Vec<usize>) = preds.iter().partition(|&&p| cfg.dominates(hb, bassan::Block(p as u32)));
            if back.is_empty() || enter.is_empty() || enter.iter().any(|&p| !matches!(func.blocks[p].term, Term::Jump(_))) {
                continue;
            }
            // the natural loop
            let mut inside = vec![false; nb];
            inside[h] = true;
            let mut work = back.clone();
            while let Some(b) = work.pop() {
                if !std::mem::replace(&mut inside[b], true) {
                    work.extend(cfg.preds[b].iter().filter(|p| cfg.reachable(**p)).map(|p| p.index()));
                }
            }
            let (mut ops, mut used, mut pure) = (0u64, Vec::new(), true);
            for (bi, bd) in func.blocks.iter().enumerate().filter(|(bi, _)| inside[*bi]) {
                pure &= !matches!(bd.term, Term::Try { .. });
                for (i, inst) in bd.insts.iter().enumerate() {
                    match *inst {
                        Insn::CheckInts(_) => {}
                        Insn::Lit(_, v) if !v.is_object() || map.inst_pc[map.inst(bi, i)] == NO_PC => {}
                        Insn::Binary { op, recv, arg, .. } if let Some((_, num, false)) = self.kinds[map.inst(bi, i)] => {
                            let (ca, cb) = self.classes(map.inst(bi, i), num);
                            ops |= redef_bit(op, ca);
                            used.extend([(recv, ca), (arg, cb)]);
                        }
                        _ => pure = false,
                    }
                }
            }
            if !pure || ops == 0 {
                continue;
            }
            // The arguments of the edges from `from` for the header's parameter `i`.
            let params = &func.blocks[h].params;
            let args = |from: &[usize], i: usize| -> Vec<Value> { from.iter().flat_map(|&p| func.blocks[p].term.edges().iter().filter(|e| e.block == hb).map(move |e| e.args.get(&func.pool)[i])).collect() };
            let outside = |a: Value| def_block[a.index()] != OUT && !inside[def_block[a.index()]];
            // By class: the parameters the typed ops need to be of it (and are, on every turn,
            // if they are on entry), and the values from outside they need so.
            let mut wanted: Vec<(Vec<bool>, Vec<Value>)> = Vec::new();
            for num in [Num::Fix, Num::Flo] {
                let (k, other) = (num as usize, 1 - num as usize);
                let not_one = |s: &Self, a: Value| s.consts[a.index()].is_some_and(|b| !num.is(b)) || s.is[other][a.index()];
                // Which parameters are of the class on every turn if they are on entry: the
                // most that hold together.
                let mut is: Vec<bool> = params.iter().enumerate().map(|(i, p)| self.live[p.index()] && !args(&enter, i).iter().any(|&a| not_one(self, a))).collect();
                loop {
                    let before = is.clone();
                    for i in 0..params.len() {
                        is[i] &= args(&back, i).iter().all(|&a| {
                            let ai = a.index();
                            self.consts[ai].is_some_and(|b| num.is(b)) || self.is[k][ai] || params.iter().position(|p| *p == a).is_some_and(|j| before[j]) || (outside(a) && !not_one(self, a) && self.consts[ai].is_none())
                        });
                    }
                    if is == before {
                        break;
                    }
                }
                // What the typed ops read of them, and what those need in turn.
                let mut need = vec![false; params.len()];
                let mut invariant: Vec<Value> = Vec::new();
                let mut work: Vec<Value> = used.iter().filter(|u| u.1 == num).map(|u| u.0).collect();
                while let Some(a) = work.pop() {
                    if let Some(j) = params.iter().position(|p| *p == a) {
                        if is[j] && !std::mem::replace(&mut need[j], true) {
                            work.extend(args(&back, j));
                        }
                    } else if outside(a) && self.consts[a.index()].is_none() && !self.is[k][a.index()] && !self.is[other][a.index()] && !invariant.contains(&a) {
                        invariant.push(a);
                    }
                }
                wanted.push((need, invariant));
            }
            // A value both a Fixnum and a flonum: its ops were typed against each other.
            let (fix, flo) = (&wanted[0], &wanted[1]);
            if fix.0.iter().zip(&flo.0).any(|(a, b)| *a && *b) || fix.1.iter().any(|v| flo.1.contains(v)) {
                continue;
            }
            // A loop's body: what its frame holds now is known, and a guard before the loop
            // that fails for it would fail at every entry (its ops may never run).
            let clash = |v: Value, num: Num| self.seeds.iter().any(|&(s, n)| s == v && n != Some(num));
            let entered = |need: &[bool], num: Num| enter.iter().any(|&p| func.blocks[p].term.edges().iter().any(|e| e.block == hb && e.args.get(&func.pool).iter().zip(need).any(|(a, n)| *n && clash(*a, num))));
            if [Num::Fix, Num::Flo].into_iter().zip(&wanted).any(|(num, (need, invariant))| invariant.iter().any(|v| clash(*v, num)) || entered(need, num)) {
                continue;
            }
            let mut pres: Vec<Pre> = enter.iter().map(|_| Pre { header: h, pc, ops, vals: Vec::new() }).collect();
            for (num, (need, invariant)) in [Num::Fix, Num::Flo].into_iter().zip(&wanted) {
                let k = num as usize;
                for (j, p) in params.iter().enumerate() {
                    if need[j] {
                        self.is[k][p.index()] = true;
                    }
                }
                invariant.iter().for_each(|v| self.proved[k][v.index()].push(hb));
                for (pre, &p) in pres.iter_mut().zip(&enter) {
                    let Term::Jump(e) = &func.blocks[p].term else { unreachable!("checked") };
                    pre.vals.extend(e.args.get(&func.pool).iter().zip(need).filter(|(_, n)| **n).map(|(a, _)| (*a, num)));
                    pre.vals.extend(invariant.iter().map(|v| (*v, num)));
                }
            }
            self.hoisted[h] = ops;
            for (pre, &p) in pres.into_iter().zip(&enter) {
                self.pre[p].push(pre);
            }
        }
    }
}

/// The entries of frame 0 for (register, value) pairs, and the values they name.
fn places(consts: &[Option<u64>], frame: &[(u32, usize)]) -> (Vec<Entry>, Vec<Value>) {
    let (mut entries, mut vals): (Vec<Entry>, Vec<Value>) = (Vec::new(), Vec::new());
    for &(slot, v) in frame {
        let place = match consts[v] {
            Some(bits) => Place::Const(bits),
            None => Place::Val(vals.iter().position(|x| *x == Value(v as u32)).unwrap_or_else(|| {
                vals.push(Value(v as u32));
                vals.len() - 1
            }) as u32),
        };
        // Several `lit nil` share a register that nothing else writes (`lower`).
        let e = Entry { frame: 0, slot, place };
        if !(matches!(place, Place::Const(_)) && entries.contains(&e)) {
            entries.push(e);
        }
    }
    (entries, vals)
}

/// The KASSAN of `func`, whose code is `code` and whose map is `map`.  Err: why it has none.
/// `profile`, `strict`: which `opt_*` ops are not typed (`Build::typed_at`); `no_hoist`: no
/// guards before loops; `last`: no flonum op leaves.  With it: the sites typed as flonum ops
/// that the profile has not seen.  `sites`: the sends that may be native calls.  `osr`: the
/// function is a loop's (`func` and `map` are its), with what its entry's parameters are now.
#[allow(clippy::too_many_arguments)]
pub fn build(func: &Func<Insn>, map: &LowerMap, code: &Code, profile: &[u8], sites: &Sites, strict: bool, no_hoist: bool, last: bool, osr: Option<(&super::osr::Osr, &[(Value, Option<Num>)])>) -> Result<(Kfunc, Vec<(u32, u8)>), String> {
    let nv = func.num_values as usize;
    let nb = func.blocks.len();
    let mut b = Build {
        func,
        map,
        code,
        profile,
        strict,
        no_hoist,
        last,
        kinds: vec![None; map.inst_pc.len()],
        mixed: vec![0; map.inst_pc.len()],
        sends: vec![None; map.inst_pc.len()],
        deps: Vec::new(),
        assumed: Vec::new(),
        live: osr.map_or_else(|| live_values(func), |o| o.0.live.clone()),
        pool: Vec::new(),
        snaps: Vec::new(),
        num_values: func.num_values,
        consts: vec![None; nv],
        is: [vec![false; nv], vec![false; nv]],
        proved: [vec![Vec::new(); nv], vec![Vec::new(); nv]],
        redef: 0,
        redef_out: vec![None; nb],
        hoisted: vec![0; nb],
        pre: (0..nb).map(|_| Vec::new()).collect(),
        edge_snaps: Vec::new(),
        sites,
        calls: Vec::new(),
        attr_sites: Vec::new(),
        spec: false,
        seeds: osr.map_or(&[], |o| o.1),
        leave_snaps: Vec::new(),
        outer: Vec::new(),
        keep: sites.ivars.is_some() && (!sites.callees.is_empty() || func.blocks.iter().any(|b| b.insts.iter().any(|i| matches!(i, Insn::GetInstanceVariable(..) | Insn::SetInstanceVariable(..))))),
        at: (0, 0),
        snap_at: Vec::new(),
        call_at: Vec::new(),
    };
    let cfg = Cfg::new(func);
    b.guess(&cfg);
    if !b.no_hoist {
        b.hoist(&cfg);
    }
    let mut blocks: Vec<BlockData<Kassan>> = func
        .blocks
        .iter()
        .enumerate()
        .map(|(bi, bd)| BlockData { params: bd.params.iter().copied().filter(|p| bi == 0 || b.live[p.index()]).collect(), insts: Vec::new(), term: Term::Unreachable, lines: Vec::new() })
        .collect();
    // Dominators first: a guard is known where its block dominates.
    for &blk in &cfg.rpo {
        let bi = blk.index();
        let bd = &func.blocks[bi];
        // What every way in has guarded; a header with a turn not built yet: what was guarded
        // before its loop.
        b.redef = if bi == 0 { 0 } else { cfg.preds[bi].iter().filter(|p| cfg.reachable(**p)).try_fold(!0u64, |m, p| b.redef_out[p.index()].map(|o| m & o)).unwrap_or(b.hoisted[bi]) };
        let mut insts = Vec::new();
        for (i, inst) in bd.insts.iter().enumerate() {
            b.at = (bi, i);
            b.inst(inst, map.inst(bi, i), blk, &cfg, &mut insts)?;
            b.call_at.resize(b.calls.len(), b.at);
        }
        b.at = (bi, bd.insts.len());
        b.pre(bi, &cfg, &mut insts);
        // The loop's body ends here: the frame as the interpreter goes on with it.
        if let Some(l) = osr.and_then(|o| o.0.leave[bi].as_ref()) {
            let id = b.snaps.len() as u32;
            let state = b.snapshot(l.pc, &mut insts);
            let vals: Vec<Value> = l.frame.iter().map(|f| f.1).collect();
            let vals = b.list(&vals);
            let Some(Kassan::Snapshot { vals: l, .. }) = insts.last_mut() else { unreachable!("a snapshot") };
            *l = vals;
            b.leave_snaps.push(id);
            insts.push(Kassan::Leave { state });
        }
        let term = match &bd.term {
            Term::Jump(e) => Term::Jump(b.edge(e, 0)),
            Term::Branch { cond, to } => Term::Branch { cond: *cond, to: [b.edge(&to[0], 0), b.edge(&to[1], 0)] },
            Term::BranchNil { cond, to } => Term::BranchNil { cond: *cond, to: [b.edge(&to[0], 0), b.edge(&to[1], 0)] },
            Term::Return(v) => Term::Return(*v),
            Term::Unreachable => Term::Unreachable,
            Term::Try { inst, to } => {
                let n = map.inst(bi, bd.insts.len());
                // (its op does nothing here; the edge says what the handler reads)
                if matches!(inst, Insn::CheckInts(_)) {
                    b.inst(inst, n, blk, &cfg, &mut insts)?;
                }
                let inst = b.unfold(inst, n, &mut insts);
                Term::Try { inst: b.interp(&inst, n)?, to: [b.edge(&to[0], 0), b.edge(&to[1], 1)] }
            }
        };
        b.call_at.resize(b.calls.len(), b.at);
        blocks[bi].insts = insts;
        blocks[bi].term = term;
        b.redef_out[bi] = Some(b.redef);
    }
    let mut f = Func { name: func.name.clone(), blocks, pool: std::mem::take(&mut b.pool), num_values: b.num_values, assigns: Vec::new(), clears: func.clears.clone() };
    let mut reg = map.reg.clone();
    reg.resize(f.num_values as usize, NO_REG);

    // In a clone, what its variables have too: its frame is made of values only (of the function itself they are in their
    // registers, `lower::stays`).
    let held = match sites.clone {
        Some(_) => {
            let refs = super::lower::references(&f);
            crate::held::at_points(func, &b.live, &|v| map.reg[v] != NO_REG && refs[v], &b.snap_at.iter().chain(&b.call_at).copied().collect())?
        }
        None => Default::default(),
    };
    let add_held = |at: (usize, usize), frame: &mut Vec<(u32, usize)>| {
        for v in held.get(&at).into_iter().flatten().map(|v| v.index()) {
            if !frame.iter().any(|f| f.0 == map.reg[v]) {
                frame.push((map.reg[v], v));
            }
        }
    };

    // What is live at each snapshot, and across each `Try`: the interpreter reads it if the
    // frame goes on there.
    let lv = Liveness::new(&f, &Cfg::new(&f));
    let mut after: Vec<After> = vec![After::default(); b.calls.len()];
    let has_reg = |v: usize| reg[v] != NO_REG;
    for bi in 0..f.blocks.len() {
        // a sorted set of the few live values: a bit set is read whole at every snapshot
        let mut live: std::collections::BTreeSet<usize> = lv.live_out[bi].iter().collect();
        f.term_uses(&f.blocks[bi].term, &mut |v| {
            live.insert(v.index());
        });
        if let Term::Try { .. } = &f.blocks[bi].term {
            let uses: Vec<Value> = live.iter().copied().filter(|&v| has_reg(v)).map(|v| Value(v as u32)).collect();
            let start = f.pool.len() as u32;
            f.pool.extend_from_slice(&uses);
            let Term::Try { inst: Kassan::Interp { uses: l, .. }, .. } = &mut f.blocks[bi].term else { unreachable!("a try of an interp") };
            *l = ArgList { start, len: uses.len() as u32 };
        }
        for i in (0..f.blocks[bi].insts.len()).rev() {
            let inst = f.blocks[bi].insts[i].clone();
            if let Some(d) = inst.def() {
                live.remove(&d.index());
            }
            // The caller's frame while the callee runs, should its frame be made by an exit.
            if let Kassan::Call { call, .. } = inst {
                let c = &b.calls[call as usize];
                let mut frame: Vec<(u32, usize)> = live.iter().copied().filter(|&v| has_reg(v) && reg[v] != c.dst).map(|v| (reg[v], v)).collect();
                add_held(b.call_at[call as usize], &mut frame);
                let under = frame.iter().find(|f| f.0 == c.dst).map(|f| Value(f.1 as u32));
                frame.retain(|f| f.0 != c.dst);
                let (entries, vals) = places(&b.consts, &frame);
                after[call as usize] = After { entries, vals, under };
            }
            if let Kassan::Snapshot { id, .. } = inst {
                // (register, value): what the interpreter reads if it goes on there
                let mut frame: Vec<(u32, usize)> = Vec::new();
                let leave = osr.and_then(|o| o.0.leave[bi].as_ref()).filter(|_| b.leave_snaps.contains(&id));
                match b.edge_snaps.iter().find(|(s, _)| *s == id) {
                    _ if let Some(l) = leave => frame.extend(l.frame.iter().map(|&(r, v)| (r, v.index()))),
                    // After the jump: the header's parameters are this edge's arguments.
                    Some(&(_, h)) => {
                        let Term::Jump(e) = &f.blocks[bi].term else { unreachable!("a loop is entered by jumps") };
                        frame.extend(f.blocks[h].params.iter().zip(e.args.get(&f.pool)).filter(|(p, _)| has_reg(p.index())).map(|(p, a)| (reg[p.index()], a.index())));
                        frame.extend(lv.live_in[h].iter().filter(|&v| has_reg(v)).map(|v| (reg[v], v)));
                    }
                    None => frame.extend(live.iter().copied().filter(|&v| has_reg(v)).map(|v| (reg[v], v))),
                }
                add_held(b.snap_at[id as usize], &mut frame);
                let (entries, vals) = places(&b.consts, &frame);
                b.snaps[id as usize].entries = entries;
                let start = f.pool.len() as u32;
                f.pool.extend_from_slice(&vals);
                let Kassan::Snapshot { vals: l, .. } = &mut f.blocks[bi].insts[i] else { unreachable!() };
                *l = ArgList { start, len: vals.len() as u32 };
            }
            f.inst_uses(&inst, &mut |v| {
                live.insert(v.index());
            });
        }
    }
    // Its instance variables in line need no test of `self` if the body assumes the class.
    let self_heap = sites.self_heap && sites.self_class.is_some() && code.ops.iter().any(|o| matches!(o.get().unfused(), Op::GetInstanceVariable(..) | Op::SetInstanceVariable(..)));
    let self_class = sites.self_class.filter(|_| b.spec || self_heap);
    let mut plain = Vec::new();
    if sites.ivars.is_some() {
        plain = vec![false; map.inst_pc.len()];
        for (bi, bd) in func.blocks.iter().enumerate() {
            let try_inst = if let Term::Try { inst, .. } = &bd.term { Some(inst) } else { None };
            for (i, inst) in bd.insts.iter().chain(try_inst).enumerate() {
                plain[map.inst(bi, i)] = inst.keeps_ivars() && !matches!(inst, Insn::SetInstanceVariable(..));
            }
        }
    }
    let repr = vec![super::kassan::Repr::Word; reg.len()];
    Ok((Kfunc { f, snaps: b.snaps, reg, repr, nregs: code.nregs, frame: code.frame, window: code.nregs + 1, depth: 0, after, outer: b.outer, clones: Vec::new(), calls: b.calls, attr_sites: b.attr_sites, self_class, self_heap, attrs: sites.attrs.clone(), builtins: sites.builtins.clone(), leaves: sites.leaves.clone(), deps: b.deps, yield_to: sites.yield_to, yields: sites.yields.clone(), sym_sends: sites.sym_sends.clone(), plain }, b.assumed))
}
