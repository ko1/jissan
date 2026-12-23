//! KASSAN: the JIT's HIR (docs/jit.md 2.2).  A second instruction set in bassan's framework:
//! one compilation of a BASSAN function under assumptions.  Its values are the BASSAN
//! function's (same numbers, so `LowerMap::reg` names their registers) and, after them, the
//! snapshots.
//!
//! **Snapshots** (docs/jit.md 3.1).  A snapshot is an instruction: it says where the value of
//! each interpreter register is at an instruction boundary, and at which pc the interpreter
//! goes on.  A guard names a snapshot (`state`); several guards share one.  Between a snapshot
//! and a guard that names it nothing has an effect, so that leaving by it and doing the ops
//! again in the interpreter is the same program.

use crate::code::NO_REG;
use crate::insn::BinaryOp;
use bassan::{ArgList, Func, Inst, Term, Value};
use std::fmt;

/// Fixnum arithmetic: the result is a Fixnum, or the op leaves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Neq,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FloatOp {
    Arith(Arith),
    Cmp(Cmp),
}

/// The two classes of typed ops: a Fixnum, or a flonum (a Float that is an immediate).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Num {
    Fix,
    Flo,
}

impl Num {
    /// Is the word `bits` one?
    pub fn is(self, bits: u64) -> bool {
        match self {
            Num::Fix => bits & 1 == 1,
            Num::Flo => bits & 3 == 2,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Kassan {
    /// A value that is no heap reference, as its bits.
    Const(Value, u64),
    /// The interpreter's state before an instruction: `Kfunc::snaps[id]`; `vals` are the values
    /// its places name.
    Snapshot { dst: Value, id: u32, vals: ArgList },
    /// Leaves by `state` unless `v` is a Fixnum.
    GuardFixnum { v: Value, state: Value },
    /// Leaves by `state` unless `v` is a flonum.
    GuardFlonum { v: Value, state: Value },
    /// Leaves by `state` if `op` of Integer (`Fix`) or Float (`Flo`) is not the builtin
    /// (`Vm::redefined`).
    GuardNotRedefined { op: BinaryOp, class: Num, state: Value },
    /// On two Fixnums.  Leaves by `state` if the result is not a Fixnum (overflow, a zero divisor).
    FixnumArith { op: Arith, dst: Value, a: Value, b: Value, state: Value },
    /// On two Fixnums: true or false.
    FixnumCmp { op: Cmp, dst: Value, a: Value, b: Value },
    /// On two flonums (`Add`, `Sub`, `Mul`, `Div`).  Leaves by `state` if the result has no
    /// flonum, unless `dst` is a `Repr::Double`.
    FloatArith { op: Arith, dst: Value, a: Value, b: Value, state: Value },
    /// On two flonums: true or false.
    FloatCmp { op: Cmp, dst: Value, a: Value, b: Value },
    /// `Interp` of a binary `opt_*` op with its case of two flonums in line: taken if both are
    /// flonums, Float's `bop` is the builtin and the result has a flonum.  It never leaves; the
    /// result is anything.
    FloatOrInterp { op: FloatOp, bop: BinaryOp, dst: Value, a: Value, b: Value, inst: u32, uses: ArgList },
    /// A send whose method is known (`Kfunc::calls[call]`, from the site's inline cache): a
    /// native call of its machine code, or, when the receiver is of another class or the
    /// stacks are at their end, `Interp` (same `inst`; `uses` are the receiver and the
    /// arguments in order).  `state`: the frame before the send, where the body leaves once
    /// the method table changed under it (a patch point, docs/jit.md 4.3).
    Call { dst: Value, call: u32, inst: u32, uses: ArgList, state: Value },
    /// A send of an `attr_reader` or `attr_writer` method (`Kfunc::attr_sites[site]`, from the
    /// site's inline cache) with the instance variable in line: if `recv` has the class and
    /// the shape, its slot is read, or gets `arg` (a reader: `arg` is `recv` again); else
    /// `Interp` (same `inst`, `uses`).  `state`: as `Call`'s, the frame before the send, where
    /// the body leaves once a method of that name changed (a patch point).
    Attr { dst: Value, recv: Value, arg: Value, site: u32, inst: u32, uses: ArgList, state: Value },
    /// Leaves by `state`, always: the last instruction of a block where the body of a loop
    /// (docs/jit.md 5.11) ends, and the interpreter goes on.  Not a failed assumption: the exit
    /// is not counted against the body.
    Leave { state: Value },
    /// The BASSAN instruction number `inst` (`LowerMap::inst`), done by the interpreter's code
    /// for its op on the frame in memory.  `uses`: the values the interpreter reads from their
    /// registers for it (in a `Try`: also what the handler's path reads).
    Interp { dst: Option<Value>, inst: u32, uses: ArgList },
}

/// How the lowering keeps a value (docs/jit-opt.md 4.4): chosen by a pass (`opt::repr`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Repr {
    /// A tagged word.
    Word,
    /// A double and no word: a `FloatArith`'s result that only float ops and snapshots
    /// read.  It need not have a flonum: its op does not leave.
    Double,
}

/// Where a snapshot finds the value of a register.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// The `n`-th value of the snapshot's list, wherever the backend keeps it.
    Val(u32),
    /// These bits.
    Const(u64),
    /// The `n`-th value of the list, a `FloatArith`'s result, as its double: the exit makes
    /// the Float (a flonum or an object), after it stored the other registers.  The only
    /// place of a `Repr::Double` value.
    Double(u32),
}

/// Register `slot` of frame `frame` (0: the function's own; inlined callees count up) is at `place`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub frame: u16,
    pub slot: u32,
    pub place: Place,
}

