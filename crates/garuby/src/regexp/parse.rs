//! Pattern → tree, after Onigmo's regparse.c (Ruby's syntax only): the same tokens, the same nodes and the
//! same errors and warnings, so that what the later passes decide by the tree's shape comes out the same.

use super::class::{CClass, ClassErr, code_len};
use super::uni;
use crate::enc::{Enc, RAW};

pub const IGNORECASE: u32 = 1;
pub const EXTEND: u32 = 2;
pub const MULTILINE: u32 = 4;
/// `\d \s \w \h` and the like are of ASCII; `[[:x:]]` and `\b` are not then, with these two.
pub const ASCII_RANGE: u32 = 8;
pub const POSIX_ALL: u32 = 16;
pub const WORD_BOUND_ALL: u32 = 32;

pub const INF: u32 = !0;
const MAX_REPEAT: u32 = 100_000;
const MAX_BACKREF: u32 = 1000;
const MAX_GROUPS: usize = 32767;
const MAX_DEPTH: u32 = 4096;

pub type Id = u32;
/// The error's message.
pub type PResult<T> = Result<T, String>;

pub fn fail<T>(m: &str) -> PResult<T> { Err(m.to_string()) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    BeginBuf,
    EndBuf,
    SemiEndBuf,
    BeginLine,
    EndLine,
    BeginPos,
    /// Of ASCII?
    WordBound(bool),
    NotWordBound(bool),
    Keep,
    Ahead,
    AheadNot,
    Behind,
    BehindNot,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Enclose {
    Memory(usize),
    Option(u32),
    Atomic,
    /// The group that is asked; by name?
    Condition(usize, bool),
    Absent,
}

/// `Quant::empty`: what is repeated may be empty, ...
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Empty {
    No,
    Yes,
    /// ... and has groups,
    Mem,
    /// ... and a recursion.
    Rec,
}

#[derive(Clone, Debug)]
pub enum Node {
    Str { s: Vec<u8>, raw: bool, fold: bool },
    Class(Box<CClass>),
    /// `\w`
    Word { not: bool, ascii: bool },
    Any,
    Backref { nums: Vec<usize>, named: bool, level: Option<i32>, recursion: bool, varlen: bool },
    Quant { of: Id, lo: u32, up: u32, greedy: bool, empty: Empty, referred: bool, in_repeat: bool, next: Option<u8> },
    Enclose { of: Id, kind: Enclose, st: State },
    Anchor { kind: Anchor, of: Option<Id>, chars: i32 },
    List(Vec<Id>),
    Alt(Vec<Id>),
    Call { name: Vec<u8>, num: usize, recursion: bool },
}

/// Of an `Enclose`.
#[derive(Clone, Copy, Default, Debug)]
pub struct State {
    pub named: bool,
    pub called: bool,
    pub recursion: bool,
    pub mark1: bool,
    pub mark2: bool,
    pub min: Option<usize>,
    pub chars: Option<usize>,
}

pub struct Tree {
    pub nodes: Vec<Node>,
    pub root: Id,
    /// The node of each group (0: the whole pattern, if it is called).
    pub mem: Vec<Option<Id>>,
    /// The groups of a name; the names in the order they come.
    pub names: Vec<(Vec<u8>, Vec<usize>)>,
    pub num_named: usize,
    pub num_call: usize,
    /// The message, and whether it is for `$VERBOSE` only.
    pub warnings: Vec<(String, bool)>,
    pub enc: Enc,
}

impl Tree {
    pub fn add_node(&mut self, n: Node) -> Id {
        self.nodes.push(n);
        self.nodes.len() as Id - 1
    }
    pub fn at(&self, i: Id) -> &Node { &self.nodes[i as usize] }
    pub fn at_mut(&mut self, i: Id) -> &mut Node { &mut self.nodes[i as usize] }
    pub fn str_node(&mut self, s: Vec<u8>, raw: bool) -> Id { self.add_node(Node::Str { s, raw, fold: false }) }
    pub fn enclose(&mut self, kind: Enclose, of: Id) -> Id { self.add_node(Node::Enclose { of, kind, st: State::default() }) }
    pub fn quant(&mut self, lo: u32, up: u32, greedy: bool, of: Id) -> Id { self.add_node(Node::Quant { of, lo, up, greedy, empty: Empty::No, referred: false, in_repeat: false, next: None }) }
    pub fn groups(&self) -> usize { self.mem.len() - 1 }
}

#[derive(Clone, Debug)]
enum Tok {
    Eot,
    /// The base: 8 or 16.
    Raw(u8, u32),
    Char,
    Str,
    Code(u32),
    Any,
    Type(u32, bool),
    Backref { nums: Vec<usize>, named: bool, level: Option<i32> },
    Call { name: Vec<u8>, num: i64, rel: bool },
    Anchor(Anchor),
    Repeat { lo: u32, up: u32, greedy: bool, possessive: bool },
    Alt,
    Open,
    Close,
    ClassOpen,
    Prop(bool),
    LineBreak,
    Grapheme,
    Keep,
    ClassClose,
    Range,
    PosixOpen,
    And,
    Nested,
}

struct Parser<'a> {
    t: Tree,
    s: &'a [u8],
    p: usize,
    e: Enc,
    option: u32,
    depth: u32,
    tok: Tok,
    /// The character of the token, whether it was after a `\`, where it is.
    c: u32,
    escaped: bool,
    back: usize,
    class_size: usize,
    dup: bool,
    dup_told: bool,
}

/// What a name in `\k<..>` and the like is.
struct Name {
    text: Vec<u8>,
    num: Option<i64>,
    level: Option<i32>,
}

/// The two states of a class being read (`CCSTATE`, `CCVALTYPE`).
#[derive(Clone, Copy, PartialEq)]
enum CcState {
    Value,
    Range,
    Complete,
    Start,
}
#[derive(Clone, Copy, PartialEq)]
enum CcVal {
    Byte,
    Code,
    Class,
}

/// A class and the one of the same without what the options say of ASCII (`asc_cc`, for the foldings).
struct Pair {
    cc: CClass,
    asc: Option<CClass>,
}

fn digit(c: u32) -> bool { c < 0x80 && (c as u8).is_ascii_digit() }
fn xdigit(c: u32) -> Option<u32> { char::from_u32(c)?.to_digit(16) }

/// `reduce`'s table: child, then parent.
#[derive(Clone, Copy, PartialEq)]
enum Reduce {
    AsIs,
    Del,
    Star,
    StarLazy,
    Lazy,
    PlusLazy,
}

/// `? * + ?? *? +?`: 0 to 5.
fn popular(lo: u32, up: u32, greedy: bool) -> Option<usize> {
    let n = match (lo, up) {
        (0, 1) => 0,
        (0, INF) => 1,
        (1, INF) => 2,
        _ => return None,
    };
    Some(if greedy { n } else { n + 3 })
}

fn reduce_kind(child: usize, parent: usize) -> Reduce {
    use Reduce::*;
    const T: [[Reduce; 6]; 6] = [
        [Del, Star, Star, Lazy, StarLazy, AsIs],
        [Del, Del, Del, PlusLazy, PlusLazy, Del],
        [Star, Star, Del, AsIs, PlusLazy, Del],
        [Del, StarLazy, StarLazy, Del, StarLazy, StarLazy],
        [Del, Del, Del, Del, Del, Del],
        [AsIs, AsIs, AsIs, StarLazy, StarLazy, Del],
    ];
    T[child][parent]
}

impl Tree {
    /// `onig_reduce_nested_quantifier`: `parent` repeats `child`.
    pub fn reduce(&mut self, parent: Id, child: Id) {
        let q = |n: &Node| match *n {
            Node::Quant { of, lo, up, greedy, .. } => (of, lo, up, greedy),
            _ => unreachable!(),
        };
        let ((_, plo, pup, pg), (inner, clo, cup, cg)) = (q(self.at(parent)), q(self.at(child)));
        let (Some(p), Some(c)) = (popular(plo, pup, pg), popular(clo, cup, cg)) else { return };
        let mut set = |i: Id, to: Id, l: u32, u: u32, g: bool| {
            if let Node::Quant { of, lo, up, greedy, .. } = self.at_mut(i) {
                (*of, *lo, *up, *greedy) = (to, l, u, g);
            }
        };
        match reduce_kind(c, p) {
            Reduce::Del => *self.at_mut(parent) = self.at(child).clone(),
            Reduce::Star => set(parent, inner, 0, INF, true),
            Reduce::StarLazy => set(parent, inner, 0, INF, false),
            Reduce::Lazy => set(parent, inner, 0, 1, false),
            Reduce::PlusLazy => {
                set(child, inner, 1, INF, true);
                set(parent, child, 0, 1, false);
            }
            Reduce::AsIs => set(parent, child, plo, pup, pg),
        }
    }
}

