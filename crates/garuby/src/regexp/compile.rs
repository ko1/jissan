//! The tree → a program for exec.rs.  Which repeats are written out and which are counted, where an empty
//! turn is looked for and what is memoized are Onigmo's choices (they show in the captures and in
//! `Regexp.linear_time?`); runs of one set, alternatives chosen by the next byte and what a search looks
//! for first are ours.

use super::class::{CClass, code_len, is_ctype};
use super::parse::*;
use super::tree::{self, Mem};
use super::uni;
use crate::enc::Enc;

pub const NONE: u32 = !0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Byte(u8),
    /// `lits[a..a + n]`
    Lit(u32, u32),
    /// The same, folded: the text matches in any case.
    Fold(u32, u32),
    Set(u32),
    Run(u32),
    Jmp(u32),
    /// Try what follows, then the other.
    Push(u32),
    /// `Push` by the next byte: a table (`tables`) of what can match (`THIS`, `REST`).
    Branch(u32, u32),
    MemStart(u32),
    /// In a counted repeat: the old start comes back, but `NullEndMem` does not look at it.
    MemStartQuiet(u32),
    MemStartPush(u32),
    MemEnd(u32),
    MemEndPush(u32),
    MemEndRec(u32),
    MemEndPushRec(u32),
    Keep,
    Backref(u32),
    RepStart(u32),
    RepInc(u32),
    NullStart(u32),
    /// The turn was empty: skips the op after it.
    NullEnd(u32),
    NullEndMem(u32),
    NullEndRec(u32),
    Ahead,
    AheadEnd,
    /// `(?!`: on failure of what follows, go on there.
    AheadNot(u32),
    NotEnd,
    Atomic,
    AtomicEnd,
    /// Back by that many characters.
    Behind(u32),
    BehindNot(u32, u32),
    AbsentPos,
    Absent(u32),
    AbsentEnd,
    Call(u32),
    Return,
    /// Has the group matched?  Else go there.
    Cond(u32, u32),
    BeginBuf,
    EndBuf,
    SemiEndBuf,
    BeginLine,
    EndLine,
    BeginPos,
    /// By the set of word characters.
    WordBound(u32),
    NotWordBound(u32),
    Fail,
    End,
}

/// In a table of `Branch`, by byte (256: the end of the text).
pub const THIS: u8 = 1;
pub const REST: u8 = 2;
pub type Table = Box<[u8; 257]>;

/// A set of characters.
#[derive(Clone, PartialEq, Debug)]
pub struct Set {
    /// By the first byte; all there is to know if `bytes`.
    pub first: Box<[bool; 256]>,
    /// A character is in it if its first byte is, and a run of it is a run of such bytes.
    pub bytes: bool,
    /// `first` is right for ASCII characters.
    pub ascii: bool,
    /// The characters that are not ASCII (or not `ascii`).
    pub wide: Vec<(u32, u32)>,
    /// A byte that is part of no character is in it.
    pub raw: bool,
    /// All bytes but this one.
    pub but: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Greedy,
    Lazy,
    Possessive,
}

/// `[..]{min,max}`
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub set: u32,
    pub min: u32,
    pub max: u32,
    pub mode: Mode,
    /// What comes after starts with this byte.
    pub next: Option<u8>,
}

#[derive(Clone, Copy, Debug)]
pub struct Rep {
    pub lo: u32,
    pub up: u32,
    pub greedy: bool,
    pub body: u32,
    pub end: u32,
    /// Its counter is to be looked for on the stack (there are calls).
    pub search: bool,
    /// Its points for the memo: the first, how many there are in a turn.
    pub base: u64,
    pub inner: u64,
}

#[derive(Clone, Debug)]
pub struct Ref {
    /// The last first.
    pub nums: Vec<u32>,
    pub fold: bool,
    pub level: Option<i32>,
}

/// A place whose failure can be remembered.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    /// Among all, or in a turn of `rep`.
    pub at: u64,
    pub rep: u32,
    /// In a look-around: > 0; in an atomic group: < 0.
    pub nest: i32,
    /// The op that ends the innermost of those.
    pub done: u32,
    /// The loops around it whose turn must not be empty (`null_ids`, the outermost first): from, how many.
    /// What follows depends on whether their turns began at this very place, so there are places for 0 to all of
    /// them: a turn of an inner loop does not begin before that of an outer one, so it is the inner ones that did.
    pub nulls: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    Any,
    /// At the start of the text only.
    Text,
    /// Where the search starts only.
    Pos,
    /// At the start of a line only.
    Line,
    /// `.*`: if it fails at a place it does up to the end of the line.
    DotStar,
}

#[derive(Debug)]
pub struct Prog {
    pub ops: Vec<Op>,
    pub lits: Vec<u8>,
    pub sets: Vec<Set>,
    pub runs: Vec<Run>,
    pub reps: Vec<Rep>,
    pub refs: Vec<Ref>,
    pub tables: Vec<Table>,
    pub nulls: u32,
    pub null_ids: Vec<u32>,
    /// By loop: its turn is not empty either if a group in it changed.
    pub null_mem: Vec<bool>,
    /// The groups in counted loops that such a turn leaves early: what they are decides about turns to come, so it is
    /// in the key of what is remembered (`Matcher::states`).
    pub state_groups: Vec<u32>,
    /// Groups, the whole match (0) included.
    pub ncap: usize,
    pub names: Vec<(String, Vec<usize>)>,
    pub enc: Enc,
    /// The groups are not only for the result.
    pub needs_mem: bool,
    pub calls: bool,
    /// Can fail only once at each place: `Regexp.linear_time?`.
    pub linear: bool,
    /// By op; empty if nothing is memoized.
    pub points: Vec<Point>,
    pub point_of: Vec<u32>,
    pub npoints: u64,
    // What a search looks for.
    pub start: Start,
    /// A match starts with these bytes.
    pub prefix: Vec<u8>,
    /// All of the pattern is `prefix`.
    pub literal: bool,
    pub first: Option<Box<[bool; 256]>>,
    /// These bytes are in every match.
    pub must: Vec<u8>,
    /// If there are none: a byte of this set is.
    pub must_set: Option<Box<[bool; 256]>>,
    pub min: usize,
    pub warnings: Vec<(String, bool)>,
}