#[derive(Clone, Debug, Default)]
pub struct Snap {
    /// The pc of the op the interpreter does next.
    pub pc: u32,
    pub entries: Vec<Entry>,
}

/// How a native call knows that its receiver is of the class the method was found for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecvGuard {
    /// The receiver is `self`, whose class the body is compiled for (`Kfunc::self_class`).
    SelfClass,
    /// A Fixnum (the class is Integer): its tag.
    Fixnum,
    /// A class that only heap objects have: the header's class number (docs/jit.md 5.15).
    Heap,
    /// Anything else: a helper gives the class.
    Class,
}

/// What a `Call` calls: the method `mid` that the receiver's class `class` has in `owner`,
/// the function `func` with the lexical scope `cref` and a frame of `frame` registers; its
/// machine code is read from `Jit::cells[cell]` at each call.
#[derive(Clone, Copy, Debug)]
pub struct Callee {
    pub func: u32,
    pub owner: u32,
    pub mid: u32,
    /// The name the site sends: not `mid` for an alias, and the one whose redefinition
    /// makes the call invalid (`Jit::deps`).
    pub name: u32,
    pub cref: u32,
    pub frame: u32,
    pub class: u32,
    pub cell: u32,
    /// The call site's descriptor (`Jit::descs`): what the callee's frame record is made of.
    pub desc: u32,
    /// The callee's frames are known to need their record: the call writes all of it.
    pub full: bool,
    pub guard: RecvGuard,
    /// `Class#new` (docs/jit.md 5.15): the send makes the object, and the callee is its
    /// `initialize`.
    pub alloc: Option<Alloc>,
}

/// What a `Call` that is `Class#new` assumes: the receiver is the class `class`, whose
/// instances are plain objects of `cap` slots (`Class::slots_hint` when the body was made).
/// `init`: `initialize` is a method to call (the callee); else it is BasicObject's, which
/// does nothing.
#[derive(Clone, Copy, Debug)]
pub struct Alloc {
    pub class: u32,
    pub cap: u32,
    pub init: bool,
}

/// The block that a `yield` of the body calls natively if the frame's block is of this
/// function (as the block of the frame the body was made in was): a plain block whose frame
/// is `frame` registers, the environment in register `nregs`, which takes `lo ..= lo + span`
/// arguments (`Code::fast_lo`, `fast_span`); its machine code is read from `Jit::cells[cell]`.
#[derive(Clone, Copy, Debug)]
pub struct YieldTo {
    pub func: u32,
    pub frame: u32,
    pub nregs: u32,
    pub lo: u32,
    pub span: u32,
    pub cell: u32,
}

/// What an `Attr` assumes: the receiver's class `class` has the attr method `name`, and an
/// object of the shape word `shape` has the variable in slot `slot` in line (None: it has
/// none, a reader gives nil).
#[derive(Clone, Copy, Debug)]
pub struct AttrSite {
    pub class: u32,
    pub name: u32,
    pub shape: u32,
    pub slot: Option<u32>,
    pub writer: bool,
}