/// The foldings of all characters (`ONIGENC_APPLY_ALL_CASE_FOLD`): `f(from, to)`.
fn all_folds(e: Enc, f: &mut dyn FnMut(u32, &[u32]) -> PResult<()>) -> PResult<()> {
    if !e.unicode() {
        for c in b'A'..=b'Z' {
            f(c as u32, &[c as u32 + 32])?;
            f(c as u32 + 32, &[c as u32])?;
        }
        return Ok(());
    }
    let t = uni::folds();
    for (from, to) in &t.un1 {
        for (j, &c) in to.iter().enumerate() {
            f(c, &[*from])?;
            f(*from, &[c])?;
            for &d in &to[..j] {
                f(c, &[d])?;
                f(d, &[c])?;
            }
        }
    }
    let mut many = |from: &[u32], to: &[u32]| {
        for (j, &c) in to.iter().enumerate() {
            f(c, from)?;
            for (_, &d) in to.iter().enumerate().filter(|x| x.0 != j) {
                f(c, &[d])?;
            }
        }
        Ok(())
    };
    t.un2.iter().try_for_each(|(from, to)| many(from, to))?;
    t.un3.iter().try_for_each(|(from, to)| many(from, to))
}

/// `told` gets the warnings, also of a pattern that is wrong.
pub fn parse(s: &[u8], e: Enc, flags: u8, told: &mut Vec<(String, bool)>) -> PResult<Tree> {
    let t = Tree { nodes: Vec::new(), root: 0, mem: vec![None], names: Vec::new(), num_named: 0, num_call: 0, warnings: Vec::new(), enc: e };
    let option = (flags & 7) as u32 | ASCII_RANGE | POSIX_ALL | WORD_BOUND_ALL;
    let mut p = Parser { t, s, p: 0, e, option, depth: 0, tok: Tok::Eot, c: 0, escaped: false, back: 0, class_size: 0, dup: false, dup_told: false };
    let r = p.token().and_then(|_| p.subexp(false));
    *told = std::mem::take(&mut p.t.warnings);
    let mut root = r?;
    if p.t.num_call > 0 {
        root = p.t.enclose(Enclose::Memory(0), root);
        p.t.mem[0] = Some(root);
    }
    p.t.root = root;
    Ok(p.t)
}

