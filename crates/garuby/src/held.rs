//! What the variables of the program have (docs/design.md 6.6).
//!
//! A variable keeps its object until it is assigned again or the frame ends, as in CRuby, also when nothing reads it any
//! more: an IO closes, and a lock goes, when its object is collected.  `Func::assigns` says what each variable is assigned
//! and where; from that, what they may have at each point.  Who uses it: the allocator (a register is lent to no other
//! value while a variable has its value), and the JIT for a callee in line, whose frame is made from values.

use crate::code::LowerMap;
use crate::insn::Insn;
use bassan::{Assign, Inst, BitSet, Block, BlockData, Edge, Func, Term, Value};
use std::collections::HashSet;

type HashMap<K, V> = crate::insn::FxMap<K, V>;

/// A place that `Held::walk` comes to.
#[derive(Clone, Copy)]
pub enum At {
    /// A value is written: a parameter, by an instruction, a `Try`'s exception.
    Def(usize),
    /// The value of a `Try`: as `Def`, if it does not raise.
    TryDef(usize),
    /// Before instruction `.1` of block `.0` (or its terminator).
    Point(usize, usize),
}

/// What the variables have at a point: by variable (its number in `Held::vars`), a pair, `NONE`, or `MANY`: more than one
/// where ways meet, which are in the map.
#[derive(Clone)]
pub struct Now {
    one: Vec<u32>,
    many: HashMap<usize, Vec<usize>>,
}

const NONE: u32 = u32::MAX;
const MANY: u32 = u32::MAX - 1;

impl Now {
    fn pairs(&self) -> impl Iterator<Item = usize> + '_ { self.one.iter().filter(|&&p| p < MANY).map(|&p| p as usize).chain(self.many.values().flatten().copied()) }
}

pub struct Held<'f> {
    f: &'f Func<Insn>,
    live: &'f [bool],
    /// (variable, value): what a set of `BitSet`s below has the numbers of.
    pairs: Vec<(u32, usize)>,
    id: HashMap<(u32, usize), usize>,
    of_var: HashMap<u32, Vec<usize>>,
    /// By variable: its number.
    vars: HashMap<u32, usize>,
    /// Of each of `Func::assigns`: the variable's number, and the pair it gives (`NONE`: a literal; `MANY`: it is no
    /// assignment, as the parameter is not written).
    each: Vec<(u32, u32)>,
    /// By block: its part of `Func::assigns`.
    evs: Vec<std::ops::Range<usize>>,
    /// By block: what they have where it is entered.
    into: Vec<BitSet>,
    /// By block: what its assignments take from the variables, and give them at its end.
    kill: Vec<BitSet>,
    gives: Vec<BitSet>,
}

/// The literals: no object that a variable could keep.
fn literals(f: &Func<Insn>) -> Vec<bool> {
    let mut lit = vec![false; f.num_values as usize];
    f.blocks.iter().flat_map(|b| &b.insts).for_each(|i| if let Insn::Lit(d, _) = i { lit[d.index()] = true });
    lit
}