pub struct Kfunc {
    pub f: Func<Kassan>,
    pub snaps: Vec<Snap>,
    /// The register of each value, or `NO_REG`.
    pub reg: Vec<u32>,
    /// By value.
    pub repr: Vec<Repr>,
    /// The registers of the frame.
    pub nregs: u32,
    /// The frame's size (registers and environment): a callee's registers start there.
    pub frame: u32,
    pub calls: Vec<Callee>,
    pub attr_sites: Vec<AttrSite>,
    /// The class of `self` that the body assumes (a `Call` with `RecvGuard::SelfClass`).
    pub self_class: Option<u32>,
    /// `self` is a heap object in every frame of the body (`Sites::self_heap`; the body
    /// assumes `self_class`): its instance variables are read without the test.
    pub self_heap: bool,
    /// By send site: the cache held an `attr_reader` (false) or an `attr_writer` (true, and
    /// the register of its argument) when the body was made; the send first asks the cache.
    pub attrs: std::collections::HashMap<u32, (bool, u32)>,
    /// The send sites whose cache held a builtin called plainly (no block, splat or keywords;
    /// not `send`): `Vm::send_builtin` calls it by the cache.
    pub builtins: std::collections::HashSet<u32>,
    /// The block its `yield`s expect, and by the pc of a `yield` that it takes: the site's
    /// descriptor (`Jit::descs`).
    pub yield_to: Option<YieldTo>,
    pub yields: std::collections::HashMap<u32, u32>,
    /// By send site: the cache held the builtin `send` / `__send__` called without a block or
    /// keywords when the body was made (docs/jit.md 5.16): the site is a splat, and its
    /// arguments in the pool (start, length).
    pub sym_sends: std::collections::HashMap<u32, (bool, u32, u32)>,
}

use Kassan::*;

impl Kassan {
    pub fn state(&self) -> Option<Value> {
        match *self {
            GuardFixnum { state, .. } | GuardFlonum { state, .. } | GuardNotRedefined { state, .. } | FixnumArith { state, .. } | FloatArith { state, .. } | Call { state, .. } | Attr { state, .. } | Leave { state } => Some(state),
            _ => None,
        }
    }
    /// Does it change anything the interpreter could see?
    pub fn has_effect(&self) -> bool { matches!(self, Interp { .. } | FloatOrInterp { .. } | Call { .. } | Attr { .. }) }
}

