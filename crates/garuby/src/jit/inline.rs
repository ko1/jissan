//! Splicing a callee's KASSAN into its caller's (docs/jit-inline.md; O6).
//!
//! A **clone** is the KASSAN of a small method built for the class of its receiver
//! (`build::Sites::clone`), with every call in it spliced already.  The `Call` becomes the
//! patch point of the method, the receiver's guard and the room for the frames an exit may
//! push, then a jump to the clone's blocks, whose returns jump to what followed the call.  No
//! frame is made on the way.  The callee's parameters are the caller's values; its other
//! values have their homes where its frame would be, after the caller's.
//!
//! A snapshot in the clone has the chain of frames (`Snap::frames`): the caller's registers as
//! they are while the callee runs (`Kfunc::after`), and the callee's.
//!
//! An op with no form in line is a `Bail`: from there the callee is the interpreter's
//! (`Finish`), and its value comes back to the caller's machine code.

use super::kassan::{After, BlockUse, Callee, Cmp, Entry, FrameKind, ITER_FRAME, Iter, HeapOp, Kassan, Kfunc, Num, Place, RecvGuard, Repr, Snap, SnapFrame};
use crate::code::NO_REG;
use bassan::{ArgList, Block, BlockData, Cfg, Edge, Inst, Term, Value};
use std::collections::HashMap;

/// A callee has at most this many BASSAN instructions, its own clones not counted.
pub const MAX_CALLEE: usize = 56;
/// The clones of one body have at most this many together.
pub const MAX_ADDED: usize = 800;
/// Clones in clones: the frames an exit pushes at most.
pub const MAX_DEPTH: usize = 3;
/// Fewer entries of a clone for each time it was finished by the interpreter: it costs more
/// than a call would (a call is about 17 instructions, a `Finish` 200 to 300).
pub const MIN_RUNS: u64 = 16;
/// The clones with a `Finish` that are counted (`Jit::clone_runs`), by the function called.
pub const COUNTERS: usize = 1024;

/// Cuts the blocks of a clone at their `Bail`s, and empties the blocks nothing reaches then.
/// False: no way to a `return` is left.
pub fn cut(k: &mut Kfunc) -> bool {
    let mut any = false;
    for b in &mut k.f.blocks {
        if let Some(at) = b.insts.iter().position(|i| matches!(i, Kassan::Bail { .. })) {
            b.insts.truncate(at + 1);
            b.term = Term::Unreachable;
            any = true;
        }
    }
    if any {
        prune(k);
    }
    k.f.blocks.iter().any(|b| matches!(b.term, Term::Return(_)))
}

/// Empties the blocks nothing reaches.
fn prune(k: &mut Kfunc) {
    let cfg = Cfg::new(&k.f);
    for (bi, b) in k.f.blocks.iter_mut().enumerate() {
        if !cfg.reachable(Block(bi as u32)) {
            *b = BlockData { params: Vec::new(), insts: Vec::new(), term: Term::Unreachable, lines: Vec::new() };
        }
    }
}

/// How many `Bail`s are in `k`.
pub fn bails(k: &Kfunc) -> u32 { k.f.blocks.iter().flat_map(|b| &b.insts).filter(|i| matches!(i, Kassan::Bail { .. })).count() as u32 }

