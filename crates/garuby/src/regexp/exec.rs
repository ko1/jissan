//! The matcher: backtracking with a stack of its own, so neither a long text nor a deep pattern takes
//! the machine's.  Nothing here knows the heap: the text is a borrowed slice, and what goes on between
//! two calls is in `Matcher` as numbers, so the VM may stop a match to run a signal's handler
//! (`Stop::Pause`) and go on with it on a copy of the text.
//!
//! When a match fails more often than a pattern without references has to, the places that failed are
//! remembered from then on (`Memo`, as Onigmo's match cache): that makes `/(a*)*b/` and the like linear.

use super::compile::*;
use super::tree::fold_char;
use super::uni;
use crate::enc::{Enc, RAW};
use std::collections::HashMap;
use std::time::Instant;

pub const UNSET: u32 = u32::MAX;
/// Texts are shorter than this.
pub const MAX_TEXT: usize = u32::MAX as usize - 8;

/// How the bytes of the text are characters.
pub trait Dec: Copy {
    /// The codepoint at `p < s.len()` (`RAW` and the byte if there is none) and its bytes.
    fn at(self, s: &[u8], p: usize) -> (u64, usize);
    /// Its bytes only.
    fn len(self, s: &[u8], p: usize) -> usize;
    /// Where the character before `p > 0` starts.
    fn before(self, s: &[u8], p: usize) -> usize;
    fn enc(self) -> Enc;
    /// `len`, 1 at the end.
    fn len_or(self, s: &[u8], p: usize) -> u32 { if p < s.len() { self.len(s, p) as u32 } else { 1 } }
}

/// UTF-8, and ASCII texts of all encodings that have it.
#[derive(Clone, Copy)]
pub struct Utf8;
impl Dec for Utf8 {
    #[inline(always)]
    fn at(self, s: &[u8], p: usize) -> (u64, usize) {
        let b = s[p];
        if b < 0x80 {
            return (b as u64, 1);
        }
        let c = |i: usize| (s.get(p + i).copied().unwrap_or(0) as u64) & 63;
        let n = self.len(s, p);
        match n {
            2 => ((b as u64 & 31) << 6 | c(1), 2),
            3 => ((b as u64 & 15) << 12 | c(1) << 6 | c(2), 3),
            4 => ((b as u64 & 7) << 18 | c(1) << 12 | c(2) << 6 | c(3), 4),
            _ => (RAW | b as u64, 1),
        }
    }
    #[inline(always)]
    fn len(self, s: &[u8], p: usize) -> usize {
        let b = s[p];
        if b < 0x80 {
            return 1;
        }
        let n = match b {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => return 1,
        };
        // (only the rest of a String that was cut in a character is not whole)
        if s.len() - p >= n && s[p + 1] & 0xc0 == 0x80 { n } else { 1 }
    }
    #[inline(always)]
    fn before(self, s: &[u8], p: usize) -> usize {
        let mut q = p - 1;
        while q > 0 && s[q] & 0xc0 == 0x80 && p - q < 4 {
            q -= 1;
        }
        // (bytes that are no character are one each)
        if q + self.len(s, q) >= p { q } else { p - 1 }
    }
    fn enc(self) -> Enc { Enc::UTF8 }
}

impl Dec for Enc {
    fn at(self, s: &[u8], p: usize) -> (u64, usize) { self.char_at(&s[p..]).unwrap_or((RAW, 1)) }
    fn len(self, s: &[u8], p: usize) -> usize { if self.single() { 1 } else { self.step(&s[p..]).max(1) } }
    fn before(self, s: &[u8], p: usize) -> usize { self.head(s, p - 1) }
    fn enc(self) -> Enc { self }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum K {
    /// Go on at op `a`, place `b`.
    Alt,
    /// The same, of `(?!` and `(?<!`.
    NotAlt,
    /// The run of op `a` may end earlier: from `b` on, now at `c`.
    Greedy,
    /// ... may go on from `b`, `c` characters more at most; it began at `d`.
    Lazy,
    /// Group `a` had the start `b` and the end `c`; it got a start at `d`,
    Start,
    /// The same for `MemStartQuiet`.
    Quiet,
    /// ... an end.
    End,
    /// Its end is not on the stack.
    EndMark,
    Keep,
    /// Counter `a`, at `b`; the one before it is entry `c`.
    Rep,
    /// The counter of entry `b` was raised.
    Inc,
    /// A turn of loop `a` began at `b`; the one before is entry `c`.
    Null,
    NullEnd,
    /// `(?=` began at `b`.
    Ahead,
    Atomic,
    /// A call that returns to op `a`.
    Frame,
    Return,
    /// `(?~` began at `b`; the text ended at `c`.
    AbsentPos,
    Absent,
    /// To remember when it is popped: the bit `b + c << 32` failed.
    Memo,
    /// The atomic group that it was in leads nowhere.
    MemoAtomic,
    /// The places `b..=c` of the run of op `a` failed.
    MemoRun,
    MemoRunAtomic,
    Void,
}

#[derive(Clone, Copy, Debug)]
struct Ent {
    k: K,
    a: u32,
    b: u32,
    c: u32,
    d: u32,
}

/// Two bits for each point at each place: 1 = what follows there fails, 2 = the look-around it is in
/// matches (of an atomic group: matches, and what follows that fails).
enum Memo {
    Off,
    Flat(Vec<u64>),
    /// By chunks of `CHUNK` words, for what would be too large.
    Sparse(HashMap<u64, Box<[u64; CHUNK]>>),
}
const CHUNK: usize = 64;
/// Up to 64 MB.
const FLAT_WORDS: u64 = 1 << 23;

/// Of a group: not set, begun here, not empty, empty here, empty elsewhere.
const STATES: u64 = 5;
/// With more groups than that nothing is remembered.
pub const STATE_GROUPS: usize = 4;
/// Of a place that is not remembered.
const NO_KEY: u64 = u64::MAX;

impl Memo {
    fn get(&self, key: u64) -> u64 {
        if key == NO_KEY {
            return 0;
        }
        let (w, sh) = (key >> 5, key as u32 % 32 * 2);
        match self {
            Memo::Off => 0,
            Memo::Flat(v) => v[w as usize] >> sh & 3,
            Memo::Sparse(m) => m.get(&(w / CHUNK as u64)).map_or(0, |c| c[w as usize % CHUNK] >> sh & 3),
        }
    }
    fn put(&mut self, key: u64, bits: u64) {
        if key == NO_KEY {
            return;
        }
        let (w, sh) = (key >> 5, key as u32 % 32 * 2);
        match self {
            Memo::Off => {}
            Memo::Flat(v) => v[w as usize] |= bits << sh,
            Memo::Sparse(m) => m.entry(w / CHUNK as u64).or_insert_with(|| Box::new([0; CHUNK]))[w as usize % CHUNK] |= bits << sh,
        }
    }
}

pub enum Stop {
    Match,
    Fail,
    /// Something waits (`interrupt::pending`): call again to go on.
    Pause,
    Timeout,
}

/// The vectors of a `Matcher`, kept for the next one.
#[derive(Default)]
pub struct Room {
    stk: Vec<Ent>,
    regs: Vec<u32>,
}

pub struct Matcher<'p> {
    p: &'p Prog,
    stk: Vec<Ent>,
    /// The starts of the groups, their ends, then the entry of each counter and of each loop's turn.
    regs: Vec<u32>,
    ncap: usize,
    keep: u32,
    /// Where the search began (`\G`), and where the match does.
    from: usize,
    at: usize,
    /// The end of the text (in `(?~`: nearer), and whether that is before its start.
    end: usize,
    no_end: bool,
    /// Where it goes on after a pause: the op, the place, in the middle of a failure.
    pc: usize,
    pos: usize,
    paused: bool,
    /// The pause was at a failure (else before the op at `pc`).
    refail: bool,
    work: u64,
    poll: u64,
    /// The lower of `poll` and `memo_from`.
    due: u64,
    /// When to begin to remember.
    memo_from: u64,
    memo: Memo,
    pub deadline: Option<Instant>,
    /// Which way the search goes, and whether it tries one place only.
    back: bool,
    once: bool,
    caps: bool,
    /// `must` is there.
    must_at: usize,
}