impl<'f> Held<'f> {
    /// None: no variable has an object.  `live`: `live_values`; a parameter that is not is not written.
    pub fn new(f: &'f Func<Insn>, live: &'f [bool]) -> Option<Held<'f>> {
        if f.assigns.is_empty() {
            return None;
        }
        let lit = literals(f);
        let mut h = Held { f, live, pairs: Vec::new(), id: HashMap::default(), of_var: HashMap::default(), vars: HashMap::default(), each: Vec::new(), evs: vec![0..0; f.blocks.len()], into: Vec::new(), kill: Vec::new(), gives: Vec::new() };
        let mut param = vec![false; f.num_values as usize];
        f.blocks.iter().skip(1).flat_map(|b| &b.params).for_each(|p| param[p.index()] = true);
        for (i, a) in f.assigns.iter().enumerate() {
            let n = h.vars.len();
            h.vars.entry(a.var).or_insert(n);
            let r = &mut h.evs[a.block.index()];
            *r = if r.end == 0 { i..i + 1 } else { r.start..i + 1 };
            let v = a.value.index();
            if !lit[v] && !(param[v] && !live[v]) && !h.id.contains_key(&(a.var, v)) {
                h.id.insert((a.var, v), h.pairs.len());
                h.of_var.entry(a.var).or_default().push(h.pairs.len());
                h.pairs.push((a.var, v));
            }
        }
        if h.pairs.is_empty() {
            return None;
        }
        let mut block_of = vec![u32::MAX; f.num_values as usize];
        f.blocks.iter().enumerate().skip(1).for_each(|(bi, b)| b.params.iter().for_each(|p| block_of[p.index()] = bi as u32));
        h.each = f
            .assigns
            .iter()
            .map(|a| {
                let v = a.value.index();
                let p = match h.id.get(&(a.var, v)) {
                    Some(&p) => p as u32,
                    None if !live[v] && block_of[v] == a.block.0 => MANY,
                    None => NONE,
                };
                (h.vars[&a.var] as u32, p)
            })
            .collect();
        let mut of: Vec<&[usize]> = vec![&[]; h.vars.len()];
        h.of_var.iter().for_each(|(v, ps)| of[h.vars[v]] = ps);
        h.into = vec![BitSet::new(h.pairs.len()); f.blocks.len()];
        let mut seen_var = vec![usize::MAX; h.vars.len()];
        for bi in 0..f.blocks.len() {
            let (mut kill, mut gives) = (BitSet::new(h.pairs.len()), BitSet::new(h.pairs.len()));
            // (the last of each variable is what it gives)
            for &(n, p) in h.each[h.evs[bi].clone()].iter().rev().filter(|e| e.1 != MANY) {
                if seen_var[n as usize] != bi {
                    seen_var[n as usize] = bi;
                    of[n as usize].iter().for_each(|&q| kill.insert(q));
                    if p != NONE {
                        gives.insert(p as usize);
                    }
                }
            }
            h.kill.push(kill);
            h.gives.push(gives);
        }
        let mut todo = std::collections::BTreeSet::from([0]);
        let mut seen = vec![false; f.blocks.len()];
        while let Some(bi) = todo.pop_first() {
            seen[bi] = true;
            let out = h.out(bi);
            for e in f.blocks[bi].term.edges() {
                let to = e.block.index();
                if h.into[to].union_with(&out) || !seen[to] {
                    todo.insert(to);
                }
            }
        }
        Some(h)
    }

    /// What is assigned at `at` of the block: a literal, or a parameter that is not written, only takes a place.  (The
    /// variable of a parameter that is not written has what came in: that is what `forced` made sure of.)
    /// `gone`: the values that no variable has any more.
    fn assign(&self, bi: usize, at: usize, now: &mut Now, gone: &mut Vec<usize>) {
        gone.clear();
        for i in self.at(bi, at) {
            let (n, p) = self.each[i];
            if p == MANY {
                continue;
            }
            let n = n as usize;
            match std::mem::replace(&mut now.one[n], p) {
                NONE => {}
                MANY => gone.extend(now.many.remove(&n).into_iter().flatten().map(|p| self.value(p))),
                p => gone.push(self.value(p as usize)),
            }
        }
        if gone.is_empty() {
            return;
        }
        gone.retain(|&v| !self.values(now).any(|x| x == v));
        gone.sort_unstable();
        gone.dedup();
    }

    /// The assignments at `at` of the block.
    fn at(&self, bi: usize, at: usize) -> std::ops::Range<usize> {
        let r = self.evs[bi].clone();
        let all = &self.f.assigns[r.clone()];
        let from = all.partition_point(|a| (a.at as usize) < at);
        let to = from + all[from..].partition_point(|a| a.at as usize == at);
        r.start + from..r.start + to
    }

    fn now(&self, s: &BitSet) -> Now {
        let mut now = Now { one: vec![NONE; self.vars.len()], many: HashMap::default() };
        for p in s.iter() {
            let n = self.vars[&self.pairs[p].0];
            match now.one[n] {
                NONE => now.one[n] = p as u32,
                MANY => now.many.get_mut(&n).expect("it has more than one").push(p),
                q => {
                    now.one[n] = MANY;
                    now.many.insert(n, vec![q as usize, p]);
                }
            }
        }
        now
    }

    /// What they have at the end of block `bi`.
    fn out(&self, bi: usize) -> BitSet {
        let mut s = self.into[bi].clone();
        s.subtract(&self.kill[bi]);
        s.union_with(&self.gives[bi]);
        s
    }

    /// The values that the variables have (one more than once if several have it).
    pub fn values<'n>(&'n self, now: &'n Now) -> impl Iterator<Item = usize> + 'n { now.pairs().map(|p| self.value(p)) }

    fn has(&self, now: &Now, p: usize) -> bool { now.pairs().any(|q| q == p) }

    /// The value of a member of a set.
    pub fn value(&self, p: usize) -> usize { self.pairs[p].1 }


    /// Goes through block `bi`; `each(where, the values that go with what is assigned there, what the variables have then)`.
    /// `writes`: the value that an instruction writes (none if it is not emitted).
    pub fn walk(&self, bi: usize, writes: &dyn Fn(&Insn) -> Option<Value>, each: &mut dyn FnMut(At, &[usize], &Now)) {
        let b = &self.f.blocks[bi];
        let mut now = self.now(&self.into[bi]);
        let mut gone = Vec::new();
        for k in 0..=b.insts.len() {
            self.assign(bi, k, &mut now, &mut gone);
            if k == 0 {
                b.params.iter().filter(|p| self.live[p.index()]).for_each(|p| each(At::Def(p.index()), &gone, &now));
            } else if let Some(d) = writes(&b.insts[k - 1]) {
                each(At::Def(d.index()), &gone, &now);
            }
            each(At::Point(bi, k), &[], &now);
        }
        if let Term::Try { inst, to } = &b.term {
            // (either may be written; on the exception's path a variable still has what it had)
            each(At::Def(self.f.blocks[to[1].block.index()].params[0].index()), &[], &now);
            if let Some(d) = inst.def() {
                let mut then = now.clone();
                self.assign(to[0].block.index(), 0, &mut then, &mut gone);
                each(At::TryDef(d.index()), &gone, &then);
            }
        }
    }

    /// Goes through all blocks.
    pub fn walk_all(&self, writes: &dyn Fn(&Insn) -> Option<Value>, each: &mut dyn FnMut(At, &[usize], &Now)) { (0..self.f.blocks.len()).for_each(|bi| self.walk(bi, writes, each)) }
}