impl Parser<'_> {
    fn end(&self) -> bool { self.p >= self.s.len() }
    fn code_at(&self, p: usize) -> (u32, usize) {
        match self.e.char_at(&self.s[p..]) {
            Some((c, n)) => ((c & !RAW) as u32, n),
            None => (0, 0),
        }
    }
    fn fetch(&mut self) -> u32 {
        let (c, n) = self.code_at(self.p);
        self.p += n;
        c
    }
    fn peek(&self) -> u32 { if self.end() { 0 } else { self.code_at(self.p).0 } }
    fn peek_is(&self, c: u8) -> bool { !self.end() && self.peek() == c as u32 }

    fn warn(&mut self, m: &str, verbose: bool) {
        let mut out = m.as_bytes().to_vec();
        // (Onigmo's buffer is of 256 bytes: a long pattern is not shown)
        if out.len() + self.s.len() * 4 + 4 < 256 {
            out.extend(b": /");
            let mut i = 0;
            while i < self.s.len() {
                let n = self.code_at(i).1.max(1);
                let b = self.s[i];
                if n > 1 || self.e.min_len() > 1 {
                    if self.e.min_len() == 1 {
                        out.extend(&self.s[i..i + n]);
                    } else {
                        self.s[i..i + n].iter().for_each(|b| out.extend(format!("\\x{b:02x}").bytes()));
                    }
                    i += n;
                    continue;
                }
                match b {
                    b'\\' => {
                        let k = if i + 1 < self.s.len() { self.code_at(i + 1).1.max(1) } else { 0 };
                        out.extend(&self.s[i..i + 1 + k]);
                        i += k;
                    }
                    b'/' => out.extend(b"\\/"),
                    0x20..=0x7e => out.push(b),
                    _ => out.extend(format!("\\x{b:02x}").bytes()),
                }
                i += 1;
            }
            out.push(b'/');
        }
        self.t.warnings.push((String::from_utf8_lossy(&out).into_owned(), verbose));
    }

    fn unescaped_in_class(&mut self, c: char) { self.warn(&format!("character class has '{c}' without escape"), false) }

    fn dup_check(&mut self) {
        if std::mem::take(&mut self.dup) && !self.dup_told {
            self.dup_told = true;
            self.warn("character class has duplicated range", true);
        }
    }

    fn named_error<T>(&self, m: &str, from: usize, to: usize) -> PResult<T> {
        let par = self.s.get(from..to).unwrap_or(&[]);
        let (cut, more) = if par.len() > 47 { (&par[..47], "...") } else { (par, "") };
        Err(m.replace("%n", &(String::from_utf8_lossy(cut).into_owned() + more)))
    }

    fn bad_class<T>(&mut self, r: Result<T, ClassErr>) -> PResult<T> {
        self.dup_check();
        r.map_err(|e| match e {
            ClassErr::TooManyRanges => "too many multibyte code ranges are specified",
            ClassErr::EmptyRange => "empty range in char class",
        }.to_string())
    }

    /// A decimal number; an Err if it is too big.
    fn number(&mut self) -> Result<u32, ()> {
        let mut n: u64 = 0;
        while !self.end() && digit(self.peek()) {
            n = n * 10 + (self.fetch() - 48) as u64;
            if n > i32::MAX as u64 {
                return Err(());
            }
        }
        Ok(n as u32)
    }

    fn radix(&mut self, base: u32, max: usize) -> Option<u32> {
        let mut n: u64 = 0;
        for _ in 0..max {
            let Some(d) = xdigit(self.peek()).filter(|&d| d < base && !self.end()) else { break };
            self.fetch();
            n = n * base as u64 + d as u64;
            if n > i32::MAX as u64 {
                return None;
            }
        }
        Some(n as u32)
    }

    fn interval(&mut self) -> PResult<bool> {
        const BIG: &str = "too big number for repeat range";
        let start = self.p;
        let Ok(lo) = self.number() else { return fail(BIG) };
        if lo > MAX_REPEAT {
            return fail(BIG);
        }
        let no_lo = self.p == start;
        let mut ok = !self.end();
        let mut up = lo;
        let mut fixed = false;
        if ok {
            if self.peek_is(b',') {
                self.fetch();
                let at = self.p;
                let Ok(n) = self.number() else { return fail(BIG) };
                if n > MAX_REPEAT {
                    return fail(BIG);
                }
                up = if self.p == at { INF } else { n };
                ok = !(no_lo && self.p == at);
            } else {
                fixed = true;
                ok = !no_lo;
            }
        }
        if !ok || self.end() || self.fetch() != b'}' as u32 {
            self.p = start;
            return Ok(false);
        }
        if up != INF && lo > up {
            return fail("upper is smaller than lower in repeat range");
        }
        // (`{n}?` is of what `{n}` gave: `{n}` is only greedy)
        let greedy = !(!fixed && self.peek_is(b'?'));
        if !greedy {
            self.fetch();
        }
        self.tok = Tok::Repeat { lo, up, greedy, possessive: false };
        Ok(true)
    }

    fn repeat(&mut self, lo: u32, up: u32) {
        let (mut greedy, mut possessive) = (true, false);
        if self.peek_is(b'?') {
            self.fetch();
            greedy = false;
        } else if self.peek_is(b'+') {
            self.fetch();
            possessive = true;
        }
        self.tok = Tok::Repeat { lo, up, greedy, possessive };
    }

    /// The character after a `\` at `self.p`: `\M-x`, `\C-x`, `\cx`, `\n` ...
    fn escaped_value(&mut self) -> PResult<u32> {
        if self.end() {
            return fail("end pattern at escape");
        }
        let c = self.fetch();
        let control = |p: &mut Self| -> PResult<u32> {
            if p.end() {
                return fail("end pattern at control");
            }
            let mut c = p.fetch();
            if c == b'?' as u32 {
                return Ok(0x7f);
            }
            if c == b'\\' as u32 {
                c = p.escaped_value()?;
            }
            Ok(c & 0x9f)
        };
        Ok(match u8::try_from(c).unwrap_or(0) {
            b'M' => {
                if self.end() {
                    return fail("end pattern at meta");
                }
                if self.fetch() != b'-' as u32 {
                    return fail("invalid meta-code syntax");
                }
                if self.end() {
                    return fail("end pattern at meta");
                }
                let mut c = self.fetch();
                if c == b'\\' as u32 {
                    c = self.escaped_value()?;
                }
                c & 0xff | 0x80
            }
            b'C' => {
                if self.end() {
                    return fail("end pattern at control");
                }
                if self.fetch() != b'-' as u32 {
                    return fail("invalid control-code syntax");
                }
                control(self)?
            }
            b'c' => control(self)?,
            b'n' => 10,
            b't' => 9,
            b'r' => 13,
            b'f' => 12,
            b'a' => 7,
            b'b' => 8,
            b'e' => 27,
            b'v' => 11,
            b if b.is_ascii_alphabetic() => {
                self.warn(&format!("Unknown escape \\{} is ignored", b as char), true);
                c
            }
            _ => c,
        })
    }

    /// `\x{..}`, `\xHH`: the token, or none if it is an `x`.
    fn hex_escape(&mut self) -> PResult<()> {
        if self.end() {
            return Ok(());
        }
        if self.peek_is(b'{') {
            let start = self.p;
            self.fetch();
            let at = self.p;
            let Some(n) = self.radix(16, 8) else { return fail("too big wide-char value") };
            if !self.end() && xdigit(self.peek()).is_some() {
                return fail("too long wide-char value");
            }
            if self.p > at && self.peek_is(b'}') {
                self.fetch();
                self.tok = Tok::Code(n);
            } else {
                self.p = start;
            }
            return Ok(());
        }
        let n = self.radix(16, 2).unwrap_or(0);
        self.c = n;
        self.tok = Tok::Raw(n as u8, 16);
        Ok(())
    }

    fn octal(&mut self, max: usize) -> PResult<()> {
        match self.radix(8, max) {
            Some(n) if n <= 0xff => {
                self.c = n;
                self.tok = Tok::Raw(n as u8, 8);
                Ok(())
            }
            _ => fail("too big number"),
        }
    }

    /// `\w \d \s \h` and their opposites.
    fn char_type(c: u8) -> Option<Tok> {
        let t = match c.to_ascii_lowercase() {
            b'w' => uni::WORD,
            b'd' => uni::DIGIT,
            b's' => uni::SPACE,
            b'h' => uni::XDIGIT,
            _ => return None,
        };
        Some(Tok::Type(t, c.is_ascii_uppercase()))
    }

    /// `\p{`, `\P{`, `\p{^`
    fn property(&mut self, c: u8) {
        if !self.peek_is(b'{') {
            self.warn(&format!("invalid Unicode Property \\{}", c as char), false);
            return;
        }
        self.fetch();
        let mut not = c == b'P';
        if self.peek_is(b'^') {
            self.fetch();
            not = !not;
        }
        self.tok = Tok::Prop(not);
    }

    fn token_in_class(&mut self) -> PResult<()> {
        self.escaped = false;
        if self.end() {
            self.tok = Tok::Eot;
            return Ok(());
        }
        let c = self.fetch();
        self.c = c;
        self.tok = Tok::Char;
        match u8::try_from(c).unwrap_or(0) {
            b']' => self.tok = Tok::ClassClose,
            b'-' => self.tok = Tok::Range,
            b'\\' => {
                if self.end() {
                    return fail("end pattern at escape");
                }
                let at = self.p;
                let c = self.fetch();
                self.c = c;
                self.escaped = true;
                let b = u8::try_from(c).unwrap_or(0);
                if let Some(t) = Self::char_type(b) {
                    self.tok = t;
                    return Ok(());
                }
                match b {
                    b'p' | b'P' if self.end() => {}
                    b'p' | b'P' => self.property(b),
                    b'x' => self.hex_escape()?,
                    b'u' | b'o' => {}
                    b'0'..=b'7' => {
                        self.p = at;
                        self.octal(3)?;
                    }
                    _ => {
                        self.p = at;
                        let v = self.escaped_value()?;
                        if v != c {
                            self.tok = Tok::Code(v);
                        }
                    }
                }
            }
            b'[' => {
                self.tok = Tok::Nested;
                if self.peek_is(b':') {
                    self.back = self.p;
                    self.fetch();
                    if self.closes_posix() { self.tok = Tok::PosixOpen } else { self.p = self.back }
                }
            }
            b'&' if self.peek_is(b'&') => {
                self.fetch();
                self.tok = Tok::And;
            }
            _ => {}
        }
        Ok(())
    }

    /// Is there a `:]` before the next `]` (`str_exist_check_with_esc`)?
    fn closes_posix(&self) -> bool {
        let (mut p, mut esc) = (self.p, false);
        while p < self.s.len() {
            let (c, n) = self.code_at(p);
            if esc {
                esc = false;
            } else if c == b':' as u32 {
                if p + n < self.s.len() && self.code_at(p + n).0 == b']' as u32 {
                    return true;
                }
            } else if c == b']' as u32 {
                return false;
            } else if c == b'\\' as u32 {
                esc = true;
            }
            p += n;
        }
        false
    }

    fn close_of(open: u32) -> u32 {
        (match open as u8 {
            b'<' => b'>',
            b'\'' => b'\'',
            b'(' => b')',
            _ => b'}',
        }) as u32
    }

    /// `fetch_name`: a name that ends with what closes `open`; `refers`: it may be a number.
    fn name(&mut self, open: u32, refers: bool) -> PResult<Name> {
        const BAD: &str = "invalid group name <%n>";
        const CHAR: &str = "invalid char in group name <%n>";
        let close = Self::close_of(open);
        let start = self.p;
        if self.end() {
            return fail("group name is empty");
        }
        let mut c = self.fetch();
        if c == close {
            return fail("group name is empty");
        }
        // 0: a name, 1: a number, 2: a `-` so far
        let mut kind = 0;
        let mut bad = None;
        if digit(c) {
            if refers { kind = 1 } else { bad = Some(BAD) }
        } else if c == b'-' as u32 {
            if refers { kind = 2 } else { bad = Some(BAD) }
        }
        let mut end = self.s.len();
        if bad.is_none() {
            while !self.end() {
                end = self.p;
                c = self.fetch();
                if c == close || c == b')' as u32 {
                    if kind == 2 {
                        bad = Some(BAD);
                    }
                    break;
                }
                if kind != 0 {
                    if digit(c) {
                        kind = 1;
                    } else {
                        bad = Some(if self.is_word(c) { BAD } else { CHAR });
                        break;
                    }
                }
            }
            if bad.is_none() {
                if c != close {
                    return self.named_error(BAD, start, self.s.len());
                }
                let text = self.s[start..end].to_vec();
                let num = if kind == 0 { None } else { Some(self.name_number(start, end)?) };
                return Ok(Name { text, num, level: None });
            }
        }
        // (up to the end of the name, for the message)
        while !self.end() {
            end = self.p;
            c = self.fetch();
            if c == close || c == b')' as u32 {
                break;
            }
        }
        if self.end() {
            end = self.s.len();
        }
        self.named_error(bad.unwrap(), start, end)
    }

    fn is_word(&self, c: u32) -> bool { super::class::is_ctype(self.e, c, uni::WORD) }

    /// `end`: of what the message about 0 shows (for `\k` Onigmo's is the end of the pattern).
    fn name_number(&mut self, start: usize, end: usize) -> PResult<i64> {
        let neg = self.s[start] == b'-';
        let after = std::mem::replace(&mut self.p, start + neg as usize);
        let n = self.number();
        self.p = after;
        match n {
            Err(()) => fail("too big number"),
            Ok(0) => self.named_error("invalid group name <%n>", start, end),
            Ok(n) => Ok(if neg { -(n as i64) } else { n as i64 }),
        }
    }

    /// `fetch_name_with_level`: `\k<name+1>`
    fn name_with_level(&mut self, open: u32) -> PResult<Name> {
        const BAD: &str = "invalid group name <%n>";
        let close = Self::close_of(open);
        let start = self.p;
        if self.end() {
            return fail("group name is empty");
        }
        let mut c = self.fetch();
        if c == close {
            return fail("group name is empty");
        }
        let mut kind = if digit(c) { 1 } else if c == b'-' as u32 { 2 } else { 0 };
        let mut bad = None;
        let mut end = self.s.len();
        while !self.end() {
            end = self.p;
            c = self.fetch();
            if c == close || matches!(u8::try_from(c), Ok(b')' | b'+' | b'-')) {
                if kind == 2 {
                    bad = Some(BAD);
                }
                break;
            }
            if kind != 0 {
                if digit(c) {
                    kind = 1;
                } else {
                    bad = Some(BAD);
                    kind = 0;
                }
            }
        }
        let mut level = None;
        if bad.is_none() && c != close {
            bad = Some(BAD);
            if c == b'+' as u32 || c == b'-' as u32 {
                if self.end() {
                    return self.named_error("invalid char in group name <%n>", start, end);
                }
                if digit(self.peek()) {
                    let Ok(n) = self.number() else { return fail("too big number") };
                    level = Some(if c == b'-' as u32 { -(n as i32) } else { n as i32 });
                    if !self.end() && self.fetch() == close {
                        bad = None;
                    }
                }
            }
            if bad.is_some() {
                end = self.s.len();
            }
        }
        if let Some(m) = bad {
            return self.named_error(m, start, end);
        }
        let num = if kind == 0 { None } else { Some(self.name_number(start, self.s.len())?) };
        Ok(Name { text: self.s[start..end].to_vec(), num, level })
    }

    fn groups_named(&self, n: &[u8]) -> Option<&Vec<usize>> { self.t.names.iter().find(|x| x.0 == n).map(|x| &x.1) }

    /// `\k<..>`
    fn named_backref(&mut self, open: u32) -> PResult<()> {
        let start = self.p;
        let n = self.name_with_level(open)?;
        let (nums, named) = match n.num {
            Some(k) => {
                let k = if k < 0 { self.t.groups() as i64 + 1 + k } else { k };
                if k <= 0 {
                    return fail("invalid backref number/name");
                }
                (vec![k as usize], false)
            }
            None => match self.groups_named(&n.text) {
                Some(v) => (v.clone(), true),
                None => return self.named_error("undefined name <%n> reference", start, start + n.text.len()),
            },
        };
        self.tok = Tok::Backref { nums, named, level: n.level };
        Ok(())
    }

    fn token(&mut self) -> PResult<()> {
        let entry = self.p;
        loop {
            if self.end() {
                self.tok = Tok::Eot;
                return Ok(());
            }
            self.tok = Tok::Str;
            self.escaped = false;
            let start = self.p;
            self.back = start;
            let c = self.fetch();
            self.c = c;
            let b = u8::try_from(c).unwrap_or(0);
            match b {
                b'\\' => return self.token_escape(),
                b'.' => self.tok = Tok::Any,
                b'*' => self.repeat(0, INF),
                b'+' => self.repeat(1, INF),
                b'?' => self.repeat(0, 1),
                b'{' => {
                    self.interval()?;
                }
                b'|' => self.tok = Tok::Alt,
                b'(' => {
                    if self.peek_is(b'?') {
                        let at = self.p;
                        self.fetch();
                        if self.peek_is(b'#') {
                            self.fetch();
                            loop {
                                if self.end() {
                                    return fail("end pattern in group");
                                }
                                match u8::try_from(self.fetch()).unwrap_or(0) {
                                    b'\\' if !self.end() => {
                                        self.fetch();
                                    }
                                    b')' => break,
                                    _ => {}
                                }
                            }
                            continue;
                        }
                        self.p = at;
                    }
                    self.tok = Tok::Open;
                }
                b')' => self.tok = Tok::Close,
                b'^' => self.tok = Tok::Anchor(Anchor::BeginLine),
                b'$' => self.tok = Tok::Anchor(Anchor::EndLine),
                b'[' => self.tok = Tok::ClassOpen,
                b']' if entry > 0 => self.warn("regular expression has ']' without escape", false),
                b'#' if self.option & EXTEND != 0 => {
                    while !self.end() && self.fetch() != 10 {}
                    continue;
                }
                b' ' | b'\t' | b'\n' | b'\r' | 12 if self.option & EXTEND != 0 => continue,
                _ => {}
            }
            return Ok(());
        }
    }

    fn token_escape(&mut self) -> PResult<()> {
        if self.end() {
            return fail("end pattern at escape");
        }
        self.back = self.p;
        let at = self.p;
        let c = self.fetch();
        self.c = c;
        self.escaped = true;
        let b = u8::try_from(c).unwrap_or(0);
        if let Some(t) = Self::char_type(b) {
            self.tok = t;
            return Ok(());
        }
        let ascii = self.option & ASCII_RANGE != 0 && self.option & WORD_BOUND_ALL == 0;
        let quoted = |p: &Self| p.peek_is(b'<') || p.peek_is(b'\'');
        match b {
            b'b' => self.tok = Tok::Anchor(Anchor::WordBound(ascii)),
            b'B' => self.tok = Tok::Anchor(Anchor::NotWordBound(ascii)),
            b'A' => self.tok = Tok::Anchor(Anchor::BeginBuf),
            b'Z' => self.tok = Tok::Anchor(Anchor::SemiEndBuf),
            b'z' => self.tok = Tok::Anchor(Anchor::EndBuf),
            b'G' => self.tok = Tok::Anchor(Anchor::BeginPos),
            b'x' => self.hex_escape()?,
            b'u' | b'o' | b'Q' => {}
            b'1'..=b'9' => {
                self.p = at;
                if let Ok(n) = self.number() && n <= MAX_BACKREF && (n as usize <= self.t.groups() || n <= 9) {
                    self.tok = Tok::Backref { nums: vec![n as usize], named: false, level: None };
                    return Ok(());
                }
                self.p = at;
                if b >= b'8' {
                    self.fetch();
                } else {
                    self.octal(3)?;
                }
            }
            b'0' => self.octal(2)?,
            b'k' if !self.end() => {
                if quoted(self) {
                    let open = self.fetch();
                    self.named_backref(open)?;
                } else {
                    self.warn("invalid back reference", false);
                }
            }
            b'g' if !self.end() => {
                if !quoted(self) {
                    self.warn("invalid subexp call", false);
                    return Ok(());
                }
                let open = self.fetch();
                let mut rel = false;
                if self.peek_is(b'0') {
                    self.fetch();
                    if !self.end() && self.peek() == Self::close_of(open) {
                        self.fetch();
                        self.tok = Tok::Call { name: Vec::new(), num: 0, rel: false };
                        return Ok(());
                    }
                } else if self.peek_is(b'+') {
                    self.fetch();
                    rel = true;
                }
                let n = self.name(open, true)?;
                self.tok = Tok::Call { num: n.num.unwrap_or(0), name: n.text, rel };
            }
            b'p' | b'P' => self.property(b),
            b'R' => self.tok = Tok::LineBreak,
            b'X' => self.tok = Tok::Grapheme,
            b'K' => self.tok = Tok::Keep,
            _ => {
                self.p = at;
                let v = self.escaped_value()?;
                if v != c {
                    self.tok = Tok::Code(v);
                } else {
                    self.p = at + self.code_at(at).1;
                }
            }
        }
        Ok(())
    }

    /// The property named up to the `}`.
    fn property_name(&mut self) -> PResult<u32> {
        let start = self.p;
        let mut end = start;
        while !self.end() {
            end = self.p;
            let c = self.fetch();
            match u8::try_from(c).unwrap_or(0) {
                b'}' => {
                    if let Some(t) = self.find_property(&self.s[start..end]) {
                        return Ok(t);
                    }
                    break;
                }
                b'(' | b')' | b'{' | b'|' => break,
                _ => {}
            }
        }
        self.named_error("invalid character property name {%n}", start, end)
    }

    fn find_property(&self, name: &[u8]) -> Option<u32> {
        let mut n = Vec::new();
        for c in self.e.chars(name) {
            match u8::try_from(c).ok().filter(u8::is_ascii)? {
                b' ' | b'-' | b'_' if self.e.unicode() => {}
                b => n.push(b.to_ascii_lowercase()),
            }
        }
        if self.e.unicode() {
            return uni::property(&n);
        }
        uni::POSIX.iter().find(|p| p.0.as_bytes() == n).map(|p| p.1)
    }

    fn add_ctype(&mut self, cc: &mut CClass, t: u32, not: bool, ascii: bool) -> PResult<()> {
        let r = cc.add_ctype(t, not, ascii, self.e, &mut self.dup);
        self.bad_class(r)
    }

    /// `[[:alpha:]]`; false if it is not one.
    fn posix(&mut self, w: &mut Pair) -> PResult<bool> {
        const BAD: &str = "invalid POSIX bracket type";
        let not = self.peek_is(b'^');
        if not {
            self.fetch();
        }
        let rest: Vec<u8> = self.e.chars(&self.s[self.p..]).take(8).map(|c| u8::try_from(c).unwrap_or(0)).collect();
        let ascii = self.option & ASCII_RANGE != 0 && self.option & POSIX_ALL == 0;
        if self.e.count(&self.s[self.p..]) >= 7 && let Some((n, t)) = uni::POSIX.iter().find(|p| rest.starts_with(p.0.as_bytes())) {
            (0..n.len()).for_each(|_| { self.fetch(); });
            if !rest[n.len()..].starts_with(b":]") {
                return fail(BAD);
            }
            self.add_ctype(&mut w.cc, *t, not, ascii)?;
            if let Some(a) = &mut w.asc && *t != uni::WORD && *t != uni::ASCII && !ascii {
                self.add_ctype(a, *t, not, ascii)?;
            }
            self.fetch();
            self.fetch();
            return Ok(true);
        }
        let mut i = 0;
        while !self.end() && !self.peek_is(b':') && !self.peek_is(b']') {
            self.fetch();
            i += 1;
            if i > 20 {
                break;
            }
        }
        if self.peek_is(b':') {
            self.fetch();
            if self.peek_is(b']') {
                return fail(BAD);
            }
        }
        Ok(false)
    }

    /// The value `v` read before is a member by itself.
    fn put_value(&mut self, w: &mut Pair, v: u32, kind: CcVal) -> PResult<()> {
        match kind {
            CcVal::Byte => {
                w.cc.set_dup(v, &mut self.dup);
                if let Some(a) = &mut w.asc {
                    a.set(v);
                }
            }
            CcVal::Code => {
                let r = w.cc.add(v, v, Some(&mut self.dup));
                self.bad_class(r)?;
                if let Some(a) = &mut w.asc {
                    let r = a.add(v, v, None);
                    self.bad_class(r)?;
                }
            }
            CcVal::Class => {}
        }
        self.dup_check();
        Ok(())
    }

    fn put_range(&mut self, w: &mut Pair, from: u32, to: u32, kinds: (CcVal, CcVal)) -> PResult<()> {
        if from > to {
            return fail("empty range in char class");
        }
        let (bytes, codes) = (kinds.0 == CcVal::Byte || kinds.1 == CcVal::Byte, kinds.0 == CcVal::Code || kinds.1 == CcVal::Code);
        if bytes && !codes && to > 0xff {
            return fail("invalid code point value");
        }
        for (i, c) in [Some(&mut w.cc), w.asc.as_mut()].into_iter().enumerate() {
            let Some(c) = c else { continue };
            if bytes {
                c.set_range(from, to, (i == 0).then_some(&mut self.dup));
            }
            if codes {
                let r = c.add(from, to, (i == 0).then_some(&mut self.dup));
                if let Err(e) = r {
                    return self.bad_class(Err(e));
                }
            }
        }
        self.dup_check();
        Ok(())
    }

    fn check_code(&self, c: u32) -> PResult<()> { if self.e.unicode() && char::from_u32(c).is_none() { fail("invalid code point value") } else { Ok(()) } }

    /// `[..]`, from after the `[` to after the `]`.
    fn char_class(&mut self) -> PResult<Pair> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return fail("parse depth limit over");
        }
        self.token_in_class()?;
        let neg = matches!(self.tok, Tok::Char) && self.c == b'^' as u32 && !self.escaped;
        if neg {
            self.token_in_class()?;
        }
        if matches!(self.tok, Tok::ClassClose) {
            if !self.closes_later() {
                return fail("empty char-class");
            }
            self.unescaped_in_class(']');
            self.tok = Tok::Char;
        }
        let new = |i: bool| Pair { cc: CClass::default(), asc: i.then(CClass::default) };
        let icase = self.option & IGNORECASE != 0;
        let mut w = new(icase);
        let mut prev: Option<Pair> = None;
        let mut and_start = false;
        let mut state = CcState::Start;
        // The value read last, a range's start perhaps.
        let mut last = (0, CcVal::Class);
        while !matches!(self.tok, Tok::ClassClose) {
            let mut fetched = false;
            // The next value, if the token is one.
            let mut val: Option<(u32, CcVal)> = None;
            let mut next_class = false;
            let by_len = |p: &Self, c: u32| match code_len(p.e, c) {
                Some(1) => Ok((c, CcVal::Byte)),
                Some(_) => Ok((c, CcVal::Code)),
                None => fail("invalid code point value"),
            };
            match self.tok.clone() {
                Tok::Char => val = Some(by_len(self, self.c)?),
                Tok::Raw(b, base) => {
                    let (c, more) = self.raw_in_class(b, base)?;
                    fetched = more;
                    val = Some((c, if self.e.single() || code_len(self.e, c) == Some(1) { CcVal::Byte } else { CcVal::Code }));
                }
                Tok::Code(c) => {
                    self.check_code(c)?;
                    val = Some(by_len(self, c)?);
                }
                Tok::PosixOpen => {
                    let back = self.back;
                    if self.posix(&mut w)? {
                        next_class = true;
                    } else {
                        self.unescaped_in_class('[');
                        self.p = back;
                        val = Some(by_len(self, b'[' as u32)?);
                    }
                }
                Tok::Type(t, not) => {
                    let ascii = self.option & ASCII_RANGE != 0;
                    self.add_ctype(&mut w.cc, t, not, ascii)?;
                    if let Some(a) = &mut w.asc && t != uni::WORD {
                        let r = a.add_ctype(t, not, ascii, self.e, &mut self.dup);
                        self.bad_class(r)?;
                    }
                    next_class = true;
                }
                Tok::Prop(not) => {
                    let t = self.property_name()?;
                    self.add_ctype(&mut w.cc, t, not, false)?;
                    if let Some(a) = &mut w.asc && t != uni::ASCII {
                        let r = a.add_ctype(t, not, false, self.e, &mut self.dup);
                        self.bad_class(r)?;
                    }
                    next_class = true;
                }
                Tok::Range => match state {
                    CcState::Value | CcState::Complete => {
                        self.token_in_class()?;
                        fetched = true;
                        let dash = Some(by_len(self, b'-' as u32)?);
                        match self.tok {
                            Tok::ClassClose => val = dash,
                            Tok::And => {
                                self.unescaped_in_class('-');
                                val = dash;
                            }
                            _ if state == CcState::Complete => {
                                self.unescaped_in_class('-');
                                val = dash;
                            }
                            _ if last.1 == CcVal::Class => return fail("unmatched range specifier in char-class"),
                            _ => state = CcState::Range,
                        }
                    }
                    CcState::Start => {
                        self.token_in_class()?;
                        fetched = true;
                        if matches!(self.tok, Tok::Range) || and_start {
                            self.unescaped_in_class('-');
                        }
                        val = Some(by_len(self, b'-' as u32)?);
                    }
                    CcState::Range => {
                        self.unescaped_in_class('-');
                        val = Some((b'-' as u32, CcVal::Byte));
                    }
                },
                Tok::Nested => {
                    let inner = self.char_class()?;
                    let r = w.cc.or(&inner.cc, self.e, &mut self.dup);
                    self.bad_class(r)?;
                    if let (Some(a), Some(b)) = (&mut w.asc, &inner.asc) {
                        let r = a.or(b, self.e, &mut self.dup);
                        self.bad_class(r)?;
                    }
                }
                Tok::And => {
                    if state == CcState::Value {
                        self.put_value(&mut w, last.0, last.1)?;
                    }
                    and_start = true;
                    state = CcState::Start;
                    let done = std::mem::replace(&mut w, new(icase));
                    prev = Some(self.and_pair(prev.take(), done)?);
                }
                Tok::Eot => return fail("premature end of char-class"),
                _ => return fail("internal parser error (bug)"),
            }
            if next_class {
                if state == CcState::Range {
                    return fail("char-class value at end of range");
                }
                if state == CcState::Value {
                    self.put_value(&mut w, last.0, last.1)?;
                }
                state = CcState::Value;
                last.1 = CcVal::Class;
            }
            if let Some((c, kind)) = val {
                match state {
                    CcState::Value => self.put_value(&mut w, last.0, last.1)?,
                    CcState::Range => {
                        self.put_range(&mut w, last.0, c, (last.1, kind))?;
                        state = CcState::Complete;
                    }
                    CcState::Complete | CcState::Start => state = CcState::Value,
                }
                last = (c, kind);
            }
            if !fetched {
                self.token_in_class()?;
            }
        }
        if state == CcState::Value {
            self.put_value(&mut w, last.0, last.1)?;
        }
        if prev.is_some() {
            w = self.and_pair(prev, w)?;
        }
        w.cc.not = neg;
        if let Some(a) = &mut w.asc {
            a.not = neg;
        }
        self.depth -= 1;
        Ok(w)
    }

    fn and_pair(&mut self, prev: Option<Pair>, w: Pair) -> PResult<Pair> {
        let Some(mut p) = prev else { return Ok(w) };
        let r = p.cc.and(&w.cc, self.e);
        self.bad_class(r)?;
        if let (Some(a), Some(b)) = (&mut p.asc, &w.asc) {
            let r = a.and(b, self.e);
            self.bad_class(r)?;
        }
        Ok(p)
    }

    /// There is a `]` after this one (`code_exist_check`).
    fn closes_later(&self) -> bool {
        let (mut p, mut esc) = (self.p, false);
        while p < self.s.len() {
            if esc {
                // (as Onigmo: the character after a `\` is looked at again)
                esc = false;
                continue;
            }
            let (c, n) = self.code_at(p);
            p += n;
            if c == b']' as u32 {
                return true;
            }
            esc = c == b'\\' as u32;
        }
        false
    }

    /// The character that `\xHH` escapes in a row make; whether a token after them was read.
    fn raw_in_class(&mut self, b: u8, base: u32) -> PResult<(u32, bool)> {
        if self.e.single() {
            return Ok((b as u32, false));
        }
        let mut buf = vec![b];
        let mut fetched = false;
        let first = self.p;
        while self.e.precise_len(&buf).is_none() && buf.len() < 6 {
            self.token_in_class()?;
            match self.tok {
                Tok::Raw(c, x) if x == base => buf.push(c),
                _ => {
                    fetched = true;
                    break;
                }
            }
        }
        match self.e.precise_len(&buf) {
            Some(n) if n == buf.len() => {
                if n == 1 {
                    self.p = first;
                    fetched = false;
                }
                Ok(((self.e.char_at(&buf).unwrap().0 & !RAW) as u32, fetched))
            }
            _ => fail(if fetched || matches!(self.tok, Tok::Eot) { "too short multibyte code string" } else { "invalid code point value" }),
        }
    }

    fn count_class(&mut self, c: &CClass) -> PResult<()> {
        self.class_size += c.mb.as_ref().map_or(0, |v| v.len() * 8 + 4);
        if self.class_size > i32::MAX as usize / 4 { fail("too big compiled program") } else { Ok(()) }
    }

    /// `cclass_case_fold`: the class with the characters that fold to its own; the node, an `Alt` if some fold to more than one.
    fn fold_class(&mut self, mut cc: CClass, asc: Option<&CClass>) -> PResult<Id> {
        let e = self.e;
        let mut strs: Vec<Vec<u8>> = Vec::new();
        let same = asc.is_none();
        // (`asc` None: the class itself, as it grows)
        all_folds(e, &mut |from, to| {
            let add = (from < 0x80) == (to[0] < 0x80) || if same { cc.has(e, from) != cc.not } else { asc.is_some_and(|a| a.has(e, from) != a.not) };
            // (`onig_is_code_in_cc` minds the `^`: `is_in != 0 && !not || is_in == 0 && not`)
            let member = cc.has(e, from) != cc.not;
            if let [c] = *to {
                if member && add {
                    if code_len(e, c) == Some(1) { cc.set(c) } else { cc.add(c, c, None).map_err(|_| "too many multibyte code ranges are specified")? }
                }
            } else if member && !cc.not {
                let mut s = Vec::new();
                to.iter().for_each(|&c| { let _ = e.encode(c, &mut s); });
                strs.push(s);
            }
            Ok(())
        })?;
        let id = self.t.add_node(Node::Class(Box::new(cc)));
        if strs.is_empty() {
            return Ok(id);
        }
        let mut alts = vec![id];
        alts.extend(strs.into_iter().map(|s| self.t.add_node(Node::Str { s, raw: false, fold: true })));
        Ok(self.t.add_node(Node::Alt(alts)))
    }

    fn prop_class(&mut self, name: &str) -> PResult<CClass> {
        let mut c = CClass::default();
        let t = uni::property(name.as_bytes()).ok_or("invalid character property name")?;
        self.add_ctype(&mut c, t, false, false)?;
        Ok(c)
    }
    fn class_id(&mut self, name: &str) -> PResult<Id> {
        let c = self.prop_class(name)?;
        Ok(self.t.add_node(Node::Class(Box::new(c))))
    }
    fn repeated(&mut self, name: &str, lo: u32, up: u32) -> PResult<Id> {
        let c = self.class_id(name)?;
        Ok(self.t.quant(lo, up, true, c))
    }
    fn encoded(&self, cs: &[u32]) -> Vec<u8> {
        let mut s = Vec::new();
        cs.iter().for_each(|&c| { let _ = self.e.encode(c, &mut s); });
        s
    }

    /// `\R`: `(?>\r\n|[\n-\r\u{85}\u{2028}\u{2029}])`
    fn linebreak(&mut self) -> PResult<Id> {
        let s = self.encoded(&[13, 10]);
        let left = self.t.str_node(s, true);
        let mut c = CClass::default();
        if self.e.min_len() > 1 {
            let r = c.add(10, 13, None);
            self.bad_class(r)?;
        } else {
            c.set_range(10, 13, None);
        }
        if self.e.unicode() {
            let r = c.add(0x85, 0x85, None).and_then(|_| c.add(0x2028, 0x2029, None));
            self.bad_class(r)?;
        }
        let right = self.t.add_node(Node::Class(Box::new(c)));
        let alt = self.t.add_node(Node::Alt(vec![left, right]));
        Ok(self.t.enclose(Enclose::Atomic, alt))
    }

    /// `\X` (UAX #29, as `node_extended_grapheme_cluster` has it).
    fn grapheme(&mut self) -> PResult<Id> {
        let s = self.encoded(&[13, 10]);
        let crlf = self.t.str_node(s, true);
        let any = self.t.add_node(Node::Any);
        let any = self.t.enclose(Enclose::Option(self.option | MULTILINE), any);
        if !self.e.unicode() {
            let alt = self.t.add_node(Node::Alt(vec![crlf, any]));
            return Ok(self.t.enclose(Enclose::Atomic, alt));
        }
        const B: &str = "graphemeclusterbreak=";
        let wide = self.e.min_len() > 1;
        let mut control = self.prop_class(&format!("{B}control"))?;
        for c in [10, 13] {
            if wide { let _ = control.add(c, c, None); } else { control.set(c) }
        }
        let mut other = control.clone();
        other.not = true;
        let control = self.t.add_node(Node::Class(Box::new(control)));
        let prepend = self.repeated(&format!("{B}prepend"), 0, INF)?;
        // L* (V+ | LV V* | LVT) T*
        let v1 = self.repeated(&format!("{B}v"), 1, INF)?;
        let lv = self.class_id(&format!("{B}lv"))?;
        let v0 = self.repeated(&format!("{B}v"), 0, INF)?;
        let lvv = self.t.add_node(Node::List(vec![lv, v0]));
        let lvt = self.class_id(&format!("{B}lvt"))?;
        let mid = self.t.add_node(Node::Alt(vec![v1, lvv, lvt]));
        let l0 = self.repeated(&format!("{B}l"), 0, INF)?;
        let t0 = self.repeated(&format!("{B}t"), 0, INF)?;
        let hangul = self.t.add_node(Node::List(vec![l0, mid, t0]));
        let l1 = self.repeated(&format!("{B}l"), 1, INF)?;
        let t1 = self.repeated(&format!("{B}t"), 1, INF)?;
        let ri = self.repeated("regionalindicator", 2, 2)?;
        // \p{ExtPict} (Extend* ZWJ \p{ExtPict})*
        let pict = self.class_id("extendedpictographic")?;
        let ext = self.repeated(&format!("{B}extend"), 0, INF)?;
        let s = self.encoded(&[0x200d]);
        let zwj = self.t.str_node(s, true);
        let pict2 = self.class_id("extendedpictographic")?;
        let more = self.t.add_node(Node::List(vec![ext, zwj, pict2]));
        let more = self.t.quant(0, INF, true, more);
        let picts = self.t.add_node(Node::List(vec![pict, more]));
        let conjunct = |p: &mut Self, extend_only: bool| -> PResult<Id> {
            let mut l = p.prop_class("incb=linker")?;
            if extend_only {
                let x = p.prop_class(&format!("{B}extend"))?;
                let r = l.and(&x, p.e);
                p.bad_class(r)?;
            }
            let l = p.t.add_node(Node::Class(Box::new(l)));
            let x = p.repeated("incb=extend", 0, INF)?;
            let c = p.class_id("incb=consonant")?;
            Ok(p.t.add_node(Node::List(vec![l, x, c])))
        };
        let linker = conjunct(self, false)?;
        let other = self.t.add_node(Node::Class(Box::new(other)));
        let core = self.t.add_node(Node::Alt(vec![hangul, l1, t1, ri, picts, linker, other]));
        let post1 = conjunct(self, true)?;
        let mut x = self.prop_class(&format!("{B}extend"))?;
        let sp = uni::property(format!("{B}spacingmark").as_bytes()).ok_or("invalid character property name")?;
        self.add_ctype(&mut x, sp, false, false)?;
        let r = x.add(0x200d, 0x200d, None);
        self.bad_class(r)?;
        let post2 = self.t.add_node(Node::Class(Box::new(x)));
        let post = self.t.add_node(Node::Alt(vec![post1, post2]));
        let post = self.t.quant(0, INF, true, post);
        let cluster = self.t.add_node(Node::List(vec![prepend, core, post]));
        let alt = self.t.add_node(Node::Alt(vec![crlf, control, cluster, any]));
        let atomic = self.t.enclose(Enclose::Atomic, alt);
        Ok(self.t.enclose(Enclose::Option(self.option & !IGNORECASE), atomic))
    }

    /// A list of alternatives up to the end, or up to the `)` that ends a group.
    fn subexp(&mut self, group: bool) -> PResult<Id> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return fail("parse depth limit over");
        }
        let mut alts = vec![self.branch(group)?];
        while matches!(self.tok, Tok::Alt) {
            self.token()?;
            alts.push(self.branch(group)?);
        }
        if group && !matches!(self.tok, Tok::Close) {
            return fail("end pattern with unmatched parenthesis");
        }
        self.depth -= 1;
        Ok(if alts.len() == 1 { alts[0] } else { self.t.add_node(Node::Alt(alts)) })
    }

    fn ends_branch(&self, group: bool) -> bool { matches!(self.tok, Tok::Eot | Tok::Alt) || group && matches!(self.tok, Tok::Close) }

    fn branch(&mut self, group: bool) -> PResult<Id> {
        let first = self.exp(group)?;
        if self.ends_branch(group) {
            return Ok(first);
        }
        let mut items = vec![first];
        while !self.ends_branch(group) {
            let n = self.exp(group)?;
            match self.t.at(n) {
                Node::List(v) => items.extend(v.clone()),
                _ => items.push(n),
            }
        }
        Ok(self.t.add_node(Node::List(items)))
    }

    /// The characters from the token on that are a string; the token after them is read.
    fn string(&mut self, mut s: Vec<u8>) -> PResult<Id> {
        loop {
            self.token()?;
            match self.tok {
                Tok::Str => s.extend_from_slice(&self.s[self.back..self.p]),
                Tok::Code(c) => {
                    self.check_code(c)?;
                    self.put_code(c, &mut s)?;
                }
                _ => return Ok(self.t.str_node(s, false)),
            }
        }
    }
    fn put_code(&self, c: u32, s: &mut Vec<u8>) -> PResult<()> { self.e.encode(c, s).or_else(|_| fail("invalid code point value")) }

    /// One expression with what repeats it; the token after it is read.
    fn exp(&mut self, group: bool) -> PResult<Id> {
        if self.ends_branch(group) {
            return Ok(self.t.str_node(Vec::new(), false));
        }
        let mut depth = self.depth;
        let mut grouped = false;
        // The token after it is read already.
        let mut read = false;
        let id = match self.tok.clone() {
            Tok::Open => {
                let (n, kind) = self.enclose()?;
                match kind {
                    Opened::Group => grouped = true,
                    Opened::Node => {}
                    // `(?i)`: the rest of the group is in it
                    Opened::Option(o) => {
                        let prev = std::mem::replace(&mut self.option, o);
                        self.token()?;
                        let rest = self.subexp(group);
                        self.option = prev;
                        return Ok(self.t.enclose(Enclose::Option(o), rest?));
                    }
                }
                n
            }
            Tok::Close => return fail("unmatched close parenthesis"),
            Tok::LineBreak => self.linebreak()?,
            Tok::Grapheme => self.grapheme()?,
            Tok::Keep => self.t.add_node(Node::Anchor { kind: Anchor::Keep, of: None, chars: -1 }),
            Tok::Str => {
                read = true;
                self.string(self.s[self.back..self.p].to_vec())?
            }
            Tok::Raw(b, _) => {
                read = true;
                self.raw_string(b)?
            }
            Tok::Code(c) => {
                read = true;
                self.check_code(c)?;
                let mut s = Vec::new();
                self.put_code(c, &mut s)?;
                self.string(s)?
            }
            Tok::Type(uni::WORD, not) => self.t.add_node(Node::Word { not, ascii: self.option & ASCII_RANGE != 0 }),
            Tok::Type(t, not) => {
                let mut c = CClass::default();
                self.add_ctype(&mut c, t, false, self.option & ASCII_RANGE != 0)?;
                c.not = not;
                self.count_class(&c)?;
                self.t.add_node(Node::Class(Box::new(c)))
            }
            Tok::Prop(not) => {
                let t = self.property_name()?;
                let mut c = CClass::default();
                self.add_ctype(&mut c, t, false, false)?;
                c.not = not;
                self.count_class(&c)?;
                if self.option & IGNORECASE != 0 && t != uni::ASCII { self.fold_class(c, None)? } else { self.t.add_node(Node::Class(Box::new(c))) }
            }
            Tok::ClassOpen => {
                let w = self.char_class()?;
                if let Some(c) = w.cc.only() {
                    read = true;
                    let mut s = Vec::new();
                    self.put_code(c, &mut s)?;
                    self.string(s)?
                } else {
                    self.count_class(&w.cc)?;
                    if self.option & IGNORECASE != 0 { self.fold_class(w.cc, w.asc.as_ref())? } else { self.t.add_node(Node::Class(Box::new(w.cc))) }
                }
            }
            Tok::Any => self.t.add_node(Node::Any),
            Tok::Backref { nums, named, level } => {
                let varlen = self.option & IGNORECASE != 0 && !self.e.single() && !matches!(self.e.kind(), crate::enc::Kind::Utf32(_));
                // (a reference in the group itself)
                let recursion = nums.iter().any(|&n| n <= self.t.groups() && self.t.mem[n].is_none());
                self.t.add_node(Node::Backref { nums, named, level, recursion, varlen })
            }
            Tok::Call { name, mut num, rel } => {
                if num < 0 || rel {
                    if num > MAX_GROUPS as i64 {
                        return fail("invalid backref number/name");
                    }
                    if num > 0 {
                        num -= 1;
                    }
                    num += self.t.groups() as i64 + 1;
                    if num <= 0 {
                        return fail("invalid backref number/name");
                    }
                }
                self.t.num_call += 1;
                self.t.add_node(Node::Call { name, num: num as usize, recursion: false })
            }
            Tok::Anchor(kind) => self.t.add_node(Node::Anchor { kind, of: None, chars: -1 }),
            Tok::Repeat { .. } => return fail("target of repeat operator is not specified"),
            _ => return fail("internal parser error (bug)"),
        };
        if !read {
            self.token()?;
        }
        // What the repeats are of: a node, or the last of the list that a string was split into.
        let mut top = id;
        let mut target = id;
        while let Tok::Repeat { lo, up, greedy, possessive, .. } = self.tok {
            depth += 1;
            if depth > MAX_DEPTH {
                return fail("parse depth limit over");
            }
            let mut new = self.t.quant(lo, up, greedy, target);
            let split = self.set_quantifier(new, target, grouped)?;
            if possessive {
                new = self.t.enclose(Enclose::Atomic, new);
            }
            match split {
                Split::Same => new = target,
                Split::Last(head) => {
                    let list = self.t.add_node(Node::List(vec![head, new]));
                    self.replace(&mut top, target, list);
                    target = new;
                    self.token()?;
                    continue;
                }
                Split::All => {}
            }
            if new != target {
                self.replace(&mut top, target, new);
                target = new;
            }
            self.token()?;
        }
        Ok(top)
    }

    /// `new` in the place of `old`: the top, or the last item of the top list.
    fn replace(&mut self, top: &mut Id, old: Id, new: Id) {
        if *top == old {
            *top = new;
        } else if let Node::List(v) = self.t.at_mut(*top) {
            replace_last(v, old, new);
        }
    }

    fn raw_string(&mut self, b: u8) -> PResult<Id> {
        let mut s = vec![b];
        loop {
            if s.len() >= self.e.min_len() {
                match self.e.precise_len(&s) {
                    Some(n) if n == s.len() => {
                        self.token()?;
                        return Ok(self.t.str_node(s, false));
                    }
                    _ if self.e.single() => {
                        self.token()?;
                        return Ok(self.t.str_node(s, false));
                    }
                    _ if self.e.bad_len(&s).1 => {}
                    _ => return fail("invalid code point value"),
                }
            }
            self.token()?;
            match self.tok {
                Tok::Raw(b, _) => s.push(b),
                _ => return fail("too short multibyte code string"),
            }
        }
    }

    fn set_quantifier(&mut self, q: Id, target: Id, grouped: bool) -> PResult<Split> {
        let Node::Quant { lo, up, greedy, .. } = *self.t.at(q) else { unreachable!() };
        if lo == 1 && up == 1 {
            return Ok(Split::Same);
        }
        match self.t.at(target).clone() {
            Node::Str { s, raw, .. } if !grouped => {
                // `abc+` repeats the `c`
                let mut at = 0;
                let mut n = 0;
                while at < s.len() {
                    n = self.e.step(&s[at..]);
                    at += n;
                }
                if n > 0 && n < s.len() {
                    let last = self.t.str_node(s[s.len() - n..].to_vec(), raw);
                    let head = self.t.str_node(s[..s.len() - n].to_vec(), raw);
                    if let Node::Quant { of, .. } = self.t.at_mut(q) {
                        *of = last;
                    }
                    return Ok(Split::Last(head));
                }
            }
            Node::Quant { lo: tlo, up: tup, greedy: tg, .. } => {
                let (n, t) = (popular(lo, up, greedy), popular(tlo, tup, tg));
                if let (Some(n), Some(t)) = (n, t) {
                    const Q: [&str; 6] = ["?", "*", "+", "??", "*?", "+?"];
                    let to = match reduce_kind(t, n) {
                        Reduce::AsIs => None,
                        Reduce::Del => {
                            self.warn(&format!("regular expression has redundant nested repeat operator '{}'", Q[t]), false);
                            None
                        }
                        Reduce::Star => Some("*"),
                        Reduce::StarLazy => Some("*?"),
                        Reduce::Lazy => Some("??"),
                        Reduce::PlusLazy => Some("+ and ??"),
                    };
                    if let Some(to) = to {
                        self.warn(&format!("nested repeat operator '{}' and '{}' was replaced with '{to}' in regular expression", Q[t], Q[n]), false);
                    }
                    self.t.reduce(q, target);
                } else if matches!(t, Some(1 | 2)) && up != INF && up > 1 && greedy && let Node::Quant { up, .. } = self.t.at_mut(q) {
                    // (?:a*){n,m} is (?:a*){n,n}
                    *up = if lo == 0 { 1 } else { lo };
                }
            }
            _ => {}
        }
        Ok(Split::All)
    }

    /// What is after a `(`, up to the `)`.
    fn enclose(&mut self) -> PResult<(Id, Opened)> {
        const UNMATCHED: &str = "end pattern with unmatched parenthesis";
        const OPTION: &str = "undefined group option";
        if self.end() {
            return fail(UNMATCHED);
        }
        let anchor = |k| Node::Anchor { kind: k, of: Some(0), chars: -1 };
        let of = |kind, st| Node::Enclose { of: 0, kind, st };
        let mut node = if !self.peek_is(b'?') {
            let n = self.new_group()?;
            of(Enclose::Memory(n), State::default())
        } else {
            self.fetch();
            if self.end() {
                return fail("end pattern in group");
            }
            let c = self.fetch();
            match u8::try_from(c).unwrap_or(0) {
                b':' => {
                    self.token()?;
                    return Ok((self.subexp(true)?, Opened::Group));
                }
                b'=' => anchor(Anchor::Ahead),
                b'!' => anchor(Anchor::AheadNot),
                b'>' => of(Enclose::Atomic, State::default()),
                b'~' => of(Enclose::Absent, State::default()),
                b'<' if self.end() => return fail(UNMATCHED),
                b'<' if self.peek_is(b'=') => {
                    self.fetch();
                    anchor(Anchor::Behind)
                }
                b'<' if self.peek_is(b'!') => {
                    self.fetch();
                    anchor(Anchor::BehindNot)
                }
                b'<' | b'\'' => {
                    let n = self.name(c, false)?;
                    let num = self.new_group()?;
                    match self.t.names.iter_mut().find(|x| x.0 == n.text) {
                        Some(x) => x.1.push(num),
                        None => self.t.names.push((n.text, vec![num])),
                    }
                    self.t.num_named += 1;
                    of(Enclose::Memory(num), State { named: true, ..State::default() })
                }
                b'(' if !self.end() => {
                    let (num, named) = if digit(self.peek()) {
                        let n = self.name(b'(' as u32, true)?;
                        (n.num.unwrap_or(0) as usize, false)
                    } else if self.peek_is(b'<') || self.peek_is(b'\'') {
                        let open = self.fetch();
                        self.named_backref(open)?;
                        if !self.peek_is(b')') {
                            return fail(OPTION);
                        }
                        self.fetch();
                        let Tok::Backref { nums, .. } = &self.tok else { unreachable!() };
                        (nums[0], true)
                    } else {
                        return fail("invalid conditional pattern");
                    };
                    of(Enclose::Condition(num, named), State::default())
                }
                b'-' | b'i' | b'm' | b'x' | b'a' | b'd' | b'u' => return self.options(c),
                _ => return fail(OPTION),
            }
        };
        self.token()?;
        let inner = self.subexp(true)?;
        match &mut node {
            Node::Anchor { of, .. } => *of = Some(inner),
            Node::Enclose { of, kind: Enclose::Condition(..), .. } => {
                // `(?(1)a)` is `(?(1)a|)`
                *of = if matches!(self.t.at(inner), Node::Alt(_)) {
                    inner
                } else {
                    let empty = self.t.str_node(Vec::new(), false);
                    self.t.add_node(Node::Alt(vec![inner, empty]))
                };
            }
            Node::Enclose { of, .. } => *of = inner,
            _ => unreachable!(),
        }
        let id = self.t.add_node(node);
        if let Node::Enclose { kind: Enclose::Memory(n), .. } = *self.t.at(id) {
            self.t.mem[n] = Some(id);
        }
        Ok((id, Opened::Node))
    }

    fn new_group(&mut self) -> PResult<usize> {
        if self.t.groups() >= MAX_GROUPS {
            return fail("too many capture groups are specified");
        }
        self.t.mem.push(None);
        Ok(self.t.groups())
    }

    /// `(?i-mx:..)` and `(?i-mx)`
    fn options(&mut self, first: u32) -> PResult<(Id, Opened)> {
        let mut o = self.option;
        let mut c = first;
        let mut neg = false;
        loop {
            let mut put = |bits: u32| if neg { o &= !bits } else { o |= bits };
            match u8::try_from(c).unwrap_or(0) {
                b'-' => neg = true,
                b'x' => put(EXTEND),
                b'i' => put(IGNORECASE),
                b'm' => put(MULTILINE),
                b'a' if !neg => o = o & !(POSIX_ALL | WORD_BOUND_ALL) | ASCII_RANGE,
                b'u' if !neg => o &= !(ASCII_RANGE | POSIX_ALL | WORD_BOUND_ALL),
                b'd' if !neg => o |= ASCII_RANGE | POSIX_ALL | WORD_BOUND_ALL,
                b')' => return Ok((0, Opened::Option(o))),
                b':' => {
                    let prev = std::mem::replace(&mut self.option, o);
                    let r = self.token().and_then(|_| self.subexp(true));
                    self.option = prev;
                    let inner = r?;
                    return Ok((self.t.enclose(Enclose::Option(o), inner), Opened::Node));
                }
                _ => return fail("undefined group option"),
            }
            if self.end() {
                return fail("end pattern in group");
            }
            c = self.fetch();
        }
    }
}

fn replace_last(v: &mut [Id], old: Id, new: Id) {
    if let Some(x) = v.last_mut().filter(|x| **x == old) {
        *x = new;
    }
}

enum Opened {
    Group,
    Node,
    Option(u32),
}

enum Split {
    /// `{1,1}`: nothing is repeated.
    Same,
    /// The node before what is repeated.
    Last(Id),
    All,
}