const POLL: u64 = 4096;

/// `GARUBY_RE_MEMO=1`: remember from the first failure on (a test of the memo, which few texts reach); `0`: never.
fn always_memo() -> i8 {
    static ON: std::sync::OnceLock<i8> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("GARUBY_RE_MEMO").map_or(0, |v| if v == "0" { -1 } else { !v.is_empty() as i8 }))
}

thread_local! {
    static ROOM: std::cell::Cell<Room> = const { std::cell::Cell::new(Room { stk: Vec::new(), regs: Vec::new() }) };
}

impl Drop for Matcher<'_> {
    fn drop(&mut self) {
        // (not the room of a match that needed very much)
        if self.stk.capacity() < 1 << 16 {
            ROOM.set(Room { stk: std::mem::take(&mut self.stk), regs: std::mem::take(&mut self.regs) });
        }
    }
}

/// What a look at the memo says.
enum Hit {
    No,
    Fail,
    /// Go on at that op.
    Go(usize),
    /// The atomic group fails.
    AtomicFail,
}

impl<'p> Matcher<'p> {
    /// `caps`: the groups are wanted.
    pub fn new(p: &'p Prog, from: usize, caps: bool) -> Matcher<'p> {
        let mut r = ROOM.take();
        r.stk.clear();
        r.regs.clear();
        r.regs.resize(2 * p.ncap + p.reps.len() + p.nulls as usize, UNSET);
        Matcher {
            p, stk: r.stk, regs: r.regs, ncap: p.ncap, keep: 0, from, at: from, end: 0, no_end: false, pc: 0, pos: 0, paused: false, refail: false, work: 0, poll: POLL, due: POLL,
            memo_from: 0, memo: Memo::Off, deadline: None, back: false, once: false, caps: caps || p.needs_mem, must_at: usize::MAX,
        }
    }
    /// Matches at the start only.
    pub fn once(mut self) -> Self {
        self.once = true;
        self
    }
    /// Searches towards the start of the text.
    pub fn back(mut self) -> Self {
        self.back = true;
        self
    }

    /// The place where the match was tried.
    pub fn began(&self) -> usize { self.at }
    pub fn whole(&self) -> (u32, u32) { (self.keep.min(self.pos as u32), self.pos as u32) }
    /// The groups, (UNSET, UNSET) for one that did not match.
    pub fn groups(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        (1..self.ncap).map(|i| (self.regs[i], self.regs[self.ncap + i])).map(|(a, b)| if b == UNSET || a == UNSET { (UNSET, UNSET) } else { (a.min(b), b) })
    }

    /// Goes on until there is a match.  `s` is the same text at each call.
    pub fn search<D: Dec>(&mut self, s: &[u8], d: D) -> Stop {
        if self.memo_from == 0 {
            if s.len() > MAX_TEXT || self.at > s.len() {
                return Stop::Fail;
            }
            self.memo_from = if self.p.points.is_empty() || self.p.state_groups.len() > STATE_GROUPS || always_memo() < 0 { u64::MAX } else if always_memo() > 0 { 1 } else { (s.len() as u64 + 1) * self.p.npoints.min(1 << 20) + 256 };
            self.due = self.poll.min(self.memo_from);
        }
        loop {
            if !self.paused {
                match self.next_start(s, d) {
                    Some(at) => self.at = at,
                    None => return Stop::Fail,
                }
                if self.p.literal && self.caps_free() && !self.once {
                    self.keep = self.at as u32;
                    self.pos = self.at + self.p.prefix.len();
                    return Stop::Match;
                }
                self.stk.clear();
                self.regs.fill(UNSET);
                self.keep = self.at as u32;
                self.end = s.len();
                self.no_end = false;
                (self.pc, self.pos) = (0, self.at);
            }
            match self.run(s, d) {
                Stop::Fail => {}
                r => return r,
            }
            if self.once || !self.step(s, d) {
                return Stop::Fail;
            }
        }
    }

    fn caps_free(&self) -> bool { self.ncap == 1 && !self.back }

    /// To the next place after a failure at `at`.
    fn step<D: Dec>(&mut self, s: &[u8], d: D) -> bool {
        if self.back {
            // (Onigmo tries `\G..` at the first place only)
            if self.at == 0 || self.p.start == Start::Pos {
                return false;
            }
            self.at = d.before(s, self.at);
            return true;
        }
        match self.p.start {
            Start::Text | Start::Pos => return false,
            Start::DotStar => match find_byte(s, b'\n', self.at) {
                Some(i) if self.at < s.len() => self.at = i + 1,
                _ => return false,
            },
            _ => {
                if self.at >= s.len() {
                    return false;
                }
                self.at += d.len(s, self.at);
            }
        }
        true
    }

    /// A place from `at` on that has something that each match has; none: there is no match.
    #[inline]
    fn must_from(&self, s: &[u8], at: usize) -> Option<usize> {
        let p = self.p;
        if !p.must.is_empty() {
            return find(s, &p.must, at);
        }
        match &p.must_set {
            Some(m) => s[at..].iter().position(|b| m[*b as usize]).map(|i| at + i),
            None => Some(at),
        }
    }

    /// The first place from `at` on where there may be a match.
    fn next_start<D: Dec>(&mut self, s: &[u8], d: D) -> Option<usize> {
        let p = self.p;
        let at = self.at;
        if self.back || self.once {
            let ok = |at: usize| s.len() - at >= p.min && p.first.as_ref().is_none_or(|f| at < s.len() && f[s[at] as usize]);
            if self.once {
                return ok(at).then_some(at);
            }
            self.must_from(s, 0)?;
            let mut at = at;
            while !ok(at) {
                if at == 0 {
                    return None;
                }
                at = d.before(s, at);
            }
            return Some(at);
        }
        if at > s.len() || s.len() - at < p.min {
            return None;
        }
        match p.start {
            Start::Text if at > 0 => return None,
            // (`must` is looked for if it takes long: `look_up`)
            Start::Text | Start::Pos => return Some(at),
            _ => {}
        }
        if self.must_at < at || self.must_at == usize::MAX {
            self.must_at = self.must_from(s, at)?;
        }
        match p.start {
            Start::Line => {
                let mut at = at;
                while at > 0 && !(s[at - 1] == b'\n' && at < s.len()) {
                    at = find_byte(s, b'\n', at)? + 1;
                }
                return Some(at);
            }
            _ => {}
        }
        if !p.prefix.is_empty() {
            let mut from = at;
            loop {
                let i = find(s, &p.prefix, from)?;
                // (in the encodings whose second bytes are ASCII a character may not start there)
                if p.enc == Enc::UTF8 || d.enc() == Enc::UTF8 || d.enc().head(s, i) == i {
                    return Some(i);
                }
                from = i + 1;
            }
        }
        if let Some(f) = &p.first {
            let mut at = at;
            while !f[*s.get(at)? as usize] {
                at += d.len(s, at);
            }
            return Some(at);
        }
        Some(at)
    }

    #[inline(always)]
    fn push(&mut self, k: K, a: u32, b: u32, c: u32, d: u32) { self.stk.push(Ent { k, a, b, c, d }) }

    /// The number of the point of op `pc` at `pos`, twice the bit.
    fn key(&self, pc: usize, pos: usize) -> u64 {
        let pt = &self.p.points[self.p.point_of[pc] as usize];
        let regs = &self.regs[2 * self.ncap + self.p.reps.len()..];
        // (the loops whose turn began here)
        let ids = &self.p.null_ids[pt.nulls.0 as usize..][..pt.nulls.1 as usize];
        let turns = ids.iter().rev().take_while(|&&i| self.stk[regs[i as usize] as usize].b as usize == pos).count();
        // (is that turn empty if it ends here?  Its groups say it too, and they are not in the key: nothing is remembered)
        if ids[ids.len() - turns..].iter().any(|&i| self.p.null_mem[i as usize]) {
            return NO_KEY;
        }
        self.key_of(pc, pos, turns)
    }
    fn key_of(&self, pc: usize, pos: usize, turns: usize) -> u64 {
        let pt = &self.p.points[self.p.point_of[pc] as usize];
        let mut k = pt.at + turns as u64;
        if pt.rep != NONE {
            let r = &self.p.reps[pt.rep as usize];
            let n = self.stk[self.regs[2 * self.ncap + pt.rep as usize] as usize].b;
            k += r.base + r.inner * n.min(if r.up == UNSET { r.lo } else { r.up }) as u64;
        }
        (k + self.p.npoints * pos as u64) * STATES.pow(self.p.state_groups.len() as u32) + self.states(pos)
    }

    /// What the groups that decide whether a turn is empty (`empty_turn`) are, for all places from `pos` on.
    fn states(&self, pos: usize) -> u64 {
        self.p.state_groups.iter().fold(0, |k, &g| {
            let (a, b) = (self.regs[g as usize], self.regs[self.ncap + g as usize]);
            let here = a as usize == pos;
            k * STATES + match (a == UNSET, b == UNSET) {
                (true, _) => 0,
                // (its end is to come)
                (_, true) => if here { 1 } else { 2 },
                _ if a != b => 2,
                _ => if here { 3 } else { 4 },
            }
        })
    }

    fn hit(&self, pc: usize, bits: u64) -> Hit {
        let pt = &self.p.points[self.p.point_of[pc] as usize];
        match bits {
            0 => Hit::No,
            1 => Hit::Fail,
            _ if pt.nest < 0 => Hit::AtomicFail,
            _ => Hit::Go(pt.done as usize),
        }
    }

    /// Before the choice of op `pc` at `pos`, when places are remembered.
    #[cold]
    fn look(&mut self, pc: usize, pos: usize) -> Hit {
        let k = self.key(pc, pos);
        let h = self.hit(pc, self.memo.get(k));
        if let Hit::No = h {
            self.push(K::Memo, 0, k as u32, (k >> 32) as u32, 0);
        }
        h
    }

    fn put(&mut self, e: Ent, bits: u64) { self.memo.put(e.b as u64 | (e.c as u64) << 32, bits) }

    fn put_run<D: Dec>(&mut self, s: &[u8], d: D, pc: usize, from: usize, to: usize, bits: u64) {
        let mut q = from;
        loop {
            let k = self.key(pc, q);
            self.memo.put(k, bits);
            if q >= to {
                break;
            }
            q += d.len(s, q);
        }
    }

    /// The same for a run that is done with, whose loops are not as they were; not its first place, where
    /// their turns may have begun.
    fn put_done<D: Dec>(&mut self, s: &[u8], d: D, pc: usize, from: usize, to: usize, bits: u64) {
        let mut q = from;
        while q <= to {
            self.memo.put(self.key_of(pc, q, 0), bits);
            q += if q < s.len() { d.len(s, q) } else { 1 };
        }
    }

    /// `due` came: the memo starts, or the matcher stops, for the timeout or for a signal.
    #[cold]
    fn look_up(&mut self, s: &[u8]) -> Option<Stop> {
        let poll = self.work >= self.poll;
        if poll {
            self.poll = self.work + POLL;
            // One place only: is there what each match has?  (A short match does not pay for a look at the whole
            // text: a scanner goes through it piece by piece.  A look-behind has no part in `must`.)
            if self.must_at == usize::MAX && !self.back {
                self.must_at = 0;
                if self.must_from(s, self.at).is_none() {
                    return Some(Stop::Fail);
                }
            }
        }
        if self.work >= self.memo_from {
            self.start_memo(s);
        }
        self.due = self.poll.min(self.memo_from);
        if poll && self.deadline.is_some_and(|t| Instant::now() >= t) {
            return Some(Stop::Timeout);
        }
        if poll && crate::interrupt::came() {
            self.paused = true;
            return Some(Stop::Pause);
        }
        None
    }

    #[cold]
    fn start_memo(&mut self, s: &[u8]) {
        self.memo_from = u64::MAX;
        let words = (self.p.npoints as u128 * (s.len() as u128 + 1) * (STATES as u128).pow(self.p.state_groups.len() as u32)).div_ceil(32);
        if words > u64::MAX as u128 >> 8 {
            return;
        }
        self.memo = if words as u64 <= FLAT_WORDS { Memo::Flat(vec![0; words as usize]) } else { Memo::Sparse(HashMap::new()) };
    }

    /// An atomic group ends: the choices in it are gone, what it did to the groups stays.
    /// `to`: its marker.  (A look-ahead that matched ends the same way.)
    fn close<D: Dec>(&mut self, s: &[u8], d: D, to: K) -> Ent {
        let mut i = self.stk.len();
        let mut keep = self.p.calls;
        let ahead = to == K::Ahead;
        let mut runs = Vec::new();
        loop {
            i -= 1;
            let e = self.stk[i];
            match e.k {
                k if k == to => break,
                K::Start | K::Quiet | K::End | K::EndMark | K::Keep | K::MemoAtomic | K::MemoRunAtomic => keep = true,
                K::Memo if ahead => {
                    self.put(e, 2);
                    self.stk[i].k = K::Void;
                }
                K::Memo => {
                    self.stk[i].k = K::MemoAtomic;
                    keep = true;
                }
                // (the places that the run went through)
                K::Greedy | K::Lazy | K::MemoRun if !matches!(self.memo, Memo::Off) && self.p.point_of[e.a as usize] != NONE => {
                    let (lo, to) = match e.k {
                        K::Lazy => (e.d, e.b),
                        _ => (e.b, e.c),
                    };
                    let max = self.p.ops[e.a as usize];
                    let bounded = matches!(max, Op::Run(r) if self.p.runs[r as usize].max != UNSET);
                    let pt = &self.p.points[self.p.point_of[e.a as usize] as usize];
                    // (a possessive run says in `d` that it is empty: its `b` may be its end)
                    let first = pt.nulls.1 > 0 && (e.k != K::MemoRun || !bounded || e.d != 0);
                    let from = if bounded && (to > lo || !first) { to } else if first { lo + d.len_or(s, lo as usize) } else { lo };
                    if pt.rep != NONE || from > to || !self.p.state_groups.is_empty() {
                        // (its counter is not what it was there)
                        self.stk[i].k = K::Void;
                    } else if ahead {
                        runs.push((e.a, from, to));
                        self.stk[i].k = K::Void;
                    } else {
                        self.stk[i] = Ent { k: K::MemoRunAtomic, a: e.a, b: from, c: to, d: 0 };
                        keep = true;
                    }
                }
                K::Alt | K::NotAlt | K::Greedy | K::Lazy => self.stk[i].k = K::Void,
                _ => {}
            }
        }
        let m = self.stk[i];
        for (pc, from, to) in runs {
            self.put_done(s, d, pc as usize, from as usize, to as usize, 2);
        }
        if !keep {
            self.stk.truncate(i);
            return m;
        }
        self.stk[i].k = K::Void;
        if !self.p.calls {
            // Only what is undone or remembered is worth its place.
            let mut j = i;
            for x in i..self.stk.len() {
                let e = self.stk[x];
                if matches!(e.k, K::Start | K::Quiet | K::End | K::EndMark | K::Keep | K::MemoAtomic | K::MemoRunAtomic) {
                    self.stk[j] = e;
                    j += 1;
                }
            }
            self.stk.truncate(j);
        }
        m
    }

    #[inline(always)]
    fn undo(&mut self, e: Ent) {
        let n = self.ncap;
        match e.k {
            K::Start | K::Quiet | K::End => {
                self.regs[e.a as usize] = e.b;
                self.regs[n + e.a as usize] = e.c;
            }
            K::Keep => self.keep = e.b,
            K::Rep => self.regs[2 * n + e.a as usize] = e.c,
            K::Inc => self.stk[e.b as usize].b -= 1,
            K::Null => self.regs[2 * n + self.p.reps.len() + e.a as usize] = e.c,
            _ => {}
        }
    }

    /// Back to the last choice: false if there is none.  `pc` and `pos` are where it goes on.
    #[inline(never)]
    fn fail<D: Dec>(&mut self, s: &[u8], d: D, pc: &mut usize, pos: &mut usize) -> bool {
        let memo = !matches!(self.memo, Memo::Off);
        loop {
            let Some(&e) = self.stk.last() else { return false };
            match e.k {
                K::Alt | K::NotAlt => {
                    self.stk.pop();
                    (*pc, *pos) = (e.a as usize, e.b as usize);
                    return true;
                }
                K::Greedy => {
                    let Op::Run(r) = self.p.ops[e.a as usize] else { unreachable!() };
                    let r = self.p.runs[r as usize];
                    let (lo, mut cur) = (e.b as usize, e.c as usize);
                    let from = cur;
                    // The last place before `cur` where what follows may start.
                    let next = loop {
                        if cur <= lo {
                            break None;
                        }
                        cur = match r.next {
                            Some(b) if d.enc() == Enc::UTF8 => match s[lo..cur].iter().rposition(|x| *x == b) {
                                Some(i) => {
                                    self.work += (cur - lo - i) as u64 / 4;
                                    lo + i
                                }
                                None => break None,
                            },
                            Some(b) => {
                                cur = d.before(s, cur);
                                if s[cur] != b {
                                    continue;
                                }
                                cur
                            }
                            None => d.before(s, cur),
                        };
                        if memo && r.max != UNSET && self.p.point_of[e.a as usize] != NONE && self.memo.get(self.key(e.a as usize, cur)) & 1 != 0 {
                            continue;
                        }
                        break Some(cur);
                    };
                    if memo && self.p.point_of[e.a as usize] != NONE {
                        // The places after it fail, those that were passed over too.
                        let low = next.map_or(lo, |q| q + d.len(s, q));
                        self.put_run(s, d, e.a as usize, low, from, 1);
                    }
                    match next {
                        Some(q) => {
                            if q == lo && !memo {
                                self.stk.pop();
                            } else {
                                self.stk.last_mut().unwrap().c = q as u32;
                            }
                            (*pc, *pos) = (e.a as usize + 1, q);
                            return true;
                        }
                        None => {
                            self.stk.pop();
                        }
                    }
                }
                K::Lazy => {
                    let Op::Run(r) = self.p.ops[e.a as usize] else { unreachable!() };
                    let r = self.p.runs[r as usize];
                    let cur = e.b as usize;
                    let q = if e.c > 0 && cur < self.end { self.one(s, d, r.set, cur) } else { None };
                    if memo && self.p.point_of[e.a as usize] != NONE {
                        let known = q.is_some_and(|q| self.memo.get(self.key(e.a as usize, q)) & 1 != 0);
                        if r.max != UNSET {
                            let k = self.key(e.a as usize, cur);
                            self.memo.put(k, 1);
                            if known {
                                let t = self.stk.last_mut().unwrap();
                                t.b = q.unwrap() as u32;
                                t.c -= 1;
                                continue;
                            }
                        } else if known || q.is_none() {
                            // All that it went through fails, once there is nowhere to go.
                            self.put_run(s, d, e.a as usize, e.d as usize, cur, 1);
                            self.stk.pop();
                            continue;
                        }
                    }
                    let Some(q) = q else {
                        self.stk.pop();
                        continue;
                    };
                    let t = self.stk.last_mut().unwrap();
                    t.b = q as u32;
                    if e.c != UNSET {
                        t.c -= 1;
                    }
                    (*pc, *pos) = (e.a as usize + 1, q);
                    return true;
                }
                K::Memo => {
                    self.stk.pop();
                    self.put(e, 1);
                }
                K::MemoAtomic => {
                    self.stk.pop();
                    self.put(e, 2);
                }
                K::MemoRun | K::MemoRunAtomic => {
                    self.stk.pop();
                    if e.k == K::MemoRun {
                        self.put_run(s, d, e.a as usize, e.b as usize, e.c as usize, 1);
                    } else {
                        self.put_done(s, d, e.a as usize, e.b as usize, e.c as usize, 2);
                    }
                }
                _ => {
                    self.stk.pop();
                    self.undo(e);
                }
            }
        }
    }

    /// Pops up to the last entry of kind `to`, that one too.  `bits`: for the places remembered on the way.
    fn pop_to<D: Dec>(&mut self, s: &[u8], d: D, to: K, bits: u64) {
        while let Some(e) = self.stk.pop() {
            if e.k == to {
                break;
            }
            match e.k {
                K::Memo if bits != 0 => self.put(e, bits),
                K::Greedy | K::Lazy | K::MemoRun if bits != 0 && !matches!(self.memo, Memo::Off) && self.p.point_of[e.a as usize] != NONE => {
                    let Op::Run(r) = self.p.ops[e.a as usize] else { unreachable!() };
                    let (from, to) = if e.k == K::Lazy { (e.d, e.b) } else { (e.b, e.c) };
                    let from = if self.p.runs[r as usize].max != UNSET { to } else { from };
                    self.put_run(s, d, e.a as usize, from as usize, to as usize, bits);
                }
                _ => self.undo(e),
            }
        }
    }

    /// The end of the character at `p` if it is in the set.
    #[inline(always)]
    fn one<D: Dec>(&self, s: &[u8], d: D, set: u32, p: usize) -> Option<usize> {
        let set = &self.p.sets[set as usize];
        let b = s[p];
        if !set.first[b as usize] {
            return None;
        }
        if b < 0x80 && set.bytes {
            return Some(p + 1);
        }
        if set.bytes {
            return Some(p + d.len(s, p));
        }
        let (c, n) = d.at(s, p);
        let ok = if c & RAW != 0 { set.raw } else { c < 0x80 && set.ascii || uni::within(&set.wide, c as u32) };
        ok.then_some(p + n)
    }

    /// The end of `n` characters of `set` from `p` on.
    #[inline(always)]
    fn skip<D: Dec>(&self, s: &[u8], d: D, set: u32, mut p: usize, n: u32) -> Option<usize> {
        for _ in 0..n {
            if p >= self.end {
                return None;
            }
            p = self.one(s, d, set, p)?;
        }
        Some(p)
    }

    /// How far a run of `set` goes from `p`, up to `max` characters.
    #[inline(always)]
    fn scan<D: Dec>(&self, s: &[u8], d: D, set: u32, mut p: usize, max: u32) -> usize {
        let set_ = &self.p.sets[set as usize];
        let s = &s[..self.end];
        if max == UNSET && set_.bytes {
            if let Some(b) = set_.but {
                return find_byte(s, b, p).unwrap_or(s.len());
            }
            while p < s.len() && set_.first[s[p] as usize] {
                p += 1;
            }
            return p;
        }
        let mut n = 0;
        while n < max && p < s.len() && let Some(q) = self.one(s, d, set, p) {
            p = q;
            n += 1;
        }
        p
    }

    /// Is there a word character before `p`, and at it?
    fn words<D: Dec>(&self, s: &[u8], d: D, set: u32, p: usize) -> (bool, bool) {
        let s = &s[..self.end];
        (p > 0 && self.one(s, d, set, d.before(s, p)).is_some(), p < s.len() && self.one(s, d, set, p).is_some())
    }

    fn run<D: Dec>(&mut self, s: &[u8], d: D) -> Stop {
        let prog = self.p;
        let ops = &prog.ops[..];
        let (mut pc, mut pos) = (self.pc, self.pos);
        let ncap = self.ncap;
        let nulls = 2 * ncap + prog.reps.len();
        let mut failed = std::mem::take(&mut self.paused) && self.refail;
        macro_rules! fail {
            () => {{
                failed = true;
                continue;
            }};
        }
        // (before the op at `$at`: a look-ahead that matches at each turn of a loop goes far without a failure)
        macro_rules! due {
            ($at:expr) => {
                if self.work >= self.due && let Some(stop) = self.look_up(s) {
                    (self.pc, self.pos, self.refail) = ($at, pos, false);
                    return stop;
                }
            };
        }
        // (`fail!`, and `look!`, are of the big loop: not in a loop of an op)
        // A choice: what the memo says of it, if there is one.
        macro_rules! look {
            ($at:expr) => {
                if !matches!(self.memo, Memo::Off) && prog.point_of[$at] != NONE {
                    match self.look($at, pos) {
                        Hit::No => {}
                        Hit::Fail => fail!(),
                        Hit::Go(to) => {
                            pc = to;
                            continue;
                        }
                        Hit::AtomicFail => {
                            self.pop_to(s, d, K::Atomic, 2);
                            fail!()
                        }
                    }
                }
            };
        }
        loop {
            if failed {
                self.work += 1;
                if self.work >= self.due && let Some(stop) = self.look_up(s) {
                    self.refail = true;
                    return stop;
                }
                if !self.fail(s, d, &mut pc, &mut pos) {
                    return Stop::Fail;
                }
                failed = false;
            }
            let at = pc;
            pc += 1;
            match ops[at] {
                Op::Byte(b) => {
                    if pos >= self.end || s[pos] != b {
                        fail!()
                    }
                    pos += 1;
                }
                Op::Lit(a, n) => {
                    let l = &prog.lits[a as usize..(a + n) as usize];
                    if !starts(&s[pos..self.end], l) {
                        fail!()
                    }
                    pos += l.len();
                }
                Op::Fold(a, n) => match same_fold(d.enc(), &s[..self.end], pos, &prog.lits[a as usize..(a + n) as usize], prog.enc) {
                    Some(q) => pos = q,
                    None => fail!(),
                },
                Op::Set(i) => {
                    if pos >= self.end {
                        fail!()
                    }
                    match self.one(s, d, i, pos) {
                        Some(q) => pos = q,
                        None => fail!(),
                    }
                }
                Op::Run(i) => {
                    let r = prog.runs[i as usize];
                    due!(at);
                    let Some(lo) = self.skip(s, d, r.set, pos, r.min) else { fail!() };
                    if r.min == r.max {
                        pos = lo;
                        continue;
                    }
                    if !matches!(self.memo, Memo::Off) && prog.point_of[at] != NONE {
                        pos = lo;
                        match self.run_memo(s, d, at, r, &mut pos) {
                            Hit::No => {}
                            Hit::Fail => fail!(),
                            Hit::Go(to) => pc = to,
                            Hit::AtomicFail => {
                                self.pop_to(s, d, K::Atomic, 2);
                                fail!()
                            }
                        }
                        continue;
                    }
                    let left = if r.max == UNSET { UNSET } else { r.max - r.min };
                    if r.mode == Mode::Lazy {
                        self.push(K::Lazy, at as u32, lo as u32, left, lo as u32);
                        pos = lo;
                        continue;
                    }
                    let to = self.scan(s, d, r.set, lo, left);
                    self.work += (to - lo) as u64 / 4;
                    pos = to;
                    if r.mode == Mode::Greedy && to > lo {
                        self.push(K::Greedy, at as u32, lo as u32, to as u32, 0);
                        // (where what follows cannot start is no place to try)
                        if let Some(b) = r.next && (to >= self.end || s[to] != b) {
                            fail!()
                        }
                    }
                }
                Op::Jmp(t) => pc = t as usize,
                Op::Push(t) => {
                    self.work += 1;
                    due!(at);
                    look!(at);
                    self.push(K::Alt, t, pos as u32, 0, 0);
                }
                Op::Branch(t, i) => {
                    self.work += 1;
                    due!(at);
                    // (also where there is one way only: many places may come here, and each would go the whole way)
                    look!(at);
                    let b = if pos < self.end { s[pos] as usize } else { 256 };
                    let x = prog.tables[i as usize][b];
                    if x == THIS | REST {
                        self.push(K::Alt, t, pos as u32, 0, 0);
                    } else if x == 0 {
                        fail!()
                    } else if x & THIS == 0 {
                        pc = t as usize;
                    }
                }
                Op::MemStart(n) => {
                    self.regs[n as usize] = pos as u32;
                    self.regs[ncap + n as usize] = UNSET;
                }
                Op::MemStartQuiet(n) => {
                    let (a, b) = (self.regs[n as usize], self.regs[ncap + n as usize]);
                    self.push(K::Quiet, n, a, b, 0);
                    self.regs[n as usize] = pos as u32;
                    self.regs[ncap + n as usize] = UNSET;
                }
                Op::MemStartPush(n) => {
                    if self.caps {
                        let (a, b) = (self.regs[n as usize], self.regs[ncap + n as usize]);
                        self.push(K::Start, n, a, b, pos as u32);
                        self.regs[n as usize] = pos as u32;
                        self.regs[ncap + n as usize] = UNSET;
                    }
                }
                Op::MemEnd(n) => self.regs[ncap + n as usize] = pos as u32,
                Op::MemEndPush(n) => {
                    let (a, b) = (self.regs[n as usize], self.regs[ncap + n as usize]);
                    self.push(K::End, n, a, b, pos as u32);
                    self.regs[ncap + n as usize] = pos as u32;
                }
                Op::MemEndRec(n) => {
                    self.regs[ncap + n as usize] = pos as u32;
                    self.regs[n as usize] = self.start_of(n);
                    self.push(K::EndMark, n, 0, 0, 0);
                }
                Op::MemEndPushRec(n) => {
                    let start = self.start_of(n);
                    // (as Onigmo: the start is that of this level before the entry is made)
                    self.regs[n as usize] = start;
                    let b = self.regs[ncap + n as usize];
                    self.push(K::End, n, start, b, pos as u32);
                    self.regs[ncap + n as usize] = pos as u32;
                }
                Op::Keep => {
                    let was = self.keep;
                    self.push(K::Keep, 0, was, 0, 0);
                    self.keep = (pos as u32).max(self.at as u32);
                }
                Op::Backref(i) => match self.backref(s, d, &prog.refs[i as usize], pos) {
                    Some(q) => pos = q,
                    None => fail!(),
                },
                Op::RepStart(i) => {
                    let r = &prog.reps[i as usize];
                    let slot = 2 * ncap + i as usize;
                    let was = self.regs[slot];
                    if r.lo == 0 {
                        look!(at);
                    }
                    self.regs[slot] = self.stk.len() as u32;
                    self.push(K::Rep, i, 0, was, 0);
                    if r.lo == 0 {
                        if r.greedy {
                            self.push(K::Alt, r.end, pos as u32, 0, 0);
                        } else {
                            self.push(K::Alt, r.body, pos as u32, 0, 0);
                            pc = r.end as usize;
                        }
                    }
                }
                Op::RepInc(i) => {
                    self.work += 1;
                    due!(at);
                    let r = &prog.reps[i as usize];
                    let e = if r.search { self.find_rep(i) } else { self.regs[2 * ncap + i as usize] };
                    self.stk[e as usize].b += 1;
                    let n = self.stk[e as usize].b;
                    self.push(K::Inc, 0, e, 0, 0);
                    if n < r.lo {
                        pc = r.body as usize;
                    } else if r.up == UNSET || n < r.up {
                        look!(at);
                        if r.greedy {
                            self.push(K::Alt, r.end, pos as u32, 0, 0);
                            pc = r.body as usize;
                        } else {
                            self.push(K::Alt, r.body, pos as u32, 0, 0);
                        }
                    }
                }
                Op::NullStart(i) => {
                    let slot = nulls + i as usize;
                    let was = self.regs[slot];
                    self.regs[slot] = self.stk.len() as u32;
                    self.push(K::Null, i, pos as u32, was, 0);
                }
                Op::NullEnd(i) => {
                    if self.stk[self.regs[nulls + i as usize] as usize].b as usize == pos {
                        pc += 1;
                    }
                }
                Op::NullEndMem(i) => match self.empty_turn(self.regs[nulls + i as usize] as usize, pos) {
                    Some(true) => pc += 1,
                    Some(false) => {}
                    None => fail!(),
                },
                Op::NullEndRec(i) => {
                    let mut level = 0;
                    let mut k = self.stk.len();
                    loop {
                        k -= 1;
                        let e = self.stk[k];
                        if e.a == i && e.k == K::NullEnd {
                            level += 1;
                        } else if e.a == i && e.k == K::Null {
                            if level == 0 {
                                break;
                            }
                            level -= 1;
                        }
                    }
                    match self.empty_turn(k, pos) {
                        Some(true) => pc += 1,
                        Some(false) => self.push(K::NullEnd, i, 0, 0, 0),
                        None => fail!(),
                    }
                }
                Op::Ahead => self.push(K::Ahead, 0, pos as u32, 0, 0),
                Op::AheadEnd => pos = self.close(s, d, K::Ahead).b as usize,
                Op::AheadNot(t) => self.push(K::NotAlt, t, pos as u32, 0, 0),
                Op::NotEnd => {
                    self.pop_to(s, d, K::NotAlt, 2);
                    fail!()
                }
                Op::Atomic => self.push(K::Atomic, 0, 0, 0, 0),
                Op::AtomicEnd => {
                    self.close(s, d, K::Atomic);
                }
                Op::Behind(n) => match back_by(s, d, pos, n) {
                    Some(q) => pos = q,
                    None => fail!(),
                },
                Op::BehindNot(t, n) => match back_by(s, d, pos, n) {
                    Some(q) => {
                        self.push(K::NotAlt, t, pos as u32, 0, 0);
                        pos = q;
                    }
                    None => pc = t as usize,
                },
                Op::AbsentPos => {
                    let e = self.end;
                    self.push(K::AbsentPos, 0, pos as u32, e as u32, 0);
                }
                Op::Absent(t) => {
                    let (aend, no_end) = (self.end, std::mem::take(&mut self.no_end));
                    let e = self.stk.pop().expect("where it began");
                    let start = e.b as usize;
                    self.end = e.c as usize;
                    if pos > start && (no_end || start > aend) {
                        // It matches the empty string where it began: never.
                        let (mut p, mut q) = (0, 0);
                        self.fail(s, d, &mut p, &mut q);
                        fail!()
                    } else if pos > start && pos >= aend {
                        if pos > aend {
                            fail!()
                        }
                        pc = t as usize;
                    } else if pos == self.end {
                        pc = t as usize;
                    } else {
                        self.push(K::Alt, t, pos as u32, 0, 0);
                        let n = d.len(s, pos);
                        self.push(K::AbsentPos, 0, start as u32, e.c, 0);
                        self.push(K::Alt, at as u32, (pos + n) as u32, 0, 0);
                        self.push(K::Absent, 0, 0, 0, 0);
                        (self.end, self.no_end) = (aend, no_end);
                    }
                }
                Op::AbsentEnd => {
                    if pos == 0 {
                        self.no_end = true;
                    } else {
                        self.end = self.end.min(d.before(s, pos));
                    }
                    self.pop_to(s, d, K::Absent, 0);
                    fail!()
                }
                Op::Call(t) => {
                    self.push(K::Frame, pc as u32, 0, 0, 0);
                    pc = t as usize;
                }
                Op::Return => {
                    let mut level = 0;
                    let mut k = self.stk.len();
                    loop {
                        k -= 1;
                        match self.stk[k].k {
                            K::Return => level += 1,
                            K::Frame if level == 0 => break,
                            K::Frame => level -= 1,
                            _ => {}
                        }
                    }
                    pc = self.stk[k].a as usize;
                    self.push(K::Return, 0, 0, 0, 0);
                }
                Op::Cond(n, t) => {
                    if self.regs[ncap + n as usize] == UNSET || self.regs[n as usize] == UNSET {
                        pc = t as usize;
                    }
                }
                Op::BeginBuf => {
                    if pos != 0 {
                        fail!()
                    }
                }
                Op::EndBuf => {
                    if pos != self.end {
                        fail!()
                    }
                }
                Op::SemiEndBuf => {
                    if pos != self.end && !(newline(s, d, pos) && pos + d.len(s, pos) == self.end) {
                        fail!()
                    }
                }
                Op::BeginLine => {
                    // (no line starts after a newline that ends the text)
                    if pos != 0 && !(pos != self.end && newline(s, d, d.before(s, pos))) {
                        fail!()
                    }
                }
                Op::EndLine => {
                    if pos != self.end && !newline(s, d, pos) {
                        fail!()
                    }
                }
                Op::BeginPos => {
                    if pos != self.from {
                        fail!()
                    }
                }
                Op::WordBound(i) => {
                    let (a, b) = self.words(s, d, i, pos);
                    if a == b {
                        fail!()
                    }
                }
                Op::NotWordBound(i) => {
                    let (a, b) = self.words(s, d, i, pos);
                    if a != b {
                        fail!()
                    }
                }
                Op::Fail => fail!(),
                Op::End => {
                    (self.pc, self.pos) = (pc, pos);
                    return Stop::Match;
                }
            }
        }
    }

    /// A run that may be tried again, when places are remembered.
    #[cold]
    fn run_memo<D: Dec>(&mut self, s: &[u8], d: D, at: usize, r: Run, pos: &mut usize) -> Hit {
        let lo = *pos;
        let exact = r.max != UNSET;
        let bits = self.memo.get(self.key(at, lo));
        if !exact {
            match self.hit(at, bits) {
                Hit::No => {}
                h => return h,
            }
        }
        if r.mode == Mode::Lazy {
            if exact && bits & 1 != 0 {
                // (the end here fails: `fail` goes on from it)
                self.push(K::Lazy, at as u32, lo as u32, r.max - r.min, lo as u32);
                return Hit::Fail;
            }
            self.push(K::Lazy, at as u32, lo as u32, if exact { r.max - r.min } else { UNSET }, lo as u32);
            return Hit::No;
        }
        let mut to = lo;
        let mut n = if exact { r.max - r.min } else { UNSET };
        while n > 0 && to < self.end && let Some(q) = self.one(&s[..self.end], d, r.set, to) {
            if !exact {
                n = UNSET;
                match self.hit(at, self.memo.get(self.key(at, q))) {
                    Hit::No => {}
                    // From there on all fails.
                    Hit::Fail => {
                        if r.mode == Mode::Possessive {
                            self.put_run(s, d, at, lo, to, 1);
                            return Hit::Fail;
                        }
                        break;
                    }
                    h => {
                        self.put_run(s, d, at, lo, to, 2);
                        return h;
                    }
                }
            } else {
                n -= 1;
            }
            to = q;
        }
        self.work += (to - lo) as u64 / 4;
        *pos = to;
        if r.mode == Mode::Possessive {
            self.push(K::MemoRun, at as u32, if exact { to as u32 } else { lo as u32 }, to as u32, (to == lo) as u32);
            if exact && self.memo.get(self.key(at, to)) & 1 != 0 {
                return Hit::Fail;
            }
            return Hit::No;
        }
        self.push(K::Greedy, at as u32, lo as u32, to as u32, 0);
        let dead = r.next.is_some_and(|b| to >= self.end || s[to] != b) || exact && self.memo.get(self.key(at, to)) & 1 != 0;
        if dead { Hit::Fail } else { Hit::No }
    }

    /// The start of group `n` that this end is of, in a recursion (`STACK_GET_MEM_START`).
    fn start_of(&self, n: u32) -> u32 {
        let mut level = 0;
        for e in self.stk.iter().rev().filter(|e| e.a == n) {
            match e.k {
                K::End | K::EndMark => level += 1,
                K::Start if level == 0 => return e.d,
                K::Start => level -= 1,
                _ => {}
            }
        }
        UNSET
    }

    fn find_rep(&self, i: u32) -> u32 {
        let mut level = 0;
        for (k, e) in self.stk.iter().enumerate().rev() {
            match e.k {
                K::Rep if level == 0 && e.a == i => return k as u32,
                K::Frame => level -= 1,
                K::Return => level += 1,
                _ => {}
            }
        }
        unreachable!("no counter")
    }

    /// Did the turn that began at entry `k` match nothing, and no group anything new (`STACK_NULL_CHECK_MEMST`)?
    /// None: it is empty, but a group has moved.
    fn empty_turn(&self, k: usize, pos: usize) -> Option<bool> {
        if self.stk[k].b as usize != pos {
            return Some(false);
        }
        let mut moved = false;
        for e in &self.stk[k..] {
            if e.k == K::Start {
                if e.c == UNSET || e.b != e.c {
                    return Some(false);
                }
                moved |= e.c as usize != pos;
            }
        }
        if moved { None } else { Some(true) }
    }

    fn backref<D: Dec>(&self, s: &[u8], d: D, r: &Ref, pos: usize) -> Option<usize> {
        let same = |a: usize, b: usize| {
            if r.fold {
                same_text(d.enc(), &s[..self.end], a, b, pos, self.p.enc)
            } else {
                (b >= a && s[pos..self.end].starts_with(&s[a..b])).then(|| pos + b - a)
            }
        };
        if let Some(nest) = r.level {
            let (mut level, mut end) = (0, None);
            for e in self.stk.iter().rev() {
                match e.k {
                    K::Frame => level -= 1,
                    K::Return => level += 1,
                    K::Start if level == nest && r.nums.contains(&e.a) => {
                        if let Some(b) = end {
                            return same(e.d as usize, b);
                        }
                    }
                    K::End if level == nest && r.nums.contains(&e.a) => end = Some(e.d as usize),
                    _ => {}
                }
            }
            return None;
        }
        r.nums.iter().find_map(|&n| {
            let (a, b) = (*self.regs.get(n as usize)?, *self.regs.get(self.ncap + n as usize)?);
            if n as usize >= self.ncap || a == UNSET || b == UNSET { None } else { same(a as usize, b as usize) }
        })
    }
}

fn newline<D: Dec>(s: &[u8], d: D, p: usize) -> bool { if d.enc().ascii_compat() { s.get(p) == Some(&b'\n') } else { p < s.len() && d.at(s, p).0 == 10 } }

fn back_by<D: Dec>(s: &[u8], d: D, mut p: usize, n: u32) -> Option<usize> {
    for _ in 0..n {
        if p == 0 {
            return None;
        }
        p = d.before(s, p);
    }
    Some(p)
}

/// The end of what is `l` (folded) at `p` in any case, by the foldings of the pattern's encoding `pe`.
fn same_fold(e: Enc, s: &[u8], mut p: usize, l: &[u8], pe: Enc) -> Option<usize> {
    let mut i = 0;
    while i < l.len() {
        let b = *s.get(p)?;
        if b < 0x80 && e.ascii_compat() {
            if b.to_ascii_lowercase() != l[i] {
                return None;
            }
            i += 1;
            p += 1;
            continue;
        }
        let mut f = Vec::with_capacity(12);
        p += fold_char(if pe.unicode() { e } else { pe }, &s[p..], &mut f);
        if !l[i..].starts_with(&f) {
            return None;
        }
        i += f.len();
    }
    Some(p)
}

/// The end of the text `a..b` at `p` in any case, character by character (`string_cmp_ic`).
fn same_text(e: Enc, s: &[u8], mut a: usize, b: usize, mut p: usize, pe: Enc) -> Option<usize> {
    let e = if pe.unicode() { e } else { pe };
    let (mut x, mut y) = (Vec::new(), Vec::new());
    while a < b {
        if p >= s.len() {
            return None;
        }
        x.clear();
        y.clear();
        a += fold_char(e, &s[a..], &mut x);
        p += fold_char(e, &s[p..], &mut y);
        if x != y {
            return None;
        }
    }
    Some(p)
}

/// The first `b` in `s` from `p` on.
#[inline]
pub fn find_byte(s: &[u8], b: u8, p: usize) -> Option<usize> {
    let t = s.get(p..)?;
    // (the compiler makes the test of a block one of vectors)
    let mut i = 0;
    for c in t.chunks_exact(32) {
        if c.iter().fold(0u8, |f, x| f | (*x == b) as u8) != 0 {
            break;
        }
        i += 32;
    }
    t[i..].iter().position(|x| *x == b).map(|k| p + i + k)
}

/// `starts_with`, without a call: most are short, or differ at once.
#[inline(always)]
fn starts(s: &[u8], l: &[u8]) -> bool { s.len() >= l.len() && s[0] == l[0] && s.iter().zip(l).all(|(x, y)| x == y) }

/// The first `l` (not empty) in `s` from `p` on.
pub fn find(s: &[u8], l: &[u8], mut p: usize) -> Option<usize> {
    let last = s.len().checked_sub(l.len())?;
    let (a, z, k) = (l[0], l[l.len() - 1], l.len() - 1);
    // Blocks where its first and its last byte are nowhere as far apart as they should be are passed over.
    while p + 32 <= last + 1 {
        let (x, y) = (&s[p..p + 32], &s[p + k..p + k + 32]);
        if x.iter().zip(y).fold(0u8, |f, (x, y)| f | ((*x == a) & (*y == z)) as u8) != 0 {
            for i in p..p + 32 {
                if s[i] == a && s[i + k] == z && s[i..].starts_with(l) {
                    return Some(i);
                }
            }
        }
        p += 32;
        // (the last block is not a whole one: it overlaps with the one before)
        if p <= last && p + 32 > last + 1 {
            p = last + 1 - 32;
            let (x, y) = (&s[p..p + 32], &s[p + k..p + k + 32]);
            if x.iter().zip(y).fold(0u8, |f, (x, y)| f | ((*x == a) & (*y == z)) as u8) == 0 {
                return None;
            }
        }
    }
    (p..=last).find(|&i| s[i] == a && s[i + k] == z && s[i..].starts_with(l))
}