/// The parameters that nothing reads and whose variable would lose its object: `x = c ? a : b` (the arguments are not
/// what `x` has), and one that a variable is assigned later.  (Else the arguments are kept, as the variable's.)
fn forced(f: &Func<Insn>, live: &[bool]) -> Vec<Value> {
    let mut dead: Vec<(usize, usize)> = vec![(0, 0); f.num_values as usize];
    let mut any = false;
    for (bi, b) in f.blocks.iter().enumerate().skip(1) {
        b.params.iter().enumerate().filter(|(_, p)| !live[p.index()]).for_each(|(i, &p)| (dead[p.index()], any) = ((bi, i), true));
    }
    if !any {
        return Vec::new();
    }
    let lit = literals(f);
    let h = Held::new(f, live);
    let outs: Vec<BitSet> = match &h {
        Some(h) => (0..f.blocks.len()).map(|bi| h.out(bi)).collect(),
        None => Vec::new(),
    };
    let mut found = std::collections::BTreeSet::new();
    let mut preds: Vec<Vec<(usize, usize)>> = vec![Vec::new(); f.blocks.len()];
    f.blocks.iter().enumerate().for_each(|(p, b)| b.term.edges().iter().enumerate().for_each(|(k, e)| preds[e.block.index()].push((p, k))));
    for a in f.assigns.iter() {
        let (bi, i) = dead[a.value.index()];
        if bi == 0 {
            continue;
        }
        let kept = |b: usize, e: &Edge, fixed: usize| {
            let arg = e.args.get(&f.pool)[i - fixed].index();
            let has = |v: Option<usize>| h.as_ref().is_some_and(|h| h.of_var.get(&a.var).into_iter().flatten().any(|&p| outs[b].contains(p) && v.is_none_or(|v| h.pairs[p].1 == v)));
            if lit[arg] { !has(None) } else { has(Some(arg)) }
        };
        let all = a.block.index() == bi
            && a.at == 0
            && preds[bi].iter().all(|&(p, k)| {
                let term = &f.blocks[p].term;
                kept(p, &term.edges()[k], (matches!(term, Term::Try { .. }) && k == 1) as usize)
            });
        if !all {
            found.insert(a.value.0);
        }
    }
    found.into_iter().map(Value).collect()
}