/// The loop that stands for the builtin `iter` around a `yield` to its block (`call`), as the
/// KASSAN of a method would be: its parameters are the receiver and what every clone given a
/// block has (`splice`).  Its registers: `FrameKind::Iter`.
///
/// The receiver's length and elements are read anew at each turn: the block may change it.
/// What an exit has to go on with is the turn: that of the block, or (`Poll`) the next one.
pub fn iterator(iter: Iter, call: Callee) -> Kfunc {
    let BlockUse::Yield(block) = call.block else { unreachable!("not a yield") };
    let v = Value;
    let (recv, this, env, first, i, more, x, y, next, out, state, at) = (v(0), v(1), v(2), v(3), v(4), v(5), v(6), v(7), v(8), v(9), v(10), v(11));
    let takes = block.lo > 0;
    let map = iter == Iter::Map;
    // The element has the home of the block's parameter; the block's value one that is written
    // by an exit only.
    let reg = vec![0, NO_REG, NO_REG, NO_REG, 1, NO_REG, ITER_FRAME + 1, 0, 1, 2, NO_REG, NO_REG];
    let mut pool = Vec::new();
    let mut edge = |to: u32, args: &[Value]| Edge { block: Block(to), args: list(&mut pool, args) };
    let (start, body, done, back) = (edge(1, &[first]), edge(2, &[]), edge(3, &[]), edge(1, &[next]));
    let block_of = |params: Vec<Value>, insts: Vec<Kassan>, term: Term<Kassan>| BlockData { params, insts, term, lines: Vec::new() };
    let mut head = vec![Kassan::Const(first, crate::value::Value::fixnum(0).expect("0").raw())];
    if map {
        head.push(Kassan::IterNew { dst: out, recv });
    }
    let test = match iter {
        Iter::Times => Kassan::FixnumCmp { op: Cmp::Lt, dst: more, a: i, b: recv },
        Iter::Each | Iter::Map => Kassan::IterMore { dst: more, recv, i },
    };
    let mut turn = Vec::new();
    let elem = if iter == Iter::Times { i } else { x };
    if takes && elem == x {
        turn.push(Kassan::IterElem { dst: x, recv, i });
    }
    let uses = if takes { list(&mut pool, &[elem]) } else { ArgList::default() };
    turn.push(Kassan::Call { dst: y, call: 0, inst: 0, uses, state });
    if map {
        turn.push(Kassan::IterPush { arr: out, v: y });
    }
    turn.push(Kassan::IterNext { dst: next, a: i });
    // Between two turns: the iterator's frame alone, at the turn to do next (`Vm::jit_iterate`).
    let turn_vals = list(&mut pool, &[i, out][..1 + map as usize]);
    let blocks = vec![
        block_of(vec![recv, this, env], head, Term::Jump(start)),
        block_of(vec![i], vec![Kassan::Snapshot { dst: at, id: 0, vals: turn_vals }, Kassan::Poll { state: at }, test], Term::Branch { cond: more, to: [body, done] }),
        block_of(Vec::new(), turn, Term::Jump(back)),
        block_of(Vec::new(), Vec::new(), Term::Return(if map { out } else { recv })),
    ];
    let mut after = After { entries: vec![Entry { frame: 0, slot: 1, place: Place::Val(0) }], vals: vec![i], under: None };
    if map {
        after.entries.push(Entry { frame: 0, slot: 2, place: Place::Val(1) });
        after.vals.push(out);
    }
    let snap = Snap { pc: 0, frames: Vec::new(), entries: after.entries.clone() };
    let n = reg.len();
    let f = bassan::Func { name: format!("{iter:?}"), blocks, pool, num_values: n as u32, assigns: Vec::new(), clears: Vec::new() };
    Kfunc { f, snaps: vec![snap], reg, repr: vec![Repr::Word; n], nregs: ITER_FRAME, frame: ITER_FRAME, window: ITER_FRAME, depth: 0, calls: vec![call], after: vec![after], outer: Vec::new(), clones: Vec::new(), attr_sites: Vec::new(), self_class: None, self_heap: false, attrs: Default::default(), builtins: Default::default(), leaves: Default::default(), deps: Vec::new(), yield_to: None, yields: Default::default(), sym_sends: Default::default(), plain: Vec::new() }
}

/// The calls that are only there to be inlined and were not are the interpreter's again.
pub fn drop_block_calls(k: &mut Kfunc) {
    if k.calls.iter().all(|c| c.block == BlockUse::None) {
        return;
    }
    let mut spliced = vec![true; k.calls.len()];
    for b in &mut k.f.blocks {
        for i in &mut b.insts {
            if let Kassan::Call { dst, call, inst, uses, .. } = *i {
                spliced[call as usize] = false;
                if k.calls[call as usize].block != BlockUse::None {
                    // (each value once, as `Build::reads`)
                    let mut v: Vec<Value> = Vec::new();
                    for x in uses.get(&k.f.pool).to_vec() {
                        if k.reg[x.index()] != NO_REG && !v.contains(&x) {
                            v.push(x);
                        }
                    }
                    *i = Kassan::Interp { dst: Some(dst), inst, uses: list(&mut k.f.pool, &v) };
                }
            }
        }
    }
    // One that was inlined stays, as a call's does: the body is entered with room for frames.
    let keep: Vec<bool> = k.calls.iter().zip(&spliced).map(|(c, s)| *s || c.block == BlockUse::None).collect();
    let to: Vec<u32> = (0..keep.len()).map(|i| keep[..i].iter().filter(|k| **k).count() as u32).collect();
    for b in &mut k.f.blocks {
        for i in &mut b.insts {
            if let Kassan::Call { call, .. } = i {
                *call = to[*call as usize];
            }
        }
    }
    let mut it = keep.iter();
    k.calls.retain(|_| *it.next().unwrap());
    let mut it = keep.iter();
    k.after.retain(|_| *it.next().unwrap());
}