/// What can be at the start: bytes, or nothing.
#[derive(Clone, Copy)]
struct First {
    set: [u64; 4],
    null: bool,
}
const ALL: [u64; 4] = [!0; 4];

struct Comp<'a> {
    t: &'a mut Tree,
    m: Mem,
    p: Prog,
    /// Onigmo's size of each node's program, and `first`, where known.
    len: Vec<Option<usize>>,
    firsts: Vec<Option<First>>,
    group_at: Vec<u32>,
    cur_rep: u32,
    inner: u64,
    nest: i32,
    /// The loops with an empty check around, those outside of a look-around not (it does not know of them).
    around: Vec<u32>,
    /// In a look-behind in such a loop: its places are before the one where the loop is, so nothing says whether a turn
    /// began there, and none is remembered.
    behind: bool,
}

/// A pattern that is wrong: the message, and what it was warned of before.
#[derive(Default)]
pub struct Bad {
    pub msg: String,
    pub warnings: Vec<(String, bool)>,
}
impl From<String> for Bad {
    fn from(msg: String) -> Bad { Bad { msg, warnings: Vec::new() } }
}

pub fn compile_pattern(src: &[u8], e: Enc, flags: u8) -> Result<Prog, Bad> {
    let mut warnings = Vec::new();
    compile_to(src, e, flags, &mut warnings).map_err(|msg| Bad { msg, warnings })
}

fn compile_to(src: &[u8], e: Enc, flags: u8, told: &mut Vec<(String, bool)>) -> PResult<Prog> {
    let mut t = parse(src, e, flags, told)?;
    let m = tree::setup(&mut t, flags)?;
    let warnings = std::mem::take(told);
    let names = t.names.iter().map(|(n, v)| (String::from_utf8_lossy(n).into_owned(), v.clone())).collect();
    let root = t.root;
    let n = t.nodes.len();
    let groups = t.mem.len();
    let p = Prog {
        ops: Vec::new(), lits: Vec::new(), sets: Vec::new(), runs: Vec::new(), reps: Vec::new(), refs: Vec::new(), tables: Vec::new(), nulls: 0, null_ids: Vec::new(), null_mem: Vec::new(), state_groups: Vec::new(),
        ncap: groups, names, enc: e, needs_mem: false, calls: t.num_call > 0, linear: true, points: Vec::new(), point_of: Vec::new(), npoints: 0,
        start: Start::Any, prefix: Vec::new(), literal: false, first: None, must: Vec::new(), must_set: None, min: 0, warnings,
    };
    let mut c = Comp { t: &mut t, m, p, len: vec![None; n], firsts: vec![None; n], group_at: vec![NONE; groups], cur_rep: NONE, inner: 0, nest: 0, around: Vec::new(), behind: false };
    let opt = (flags & 7) as u32;
    c.size(root, opt)?;
    c.node(root, opt)?;
    c.op(Op::End);
    c.fix_calls();
    c.search_info(root, opt);
    if !c.p.linear || c.p.npoints > 1 << 40 || c.p.npoints == 0 {
        c.p.points.clear();
        c.p.point_of.clear();
    } else {
        c.p.point_of.resize(c.p.ops.len(), NONE);
    }
    Ok(c.p)
}

const TOO_BIG: &str = "too big compiled program";
const MAX_SIZE: usize = i32::MAX as usize / 4;
/// (Onigmo's sizes of a jump and of the numbers in its ops.)
const JUMP: usize = 5;
const NUM: usize = 2;