/// The assignments of a value that is written again while the variable still has it (`prev = cur` in a loop, `prev` read
/// by nothing): (block, instruction, variable, value).
fn overwritten(f: &Func<Insn>, live: &[bool]) -> Vec<(Block, u32, u32, Value)> {
    let made = made_by_try(f);
    let at_def = |a: &Assign| at_def(f, &made, a);
    if f.assigns.iter().all(at_def) {
        return Vec::new();
    }
    let Some(h) = Held::new(f, live) else { return Vec::new() };
    let pair = |a: &Assign| h.id.get(&(a.var, a.value.index())).copied();
    let mut late: HashMap<usize, Vec<usize>> = HashMap::default();
    f.assigns.iter().filter(|a| !at_def(a)).filter_map(pair).for_each(|p| late.entry(h.value(p)).or_default().push(p));
    f.assigns.iter().filter(|a| at_def(a)).filter_map(pair).for_each(|p| late.entry(h.value(p)).or_default().retain(|&q| q != p));
    let mut lost: Vec<usize> = Vec::new();
    h.walk_all(&|i| i.def(), &mut |at, _, after| {
        if let At::Def(d) | At::TryDef(d) = at && let Some(ps) = late.get(&d) {
            lost.extend(ps.iter().filter(|&&p| h.has(after, p)));
        }
    });
    let of = |a: &Assign| !at_def(a) && pair(a).is_some_and(|p| lost.contains(&p));
    f.assigns.iter().filter(|a| of(a)).map(|a| (a.block, a.at, a.var, a.value)).collect()
}

/// Ends the block before the assignment and gives the variable a value of its own there, the parameter of a new block.
fn split(f: &mut Func<Insn>, (block, at, var, value): (Block, u32, u32, Value)) {
    let (bi, k) = (block.index(), at as usize);
    let own = Value(f.num_values);
    f.num_values += 1;
    let next = |b: Block| if b.index() > bi { Block(b.0 + 1) } else { b };
    for b in &mut f.blocks {
        match &mut b.term {
            Term::Jump(e) => e.block = next(e.block),
            Term::Branch { to, .. } | Term::BranchNil { to, .. } | Term::Try { to, .. } => to.iter_mut().for_each(|e| e.block = next(e.block)),
            Term::Return(_) | Term::Unreachable => {}
        }
    }
    let start = f.pool.len() as u32;
    f.pool.push(value);
    let b = &mut f.blocks[bi];
    let insts = b.insts.split_off(k);
    let term = std::mem::replace(&mut b.term, Term::Jump(Edge { block: Block(block.0 + 1), args: bassan::ArgList { start, len: 1 } }));
    let mut lines = Vec::new();
    if !b.lines.is_empty() {
        lines = b.lines.split_off(k);
        b.lines.push(lines[0]);
    }
    f.blocks.insert(bi + 1, BlockData { params: vec![own], insts, term, lines });
    let mut past = false;
    for a in &mut f.assigns {
        if a.block.index() > bi {
            a.block = Block(a.block.0 + 1);
        } else if a.block == block {
            if (a.at, a.var, a.value) == (at, var, value) && !past {
                past = true;
                *a = Assign { block: Block(block.0 + 1), at: 0, var, value: own };
            } else if past {
                *a = Assign { block: Block(block.0 + 1), at: a.at - at, ..*a };
            }
        }
    }
    f.clears.push(own);
}

/// Gives each variable but the first that is assigned the literal `k` of block `bi`, where that is made, one of its own.
fn own_literals(f: &mut Func<Insn>, bi: usize, k: usize) {
    let Insn::Lit(d, v) = f.blocks[bi].insts[k] else { return };
    let here = |a: &Assign| a.block.index() == bi && a.at as usize == k + 1 && a.value == d;
    let vars: Vec<u32> = f.assigns.iter().filter(|a| here(a)).skip(1).map(|a| a.var).collect();
    let n = vars.len();
    let (mut now, mut then) = (Vec::new(), Vec::new());
    for a in std::mem::take(&mut f.assigns) {
        let at = a.at as usize;
        if a.block.index() != bi || at <= k {
            now.push(a);
        } else if let Some(i) = vars.iter().position(|v| here(&a) && *v == a.var) {
            then.push(Assign { at: (k + 2 + i) as u32, value: Value(f.num_values + i as u32), ..a });
        } else if at == k + 1 {
            now.push(a);
        } else {
            then.push(Assign { at: a.at + n as u32, ..a });
        }
    }
    now.extend(then);
    now.sort_by_key(|a| (a.block.0, a.at));
    f.assigns = now;
    let b = &mut f.blocks[bi];
    for i in 0..n {
        b.insts.insert(k + 1 + i, Insn::Lit(Value(f.num_values + i as u32), v));
        if !b.lines.is_empty() {
            let l = b.lines[k];
            b.lines.insert(k + 1 + i, l);
        }
    }
    f.num_values += n as u32;
}