/// The bits of the constants of `k`.
fn consts(k: &Kfunc) -> HashMap<Value, u64> {
    k.f.blocks.iter().flat_map(|b| &b.insts).filter_map(|i| if let Kassan::Const(d, bits) = *i { Some((d, bits)) } else { None }).collect()
}

fn list(pool: &mut Vec<Value>, vals: &[Value]) -> ArgList {
    let start = pool.len() as u32;
    pool.extend_from_slice(vals);
    ArgList { start, len: vals.len() as u32 }
}

/// Can `inst` of the clone be lowered with the constants its operands are?  (Its own
/// instructions were built for values: a constant argument may be of another class.)
fn takes(inst: &Kassan, uses: &[Value], bits: &dyn Fn(Value) -> Option<u64>) -> bool {
    let small = |b: u64| Num::Fix.is(b) && ((b as i64) >> 1).unsigned_abs() <= 1 << 53;
    match *inst {
        Kassan::GuardFixnum { v, .. } => bits(v).is_none_or(|b| Num::Fix.is(b)),
        Kassan::GuardFlonum { v, .. } => bits(v).is_none_or(|b| Num::Flo.is(b)),
        Kassan::GuardIs { v, bits: b, .. } => bits(v).is_none_or(|x| x == b),
        Kassan::GuardClass { v, guard, .. } => bits(v).is_none_or(|b| guard == RecvGuard::Fixnum && Num::Fix.is(b)),
        Kassan::IntToFloat { v, .. } => bits(v).is_none_or(small),
        Kassan::NumToFloat { v, .. } => bits(v).is_none_or(|b| small(b) || Num::Flo.is(b)),
        Kassan::Heap { op, .. } => {
            let index = |v: Value| bits(v).is_none_or(|b| Num::Fix.is(b) && b <= 1 << 24);
            match op {
                HeapOp::Aref { .. } | HeapOp::Aset => bits(uses[0]).is_none() && index(uses[1]),
                HeapOp::Ltlt => bits(uses[0]).is_none_or(|b| Num::Fix.is(b)),
                _ => bits(uses[0]).is_none(),
            }
        }
        _ => true,
    }
}