impl Comp<'_> {
    fn op(&mut self, o: Op) -> u32 {
        self.p.ops.push(o);
        self.p.ops.len() as u32 - 1
    }
    fn here(&self) -> u32 { self.p.ops.len() as u32 }

    /// `op` may fail and be tried again at the same place.
    fn point(&mut self, op: u32) {
        if self.behind {
            return;
        }
        let at = if self.cur_rep == NONE { &mut self.p.npoints } else { &mut self.inner };
        let p = Point { at: *at, rep: self.cur_rep, nest: self.nest, done: NONE, nulls: (self.p.null_ids.len() as u32, self.around.len() as u32) };
        *at += 1 + self.around.len() as u64;
        self.p.null_ids.extend(&self.around);
        self.p.points.push(p);
        self.p.point_of.resize(op as usize, NONE);
        self.p.point_of.push(self.p.points.len() as u32 - 1);
    }

    /// Onigmo's `compile_length_tree`.
    fn size(&mut self, i: Id, opt: u32) -> PResult<usize> {
        if let Some(Some(n)) = self.len.get(i as usize) {
            return Ok(*n);
        }
        let n = match self.t.at(i).clone() {
            Node::List(v) => {
                let mut n = 0;
                for k in v {
                    n += self.size(k, opt)?;
                    if n > MAX_SIZE {
                        return fail(TOO_BIG);
                    }
                }
                n
            }
            Node::Alt(v) => {
                let mut n = (v.len() - 1) * 2 * JUMP;
                for k in v {
                    n += self.size(k, opt)?;
                    if n > MAX_SIZE {
                        return fail(TOO_BIG);
                    }
                }
                n
            }
            Node::Str { s, raw, fold } => {
                if s.is_empty() {
                    0
                } else {
                    let part = |mb: usize, bytes: usize| {
                        let k = bytes.div_ceil(mb);
                        1 + bytes + if fold { if k > 1 { 4 } else { 0 } } else { match mb {
                            1 => if k > 5 { 4 } else { 0 },
                            2 => if k > 3 { 4 } else { 0 },
                            3 => 4,
                            _ => 8,
                        } }
                    };
                    if raw {
                        part(1, s.len())
                    } else {
                        let e = self.t.enc;
                        let (mut n, mut p) = (0, 0);
                        let mut run = (0, 0);
                        while p < s.len() {
                            let k = e.step(&s[p..]);
                            if run.0 != 0 && run.0 != k && !fold {
                                n += part(run.0, run.1);
                                run = (0, 0);
                            }
                            if run.0 == 0 {
                                run.0 = k;
                            }
                            run.1 += k;
                            p += k;
                        }
                        n + part(run.0, run.1)
                    }
                }
            }
            Node::Class(c) => match &c.mb {
                None => 33,
                Some(v) => (if self.t.enc.min_len() > 1 || c.no_bits() { 1 } else { 33 }) + 4 + 4 + 8 * v.len(),
            },
            Node::Word { .. } | Node::Any => 1,
            Node::Backref { nums, level, .. } => {
                if level.is_some() {
                    1 + 4 + 4 + 4 + NUM * nums.len()
                } else if nums.len() == 1 {
                    if opt & IGNORECASE == 0 && nums[0] <= 2 { 1 } else { 1 + NUM }
                } else {
                    1 + 4 + NUM * nums.len()
                }
            }
            Node::Call { .. } => JUMP,
            Node::Quant { of, lo, up, greedy, empty, referred, next, .. } => {
                let n = self.size(of, opt)?;
                let body = n + if empty != Empty::No { 2 * (1 + NUM) } else { 0 };
                let (lo_, up_) = (lo as usize, up as usize);
                if matches!(self.t.at(of), Node::Any) && greedy && up == INF {
                    1 + next.is_some() as usize + n * lo_
                } else {
                    match how(n, lo, up, greedy, referred) {
                        How::Star(copies) => (if copies { n * lo_ } else { JUMP }) + JUMP + (greedy && next.is_some()) as usize + body + JUMP,
                        How::Skip => JUMP + n,
                        How::Nothing => 0,
                        How::Copies => n * lo_ + (JUMP + n) * (up_ - lo_),
                        How::Lazy => 2 * JUMP + n,
                        How::Count => 1 + NUM + body + 1 + 4 + NUM,
                    }
                }
            }
            Node::Enclose { of, kind, st } => {
                let o = if let Enclose::Option(o) = kind { o } else { opt };
                let n = self.size(of, o)?;
                match kind {
                    Enclose::Option(_) => n,
                    Enclose::Memory(_) => 2 * (1 + NUM) + n + if st.called { 2 * JUMP + 1 } else { 0 },
                    Enclose::Atomic => n + 2,
                    // (the size of the alternatives has the jump and a push)
                    Enclose::Condition(..) => {
                        if !matches!(self.t.at(of), Node::Alt(v) if v.len() == 2) {
                            return fail("invalid conditional pattern");
                        }
                        1 + NUM + 4 + n - JUMP
                    }
                    Enclose::Absent => n + 1 + JUMP + 1,
                }
            }
            Node::Anchor { of, kind, .. } => {
                let n = of.map_or(Ok(0), |o| self.size(o, opt))?;
                match kind {
                    Anchor::Ahead => 2 + n,
                    Anchor::AheadNot => JUMP + n + 1,
                    Anchor::Behind => JUMP + n,
                    Anchor::BehindNot => 1 + 4 + 4 + n + 1,
                    _ => 1,
                }
            }
        };
        if n > MAX_SIZE {
            return fail(TOO_BIG);
        }
        if self.len.len() <= i as usize {
            self.len.resize(i as usize + 1, None);
        }
        self.len[i as usize] = Some(n);
        Ok(n)
    }

    fn lit(&mut self, s: &[u8], fold: bool) {
        match s {
            [] => {}
            [b] if !fold || !b.is_ascii_alphabetic() && *b < 0x80 => {
                self.op(Op::Byte(*b));
            }
            _ => {
                let at = self.p.lits.len() as u32;
                self.p.lits.extend_from_slice(s);
                self.op(if fold { Op::Fold(at, s.len() as u32) } else { Op::Lit(at, s.len() as u32) });
            }
        }
    }

    fn set(&mut self, s: Set) -> u32 {
        if let Some(i) = self.p.sets.iter().position(|x| *x == s) {
            return i as u32;
        }
        self.p.sets.push(s);
        self.p.sets.len() as u32 - 1
    }

    /// The set of a node that is one character.
    fn one_char(&self, i: Id, opt: u32) -> Option<Set> {
        let e = self.t.enc;
        match self.t.at(i) {
            Node::Class(c) => Some(class_set(e, c)),
            Node::Word { not, ascii } => Some(word_set(e, *not, *ascii)),
            Node::Any => Some(any_set(e, opt & MULTILINE != 0)),
            Node::Str { s, fold, .. } => {
                let (c, n) = e.char_at(s)?;
                let c = u32::try_from(c).ok()?;
                if n != s.len() {
                    return None;
                }
                let mut cs = vec![c];
                if *fold {
                    if e.unicode() {
                        cs.extend(uni::folds().unfold(c));
                    } else if c < 0x80 {
                        cs.push((c as u8).to_ascii_uppercase() as u32);
                    }
                }
                cs.sort_unstable();
                Some(make_set(e, |c| cs.contains(&c), cs.iter().filter(|&&c| c >= 0x80).map(|&c| (c, c)).collect(), false))
            }
            _ => None,
        }
    }

    fn node(&mut self, i: Id, opt: u32) -> PResult<()> {
        match self.t.at(i).clone() {
            Node::List(v) => {
                for k in v {
                    self.node(k, opt)?;
                }
            }
            Node::Alt(v) => self.alts(&v, opt)?,
            Node::Str { s, fold, .. } => self.lit(&s, fold),
            Node::Class(_) | Node::Word { .. } | Node::Any => {
                let s = self.one_char(i, opt).expect("a character");
                let s = self.set(s);
                self.op(Op::Set(s));
            }
            Node::Backref { nums, level, .. } => {
                self.p.linear = false;
                self.p.needs_mem = true;
                self.p.refs.push(Ref { nums: nums.iter().rev().map(|&n| n as u32).collect(), fold: opt & IGNORECASE != 0, level });
                self.op(Op::Backref(self.p.refs.len() as u32 - 1));
            }
            Node::Call { num, .. } => {
                self.p.linear = false;
                self.p.needs_mem = true;
                self.op(Op::Call(num as u32));
            }
            Node::Quant { .. } => self.quant(i, opt, false)?,
            Node::Enclose { of, kind, st } => match kind {
                Enclose::Option(o) => self.node(of, o)?,
                Enclose::Memory(n) => self.group(of, n as u32, st, opt)?,
                Enclose::Atomic => {
                    if self.nest != 0 {
                        self.p.linear = false;
                    }
                    if matches!(*self.t.at(of), Node::Quant { greedy: true, of: x, up, .. } if up > 0 && self.one_char(x, opt).is_some()) {
                        return self.quant(of, opt, true);
                    }
                    self.op(Op::Atomic);
                    self.nested(-1, of, opt, Op::AtomicEnd)?;
                }
                Enclose::Condition(n, _) => {
                    self.p.linear = false;
                    self.p.needs_mem = true;
                    let Node::Alt(v) = self.t.at(of).clone() else { return fail("internal parser error (bug)") };
                    let c = self.op(Op::Cond(n as u32, 0));
                    self.node(v[0], opt)?;
                    let j = self.op(Op::Jmp(0));
                    self.p.ops[c as usize] = Op::Cond(n as u32, self.here());
                    self.node(v[1], opt)?;
                    self.p.ops[j as usize] = Op::Jmp(self.here());
                }
                Enclose::Absent => {
                    self.p.linear = false;
                    self.op(Op::AbsentPos);
                    let a = self.op(Op::Absent(0));
                    self.node(of, opt)?;
                    self.op(Op::AbsentEnd);
                    self.p.ops[a as usize] = Op::Absent(self.here());
                }
            },
            Node::Anchor { kind, of, chars } => self.anchor(kind, of, chars, opt)?,
        }
        Ok(())
    }

    /// `of` in a look-around or an atomic group, up to its `end`.
    fn nested(&mut self, nest: i32, of: Id, opt: u32, end: Op) -> PResult<()> {
        let outer = std::mem::replace(&mut self.nest, nest);
        let from = self.p.points.len();
        let around = if nest > 0 { std::mem::take(&mut self.around) } else { self.around.clone() };
        self.node(of, opt)?;
        self.around = around;
        let done = self.op(end);
        self.p.points[from..].iter_mut().filter(|p| p.done == NONE).for_each(|p| p.done = done);
        self.nest = outer;
        Ok(())
    }

    fn anchor(&mut self, kind: Anchor, of: Option<Id>, chars: i32, opt: u32) -> PResult<()> {
        let e = self.t.enc;
        if matches!(kind, Anchor::Ahead | Anchor::AheadNot | Anchor::BehindNot) && self.nest < 0 {
            self.p.linear = false;
        }
        let nest = self.nest.max(0) + 1;
        match kind {
            Anchor::Ahead => {
                self.op(Op::Ahead);
                self.nested(nest, of.unwrap(), opt, Op::AheadEnd)?;
            }
            Anchor::AheadNot | Anchor::BehindNot => {
                let a = self.op(Op::Fail);
                self.nested(nest, of.unwrap(), opt, Op::NotEnd)?;
                let to = self.here();
                self.p.ops[a as usize] = if kind == Anchor::AheadNot { Op::AheadNot(to) } else { Op::BehindNot(to, chars as u32) };
            }
            Anchor::Behind => {
                self.op(Op::Behind(chars as u32));
                let was = self.behind;
                self.behind |= !self.around.is_empty();
                self.node(of.unwrap(), opt)?;
                self.behind = was;
            }
            Anchor::WordBound(a) | Anchor::NotWordBound(a) => {
                let s = self.set(word_set(e, false, a));
                self.op(if matches!(kind, Anchor::WordBound(_)) { Op::WordBound(s) } else { Op::NotWordBound(s) });
            }
            Anchor::Keep => {
                // (what it does is not remembered)
                if self.nest != 0 {
                    self.p.npoints = u64::MAX >> 2;
                }
                self.op(Op::Keep);
            }
            _ => {
                self.op(match kind {
                    Anchor::BeginBuf => Op::BeginBuf,
                    Anchor::EndBuf => Op::EndBuf,
                    Anchor::SemiEndBuf => Op::SemiEndBuf,
                    Anchor::BeginLine => Op::BeginLine,
                    Anchor::EndLine => Op::EndLine,
                    _ => Op::BeginPos,
                });
            }
        }
        Ok(())
    }

    fn group(&mut self, of: Id, n: u32, st: State, opt: u32) -> PResult<()> {
        if self.nest != 0 {
            self.p.linear = false;
        }
        let mut jump = None;
        if st.called {
            self.p.linear = false;
            let at = self.op(Op::Call(n));
            jump = Some(self.op(Op::Jmp(0)));
            self.group_at[n as usize] = at + 2;
        }
        self.op(if self.m.start[n as usize] { Op::MemStartPush(n) } else if self.cur_rep != NONE { Op::MemStartQuiet(n) } else { Op::MemStart(n) });
        self.node(of, opt)?;
        self.op(match (self.m.end[n as usize], st.recursion) {
            (false, false) => Op::MemEnd(n),
            (true, false) => Op::MemEndPush(n),
            (false, true) => Op::MemEndRec(n),
            (true, true) => Op::MemEndPushRec(n),
        });
        if let Some(j) = jump {
            self.op(Op::Return);
            self.p.ops[j as usize] = Op::Jmp(self.here());
        }
        Ok(())
    }

    fn fix_calls(&mut self) {
        for o in &mut self.p.ops {
            if let Op::Call(n) = o {
                *n = self.group_at[*n as usize];
            }
        }
    }

    /// The op that tries what comes next and then what is elsewhere (`patch`), by the next byte if that helps.
    fn choice(&mut self, this: First, rest: First) -> u32 {
        let byte = |f: &First, b: usize| f.null || b < 256 && f.set[b >> 6] >> (b & 63) & 1 != 0;
        let i = if this.null && rest.null {
            self.op(Op::Push(0))
        } else {
            let t: Table = Box::new(std::array::from_fn(|b| byte(&this, b) as u8 * THIS | byte(&rest, b) as u8 * REST));
            let k = self.p.tables.iter().position(|x| *x == t).unwrap_or_else(|| { self.p.tables.push(t); self.p.tables.len() - 1 });
            self.op(Op::Branch(0, k as u32))
        };
        self.point(i);
        i
    }
    fn patch(&mut self, i: u32, to: u32) {
        match &mut self.p.ops[i as usize] {
            Op::Push(t) | Op::Branch(t, _) | Op::Jmp(t) => *t = to,
            _ => unreachable!(),
        }
    }

    fn alts(&mut self, v: &[Id], opt: u32) -> PResult<()> {
        let firsts: Vec<First> = v.iter().map(|&k| self.first(k, opt, 0)).collect();
        // (of all after each)
        let mut rests = firsts.clone();
        for n in (0..v.len() - 1).rev() {
            rests[n] = First { set: or(rests[n].set, rests[n + 1].set), null: rests[n].null || rests[n + 1].null };
        }
        let mut jumps = Vec::new();
        for (n, &k) in v.iter().enumerate() {
            if n + 1 == v.len() {
                self.node(k, opt)?;
                break;
            }
            let c = self.choice(firsts[n], rests[n + 1]);
            self.node(k, opt)?;
            jumps.push(self.op(Op::Jmp(0)));
            let to = self.here();
            self.patch(c, to);
        }
        let end = self.here();
        jumps.into_iter().for_each(|j| self.patch(j, end));
        Ok(())
    }

    fn quant(&mut self, i: Id, opt: u32, possessive: bool) -> PResult<()> {
        const ANY: First = First { set: ALL, null: true };
        let Node::Quant { of, lo, up, greedy, empty, referred, in_repeat, next } = *self.t.at(i) else { unreachable!() };
        let size = self.size(of, opt)?;
        let star_any = matches!(self.t.at(of), Node::Any) && greedy && up == INF;
        let how = if star_any { How::Star(true) } else { how(size, lo, up, greedy, referred) };
        if how == How::Count {
            // (counters in one another, or looked for on the stack, are not memoized)
            if self.cur_rep != NONE || self.p.calls || in_repeat {
                self.p.linear = false;
            }
            if self.p.reps.len() >= 32767 {
                return fail("too many range repeat");
            }
        }
        if up > 0 && !(how == How::Skip) && let Some(s) = self.one_char(of, opt) {
            let set = self.set(s);
            let mode = if possessive || lo == up { Mode::Possessive } else if greedy { Mode::Greedy } else { Mode::Lazy };
            self.p.runs.push(Run { set, min: lo, max: up, mode, next: if greedy { next } else { None } });
            let op = self.op(Op::Run(self.p.runs.len() as u32 - 1));
            if lo != up {
                self.point(op);
            }
            return Ok(());
        }
        let first = self.first(of, opt, 0);
        match how {
            How::Nothing => {}
            How::Skip => {
                let j = self.op(Op::Jmp(0));
                self.node(of, opt)?;
                let to = self.here();
                self.patch(j, to);
            }
            How::Star(copies) => {
                let mut enter = None;
                if copies {
                    for _ in 0..lo {
                        self.node(of, opt)?;
                    }
                } else {
                    enter = Some(self.op(Op::Jmp(0)));
                }
                if greedy {
                    let rest = next.map_or(ANY, |b| { let mut s = [0; 4]; s[b as usize >> 6] |= 1 << (b & 63); First { set: s, null: false } });
                    // (`rest` is by what follows; if this is the last of a group it is not known)
                    let top = self.choice(first, rest);
                    if let Some(j) = enter {
                        self.patch(j, top + 1);
                    }
                    self.empty_check(of, opt, empty)?;
                    self.op(Op::Jmp(top));
                    let to = self.here();
                    self.patch(top, to);
                } else {
                    let j = enter.is_none().then(|| self.op(Op::Jmp(0)));
                    let body = self.here();
                    if let Some(e) = enter {
                        self.patch(e, body);
                    }
                    self.empty_check(of, opt, empty)?;
                    let c = self.choice(ANY, ANY);
                    self.patch(c, body);
                    if let Some(j) = j {
                        self.patch(j, c);
                    }
                }
            }
            How::Copies => {
                for _ in 0..lo {
                    self.node(of, opt)?;
                }
                let mut cs = Vec::new();
                for _ in lo..up {
                    cs.push(self.choice(first, ANY));
                    self.node(of, opt)?;
                }
                let end = self.here();
                cs.into_iter().for_each(|c| self.patch(c, end));
            }
            How::Lazy => {
                let c = self.choice(ANY, first);
                let j = self.op(Op::Jmp(0));
                let to = self.here();
                self.patch(c, to);
                self.node(of, opt)?;
                let to = self.here();
                self.patch(j, to);
            }
            How::Count => {
                let id = self.p.reps.len() as u32;
                self.p.reps.push(Rep { lo, up, greedy, body: 0, end: 0, search: self.p.calls, base: 0, inner: 0 });
                let s = self.op(Op::RepStart(id));
                if lo == 0 {
                    self.point(s);
                }
                if empty > Empty::Yes {
                    self.groups_in(of);
                }
                let outer = (std::mem::replace(&mut self.cur_rep, id), std::mem::take(&mut self.inner));
                self.empty_check(of, opt, empty)?;
                let e = self.op(Op::RepInc(id));
                if lo < up {
                    self.point(e);
                }
                let inner = std::mem::replace(&mut self.inner, outer.1);
                self.cur_rep = outer.0;
                let turns = if up == INF { lo as u64 + 1 } else { up as u64 + 1 };
                let end = self.here();
                let base = self.p.npoints;
                let r = &mut self.p.reps[id as usize];
                (r.body, r.end, r.base, r.inner) = (s + 1, end, base, inner);
                self.p.npoints = self.p.npoints.saturating_add(inner.saturating_mul(turns));
            }
        }
        Ok(())
    }

    fn groups_in(&mut self, i: Id) {
        match self.t.at(i).clone() {
            Node::Enclose { of, kind, .. } => {
                if let Enclose::Memory(n) = kind && !self.p.state_groups.contains(&(n as u32)) {
                    self.p.state_groups.push(n as u32);
                }
                self.groups_in(of);
            }
            Node::Quant { of, .. } | Node::Anchor { of: Some(of), .. } => self.groups_in(of),
            Node::List(v) | Node::Alt(v) => v.into_iter().for_each(|k| self.groups_in(k)),
            _ => {}
        }
    }

    fn empty_check(&mut self, of: Id, opt: u32, empty: Empty) -> PResult<()> {
        if empty == Empty::No {
            return self.node(of, opt);
        }
        let id = self.p.nulls;
        self.p.nulls += 1;
        if self.p.nulls > 32767 {
            return fail("too many null check");
        }
        self.p.null_mem.push(empty > Empty::Yes);
        self.op(Op::NullStart(id));
        self.around.push(id);
        self.node(of, opt)?;
        self.around.pop();
        self.p.needs_mem |= empty > Empty::Yes;
        self.op(match empty {
            Empty::Mem => Op::NullEndMem(id),
            Empty::Rec => Op::NullEndRec(id),
            _ => Op::NullEnd(id),
        });
        Ok(())
    }

    /// What it can start with; more than that if it is not known.
    fn first(&mut self, i: Id, opt: u32, depth: u32) -> First {
        const ANY: First = First { set: ALL, null: true };
        let e = self.t.enc;
        if !e.ascii_compat() || depth > 200 {
            return ANY;
        }
        if let Some(Some(f)) = self.firsts.get(i as usize) {
            return *f;
        }
        let depth = depth + 1;
        let empty = First { set: [0; 4], null: true };
        let f = match self.t.at(i).clone() {
            Node::Str { s, .. } if s.is_empty() => empty,
            Node::Str { s, fold: false, .. } => bit(s[0]),
            Node::Str { s, .. } => {
                if e == Enc::UTF8 && let Some((c, _)) = e.char_at(&s).filter(|c| c.0 & crate::enc::RAW == 0) {
                    let mut f = First { set: [0; 4], null: false };
                    for c in uni::folds().heads(c as u32).chain([c as u32]) {
                        let mut b = Vec::new();
                        let _ = e.encode(c, &mut b);
                        b.first().into_iter().for_each(|&b| f.set = or(f.set, bit(b).set));
                    }
                    self.firsts.resize(self.firsts.len().max(i as usize + 1), None);
                    self.firsts[i as usize] = Some(f);
                    return f;
                }
                let b = s[0];
                let mut f = if b < 0x80 { bit(b) } else { First { set: [0; 4], null: false } };
                f.set = or(f.set, bit(b.to_ascii_uppercase()).set);
                if !e.single() {
                    // (other characters that fold to it)
                    f.set[2] = !0;
                    f.set[3] = !0;
                } else {
                    f.set = or(f.set, bit(b).set);
                }
                f
            }
            Node::Class(_) | Node::Word { .. } | Node::Any => {
                let s = self.one_char(i, opt).expect("a character");
                let mut f = First { set: [0; 4], null: false };
                (0..256).filter(|&b| s.first[b]).for_each(|b| f.set[b >> 6] |= 1 << (b & 63));
                f
            }
            Node::List(v) => {
                let mut f = empty;
                for k in v {
                    let g = self.first(k, opt, depth);
                    f = First { set: or(f.set, g.set), null: g.null };
                    if !f.null {
                        break;
                    }
                }
                f
            }
            Node::Alt(v) => v.into_iter().fold(First { set: [0; 4], null: false }, |f, k| {
                let g = self.first(k, opt, depth);
                First { set: or(f.set, g.set), null: f.null || g.null }
            }),
            Node::Quant { up: 0, .. } => empty,
            Node::Quant { of, lo, .. } => {
                let f = self.first(of, opt, depth);
                First { set: f.set, null: f.null || lo == 0 }
            }
            Node::Enclose { of, kind, .. } => match kind {
                Enclose::Option(o) => self.first(of, o, depth),
                Enclose::Memory(_) | Enclose::Atomic => self.first(of, opt, depth),
                _ => ANY,
            },
            Node::Backref { .. } | Node::Call { .. } => ANY,
            // (a look-behind goes back and does not come again to where it was: what it is of ends here)
            Node::Anchor { kind: Anchor::Behind, .. } => empty,
            Node::Anchor { .. } => empty,
        };
        if self.firsts.len() <= i as usize {
            self.firsts.resize(i as usize + 1, None);
        }
        self.firsts[i as usize] = Some(f);
        f
    }

    fn search_info(&mut self, root: Id, opt: u32) {
        let f = self.first(root, opt, 0);
        if !f.null && f.set != ALL {
            self.p.first = Some(Box::new(std::array::from_fn(|b| f.set[b >> 6] >> (b & 63) & 1 != 0)));
        }
        let mut prefix = Vec::new();
        self.p.literal = self.prefix(root, opt, &mut prefix);
        self.p.prefix = prefix;
        self.p.start = self.start(root, opt).unwrap_or(Start::Any);
        if self.p.start == Start::DotStar && (self.p.needs_mem || self.p.calls || self.p.ops.iter().any(|o| matches!(o, Op::Behind(_) | Op::BehindNot(..) | Op::WordBound(_) | Op::NotWordBound(_) | Op::Ahead | Op::AheadNot(_) | Op::BeginPos | Op::AbsentPos | Op::BeginBuf | Op::BeginLine))) {
            self.p.start = Start::Any;
        }
        self.p.min = self.min(root, 0);
        if !self.t.enc.ascii_compat() && matches!(self.p.start, Start::Line | Start::DotStar) {
            self.p.start = Start::Any;
        }
        let mut best = Vec::new();
        self.must(root, opt, &mut best);
        if best.len() > 1 || self.p.prefix.is_empty() {
            self.p.must = best;
        }
        if self.p.prefix.starts_with(&self.p.must) {
            self.p.must.clear();
        }
        if self.p.must.is_empty() && self.p.prefix.is_empty() && self.t.enc.ascii_compat() {
            let mut best = (200, None);
            self.must_set(root, opt, &mut best);
            self.p.must_set = best.1.map(|s| Box::new(std::array::from_fn(|b| s[b >> 6] >> (b & 63) & 1 != 0))).filter(|s| Some(s) != self.p.first.as_ref());
        }
    }

    /// Appends the bytes it starts with; true if that is all of it.
    fn prefix(&self, i: Id, opt: u32, out: &mut Vec<u8>) -> bool {
        match self.t.at(i) {
            Node::Str { s, fold: false, .. } => {
                out.extend_from_slice(s);
                true
            }
            Node::Str { s, .. } => s.is_empty(),
            Node::List(v) => v.iter().all(|&k| self.prefix(k, opt, out)),
            Node::Quant { of, lo, .. } if *lo > 0 => {
                self.prefix(*of, opt, out);
                false
            }
            Node::Enclose { of, kind: Enclose::Option(_) | Enclose::Atomic, .. } => self.prefix(*of, opt, out),
            Node::Enclose { of, kind: Enclose::Memory(_), .. } => {
                self.prefix(*of, opt, out);
                false
            }
            _ => false,
        }
    }

    fn start(&self, i: Id, opt: u32) -> Option<Start> {
        match self.t.at(i) {
            Node::Anchor { kind, .. } => match kind {
                Anchor::BeginBuf => Some(Start::Text),
                Anchor::BeginPos => Some(Start::Pos),
                Anchor::BeginLine => Some(Start::Line),
                _ => None,
            },
            Node::List(v) => self.start(v[0], opt),
            Node::Alt(v) => {
                let s = self.start(v[0], opt)?;
                (s != Start::DotStar && v[1..].iter().all(|&k| self.start(k, opt) == Some(s))).then_some(s)
            }
            Node::Enclose { of, kind: Enclose::Option(o), .. } => self.start(*of, *o),
            Node::Enclose { of, kind: Enclose::Memory(_), st } if !st.called => self.start(*of, opt),
            Node::Quant { of, lo: 0, up: INF, greedy: true, .. } if matches!(self.t.at(*of), Node::Any) => Some(Start::DotStar),
            _ => None,
        }
    }

    /// The fewest bytes it matches, or less.
    fn min(&self, i: Id, depth: u32) -> usize {
        if depth > 200 {
            return 0;
        }
        match self.t.at(i) {
            // (a character may fold to three)
            Node::Str { s, fold: true, .. } if !s.is_ascii() || self.t.enc.min_len() > 1 => self.t.enc.count(s).div_ceil(3) * self.t.enc.min_len(),
            Node::Str { s, .. } => s.len(),
            Node::Class(_) | Node::Word { .. } | Node::Any => 1,
            Node::List(v) => v.iter().fold(0, |n, &k| n.saturating_add(self.min(k, depth + 1))),
            Node::Alt(v) => v.iter().map(|&k| self.min(k, depth + 1)).min().unwrap_or(0),
            Node::Quant { of, lo, .. } if *lo > 0 => self.min(*of, depth + 1).saturating_mul(*lo as usize),
            Node::Enclose { of, kind, .. } if *kind != Enclose::Absent => self.min(*of, depth + 1),
            _ => 0,
        }
    }

    /// The smallest set of bytes that one is of in every match (the first of a character).
    fn must_set(&mut self, i: Id, opt: u32, best: &mut (u32, Option<[u64; 4]>)) {
        match self.t.at(i).clone() {
            Node::Str { .. } | Node::Class(_) | Node::Word { .. } | Node::Any => {
                let f = self.first(i, opt, 0);
                let n = f.set.iter().map(|x| x.count_ones()).sum();
                if !f.null && n < best.0 {
                    *best = (n, Some(f.set));
                }
            }
            Node::List(v) => v.into_iter().for_each(|k| self.must_set(k, opt, best)),
            // (one of what each of them must have)
            Node::Alt(v) => {
                let mut all = [0; 4];
                for k in v {
                    let mut one = (best.0, None);
                    self.must_set(k, opt, &mut one);
                    let Some(x) = one.1 else { return };
                    all = or(all, x);
                }
                let n = all.iter().map(|x| x.count_ones()).sum();
                if n < best.0 {
                    *best = (n, Some(all));
                }
            }
            Node::Quant { of, lo, .. } if lo > 0 => self.must_set(of, opt, best),
            Node::Enclose { of, kind: Enclose::Option(o), .. } => self.must_set(of, o, best),
            Node::Enclose { of, kind: Enclose::Memory(_) | Enclose::Atomic, .. } => self.must_set(of, opt, best),
            _ => {}
        }
    }

    /// The longest string that is in every match.
    fn must(&self, i: Id, opt: u32, best: &mut Vec<u8>) {
        match self.t.at(i) {
            Node::Str { s, fold: false, .. } if s.len() > best.len() => *best = s.clone(),
            // (`@` of /i: nothing folds to an ASCII character that is not a letter; in Shift_JIS a second byte may be one)
            Node::Str { s, fold: true, .. } if matches!(self.t.enc, Enc::UTF8 | Enc::US_ASCII | Enc::BINARY) => {
                for x in s.split(|b| !b.is_ascii() || b.is_ascii_alphabetic()) {
                    if x.len() > best.len() {
                        *best = x.to_vec();
                    }
                }
            }
            Node::List(v) => v.iter().for_each(|&k| self.must(k, opt, best)),
            Node::Quant { of, lo, .. } if *lo > 0 => self.must(*of, opt, best),
            Node::Enclose { of, kind: Enclose::Option(_) | Enclose::Memory(_) | Enclose::Atomic, .. } => self.must(*of, opt, best),
            _ => {}
        }
    }
}