/// No assignment takes an object from a variable: each is assigned one value but for the literals it starts with.
fn once_each(f: &Func<Insn>) -> bool {
    let lit = literals(f);
    let mut has: Vec<u32> = Vec::new();
    // (they are in the order of the blocks, and the entry runs once)
    f.assigns.iter().all(|a| {
        let first = !has.contains(&a.var);
        if lit[a.value.index()] {
            a.block.index() == 0 && first
        } else {
            has.push(a.var);
            first
        }
    })
}

/// `Func::clears`; and a value of its own for a variable whose value is written again while it has it.
pub fn find_clears(f: &mut Func<Insn>) {
    let lit = literals(f);
    if f.assigns.iter().all(|a| lit[a.value.index()]) {
        return;
    }
    let mut live = crate::code::live_values(f);
    loop {
        let new = forced(f, &live);
        if new.is_empty() {
            let mut at = overwritten(f, &live);
            if at.is_empty() {
                break;
            }
            // (from the end: the places before stay what they are)
            at.reverse();
            at.into_iter().for_each(|x| split(f, x));
        }
        f.clears.extend(new);
        live = crate::code::live_values(f);
    }
    if once_each(f) {
        if cfg!(debug_assertions) && let Some(h) = Held::new(f, &live) {
            h.walk_all(&|i| i.def(), &mut |_, gone, _| assert!(gone.is_empty(), "{}: a variable is assigned more than once", f.name));
        }
        return;
    }
    // `a = b = nil`: a literal of its own for each, as it is to take the place of what each had.
    let lit = literals(f);
    let mut more: Vec<(usize, usize)> = Vec::new();
    if let Some(h) = Held::new(f, &live) {
        for (bi, b) in f.blocks.iter().enumerate() {
            h.walk(bi, &|i| i.def(), &mut |at, gone, _| {
                if let At::Def(d) = at && lit[d] && gone.len() > 1 {
                    let k = b.insts.iter().position(|i| i.def() == Some(Value(d as u32))).expect("a literal is an instruction");
                    more.push((bi, k));
                }
            });
        }
    }
    let changed = !more.is_empty();
    // (from the end: the places before stay what they are)
    more.into_iter().rev().for_each(|(bi, k)| own_literals(f, bi, k));
    if changed {
        live = crate::code::live_values(f);
    }
    let lit = literals(f);
    let mut found = Vec::new();
    if let Some(h) = Held::new(f, &live) {
        h.walk_all(&|i| i.def(), &mut |at, gone, _| {
            if let At::Def(d) = at && lit[d] && !gone.is_empty() {
                found.push(Value(d as u32));
            }
        });
    }
    f.clears.extend(found);
}

/// `LowerMap::named`: the values that a variable has, and `Func::clears`.
pub fn named_values(f: &Func<Insn>) -> Vec<bool> {
    if f.assigns.is_empty() {
        return Vec::new();
    }
    let lit = literals(f);
    let mut v = vec![false; f.num_values as usize];
    f.assigns.iter().filter(|a| !lit[a.value.index()]).for_each(|a| v[a.value.index()] = true);
    f.clears.iter().for_each(|c| v[c.index()] = true);
    v
}

/// The assignments that are not where the value is made (`x = begin; f; ensure; g; end`): they read it there, or it may be
/// gone by then.  By (block, instruction).
pub fn reads(f: &Func<Insn>) -> HashMap<(usize, usize), Vec<Value>> {
    let mut m: HashMap<(usize, usize), Vec<Value>> = HashMap::default();
    if f.assigns.is_empty() {
        return m;
    }
    let lit = literals(f);
    let made = made_by_try(f);
    for a in f.assigns.iter().filter(|a| !lit[a.value.index()] && !at_def(f, &made, a)) {
        m.entry((a.block.index(), a.at as usize)).or_default().push(a.value);
    }
    m
}