impl Inst for Kassan {
    fn def(&self) -> Option<Value> {
        match *self {
            Const(d, _) | Snapshot { dst: d, .. } | FixnumArith { dst: d, .. } | FixnumCmp { dst: d, .. } | FloatArith { dst: d, .. } | FloatCmp { dst: d, .. } | FloatOrInterp { dst: d, .. } | Call { dst: d, .. } | Attr { dst: d, .. } => Some(d),
            Interp { dst, .. } => dst,
            GuardFixnum { .. } | GuardFlonum { .. } | GuardNotRedefined { .. } | Leave { .. } => None,
        }
    }
    fn def_mut(&mut self) -> Option<&mut Value> {
        match self {
            Const(d, _) | Snapshot { dst: d, .. } | FixnumArith { dst: d, .. } | FixnumCmp { dst: d, .. } | FloatArith { dst: d, .. } | FloatCmp { dst: d, .. } | FloatOrInterp { dst: d, .. } | Call { dst: d, .. } | Attr { dst: d, .. } => Some(d),
            Interp { dst, .. } => dst.as_mut(),
            GuardFixnum { .. } | GuardFlonum { .. } | GuardNotRedefined { .. } | Leave { .. } => None,
        }
    }
    fn operands(&self, f: &mut dyn FnMut(Value)) {
        let mut copy = self.clone();
        copy.operands_mut(&mut |v| f(*v));
    }
    fn operands_mut(&mut self, f: &mut dyn FnMut(&mut Value)) {
        match self {
            Const(..) | Snapshot { .. } | Interp { .. } => {}
            GuardFixnum { v, state } | GuardFlonum { v, state } => {
                f(v);
                f(state);
            }
            GuardNotRedefined { state, .. } | Call { state, .. } | Leave { state } => f(state),
            FixnumArith { a, b, state, .. } | FloatArith { a, b, state, .. } => {
                f(a);
                f(b);
                f(state);
            }
            FixnumCmp { a, b, .. } | FloatCmp { a, b, .. } | FloatOrInterp { a, b, .. } => {
                f(a);
                f(b);
            }
            Attr { recv, arg, state, .. } => {
                f(recv);
                f(arg);
                f(state);
            }
        }
    }
    fn arg_list(&self) -> Option<ArgList> {
        match self {
            Snapshot { vals: l, .. } | Interp { uses: l, .. } | FloatOrInterp { uses: l, .. } | Call { uses: l, .. } | Attr { uses: l, .. } => Some(*l),
            _ => None,
        }
    }
    fn arg_list_mut(&mut self) -> Option<&mut ArgList> {
        match self {
            Snapshot { vals: l, .. } | Interp { uses: l, .. } | FloatOrInterp { uses: l, .. } | Call { uses: l, .. } | Attr { uses: l, .. } => Some(l),
            _ => None,
        }
    }
    fn can_raise(&self) -> bool { matches!(self, Interp { .. } | FloatOrInterp { .. } | Call { .. } | Attr { .. }) }
    fn print(&self, pool: &[Value], f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |l: &ArgList| l.get(pool).iter().map(|v| v.to_string()).collect::<Vec<_>>().join(", ");
        let low = |s: String| s.to_lowercase();
        match self {
            Const(d, bits) => write!(f, "{d} = const {bits:#x}"),
            Snapshot { dst, id, vals } => write!(f, "{dst} = snapshot s{id} [{}]", list(vals)),
            GuardFixnum { v, state } => write!(f, "guard_fixnum {v} @{state}"),
            GuardFlonum { v, state } => write!(f, "guard_flonum {v} @{state}"),
            GuardNotRedefined { op, class: Num::Fix, state } => write!(f, "guard_not_redefined {op:?} @{state}"),
            GuardNotRedefined { op, class: Num::Flo, state } => write!(f, "guard_not_redefined Float {op:?} @{state}"),
            FixnumArith { op, dst, a, b, state } => write!(f, "{dst} = fixnum_{} {a}, {b} @{state}", low(format!("{op:?}"))),
            FixnumCmp { op, dst, a, b } => write!(f, "{dst} = fixnum_{} {a}, {b}", low(format!("{op:?}"))),
            FloatArith { op, dst, a, b, state } => write!(f, "{dst} = float_{} {a}, {b} @{state}", low(format!("{op:?}"))),
            FloatCmp { op, dst, a, b } => write!(f, "{dst} = float_{} {a}, {b}", low(format!("{op:?}"))),
            FloatOrInterp { op, dst, a, b, inst, uses, .. } => {
                let op = match op {
                    FloatOp::Arith(op) => low(format!("{op:?}")),
                    FloatOp::Cmp(op) => low(format!("{op:?}")),
                };
                write!(f, "{dst} = float_{op} {a}, {b} or interp #{inst} [{}]", list(uses))
            }
            Leave { state } => write!(f, "leave @{state}"),
            Attr { dst, recv, arg, site, inst, uses, state } => write!(f, "{dst} = attr a{site} {recv}, {arg} or interp #{inst} [{}] @{state}", list(uses)),
            Call { dst, call, inst, uses, state } => write!(f, "{dst} = call c{call} [{}] or interp #{inst} @{state}", list(uses)),
            Interp { dst, inst, uses } => {
                if let Some(d) = dst {
                    write!(f, "{d} = ")?;
                }
                write!(f, "interp #{inst} [{}]", list(uses))
            }
        }
    }
}

impl fmt::Display for Kfunc {
    /// `--jit-dump=kassan`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.f)?;
        for (i, s) in self.snaps.iter().enumerate() {
            let e: Vec<String> = s
                .entries
                .iter()
                .map(|e| {
                    let at = if e.frame == 0 { format!("r{}", e.slot) } else { format!("f{}.r{}", e.frame, e.slot) };
                    match e.place {
                        Place::Val(n) => format!("{at} <- #{n}"),
                        Place::Const(b) => format!("{at} <- {b:#x}"),
                        Place::Double(n) => format!("{at} <- double #{n}"),
                    }
                })
                .collect();
            writeln!(f, "s{i}: pc {} [{}]", s.pc, e.join(", "))?;
        }
        for (i, a) in self.attr_sites.iter().enumerate() {
            writeln!(f, "a{i}: class {}, shape {:#x}, slot {:?}{}", a.class, a.shape, a.slot, if a.writer { ", a writer" } else { "" })?;
        }
        for (i, c) in self.calls.iter().enumerate() {
            match c.alloc {
                Some(a) if !a.init => writeln!(f, "c{i}: new of class {}, {} slots", a.class, a.cap)?,
                Some(a) => writeln!(f, "c{i}: new of class {}, {} slots, then func{}, {} registers, cell {}", a.class, a.cap, c.func, c.frame, c.cell)?,
                None => writeln!(f, "c{i}: func{} ({:?}, class {}), {} registers, cell {}", c.func, c.guard, c.class, c.frame, c.cell)?,
            }
        }
        Ok(())
    }
}