/// Splices the clone `ck` of the callee `c` for the `Call` at instruction `at` of block `bi`.
/// `root`: `k` is the function compiled, not a clone itself; its `Bail`s become `Finish`es,
/// and an entry of a clone with one is counted by this counter.  Err: why it cannot be; `k` is
/// as it was.  `held`: a variable of the program has the call's value: it is made though nothing reads it.
pub fn splice(k: &mut Kfunc, bi: usize, at: usize, c: &Callee, ck: &Kfunc, root: Option<u32>, held: bool) -> Result<(), &'static str> {
    let Kassan::Call { dst, call, uses, state, .. } = k.f.blocks[bi].insts[at] else { unreachable!("not a call") };
    let mut args: Vec<Value> = uses.get(&k.f.pool).to_vec();
    // `self` of the frame that calls, whose blocks see it.
    let this = |k: &Kfunc| k.f.blocks[0].params.first().copied().filter(|p| k.reg[p.index()] == 0);
    match c.block {
        BlockUse::None => {}
        // (the last two parameters of the clone: the block's `self` and its environment)
        BlockUse::Given(_) | BlockUse::Iter(..) => {
            let at = args.len() - 1;
            args.insert(at, this(k).ok_or("no self")?);
        }
        // `k` is the clone given the block.
        BlockUse::Yield(b) => {
            let p = &k.f.blocks[0].params;
            let (this, env) = (p[p.len() - 2], p[p.len() - 1]);
            args.truncate(b.lo as usize);
            args.insert(0, this);
            args.push(env);
        }
    }
    let params = &ck.f.blocks[0].params;
    if params.len() != args.len() {
        return Err("parameters");
    }
    let known = consts(k);
    let recv = known.get(&args[0]).copied();
    let yields = matches!(c.block, BlockUse::Yield(_));
    if !yields && recv.is_some_and(|b| !(c.guard == RecvGuard::Fixnum && Num::Fix.is(b))) {
        return Err("a constant receiver");
    }
    if matches!(c.block, BlockUse::Iter(_, Iter::Times)) && c.guard != RecvGuard::Fixnum {
        return Err("times of what may be a Bignum");
    }
    // The clone's values: its parameters are the arguments, the others are new.
    let nv = k.f.num_values;
    let mut to: Vec<Value> = (0..ck.f.num_values).map(|v| Value(nv + v)).collect();
    params.iter().zip(&args).for_each(|(p, a)| to[p.index()] = *a);
    ck.outer.iter().for_each(|d| to[d.index()] = args[args.len() - 1]);
    let mut own = consts(ck);
    let of_param = |v: Value| params.iter().position(|p| *p == v).and_then(|i| known.get(&args[i]).copied());
    // `argument_missing` of a parameter: an argument that is given is not UNDEF.
    let undef = crate::value::Value::UNDEF.raw();
    let missing: Vec<(Value, bool)> = (ck.f.blocks.iter().flat_map(|b| &b.insts))
        .filter_map(|i| match *i {
            Kassan::FixnumCmp { op: Cmp::Eq, dst, a, b } if own.get(&b) == Some(&undef) && params.contains(&a) => Some((dst, of_param(a) == Some(undef))),
            _ => None,
        })
        .collect();
    own.extend(missing.iter().map(|&(d, m)| (d, crate::value::Value::bool(m).raw())));
    let bits = |v: Value| own.get(&v).copied().or_else(|| of_param(v));
    if !ck.f.blocks.iter().flat_map(|b| &b.insts).all(|i| takes(i, i.arg_list().map_or(&[], |l| l.get(&ck.f.pool)), &bits)) {
        return Err("a constant argument of another class");
    }

    let off = k.frame;
    let (nb, ns, nd) = (k.f.blocks.len() as u32, k.snaps.len() as u32, k.deps.len() as u32);
    let cont = Block(nb + ck.f.blocks.len() as u32);
    k.f.num_values += ck.f.num_values;
    k.reg.extend(ck.reg.iter().map(|&r| if r == NO_REG { NO_REG } else { off + r }));
    k.window = k.window.max(off + ck.window);
    k.depth = k.depth.max(1 + ck.depth);
    k.deps.extend(&ck.deps);
    let after = k.after[call as usize].clone();
    let kind = match c.block {
        BlockUse::None => FrameKind::Method,
        BlockUse::Given(b) => FrameKind::Given { func: b.func, env: b.env },
        BlockUse::Yield(b) => FrameKind::Block { env: off + b.own_env },
        BlockUse::Iter(b, iter) => FrameKind::Iter { iter, func: b.func, env: b.env },
    };
    let me = SnapFrame { func: c.func, base: off, size: c.frame, owner: c.owner, mid: c.mid, cref: c.cref, ret_pc: c.pc + 1, dst: c.dst, kind };

    // A snapshot of the clone: the caller's frame under its frames.
    let snap = |s: &Snap, vals: &[Value], outer: bool| -> (Snap, Vec<Value>) {
        let mut frames = vec![me];
        frames.extend(s.frames.iter().map(|f| {
            let kind = match f.kind {
                FrameKind::Method => FrameKind::Method,
                FrameKind::Given { func, env } => FrameKind::Given { func, env: env + off },
                FrameKind::Block { env } => FrameKind::Block { env: env + off },
                FrameKind::Iter { iter, func, env } => FrameKind::Iter { iter, func, env: env + off },
            };
            SnapFrame { base: f.base + off, dst: f.dst + off, kind, ..*f }
        }));
        let (mut entries, mut out): (Vec<Entry>, Vec<Value>) = (Vec::new(), Vec::new());
        let mut put = |frame: u16, slot: u32, v: Value, b: Option<u64>| {
            let place = match b {
                Some(b) => Place::Const(b),
                None => Place::Val(out.iter().position(|x| *x == v).unwrap_or_else(|| {
                    out.push(v);
                    out.len() - 1
                }) as u32),
            };
            entries.push(Entry { frame, slot, place });
        };
        if outer {
            after.under.inspect(|&v| put(0, c.dst, v, None));
            for e in &after.entries {
                match e.place {
                    Place::Const(b) => put(0, e.slot, Value(0), Some(b)),
                    Place::Val(n) | Place::Double(n) => put(0, e.slot, after.vals[n as usize], None),
                }
            }
        }
        // The block that the exit makes for the callee: its environment, in the register that
        // the send reads it from (the caller may be done with it).
        if let BlockUse::Given(b) | BlockUse::Iter(b, _) = c.block && !(outer && after.entries.iter().any(|e| e.slot == b.env)) {
            put(0, b.env, args[args.len() - 1], known.get(&args[args.len() - 1]).copied());
        }
        // The interpreter reads `self` without an SSA use.
        if !yields && !s.entries.iter().any(|e| e.frame == 0 && e.slot == 0) {
            put(1, 0, args[0], recv);
        }
        for e in &s.entries {
            match e.place {
                Place::Const(b) => put(e.frame + 1, e.slot, Value(0), Some(b)),
                Place::Val(n) | Place::Double(n) => put(e.frame + 1, e.slot, to[vals[n as usize].index()], of_param(vals[n as usize])),
            }
        }
        (Snap { pc: s.pc, frames, entries }, out)
    };

    let read = held && k.reg[dst.index()] != NO_REG || {
        let mut n = 0;
        for b in &k.f.blocks {
            b.insts.iter().for_each(|i| k.f.inst_uses(i, &mut |v| n += (v == dst) as u32));
            k.f.term_uses(&b.term, &mut |v| n += (v == dst) as u32);
        }
        n + k.after.iter().map(|a| (a.vals.contains(&dst) || a.under == Some(dst)) as u32).sum::<u32>() > 0
    };
    k.snaps.resize(k.snaps.len() + ck.snaps.len(), Snap::default());
    let (mut counted, mut folded) = (false, false);
    let mut blocks: Vec<BlockData<Kassan>> = Vec::with_capacity(ck.f.blocks.len() + 1);
    for (i, b) in ck.f.blocks.iter().enumerate() {
        let mut insts = Vec::with_capacity(b.insts.len());
        // (the snapshot instruction before a `Bail`: its number in the clone, its values)
        let mut last: Option<(u32, Vec<Value>)> = None;
        for inst in &b.insts {
            match inst {
                Kassan::Snapshot { dst, id, vals } => {
                    let vals = vals.get(&ck.f.pool).to_vec();
                    let (s, out) = snap(&ck.snaps[*id as usize], &vals, true);
                    k.snaps[(ns + id) as usize] = s;
                    insts.push(Kassan::Snapshot { dst: to[dst.index()], id: ns + id, vals: list(&mut k.f.pool, &out) });
                    last = Some((*id, vals));
                    continue;
                }
                Kassan::FixnumCmp { dst, .. } if let Some((_, m)) = missing.iter().find(|e| e.0 == *dst) => {
                    insts.push(Kassan::Const(to[dst.index()], crate::value::Value::bool(*m).raw()));
                    continue;
                }
                // (constants the splice made of arguments: proved by `takes`)
                Kassan::GuardFixnum { v, .. } | Kassan::GuardFlonum { v, .. } | Kassan::GuardClass { v, .. } if bits(*v).is_some() => continue,
                Kassan::Bail { .. } if root.is_some() => {
                    let (id, vals) = last.take().ok_or("a bail without a snapshot")?;
                    let (s, out) = snap(&ck.snaps[id as usize], &vals, false);
                    let d = Value(k.f.num_values);
                    k.f.num_values += 1;
                    k.reg.push(c.dst);
                    k.snaps.push(s);
                    insts.push(Kassan::Finish { dst: d, id: k.snaps.len() as u32 - 1, vals: list(&mut k.f.pool, &out), counter: root.unwrap_or(0) });
                    // (the caller's frame once the callee returned)
                    let (mut entries, mut out) = (after.entries.clone(), after.vals.clone());
                    if read {
                        entries.push(Entry { frame: 0, slot: c.dst, place: Place::Val(out.len() as u32) });
                        out.push(d);
                    }
                    let state = Value(k.f.num_values);
                    k.f.num_values += 1;
                    k.reg.push(NO_REG);
                    k.snaps.push(Snap { pc: c.pc + 1, frames: Vec::new(), entries });
                    insts.push(Kassan::Snapshot { dst: state, id: k.snaps.len() as u32 - 1, vals: list(&mut k.f.pool, &out) });
                    insts.push(Kassan::Keep { state });
                    let args = if read { list(&mut k.f.pool, &[d]) } else { ArgList::default() };
                    blocks.push(BlockData { params: b.params.iter().map(|p| to[p.index()]).collect(), insts: std::mem::take(&mut insts), term: Term::Jump(Edge { block: cont, args }), lines: Vec::new() });
                    counted = true;
                    break;
                }
                _ => {}
            }
            let mut inst = inst.clone();
            if let Some(d) = inst.def_mut() {
                *d = to[d.index()];
            }
            inst.operands_mut(&mut |v| *v = to[v.index()]);
            if let Some(l) = inst.arg_list_mut() {
                let vals: Vec<Value> = l.get(&ck.f.pool).iter().map(|v| to[v.index()]).collect();
                *l = list(&mut k.f.pool, &vals);
            }
            if let Kassan::GuardMethod { dep, .. } = &mut inst {
                *dep += nd;
            }
            insts.push(inst);
        }
        if blocks.len() > i {
            continue;
        }
        let mut edge = |e: &Edge| {
            let vals: Vec<Value> = e.args.get(&ck.f.pool).iter().map(|v| to[v.index()]).collect();
            Edge { block: Block(nb + e.block.0), args: list(&mut k.f.pool, &vals) }
        };
        let term = match &b.term {
            Term::Jump(e) => Term::Jump(edge(e)),
            // (a branch on a constant argument)
            Term::Branch { cond, to: e } => match bits(*cond) {
                Some(b) => {
                    folded = true;
                    Term::Jump(edge(&e[!crate::value::Value::from_raw(b).truthy() as usize]))
                }
                None => Term::Branch { cond: to[cond.index()], to: [edge(&e[0]), edge(&e[1])] },
            },
            Term::BranchNil { cond, to: e } => match bits(*cond) {
                Some(b) => {
                    folded = true;
                    Term::Jump(edge(&e[(b != crate::value::Value::NIL.raw()) as usize]))
                }
                None => Term::BranchNil { cond: to[cond.index()], to: [edge(&e[0]), edge(&e[1])] },
            },
            Term::Return(v) => Term::Jump(Edge { block: cont, args: if read { list(&mut k.f.pool, &[to[v.index()]]) } else { ArgList::default() } }),
            Term::Unreachable => Term::Unreachable,
            Term::Try { .. } => unreachable!("a clone with a try"),
        };
        let params = if i == 0 { Vec::new() } else { b.params.iter().map(|p| to[p.index()]).collect() };
        blocks.push(BlockData { params, insts, term, lines: Vec::new() });
    }
    if let Some(b) = blocks.first_mut() {
        b.params.clear();
    }

    // The call's block: up to the call, then what lets the clone run.
    let rest = k.f.blocks[bi].insts.split_off(at);
    let term = std::mem::replace(&mut k.f.blocks[bi].term, Term::Jump(Edge { block: Block(nb), args: ArgList::default() }));
    let dep = k.deps.len() as u32;
    // (the block of a `yield` is known, and needs no guard)
    if !yields {
        k.deps.push((c.class, c.name));
    }
    let insts = &mut k.f.blocks[bi].insts;
    if !yields {
        insts.push(Kassan::GuardMethod { dep, state });
    }
    if !yields && c.guard != RecvGuard::SelfClass && recv.is_none() {
        insts.push(Kassan::GuardClass { v: args[0], class: c.class, guard: c.guard, state });
    }
    if let Some(counter) = root {
        insts.push(Kassan::GuardRoom { depth: 1 + ck.depth, state });
        if counted {
            insts.push(Kassan::CountRun { counter });
        }
    }
    k.f.blocks.extend(blocks);
    k.f.blocks.push(BlockData { params: if read { vec![dst] } else { Vec::new() }, insts: rest.into_iter().skip(1).collect(), term, lines: Vec::new() });
    k.repr.resize(k.f.num_values as usize, Repr::Word);
    k.clones.push((0, c.func, ck.f.blocks.iter().map(|b| b.insts.len() as u32).sum(), bails(ck)));
    k.clones.extend(ck.clones.iter().map(|&(d, f, n, b)| (d + 1, f, n, b)));
    if folded {
        prune(k);
    }
    Ok(())
}