/// By point: the values that wait for one of `reads`.
fn waiting(f: &Func<Insn>) -> HashMap<(usize, usize), Vec<Value>> {
    let at = reads(f);
    let mut found = HashMap::default();
    if at.is_empty() {
        return found;
    }
    let mut into: Vec<BitSet> = vec![BitSet::new(f.num_values as usize); f.blocks.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for (bi, b) in f.blocks.iter().enumerate().rev() {
            let mut now = BitSet::new(f.num_values as usize);
            b.term.edges().iter().for_each(|e| _ = now.union_with(&into[e.block.index()]));
            if let Term::Try { inst, .. } = &b.term {
                inst.def().inspect(|d| now.remove(d.index()));
            }
            for k in (0..=b.insts.len()).rev() {
                if let Some(d) = b.insts.get(k).and_then(|i| i.def()) {
                    now.remove(d.index());
                }
                at.get(&(bi, k)).into_iter().flatten().for_each(|v| now.insert(v.index()));
                if now.iter().next().is_some() {
                    found.insert((bi, k), now.iter().map(|v| Value(v as u32)).collect());
                }
            }
            b.params.iter().for_each(|p| now.remove(p.index()));
            changed |= into[bi].union_with(&now);
        }
    }
    found
}

/// By block: the value of the `Try` that leads to it.
fn made_by_try(f: &Func<Insn>) -> Vec<usize> {
    let mut m = vec![usize::MAX; f.blocks.len()];
    for b in &f.blocks {
        if let Term::Try { inst, to } = &b.term
            && let Some(d) = inst.def()
        {
            m[to[0].block.index()] = d.index();
        }
    }
    m
}

/// Is it an assignment of the value just written?
fn at_def(f: &Func<Insn>, made: &[usize], a: &Assign) -> bool {
    let b = &f.blocks[a.block.index()];
    match a.at {
        0 => b.params.contains(&a.value) || made[a.block.index()] == a.value.index(),
        k => b.insts[k as usize - 1].def() == Some(a.value),
    }
}

/// `at_points`: why there is no value for it.
pub const ONE_WAY: &str = "a variable has an object on one way only";

/// For a callee in line, whose frame an exit makes from values: what its variables have before instruction `.1` of
/// block `.0`, for those `wanted` and the values to `keep` (that have a register and may be references).  Err: a variable that has an object on one way there only, or
/// from the turn before: no value says it.
pub fn at_points(f: &Func<Insn>, live: &[bool], keep: &dyn Fn(usize) -> bool, wanted: &HashSet<(usize, usize)>) -> Result<HashMap<(usize, usize), Vec<Value>>, String> {
    let mut found = HashMap::default();
    let Some(h) = Held::new(f, live) else { return Ok(found) };
    let cfg = bassan::Cfg::new(f);
    let mut def = vec![(0usize, 0usize); f.num_values as usize];
    for (bi, b) in f.blocks.iter().enumerate() {
        b.params.iter().for_each(|p| def[p.index()] = (bi, 0));
        b.insts.iter().enumerate().filter_map(|(i, x)| x.def().map(|d| (i, d))).for_each(|(i, d)| def[d.index()] = (bi, i + 1));
        if let Term::Try { inst, to } = &b.term {
            inst.def().inspect(|d| def[d.index()] = (to[0].block.index(), 0));
        }
    }
    let wait = waiting(f);
    let mut bad = false;
    h.walk_all(&|i| i.def(), &mut |at, _, after| {
        let At::Point(bi, i) = at else { return };
        if !wanted.contains(&(bi, i)) {
            return;
        }
        let mut vals: Vec<Value> = wait.get(&(bi, i)).into_iter().flatten().copied().filter(|v| keep(v.index())).collect();
        for v in h.values(after).filter(|&v| keep(v)) {
            let (db, di) = def[v];
            bad |= if db == bi { di > i } else { !cfg.dominates(Block(db as u32), Block(bi as u32)) };
            if !vals.contains(&Value(v as u32)) {
                vals.push(Value(v as u32));
            }
        }
        if !vals.is_empty() {
            found.insert((bi, i), vals);
        }
    });
    if bad { Err(ONE_WAY.to_string()) } else { Ok(found) }
}