fn or(a: [u64; 4], b: [u64; 4]) -> [u64; 4] { std::array::from_fn(|i| a[i] | b[i]) }
fn bit(b: u8) -> First {
    let mut s = [0; 4];
    s[b as usize >> 6] = 1 << (b & 63);
    First { set: s, null: false }
}

/// How Onigmo compiles a repeat of a program of `n` bytes.
#[derive(PartialEq, Clone, Copy)]
enum How {
    /// A loop, after copies of the first turns (or a jump into it).
    Star(bool),
    /// Not run, but called.
    Skip,
    Nothing,
    Copies,
    /// `??`
    Lazy,
    Count,
}

fn how(n: usize, lo: u32, up: u32, greedy: bool, referred: bool) -> How {
    let fits = |n: usize, k: u32| k == 0 || n <= 50 / k as usize;
    if up == INF && (lo <= 1 || fits(n, lo)) {
        How::Star(!(lo == 1 && n > 50))
    } else if up == 0 {
        if referred { How::Skip } else { How::Nothing }
    } else if up != INF && greedy && (up == 1 || fits(n + JUMP, up)) {
        How::Copies
    } else if !greedy && up == 1 && lo == 0 {
        How::Lazy
    } else {
        How::Count
    }
}

/// The set of what `is` says of ASCII and of `wide` above.
fn make_set(e: Enc, is: impl Fn(u32) -> bool, wide: Vec<(u32, u32)>, raw: bool) -> Set {
    let single = e.single();
    let mut first: Box<[bool; 256]> = Box::new(std::array::from_fn(|b| (single || b < 0x80) && is(b as u32)));
    if single {
        let but = (0..=255).find(|&b| !first[b as usize]).filter(|_| first.iter().filter(|x| !**x).count() == 1);
        return Set { first, bytes: true, ascii: true, wide: Vec::new(), raw, but };
    }
    if !e.ascii_compat() {
        let mut w: Vec<_> = (0..0x80).filter(|&c| is(c)).map(|c| (c, c)).collect();
        w.extend(wide);
        first.fill(true);
        return Set { first, bytes: false, ascii: false, wide: w, raw, but: None };
    }
    let all = matches!(wide[..], [(0..=0x80, 0x10ffff..)]);
    let bytes = e == Enc::UTF8 && (all && raw || wide.is_empty() && !raw);
    // (the first bytes that a character over 127 may have)
    if e == Enc::UTF8 && !raw {
        for &(a, b) in &wide {
            let lead = |c: u32| char::from_u32(c).map_or(if c > 0x10ffff { 0xf4 } else { 0xed }, |c| c.encode_utf8(&mut [0; 4]).as_bytes()[0]);
            (lead(a.max(0x80))..=lead(b)).for_each(|x| first[x as usize] = true);
        }
    } else if !wide.is_empty() || raw {
        first[0x80..].fill(true);
    }
    let but = (0..=255u8).find(|&b| !first[b as usize]).filter(|_| bytes && first.iter().filter(|x| !**x).count() == 1);
    Set { first, bytes, ascii: true, wide: if bytes { Vec::new() } else { wide }, raw, but }
}