/// Where an error is: made into text only when there is one.
struct At(usize, usize);

impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "b{}: inst {}", self.0, self.1) }
}

/// bassan's verifier, and the rules of snapshots and homes.
pub fn verify(k: &Kfunc) -> Result<(), Vec<String>> {
    bassan::verify(&k.f)?;
    let f = &k.f;
    let mut errs = Vec::new();
    let nv = f.num_values as usize;
    if k.reg.len() != nv || k.repr.len() != nv {
        return Err(vec![format!("{} registers and {} representations for {nv} values", k.reg.len(), k.repr.len())]);
    }
    let double = |v: Value| k.repr[v.index()] == Repr::Double;
    // 0: a block parameter or an interpreter's result (may be a heap reference), 1: a constant,
    // 2: a Fixnum, a flonum, true or false, 3: a snapshot, 4: not defined
    let mut kind = vec![4u8; nv];
    // a `FloatArith`'s result
    let mut float = vec![false; nv];
    for b in &f.blocks {
        b.params.iter().for_each(|p| kind[p.index()] = 0);
        let try_inst = match &b.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        };
        for inst in b.insts.iter().chain(try_inst) {
            if let Some(d) = inst.def() {
                kind[d.index()] = match inst {
                    Const(..) => 1,
                    FixnumArith { .. } | FixnumCmp { .. } | FloatArith { .. } | FloatCmp { .. } => 2,
                    Snapshot { .. } => 3,
                    _ => 0,
                };
                float[d.index()] = matches!(inst, FloatArith { .. });
            }
        }
    }
    let mut seen = vec![false; k.snaps.len()];
    let (mut open, mut era) = (vec![0u32; nv], 0u32);
    for (bi, b) in f.blocks.iter().enumerate() {
        // open[v] == era: v is a snapshot of this block with no effect since
        era += 1;
        for (i, inst) in b.insts.iter().enumerate() {
            let at = At(bi, i);
            match inst {
                Snapshot { dst, id, vals } => {
                    match k.snaps.get(*id as usize) {
                        None => errs.push(format!("{at}: no snapshot s{id}")),
                        Some(_) if std::mem::replace(&mut seen[*id as usize], true) => errs.push(format!("{at}: s{id} belongs to two instructions")),
                        Some(s) => {
                            let n = vals.len as usize;
                            let mut named = vec![false; n];
                            for (j, e) in s.entries.iter().enumerate() {
                                if e.frame == 0 && e.slot >= k.nregs {
                                    errs.push(format!("{at}: s{id} names r{} of {} registers", e.slot, k.nregs));
                                }
                                if s.entries[..j].iter().any(|o| (o.frame, o.slot) == (e.frame, e.slot)) {
                                    errs.push(format!("{at}: s{id} names r{} twice", e.slot));
                                }
                                match e.place {
                                    Place::Val(v) | Place::Double(v) if v as usize >= n => errs.push(format!("{at}: s{id} names value #{v} of {n}")),
                                    Place::Double(v) => {
                                        named[v as usize] = true;
                                        if !float[vals.get(&f.pool)[v as usize].index()] {
                                            errs.push(format!("{at}: s{id} takes the double of #{v}, which is no float_* result"));
                                        }
                                    }
                                    Place::Val(v) => {
                                        named[v as usize] = true;
                                        if double(vals.get(&f.pool)[v as usize]) {
                                            errs.push(format!("{at}: s{id} takes the word of #{v}, which has none"));
                                        }
                                    }
                                    Place::Const(_) => {}
                                }
                            }
                            if named.contains(&false) {
                                errs.push(format!("{at}: s{id} has a value without a place"));
                            }
                        }
                    }
                    open[dst.index()] = era;
                }
                _ => {
                    if let Some(s) = inst.state() && open[s.index()] != era {
                        errs.push(format!("{at}: {s} is not a snapshot of this block with no effect since"));
                    }
                    if inst.has_effect() {
                        era += 1;
                    }
                    if let Call { call, uses, .. } = inst {
                        match k.calls.get(*call as usize) {
                            None => errs.push(format!("{at}: no callee c{call}")),
                            Some(c) if c.guard == RecvGuard::SelfClass && (k.self_class.is_none() || uses.get(&f.pool).first().is_none_or(|r| k.reg[r.index()] != 0)) => errs.push(format!("{at}: c{call} takes its receiver for self")),
                            Some(c) if uses.len as usize > c.frame as usize => errs.push(format!("{at}: more arguments than c{call} has registers")),
                            Some(_) if uses.len == 0 => errs.push(format!("{at}: a call without a receiver")),
                            Some(_) => {}
                        }
                    }
                    if let Attr { site, .. } = inst && k.attr_sites.get(*site as usize).is_none() {
                        errs.push(format!("{at}: no attr site a{site}"));
                    }
                    if let FloatArith { op: Arith::Mod | Arith::And | Arith::Or, .. } | FloatOrInterp { op: FloatOp::Arith(Arith::Mod | Arith::And | Arith::Or), .. } = inst {
                        errs.push(format!("{at}: no such Float op"));
                    }
                }
            }
            // A snapshot is read only as a state.
            let mut value = |v: Value| {
                if kind[v.index()] == 3 {
                    errs.push(format!("{at}: the snapshot {v} is read as a value"));
                }
            };
            match *inst {
                GuardFixnum { v, .. } | GuardFlonum { v, .. } => value(v),
                FixnumArith { a, b, .. } | FixnumCmp { a, b, .. } | FloatArith { a, b, .. } | FloatCmp { a, b, .. } => {
                    value(a);
                    value(b);
                }
                FloatOrInterp { a, b, uses: l, .. } | Attr { recv: a, arg: b, uses: l, .. } => [a, b].iter().chain(l.get(&f.pool)).for_each(|v| value(*v)),
                Snapshot { vals: l, .. } | Interp { uses: l, .. } | Call { uses: l, .. } => l.get(&f.pool).iter().for_each(|v| value(*v)),
                Const(..) | GuardNotRedefined { .. } | Leave { .. } => {}
            }
            // A double has no word: float ops read it, and snapshots by `Place::Double`.
            if !matches!(inst, Snapshot { .. } | FloatArith { .. } | FloatCmp { .. }) {
                f.inst_uses(inst, &mut |v| {
                    if double(v) {
                        errs.push(format!("{at}: {v} is a double and its word is read"));
                    }
                });
            }
            if matches!(inst, Leave { .. }) && (i + 1 != b.insts.len() || !matches!(b.term, Term::Unreachable)) {
                errs.push(format!("{at}: a leave that does not end its block"));
            }
        }
        match &b.term {
            Term::Try { inst, .. } if !matches!(inst, Interp { .. }) => errs.push(format!("b{bi}: a try of what is not an interp")),
            _ => {}
        }
        f.term_uses(&b.term, &mut |v| {
            if kind[v.index()] == 3 {
                errs.push(format!("b{bi}: the terminator reads the snapshot {v}"));
            }
            if double(v) {
                errs.push(format!("b{bi}: {v} is a double and the terminator reads its word"));
            }
        });
    }
    // Homes: what may be a heap reference and is read has a register (the GC's roots are the
    // registers, docs/jit.md 3.1), and so has what the interpreter reads.
    let mut read = vec![false; nv];
    for b in &f.blocks {
        for inst in &b.insts {
            f.inst_uses(inst, &mut |v| read[v.index()] = true);
        }
        f.term_uses(&b.term, &mut |v| read[v.index()] = true);
        let try_inst = match &b.term {
            Term::Try { inst, .. } => Some(inst),
            _ => None,
        };
        for inst in b.insts.iter().chain(try_inst) {
            if let Interp { uses, .. } | FloatOrInterp { uses, .. } | Call { uses, .. } | Attr { uses, .. } | Snapshot { vals: uses, .. } = inst {
                for v in uses.get(&f.pool) {
                    if k.reg[v.index()] == NO_REG {
                        errs.push(format!("{v} has no register and the interpreter reads it"));
                    }
                }
            }
        }
    }
    for v in 0..nv {
        if k.repr[v] == Repr::Double && !float[v] {
            errs.push(format!("v{v} is a double and no float_* result"));
        }
        if kind[v] == 0 && read[v] && k.reg[v] == NO_REG {
            errs.push(format!("v{v} may be a heap reference and has no register"));
        }
    }
    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bassan::BlockData;

    /// `b0(v0): insts; return v0` with the registers `reg` and one snapshot of v0 in r0.
    fn func(insts: Vec<Kassan>, pool: Vec<Value>, reg: Vec<u32>) -> Kfunc {
        let b = BlockData { params: vec![Value(0)], insts, term: Term::Return(Value(0)), lines: Vec::new() };
        let f = Func { name: "t".to_string(), blocks: vec![b], pool, num_values: reg.len() as u32 };
        let repr = vec![Repr::Word; reg.len()];
        Kfunc { f, snaps: vec![Snap { pc: 1, entries: vec![Entry { frame: 0, slot: 0, place: Place::Val(0) }] }], reg, repr, nregs: 2, frame: 2, calls: Vec::new(), attr_sites: Vec::new(), self_class: None, self_heap: false, attrs: Default::default(), builtins: Default::default(), yield_to: None, yields: Default::default(), sym_sends: Default::default() }
    }
    const VALS: ArgList = ArgList { start: 0, len: 1 };
    const NONE: ArgList = ArgList { start: 0, len: 0 };
    fn snap() -> Kassan { Snapshot { dst: Value(1), id: 0, vals: VALS } }
    fn errs(k: &Kfunc) -> String { verify(k).err().map(|e| e.join("; ")).unwrap_or_default() }

    #[test]
    fn a_guard_under_its_snapshot() {
        let k = func(vec![snap(), GuardFixnum { v: Value(0), state: Value(1) }, GuardNotRedefined { op: BinaryOp::Plus, class: Num::Fix, state: Value(1) }], vec![Value(0)], vec![0, NO_REG]);
        assert_eq!(errs(&k), "");
        assert!(k.to_string().contains("guard_fixnum v0 @v1") && k.to_string().contains("s0: pc 1 [r0 <- #0]"), "{k}");
    }

    #[test]
    fn float_ops() {
        // v0 + v0 on flonums under s0; then the op that does not leave, which has an effect
        let guards = vec![snap(), GuardNotRedefined { op: BinaryOp::Plus, class: Num::Flo, state: Value(1) }, GuardFlonum { v: Value(0), state: Value(1) }];
        let add = FloatArith { op: Arith::Add, dst: Value(2), a: Value(0), b: Value(0), state: Value(1) };
        let soft = FloatOrInterp { op: FloatOp::Cmp(Cmp::Lt), bop: BinaryOp::Lt, dst: Value(3), a: Value(0), b: Value(2), inst: 0, uses: VALS };
        let k = func([guards.clone(), vec![add.clone(), soft.clone()]].concat(), vec![Value(0)], vec![0, NO_REG, 1, 1]);
        assert_eq!(errs(&k), "");
        let s = k.to_string();
        assert!(s.contains("guard_not_redefined Float Plus @v1") && s.contains("guard_flonum v0 @v1") && s.contains("v2 = float_add v0, v0 @v1") && s.contains("v3 = float_lt v0, v2 or interp #0 [v0]"), "{s}");
        let soft = FloatOrInterp { op: FloatOp::Cmp(Cmp::Lt), bop: BinaryOp::Lt, dst: Value(3), a: Value(0), b: Value(0), inst: 0, uses: VALS };
        let k = func([guards.clone(), vec![soft, add]].concat(), vec![Value(0)], vec![0, NO_REG, 1, 1]);
        assert!(errs(&k).contains("v1 is not a snapshot of this block with no effect since"), "{}", errs(&k));
        let rem = FloatArith { op: Arith::Mod, dst: Value(2), a: Value(0), b: Value(0), state: Value(1) };
        let k = func([guards, vec![rem]].concat(), vec![Value(0)], vec![0, NO_REG, 1]);
        assert!(errs(&k).contains("no such Float op"), "{}", errs(&k));
    }

    #[test]
    fn no_effect_between_a_snapshot_and_its_guard() {
        let interp = Interp { dst: None, inst: 0, uses: NONE };
        let k = func(vec![snap(), interp, GuardFixnum { v: Value(0), state: Value(1) }], vec![Value(0)], vec![0, NO_REG]);
        assert!(errs(&k).contains("v1 is not a snapshot of this block with no effect since"), "{}", errs(&k));
    }

    #[test]
    fn a_snapshot_is_not_a_value() {
        let k = func(vec![snap(), GuardFixnum { v: Value(1), state: Value(1) }], vec![Value(0)], vec![0, NO_REG]);
        assert!(errs(&k).contains("the snapshot v1 is read as a value"), "{}", errs(&k));
        let k = func(vec![GuardFixnum { v: Value(0), state: Value(0) }], vec![Value(0)], vec![0]);
        assert!(errs(&k).contains("v0 is not a snapshot"), "{}", errs(&k));
    }

    #[test]
    fn the_places_of_a_snapshot() {
        let mut k = func(vec![snap()], vec![Value(0)], vec![0, NO_REG]);
        k.snaps[0].entries.push(Entry { frame: 0, slot: 0, place: Place::Const(4) });
        assert!(errs(&k).contains("s0 names r0 twice"), "{}", errs(&k));
        k.snaps[0].entries = vec![Entry { frame: 0, slot: 2, place: Place::Val(1) }];
        let e = errs(&k);
        assert!(e.contains("names r2 of 2 registers") && e.contains("names value #1 of 1") && e.contains("a value without a place"), "{e}");
    }

    #[test]
    fn doubles() {
        // v2 = v0 * v0 under s0, which says nothing of it; then a snapshot that takes its double
        let guards = vec![snap(), GuardFlonum { v: Value(0), state: Value(1) }];
        let mul = FloatArith { op: Arith::Mul, dst: Value(2), a: Value(0), b: Value(0), state: Value(1) };
        let build = |place: Place, repr: Repr, more: Vec<Kassan>| {
            let s = Snapshot { dst: Value(3), id: 1, vals: ArgList { start: 1, len: 2 } };
            let mut k = func([guards.clone(), vec![mul.clone(), s, GuardFixnum { v: Value(0), state: Value(3) }], more].concat(), vec![Value(0), Value(0), Value(2)], vec![0, NO_REG, 1, NO_REG, 1]);
            k.snaps.push(Snap { pc: 2, entries: vec![Entry { frame: 0, slot: 0, place: Place::Val(0) }, Entry { frame: 0, slot: 1, place }] });
            k.repr[2] = repr;
            k
        };
        let cmp = FloatCmp { op: Cmp::Lt, dst: Value(4), a: Value(2), b: Value(0) };
        let k = build(Place::Double(1), Repr::Double, vec![cmp.clone()]);
        assert_eq!(errs(&k), "");
        assert!(k.to_string().contains("s1: pc 2 [r0 <- #0, r1 <- double #1]"), "{k}");
        // a value with a word may be taken as its double too
        assert_eq!(errs(&build(Place::Double(1), Repr::Word, vec![cmp])), "");
        let e = errs(&build(Place::Val(1), Repr::Double, vec![]));
        assert!(e.contains("s1 takes the word of #1, which has none"), "{e}");
        let e = errs(&build(Place::Double(0), Repr::Word, vec![]));
        assert!(e.contains("s1 takes the double of #0, which is no float_* result") && e.contains("a value without a place"), "{e}");
        let e = errs(&build(Place::Double(1), Repr::Double, vec![Interp { dst: None, inst: 0, uses: ArgList { start: 2, len: 1 } }]));
        assert!(e.contains("v2 is a double and its word is read"), "{e}");
        let mut k = build(Place::Double(1), Repr::Word, vec![]);
        k.repr[0] = Repr::Double;
        let e = errs(&k);
        assert!(e.contains("v0 is a double and no float_* result") && e.contains("v0 is a double and the terminator reads its word"), "{e}");
    }

    #[test]
    fn what_may_be_a_heap_reference_has_a_register() {
        // v0 is a parameter: read by the snapshot and the return, without a register
        let k = func(vec![snap()], vec![Value(0)], vec![NO_REG, NO_REG]);
        let e = errs(&k);
        assert!(e.contains("v0 has no register and the interpreter reads it") && e.contains("v0 may be a heap reference and has no register"), "{e}");
    }
}