/// `f` with a parameter wherever a variable has another value by each way, for `at_points`: in the interpreter's frame each
/// of the values is in its register, but one value has to say it here.  Only for a callee in line (its own body and the
/// interpreter do without the copies).  With the registers of the values.
pub fn joined(f: &Func<Insn>, map: &LowerMap) -> Option<(Func<Insn>, LowerMap)> {
    let (mut f, mut reg) = (f.clone(), map.reg.clone());
    let cfg = bassan::Cfg::new(&f);
    let nothing = *f.blocks[0].params.first()?;
    let mut made: Vec<(usize, u32, Value)> = Vec::new();
    loop {
        let live = crate::code::live_values(&f);
        let h = Held::new(&f, &live)?;
        let mut def = vec![0usize; f.num_values as usize];
        for (bi, b) in f.blocks.iter().enumerate() {
            b.params.iter().copied().chain(b.insts.iter().filter_map(|i| i.def())).for_each(|d| def[d.index()] = bi);
        }
        let mut new: Vec<(usize, u32, u32)> = Vec::new();
        for (bi, b) in cfg.rpo.iter().map(|b| b.index()).filter(|&bi| bi != 0).map(|bi| (bi, &h.into[bi])) {
            for (&var, ps) in &h.of_var {
                let vals: Vec<usize> = ps.iter().filter(|&&p| b.contains(p)).map(|&p| h.value(p)).filter(|&v| reg[v] != crate::code::NO_REG).collect();
                // (a value of this block itself is one from the turn before)
                let good = vals.len() < 2 && vals.iter().all(|&v| def[v] != bi && cfg.dominates(Block(def[v] as u32), Block(bi as u32)));
                if good || made.iter().any(|m| (m.0, m.1) == (bi, var)) {
                    continue;
                }
                let taken = |r: u32| new.iter().any(|n| (n.0, n.2) == (bi, r)) || made.iter().any(|m| m.0 == bi && reg[m.2.index()] == r);
                new.push((bi, var, vals.iter().map(|&v| reg[v]).find(|&r| !taken(r))?));
            }
            // (what it changes may be what is wrong in the blocks after it)
            if !new.is_empty() {
                break;
            }
        }
        if new.is_empty() {
            let outs: Vec<BitSet> = (0..f.blocks.len()).map(|bi| h.out(bi)).collect();
            let has = |b: usize, var: u32| h.of_var[&var].iter().filter(|&&p| outs[b].contains(p)).map(|&p| Value(h.value(p) as u32)).find(|v| reg[v.index()] != crate::code::NO_REG).unwrap_or(nothing);
            let mut args: Vec<Vec<Vec<Value>>> = Vec::new();
            for (bi, b) in f.blocks.iter().enumerate() {
                args.push(b.term.edges().iter().map(|e| e.args.get(&f.pool).iter().copied().chain(made.iter().filter(|m| m.0 == e.block.index()).map(|m| has(bi, m.1))).collect()).collect());
            }
            for (b, args) in f.blocks.iter_mut().zip(args) {
                let edges: &mut [Edge] = match &mut b.term {
                    Term::Jump(e) => std::slice::from_mut(e),
                    Term::Branch { to, .. } | Term::BranchNil { to, .. } => to,
                    Term::Try { .. } => return None,
                    Term::Return(_) | Term::Unreachable => &mut [],
                };
                for (e, a) in edges.iter_mut().zip(args) {
                    e.args = bassan::ArgList { start: f.pool.len() as u32, len: a.len() as u32 };
                    f.pool.extend(a);
                }
            }
            let mut named = map.named.clone();
            named.resize(reg.len(), true);
            return Some((f, LowerMap { reg, inst_base: map.inst_base.clone(), inst_pc: map.inst_pc.clone(), named, loop_heads: map.loop_heads.clone() }));
        }
        if made.len() + new.len() > 32 {
            return None;
        }
        for (bi, var, r) in new {
            let p = Value(f.num_values);
            f.num_values += 1;
            reg.resize(p.index(), crate::code::NO_REG);
            reg.push(r);
            f.blocks[bi].params.push(p);
            f.clears.push(p);
            let at = f.assigns.partition_point(|a| a.block.index() < bi);
            f.assigns.insert(at, Assign { block: Block(bi as u32), at: 0, var, value: p });
            made.push((bi, var, p));
        }
    }
}