fn class_set(e: Enc, c: &CClass) -> Set {
    let mut wide = Vec::new();
    if !e.single() {
        let all = c.mb.as_deref().unwrap_or(&[]);
        if c.not {
            let mut at = 0x80;
            for &(a, b) in all.iter().filter(|r| r.1 >= 0x80) {
                if a > at {
                    wide.push((at, a - 1));
                }
                at = b.saturating_add(1);
            }
            if at != u32::MAX {
                wide.push((at, u32::MAX));
            }
        } else {
            wide.extend(all.iter().filter(|r| r.1 >= 0x80).map(|r| (r.0.max(0x80), r.1)));
        }
        if !e.unicode() {
            // The characters of one byte (half-width katakana) are bits.
            let one = |x: u32| code_len(e, x) == Some(1);
            wide = wide.into_iter().filter(|r| r.1 > 0xff).map(|r| (r.0.max(0x100), r.1)).collect();
            let mut low: Vec<(u32, u32)> = (0x80..0x100).filter(|&x| if one(x) { c.at(x) != c.not } else { false }).map(|x| (x, x)).collect();
            low.append(&mut wide);
            wide = low;
        }
    }
    make_set(e, |x| c.has(e, x), wide, c.not)
}

fn any_set(e: Enc, all: bool) -> Set { make_set(e, |c| all || c != 10, vec![(0x80, u32::MAX)], true) }

fn word_set(e: Enc, not: bool, ascii: bool) -> Set {
    let mut wide = Vec::new();
    if !ascii && e.unicode() {
        wide.extend((0x80..0x100).filter(|&c| uni::is_word(c)).map(|c| (c, c)));
        wide.extend(uni::ranges(uni::WORD).into_iter().filter(|r| r.1 >= 0x100).map(|r| (r.0.max(0x100), r.1)));
    } else if !ascii && !e.single() {
        wide.push((0x100, u32::MAX));
    }
    if not {
        let mut out = Vec::new();
        let mut at = 0x80;
        for (a, b) in wide {
            if a > at {
                out.push((at, a - 1));
            }
            at = b.saturating_add(1);
        }
        if at != u32::MAX {
            out.push((at, u32::MAX));
        }
        wide = out;
    }
    make_set(e, |c| is_ctype(e, c, uni::WORD) != not, wide, not)
}
