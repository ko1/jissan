//! A stopgap Regexp: a small backtracking matcher plus Regexp / MatchData, until ASTrust's
//! Regexp can replace it (user 2026-11-27).  Everything lives in this file: the engine (`Prog`),
//! the heap bodies' data, the builtins (`define`) and the special globals (`special_global`).
//!
//! Supported: literals, `.`, `[...]` (ranges, `^`, `\d \w \s \h`, `[:alpha:]`), `\A \z \Z \b \B ^ $`,
//! `( ) (?: ) (?<n> ) (?= ) (?! ) (?i-mx: ) (?i)`, `|`, `* + ? {n,m}` and the lazy forms,
//! backreferences `\1`, flags `i m x`.  Not supported (NotImplementedError when the Regexp is
//! made, not when the file is compiled): lookbehind, atomic and possessive, `\p{..}`, `\k<n>`,
//! nested classes, `&&`.  A String is matched in its encoding (docs/encoding.md), a broken one never.
//!
//! `$~` is per method frame (`Vm::matches`, docs/frames.md 1.3).
//!
//! Differences from CRuby: a literal makes its Regexp at each evaluation (the compiled program is
//! cached by source and flags) through `Regexp.new`; positions are in characters but computed by
//! counting.

use crate::enc::{self, CR_ASCII, CR_UNKNOWN, Enc, RAW, Str, Tag};
use crate::insn::{Sym, intern};
use crate::strings::{Own, own, own_arg};
use crate::vm_str::Builder;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Builtin, Result, Vm, err};
use std::collections::HashMap;
use std::sync::Arc;

pub const IGNORECASE: u8 = 1;
pub const EXTENDED: u8 = 2;
pub const MULTILINE: u8 = 4;
/// It matches Strings of its own encoding, and ASCII ones, only.
pub const FIXED: u8 = 16;
/// `/../n`
pub const NOENC: u8 = 32;

// ---------------------------------------------------------------- the engine

#[derive(Clone, Copy)]
struct Flags {
    i: bool,
    m: bool,
    x: bool,
}

enum ParseError {
    Syntax(String),
    Unsupported(String),
}
type PResult<T> = std::result::Result<T, ParseError>;

fn syntax<T>(m: &str) -> PResult<T> { Err(ParseError::Syntax(m.to_string())) }
fn unsupported<T>(m: &str) -> PResult<T> { Err(ParseError::Unsupported(m.to_string())) }

enum ClassItem {
    Range(char, char),
    Digit(bool),
    Word(bool),
    Space(bool),
    Hex(bool),
    Posix(&'static str, bool),
}

struct ClassSet {
    neg: bool,
    items: Vec<ClassItem>,
    icase: bool,
}

enum Node {
    Empty,
    Char(char, bool),
    Any(bool),
    Class(ClassSet),
    Assert(Inst),
    Cat(Vec<Node>),
    Alt(Vec<Node>),
    Group(Box<Node>, Option<usize>),
    Repeat { n: Box<Node>, min: u32, max: Option<u32>, greedy: bool },
    Backref(usize, bool),
    Look { neg: bool, n: Box<Node> },
}

enum Inst {
    Char(char, bool),
    Any(bool),
    Class(Box<ClassSet>),
    Bol,
    Eol,
    StrStart,
    StrEnd,
    StrEndNl,
    WordB,
    NotWordB,
    /// Try the first, then the second.
    Split(usize, usize),
    Jmp(usize),
    Save(usize),
    Backref(usize, bool),
    /// regs[slot] = pos; `Progress` fails if the loop body matched the empty string.
    Mark(usize),
    Progress(usize),
    /// A look-ahead whose body follows and ends with `LookEnd`; matching goes on at `end`.
    Look { neg: bool, end: usize },
    LookEnd,
    Match,
}

/// A compiled pattern.
pub struct Prog {
    insts: Vec<Inst>,
    /// Groups, the whole match (0) included.
    ncap: usize,
    nregs: usize,
    names: Vec<(String, usize)>,
}

const UNSET: usize = usize::MAX;
const STEP_LIMIT: u64 = 200_000_000;

thread_local! {
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What is matched: the bytes and how they are characters (BINARY for an ASCII text).
#[derive(Clone, Copy)]
struct Sub<'a> {
    b: &'a [u8],
    e: Enc,
}

/// The engine's characters are `char`s: a character of an encoding that is not Unicode's is one of
/// an unassigned plane (none is in a class, or has a case).
fn other_char(c: u32) -> char {
    let [x, y, z, w] = c.to_be_bytes().map(u32::from);
    let n = match c {
        ..=0xffff => return char::from_u32(0x40000 + c).unwrap_or(char::REPLACEMENT_CHARACTER),
        ..=0xffffff => c & 0xffff,
        // EUC-TW's planes, and GB18030's (as many as there is room for: past them two may be one)
        _ if y >= 0xa1 => ((y - 0xa1) * 94 + z - 0xa1) * 94 + w - 0xa1,
        _ => ((((x - 0x81) * 10 + y - 0x30) * 126 + z - 0x81) * 10 + w - 0x30) % 0xb0000,
    };
    char::from_u32(0x50000 + n).unwrap_or(char::REPLACEMENT_CHARACTER)
}

#[inline]
fn decode(s: Sub, pos: usize) -> Option<(char, usize)> {
    let b = *s.b.get(pos)?;
    if b < 0x80 && s.e.ascii_compat() {
        return Some((b as char, 1));
    }
    let (c, n) = s.e.char_at(&s.b[pos..])?;
    if c & RAW != 0 {
        return Some((char::REPLACEMENT_CHARACTER, 1));
    }
    Some((if s.e.unicode() { char::from_u32(c as u32).unwrap_or(char::REPLACEMENT_CHARACTER) } else { other_char(c as u32) }, n))
}

fn prev_char(s: Sub, pos: usize) -> Option<char> { if pos == 0 { None } else { decode(s, s.e.head(s.b, pos - 1)).map(|c| c.0) } }

fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let mut it = c.to_lowercase();
    match (it.next(), it.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Where the text `a..b` of `s`, in any case, ends if it is at `pos` too: by characters.
fn same_text(s: Sub, mut a: usize, b: usize, mut pos: usize) -> Option<usize> {
    while a < b {
        let ((x, n), (y, k)) = (decode(s, a)?, decode(s, pos)?);
        // (a byte that is no character is only itself)
        if fold(x) != fold(y) || x == char::REPLACEMENT_CHARACTER && s.b[a..a + n] != s.b[pos..pos + k] {
            return None;
        }
        (a, pos) = (a + n, pos + k);
    }
    Some(pos)
}

fn upper(c: char) -> char {
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

fn is_word(c: char) -> bool { c == '_' || c.is_alphanumeric() }
fn is_space(c: char) -> bool { matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r') }

fn posix(name: &str, c: char) -> bool {
    match name {
        "alpha" => c.is_alphabetic(),
        "digit" => enc::uni::digit(c as u32),
        "alnum" => c.is_alphanumeric(),
        "upper" => c.is_uppercase(),
        "lower" => c.is_lowercase(),
        "space" => is_space(c),
        "punct" => c.is_ascii_punctuation(),
        "xdigit" => c.is_ascii_hexdigit(),
        "word" => is_word(c),
        "blank" => c == ' ' || c == '\t',
        "cntrl" => c.is_control(),
        "print" => enc::uni::print(c as u32),
        "graph" => enc::uni::print(c as u32) && !c.is_whitespace(),
        _ => false,
    }
}

impl ClassSet {
    fn item_matches(&self, c: char) -> bool {
        self.items.iter().any(|it| match *it {
            ClassItem::Range(a, b) => a <= c && c <= b,
            ClassItem::Digit(n) => c.is_ascii_digit() != n,
            // (ASCII only, unlike `[[:word:]]` and `\\b`)
            ClassItem::Word(n) => (c == '_' || c.is_ascii_alphanumeric()) != n,
            ClassItem::Space(n) => is_space(c) != n,
            ClassItem::Hex(n) => c.is_ascii_hexdigit() != n,
            ClassItem::Posix(name, n) => posix(name, c) != n,
        })
    }
    fn matches(&self, c: char) -> bool {
        let hit = self.item_matches(c) || (self.icase && (self.item_matches(fold(c)) || self.item_matches(upper(c))));
        hit != self.neg
    }
}

struct Parser {
    p: Vec<char>,
    i: usize,
    flags: Flags,
    ncap: usize,
    names: Vec<(String, usize)>,
    /// With named groups, plain `( )` do not capture.
    named: bool,
}

impl Parser {
    fn peek(&self) -> Option<char> { self.p.get(self.i).copied() }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn alt(&mut self) -> PResult<Node> {
        let mut alts = vec![self.cat()?];
        while self.eat('|') {
            alts.push(self.cat()?);
        }
        Ok(if alts.len() == 1 { alts.pop().unwrap() } else { Node::Alt(alts) })
    }

    fn skip_extended(&mut self) {
        while self.flags.x {
            match self.peek() {
                Some(c) if c.is_whitespace() => self.i += 1,
                Some('#') => {
                    while let Some(c) = self.peek() {
                        self.i += 1;
                        if c == '\n' {
                            break;
                        }
                    }
                }
                _ => break,
            }
        }
    }

    fn cat(&mut self) -> PResult<Node> {
        let mut items = Vec::new();
        loop {
            self.skip_extended();
            if matches!(self.peek(), None | Some('|') | Some(')')) {
                break;
            }
            let atom = self.atom()?;
            let atom = self.quantifiers(atom)?;
            items.push(atom);
        }
        Ok(match items.len() {
            0 => Node::Empty,
            1 => items.pop().unwrap(),
            _ => Node::Cat(items),
        })
    }

    /// `{n}`, `{n,}`, `{,m}`, `{n,m}` at `self.i` (on the `{`): the bounds and the position after it.
    fn braces(&self) -> Option<(u32, Option<u32>, usize)> {
        let mut j = self.i + 1;
        let num = |j: &mut usize| {
            let st = *j;
            while self.p.get(*j).is_some_and(|c| c.is_ascii_digit()) {
                *j += 1;
            }
            (*j > st).then(|| self.p[st..*j].iter().collect::<String>().parse::<u32>().ok()).flatten()
        };
        let lo = num(&mut j);
        let (min, max) = if self.p.get(j) == Some(&',') {
            j += 1;
            let hi = num(&mut j);
            if lo.is_none() && hi.is_none() {
                return None;
            }
            (lo.unwrap_or(0), hi)
        } else {
            let n = lo?;
            (n, Some(n))
        };
        (self.p.get(j) == Some(&'}')).then_some((min, max, j + 1))
    }

    fn quantifiers(&mut self, mut atom: Node) -> PResult<Node> {
        loop {
            self.skip_extended();
            let mut brace = false;
            let (min, max) = match self.peek() {
                Some('*') => (0, None),
                Some('+') => (1, None),
                Some('?') => (0, Some(1)),
                Some('{') => match self.braces() {
                    Some((lo, hi, end)) => {
                        self.i = end - 1;
                        brace = true;
                        (lo, hi)
                    }
                    None => return Ok(atom),
                },
                _ => return Ok(atom),
            };
            self.i += 1;
            if max.is_some_and(|m| m < min) {
                return syntax("too big number for repeat range");
            }
            let greedy = !self.eat('?');
            if greedy && !brace && self.peek() == Some('+') {
                return unsupported("possessive quantifier");
            }
            atom = Node::Repeat { n: Box::new(atom), min, max, greedy };
        }
    }

    fn atom(&mut self) -> PResult<Node> {
        let c = self.p[self.i];
        self.i += 1;
        Ok(match c {
            '(' => return self.group(),
            '[' => Node::Class(self.class()?),
            '.' => Node::Any(self.flags.m),
            '^' => Node::Assert(Inst::Bol),
            '$' => Node::Assert(Inst::Eol),
            '\\' => return self.escape(),
            '*' | '+' | '?' => return syntax("target of repeat operator is not specified"),
            c => Node::Char(if self.flags.i { fold(c) } else { c }, self.flags.i),
        })
    }

    fn group(&mut self) -> PResult<Node> {
        let saved = self.flags;
        let mut cap = None;
        let mut look = None;
        if self.eat('?') {
            match self.peek() {
                Some('#') => {
                    while let Some(c) = self.peek() {
                        self.i += 1;
                        if c == ')' {
                            break;
                        }
                    }
                    return Ok(Node::Empty);
                }
                Some(':') => self.i += 1,
                Some('=') => {
                    self.i += 1;
                    look = Some(false);
                }
                Some('!') => {
                    self.i += 1;
                    look = Some(true);
                }
                Some('>') => return unsupported("atomic group"),
                Some('<') | Some('\'') => {
                    let close = if self.peek() == Some('<') { '>' } else { '\'' };
                    self.i += 1;
                    if close == '>' && matches!(self.peek(), Some('=') | Some('!')) {
                        return unsupported("look-behind");
                    }
                    let st = self.i;
                    while self.peek().is_some_and(|c| c != close) {
                        self.i += 1;
                    }
                    if !self.eat(close) {
                        return syntax("invalid group name");
                    }
                    let name: String = self.p[st..self.i - 1].iter().collect();
                    self.ncap += 1;
                    self.names.push((name, self.ncap));
                    cap = Some(self.ncap);
                }
                _ => {
                    let mut on = true;
                    let mut f = self.flags;
                    loop {
                        let Some(c) = self.peek() else { return syntax("end pattern in group") };
                        self.i += 1;
                        match c {
                            'i' => f.i = on,
                            'm' => f.m = on,
                            'x' => f.x = on,
                            '-' => on = false,
                            ')' => {
                                self.flags = f;
                                return Ok(Node::Empty);
                            }
                            ':' => break,
                            _ => return syntax("undefined group option"),
                        }
                    }
                    self.flags = f;
                }
            }
        } else if !self.named {
            self.ncap += 1;
            cap = Some(self.ncap);
        }
        let inner = self.alt()?;
        if !self.eat(')') {
            return syntax("end pattern with unmatched parenthesis");
        }
        self.flags = saved;
        Ok(match look {
            Some(neg) => Node::Look { neg, n: Box::new(inner) },
            None => Node::Group(Box::new(inner), cap),
        })
    }

    fn hex(&mut self, max: usize) -> Option<char> {
        let st = self.i;
        while self.i - st < max && self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
            self.i += 1;
        }
        let s: String = self.p[st..self.i].iter().collect();
        u32::from_str_radix(&s, 16).ok().and_then(char::from_u32)
    }

    /// The character an escape (after the `\`) stands for, if it is one: shared by classes.
    fn escape_char(&mut self, c: char) -> PResult<Option<char>> {
        Ok(Some(match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'f' => '\x0c',
            'v' => '\x0b',
            'a' => '\x07',
            'e' => '\x1b',
            '0' => '\0',
            'x' => match self.hex(2) {
                Some(c) => c,
                None => return syntax("invalid hex escape"),
            },
            'u' => {
                if self.eat('{') {
                    let c = self.hex(6);
                    if !self.eat('}') || c.is_none() {
                        return syntax("invalid Unicode escape");
                    }
                    c.unwrap()
                } else {
                    match self.hex(4) {
                        Some(c) => c,
                        None => return syntax("invalid Unicode escape"),
                    }
                }
            }
            _ => return Ok(None),
        }))
    }

    fn shorthand(c: char) -> Option<ClassItem> {
        Some(match c {
            'd' => ClassItem::Digit(false),
            'D' => ClassItem::Digit(true),
            'w' => ClassItem::Word(false),
            'W' => ClassItem::Word(true),
            's' => ClassItem::Space(false),
            'S' => ClassItem::Space(true),
            'h' => ClassItem::Hex(false),
            'H' => ClassItem::Hex(true),
            _ => return None,
        })
    }

    fn escape(&mut self) -> PResult<Node> {
        let Some(c) = self.peek() else { return syntax("too short escape sequence") };
        self.i += 1;
        if let Some(item) = Self::shorthand(c) {
            return Ok(Node::Class(ClassSet { neg: false, items: vec![item], icase: false }));
        }
        Ok(match c {
            'A' => Node::Assert(Inst::StrStart),
            'z' => Node::Assert(Inst::StrEnd),
            'Z' => Node::Assert(Inst::StrEndNl),
            'b' => Node::Assert(Inst::WordB),
            'B' => Node::Assert(Inst::NotWordB),
            '1'..='9' => {
                let n = c as usize - '0' as usize;
                Node::Backref(n, self.flags.i)
            }
            'p' | 'P' => return unsupported("\\p{...}"),
            'k' | 'g' => return unsupported("named backreference / subexp call"),
            'G' | 'K' | 'R' | 'X' => return unsupported(&format!("\\{c}")),
            _ => {
                let ch = self.escape_char(c)?.unwrap_or(c);
                Node::Char(if self.flags.i { fold(ch) } else { ch }, self.flags.i)
            }
        })
    }

    fn class(&mut self) -> PResult<ClassSet> {
        let neg = self.eat('^');
        let mut items = Vec::new();
        loop {
            let Some(c) = self.peek() else { return syntax("premature end of char-class") };
            self.i += 1;
            let lo = match c {
                ']' if !items.is_empty() || self.i > 1 => break,
                '[' => {
                    if self.peek() == Some(':') {
                        let st = self.i + 1;
                        let mut j = st;
                        while self.p.get(j).is_some_and(|c| c.is_ascii_alphabetic() || *c == '^') {
                            j += 1;
                        }
                        if self.p.get(j) == Some(&':') && self.p.get(j + 1) == Some(&']') {
                            let name: String = self.p[st..j].iter().collect();
                            let (n, name) = match name.strip_prefix('^') {
                                Some(r) => (true, r.to_string()),
                                None => (false, name),
                            };
                            const KNOWN: [&str; 13] = ["alpha", "digit", "alnum", "upper", "lower", "space", "punct", "xdigit", "word", "blank", "cntrl", "print", "graph"];
                            match KNOWN.iter().find(|k| **k == name) {
                                Some(k) => items.push(ClassItem::Posix(k, n)),
                                None => return syntax("invalid POSIX bracket type"),
                            }
                            self.i = j + 2;
                            continue;
                        }
                    }
                    return unsupported("nested character class");
                }
                '&' if self.peek() == Some('&') => return unsupported("&& in a character class"),
                '\\' => {
                    let Some(e) = self.peek() else { return syntax("premature end of char-class") };
                    self.i += 1;
                    if let Some(item) = Self::shorthand(e) {
                        items.push(item);
                        continue;
                    }
                    match e {
                        'b' => '\x08',
                        'p' | 'P' => return unsupported("\\p{...}"),
                        _ => self.escape_char(e)?.unwrap_or(e),
                    }
                }
                c => c,
            };
            if self.peek() == Some('-') && self.p.get(self.i + 1).is_some_and(|c| *c != ']') {
                self.i += 1;
                let mut hi = self.p[self.i];
                self.i += 1;
                if hi == '\\' {
                    let Some(e) = self.peek() else { return syntax("premature end of char-class") };
                    self.i += 1;
                    hi = self.escape_char(e)?.unwrap_or(e);
                }
                if hi < lo {
                    return syntax("empty range in char class");
                }
                items.push(ClassItem::Range(lo, hi));
            } else {
                items.push(ClassItem::Range(lo, lo));
            }
        }
        Ok(ClassSet { neg, items, icase: self.flags.i })
    }
}

fn nullable(n: &Node) -> bool {
    match n {
        Node::Empty | Node::Assert(_) | Node::Backref(..) | Node::Look { .. } => true,
        Node::Char(..) | Node::Any(_) | Node::Class(_) => false,
        Node::Cat(v) => v.iter().all(nullable),
        Node::Alt(v) => v.iter().any(nullable),
        Node::Group(n, _) => nullable(n),
        Node::Repeat { n, min, .. } => *min == 0 || nullable(n),
    }
}

const MAX_INSTS: usize = 200_000;

struct Emitter {
    insts: Vec<Inst>,
    nslots: usize,
    /// First register after the groups' (set once the parse is over).
    slot_base: usize,
}

impl Emitter {
    fn push(&mut self, i: Inst) -> PResult<usize> {
        if self.insts.len() >= MAX_INSTS {
            return syntax("regular expression too big");
        }
        self.insts.push(i);
        Ok(self.insts.len() - 1)
    }

    fn emit(&mut self, n: &Node) -> PResult<()> {
        match n {
            Node::Empty => {}
            Node::Char(c, i) => {
                self.push(Inst::Char(*c, *i))?;
            }
            Node::Any(m) => {
                self.push(Inst::Any(*m))?;
            }
            Node::Class(c) => {
                let c = ClassSet { neg: c.neg, items: c.items.iter().map(clone_item).collect(), icase: c.icase };
                self.push(Inst::Class(Box::new(c)))?;
            }
            Node::Assert(a) => {
                self.push(match a {
                    Inst::Bol => Inst::Bol,
                    Inst::Eol => Inst::Eol,
                    Inst::StrStart => Inst::StrStart,
                    Inst::StrEnd => Inst::StrEnd,
                    Inst::StrEndNl => Inst::StrEndNl,
                    Inst::WordB => Inst::WordB,
                    _ => Inst::NotWordB,
                })?;
            }
            Node::Cat(v) => {
                for x in v {
                    self.emit(x)?;
                }
            }
            Node::Alt(v) => {
                let mut jumps = Vec::new();
                for (k, x) in v.iter().enumerate() {
                    if k + 1 < v.len() {
                        let split = self.push(Inst::Split(0, 0))?;
                        self.emit(x)?;
                        jumps.push(self.push(Inst::Jmp(0))?);
                        let next = self.insts.len();
                        self.insts[split] = Inst::Split(split + 1, next);
                    } else {
                        self.emit(x)?;
                    }
                }
                let end = self.insts.len();
                for j in jumps {
                    self.insts[j] = Inst::Jmp(end);
                }
            }
            Node::Group(inner, cap) => match cap {
                Some(k) => {
                    self.push(Inst::Save(2 * k))?;
                    self.emit(inner)?;
                    self.push(Inst::Save(2 * k + 1))?;
                }
                None => self.emit(inner)?,
            },
            Node::Backref(k, i) => {
                self.push(Inst::Backref(*k, *i))?;
            }
            Node::Look { neg, n } => {
                let look = self.push(Inst::Look { neg: *neg, end: 0 })?;
                self.emit(n)?;
                self.push(Inst::LookEnd)?;
                self.insts[look] = Inst::Look { neg: *neg, end: self.insts.len() };
            }
            Node::Repeat { n, min, max, greedy } => {
                for _ in 0..*min {
                    self.emit(n)?;
                }
                let split = |body: usize, end: usize| if *greedy { Inst::Split(body, end) } else { Inst::Split(end, body) };
                match max {
                    None => {
                        let top = self.push(Inst::Split(0, 0))?;
                        let slot = nullable(n).then(|| {
                            self.nslots += 1;
                            self.nslots - 1
                        });
                        if let Some(s) = slot {
                            self.push(Inst::Mark(self.slot_base + s))?;
                        }
                        self.emit(n)?;
                        if let Some(s) = slot {
                            self.push(Inst::Progress(self.slot_base + s))?;
                        }
                        self.push(Inst::Jmp(top))?;
                        let end = self.insts.len();
                        self.insts[top] = split(top + 1, end);
                    }
                    Some(max) => {
                        let mut splits = Vec::new();
                        for _ in *min..*max {
                            splits.push(self.push(Inst::Split(0, 0))?);
                            self.emit(n)?;
                        }
                        let end = self.insts.len();
                        for s in splits {
                            self.insts[s] = split(s + 1, end);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn clone_item(i: &ClassItem) -> ClassItem {
    match *i {
        ClassItem::Range(a, b) => ClassItem::Range(a, b),
        ClassItem::Digit(n) => ClassItem::Digit(n),
        ClassItem::Word(n) => ClassItem::Word(n),
        ClassItem::Space(n) => ClassItem::Space(n),
        ClassItem::Hex(n) => ClassItem::Hex(n),
        ClassItem::Posix(k, n) => ClassItem::Posix(k, n),
    }
}

enum Bt {
    Branch(usize, usize),
    Restore(usize, usize),
}

impl Prog {
    fn compile(src: &[u8], e: Enc, flags: u8) -> PResult<Prog> {
        let (sub, mut i) = (Sub { b: src, e }, 0);
        let p: Vec<char> = std::iter::from_fn(|| decode(sub, i).map(|(c, n)| { i += n; c })).collect();
        let named = p.windows(3).enumerate().any(|(k, w)| {
            w[0] == '(' && w[1] == '?' && (w[2] == '\'' || (w[2] == '<' && !matches!(p.get(k + 3), Some('=') | Some('!'))))
        });
        let mut ps = Parser { p, i: 0, flags: Flags { i: flags & IGNORECASE != 0, m: flags & MULTILINE != 0, x: flags & EXTENDED != 0 }, ncap: 0, names: Vec::new(), named };
        let ast = ps.alt()?;
        if ps.i < ps.p.len() {
            return syntax("unmatched close parenthesis");
        }
        let ncap = ps.ncap + 1;
        let mut em = Emitter { insts: Vec::new(), nslots: 0, slot_base: 2 * ncap };
        em.push(Inst::Save(0))?;
        em.emit(&ast)?;
        em.push(Inst::Save(1))?;
        em.push(Inst::Match)?;
        Ok(Prog { insts: em.insts, ncap, nregs: 2 * ncap + em.nslots, names: ps.names })
    }

    fn run(&self, sub: Sub, pc0: usize, pos0: usize, regs: &mut [usize]) -> Option<usize> {
        let s = sub.b;
        let mut stack: Vec<Bt> = Vec::new();
        let (mut pc, mut pos) = (pc0, pos0);
        loop {
            if STEPS.with(|c| {
                let n = c.get();
                c.set(n.saturating_sub(1));
                n <= 1
            }) {
                return None;
            }
            let ok = match &self.insts[pc] {
                Inst::Char(c, ic) => match decode(sub, pos) {
                    Some((x, l)) if (if *ic { fold(x) } else { x }) == *c => {
                        pos += l;
                        pc += 1;
                        true
                    }
                    _ => false,
                },
                Inst::Any(m) => match decode(sub, pos) {
                    Some((x, l)) if *m || x != '\n' => {
                        pos += l;
                        pc += 1;
                        true
                    }
                    _ => false,
                },
                Inst::Class(set) => match decode(sub, pos) {
                    Some((x, l)) if set.matches(x) => {
                        pos += l;
                        pc += 1;
                        true
                    }
                    _ => false,
                },
                // (as Onigmo: no line starts after a newline that ends the string)
                Inst::Bol => (pos == 0 || (pos < s.len() && s[pos - 1] == b'\n')).then(|| pc += 1).is_some(),
                Inst::Eol => (pos == s.len() || s[pos] == b'\n').then(|| pc += 1).is_some(),
                Inst::StrStart => (pos == 0).then(|| pc += 1).is_some(),
                Inst::StrEnd => (pos == s.len()).then(|| pc += 1).is_some(),
                Inst::StrEndNl => (pos == s.len() || (pos + 1 == s.len() && s[pos] == b'\n')).then(|| pc += 1).is_some(),
                Inst::WordB | Inst::NotWordB => {
                    let a = prev_char(sub, pos).is_some_and(is_word);
                    let b = decode(sub, pos).is_some_and(|c| is_word(c.0));
                    ((a != b) == matches!(self.insts[pc], Inst::WordB)).then(|| pc += 1).is_some()
                }
                Inst::Split(a, b) => {
                    stack.push(Bt::Branch(*b, pos));
                    pc = *a;
                    true
                }
                Inst::Jmp(t) => {
                    pc = *t;
                    true
                }
                Inst::Save(k) | Inst::Mark(k) => {
                    stack.push(Bt::Restore(*k, regs[*k]));
                    regs[*k] = pos;
                    pc += 1;
                    true
                }
                Inst::Progress(k) => (regs[*k] != pos).then(|| pc += 1).is_some(),
                Inst::Backref(k, ic) => {
                    let (a, b) = (regs.get(2 * k).copied().unwrap_or(UNSET), regs.get(2 * k + 1).copied().unwrap_or(UNSET));
                    if a == UNSET || b == UNSET || a > b {
                        false
                    } else {
                        // The end of the same text at `pos`, if it is there.
                        let end = if *ic { same_text(sub, a, b, pos) } else { s[pos..].starts_with(&s[a..b]).then(|| pos + b - a) };
                        if let Some(end) = end {
                            pos = end;
                            pc += 1;
                        }
                        end.is_some()
                    }
                }
                Inst::Look { neg, end } => {
                    let mut inner = regs.to_vec();
                    let found = self.run(sub, pc + 1, pos, &mut inner).is_some();
                    if found != *neg {
                        if found {
                            for (k, v) in inner.iter().enumerate() {
                                if regs[k] != *v {
                                    stack.push(Bt::Restore(k, regs[k]));
                                    regs[k] = *v;
                                }
                            }
                        }
                        pc = *end;
                        true
                    } else {
                        false
                    }
                }
                Inst::LookEnd | Inst::Match => return Some(pos),
            };
            if !ok {
                loop {
                    match stack.pop() {
                        None => return None,
                        Some(Bt::Restore(k, v)) => regs[k] = v,
                        Some(Bt::Branch(p, q)) => {
                            pc = p;
                            pos = q;
                            break;
                        }
                    }
                }
            }
        }
    }

    /// `search`, but a pattern that runs over the step limit is a RegexpError (CRuby has none,
    /// but this engine is exponential where Onigmo's optimizations are not).
    fn search_checked(&self, s: Sub, from: usize) -> Result<Option<Vec<Option<(usize, usize)>>>> {
        self.checked(|p| p.search(s, from))
    }

    fn checked<T>(&self, f: impl FnOnce(&Self) -> Option<T>) -> Result<Option<T>> {
        STEPS.with(|c| c.set(STEP_LIMIT));
        let r = f(self);
        if r.is_none() && STEPS.with(|c| c.get()) == 0 {
            return err(ClassId::REGEXP_ERROR, "regexp too complex for the stopgap engine (step limit)");
        }
        Ok(r)
    }

    /// The match that starts at byte `st`.
    fn match_at(&self, s: Sub, st: usize) -> Option<Vec<Option<(usize, usize)>>> {
        let mut regs = vec![UNSET; self.nregs];
        self.run(s, 0, st, &mut regs)?;
        Some(self.caps(&regs))
    }

    fn caps(&self, regs: &[usize]) -> Vec<Option<(usize, usize)>> { (0..self.ncap).map(|k| (regs[2 * k] != UNSET && regs[2 * k + 1] != UNSET).then(|| (regs[2 * k], regs[2 * k + 1]))).collect() }

    /// The first match at or after byte `from`: (start, end) of the whole match and of each group.
    fn search(&self, s: Sub, from: usize) -> Option<Vec<Option<(usize, usize)>>> {
        let anchored = matches!(self.insts.get(1), Some(Inst::StrStart));
        let mut regs = vec![UNSET; self.nregs];
        let mut st = from;
        while st <= s.b.len() {
            regs.fill(UNSET);
            if self.run(s, 0, st, &mut regs).is_some() {
                return Some(self.caps(&regs));
            }
            if anchored {
                break;
            }
            st += if st < s.b.len() { s.e.step(&s.b[st..]) } else { 1 };
        }
        None
    }
}

// ---------------------------------------------------------------- the objects

pub struct RegexpData {
    /// In the encoding `enc`.
    pub source: Vec<u8>,
    /// The options, `FIXED` and `NOENC` too.
    pub flags: u8,
    pub enc: Enc,
    prog: Arc<Prog>,
}

/// A Regexp out of the heap.
#[derive(Clone)]
struct Re {
    prog: Arc<Prog>,
    enc: Enc,
    flags: u8,
}

/// What `sub`, `scan` and the others look for: a Regexp, or a String as it is.
enum Pat {
    Re(Re),
    Str(Own),
}

pub struct MatchDataData {
    string: Vec<u8>,
    tag: Tag,
    caps: Vec<Option<(usize, usize)>>,
    names: Arc<Prog>,
}

impl RegexpData {
    pub fn bytes(&self) -> usize { self.source.capacity() }
}
impl MatchDataData {
    fn new(s: Str, caps: Vec<Option<(usize, usize)>>, prog: &Arc<Prog>) -> Self { MatchDataData { string: s.b.to_vec(), tag: s.tag, caps, names: prog.clone() } }
    fn chars_to(&self, byte: usize) -> usize { Str { b: &self.string[..byte], tag: self.tag.part() }.count() }
    fn part(&self, x: usize, y: usize) -> Str<'_> { Str { b: &self.string[x..y], tag: self.tag.part() } }
    pub fn bytes(&self) -> usize { self.string.capacity() + self.caps.capacity() * size_of::<Option<(usize, usize)>>() }
}

impl std::fmt::Debug for RegexpData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Regexp({})", String::from_utf8_lossy(&self.source)) }
}
impl std::fmt::Debug for MatchDataData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "MatchData({:?})", self.caps.first()) }
}

thread_local! {
    static CACHE: std::cell::RefCell<HashMap<(Vec<u8>, Enc, u8), Compiled>> = std::cell::RefCell::new(HashMap::new());
}

/// The program, the encoding of the Regexp and its flags.
type Compiled = (Arc<Prog>, Enc, u8);

fn compile_cached(src: Str, flags: u8) -> Result<Re> {
    let key = (src.b.to_vec(), src.enc(), flags);
    let hit = CACHE.with(|c| c.borrow().get(&key).cloned());
    let (prog, enc, flags) = match hit {
        Some(c) => c,
        None => match initialize(src, flags) {
            Ok(c) => {
                CACHE.with(|t| t.borrow_mut().insert(key, c.clone()));
                c
            }
            Err(e) => {
                let shown = String::from_utf8(expr_bytes(src, Enc::UTF8)).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
                let opts: String = [(MULTILINE, 'm'), (IGNORECASE, 'i'), (EXTENDED, 'x')].iter().filter(|o| flags & o.0 != 0).map(|o| o.1).collect();
                return match e {
                    ParseError::Syntax(m) => err(ClassId::REGEXP_ERROR, format!("{m}: /{shown}/{opts}")),
                    ParseError::Unsupported(m) => err(ClassId::NOT_IMPLEMENTED_ERROR, format!("Regexp stopgap does not support {m}: /{shown}/")),
                };
            }
        },
    };
    Ok(Re { prog, enc, flags })
}

/// `rb_reg_initialize_str`: the encoding a Regexp of `src` has, from what is in it.
fn initialize(src: Str, flags: u8) -> PResult<Compiled> {
    let mut e = src.enc();
    if flags & NOENC != 0 && e != Enc::BINARY {
        if !src.is_ascii() {
            return syntax("/.../n has a non escaped non ASCII character in non ASCII-8BIT script");
        }
        e = Enc::BINARY;
    }
    if e.dummy() {
        return syntax("can't make regexp with dummy encoding");
    }
    let (text, fixed) = preprocess(src.b, e, flags)?;
    let mut flags = flags;
    match fixed {
        Some(f) => {
            if f != e && flags & FIXED != 0 || f != Enc::BINARY && flags & NOENC != 0 {
                return syntax("incompatible character encoding");
            }
            if f != Enc::BINARY {
                e = f;
            }
            flags |= FIXED;
        }
        None if flags & FIXED == 0 => e = Enc::US_ASCII,
        None => {}
    }
    Ok((Arc::new(Prog::compile(&text, e, flags)?), e, flags))
}

/// `rb_reg_preprocess`: the escapes that stand for characters over 127 (`\xE3\x81\x82`, `\u3042`)
/// become those, and the encoding that fixes the Regexp's, if there is one.
fn preprocess(s: &[u8], e: Enc, flags: u8) -> PResult<(Vec<u8>, Option<Enc>)> {
    let mut out = Vec::with_capacity(s.len());
    let mut fixed = if e.ascii_compat() { None } else { Some(e) };
    let mut fix = |to: Enc, m: &str| -> PResult<()> { if *fixed.get_or_insert(to) == to { Ok(()) } else { syntax(m) } };
    let hex = |at: usize, max: usize| s[at.min(s.len())..].iter().take(max).take_while(|c| c.is_ascii_hexdigit()).count();
    let num = |x: &[u8], r: u32| u32::from_str_radix(std::str::from_utf8(x).unwrap_or(""), r).unwrap_or(u32::MAX);
    // A `\xHH` or `\OOO` at `at`: the byte and what is after it.
    let byte = |at: usize| -> Option<(u8, usize)> {
        if s.get(at) != Some(&b'\\') {
            return None;
        }
        match s.get(at + 1)? {
            b'x' => { let n = hex(at + 2, 2); (n > 0).then(|| (num(&s[at + 2..at + 2 + n], 16) as u8, at + 2 + n)) }
            b'0'..=b'7' => { let n = s[at + 1..].iter().take(3).take_while(|c| matches!(c, b'0'..=b'7')).count(); Some((num(&s[at + 1..at + 1 + n], 8) as u8, at + 1 + n)) }
            _ => None,
        }
    };
    // `in_class`: how many `[` are open; `extended`: the option x of each open group.
    let (mut i, mut in_class) = (0, 0usize);
    let mut extended = vec![flags & EXTENDED != 0];
    while i < s.len() {
        let Some(n) = e.precise_len(&s[i..]) else { return syntax("invalid multibyte character") };
        if n > 1 || s[i] >= 0x80 {
            fix(e, "non ASCII character in UTF-8 regexp")?;
            out.extend_from_slice(&s[i..i + n]);
            i += n;
            continue;
        }
        // What is in a comment is not looked at (`(?#..)`, and `# ..` with the option x).
        if s[i..].starts_with(b"(?#") && in_class == 0 && let Some(k) = s[i..].iter().position(|c| *c == b')') {
            out.extend_from_slice(b"(?#)");
            i += k + 1;
            continue;
        }
        if s[i] == b'#' && in_class == 0 && extended.last() == Some(&true) {
            i += s[i..].iter().position(|c| *c == b'\n').map_or(s.len() - i, |k| k + 1);
            out.extend_from_slice(b"(?#)");
            continue;
        }
        if s[i] != b'\\' || i + 1 == s.len() {
            match s[i] {
                b'[' => in_class += 1,
                b']' => in_class = in_class.saturating_sub(1),
                b'(' if in_class == 0 => {
                    // `(?x-i:..)` is a group with other options, `(?x)` changes those of the one it is in.
                    let x = extended.last() == Some(&true);
                    let opts = s[i + 1..].strip_prefix(b"?").map_or(&[][..], |r| &r[..r.iter().take_while(|c| c.is_ascii_lowercase() || **c == b'-').count()]);
                    let on = opts.split(|c| *c == b'-').next().is_some_and(|o| o.contains(&b'x'));
                    let off = opts.iter().position(|c| *c == b'-').is_some_and(|p| opts[p..].contains(&b'x'));
                    let new = (x || on) && !off;
                    match s.get(i + 2 + opts.len()) {
                        Some(b')') if !opts.is_empty() => {
                            // (its `)` closes nothing)
                            *extended.last_mut().expect("a group") = new;
                            extended.push(new);
                        }
                        Some(b':') if !opts.is_empty() => extended.push(new),
                        _ => extended.push(x),
                    }
                }
                b')' if in_class == 0 && extended.len() > 1 => { extended.pop(); }
                _ => {}
            }
            out.push(s[i]);
            i += 1;
            continue;
        }
        // (`\cX`, `\C-X`, `\M-X` take the escape after them: the parser's)
        if matches!(s[i + 1], b'c' | b'C' | b'M') {
            let mut n = if s[i + 1] == b'c' { 2 } else { 3 };
            if s.get(i + n) == Some(&b'\\') {
                n += byte(i + n).map_or(2, |b| b.1 - (i + n));
            }
            let end = (i + n).min(s.len());
            out.extend_from_slice(&s[i..end]);
            i = end;
            continue;
        }
        match s[i + 1] {
            b'x' | b'0'..=b'7' if e != Enc::US_ASCII && byte(i).is_some_and(|b| b.0 >= 0x80) => {
                let (mut c, mut at) = (Vec::new(), i);
                while c.len() < 6 && e.precise_len(&c).is_none() {
                    let Some((b, next)) = byte(at) else { return syntax(if at == s.len() || c.is_empty() { "too short escape sequence" } else { "invalid multibyte escape" }) };
                    c.push(b);
                    at = next;
                }
                if e.precise_len(&c) != Some(c.len()) {
                    return syntax("invalid multibyte escape");
                }
                fix(e, "escaped non ASCII character in UTF-8 regexp")?;
                out.extend_from_slice(&c);
                i = at;
            }
            b'u' => {
                let mut put = |c: u32| -> PResult<()> {
                    if c > 0x10ffff {
                        return syntax("invalid Unicode range");
                    }
                    if c < 0x80 {
                        out.extend_from_slice(format!("\\x{c:02X}").as_bytes());
                        return Ok(());
                    }
                    if Enc::UTF8.encode(c, &mut out).is_err() {
                        return syntax("invalid Unicode range");
                    }
                    fix(Enc::UTF8, "UTF-8 character in non UTF-8 regexp")
                };
                if s.get(i + 2) == Some(&b'{') {
                    let mut at = i + 3;
                    let mut any = false;
                    loop {
                        at += s[at..].iter().take_while(|c| matches!(c, b' ' | b'\t' | b'\n')).count();
                        let n = hex(at, 8);
                        if n == 0 {
                            break;
                        }
                        any = true;
                        put(num(&s[at..at + n], 16))?;
                        at += n;
                    }
                    if !any || s.get(at) != Some(&b'}') {
                        return syntax("invalid Unicode list");
                    }
                    i = at + 1;
                } else {
                    if hex(i + 2, 4) != 4 {
                        return syntax("invalid Unicode escape");
                    }
                    put(num(&s[i + 2..i + 6], 16))?;
                    i += 6;
                }
            }
            c => {
                out.push(b'\\');
                if c < 0x80 {
                    out.push(c);
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
    }
    Ok((out, fixed))
}

fn new_regexp(vm: &mut Vm, src: Own, flags: u8) -> Result {
    let Re { prog, enc, flags } = compile_cached(src.str(), flags)?;
    Ok(vm.new_external(ClassId::REGEXP, RegexpData { source: src.b, flags, enc, prog }))
}

/// The source of a literal with interpolations, from its pieces (`rb_reg_preprocess_dregexp`).
fn dynamic_source(vm: &mut Vm, pieces: Value, flags: u8, top: usize) -> Result<Own> {
    let n = vm.array(pieces).expect("an Array").len();
    let mut out = None;
    let mut fixed: Option<Enc> = None;
    for i in 0..n {
        let s = own(vm, vm.array(pieces).expect("an Array")[i]);
        let mut e = s.tag.enc();
        if flags & NOENC != 0 && e != Enc::BINARY {
            if !s.str().is_ascii() {
                return err(ClassId::REGEXP_ERROR, "/.../n has a non escaped non ASCII character in non ASCII-8BIT script");
            }
            e = Enc::BINARY;
        }
        // (what is looked for is only an encoding: a piece that is ASCII without an escape has none)
        if !s.tag.ascii() || !e.ascii_compat() || s.b.contains(&b'\\') {
            match preprocess(&s.b, e, flags) {
                Ok((_, Some(f))) => {
                    if let Some(x) = fixed.filter(|x| *x != f) {
                        return err(ClassId::REGEXP_ERROR, format!("encoding mismatch in dynamic regexp : {} and {}", x.name(), f.name()));
                    }
                    fixed = Some(f);
                }
                Ok(_) => {}
                Err(ParseError::Syntax(m) | ParseError::Unsupported(m)) => return err(ClassId::ARGUMENT_ERROR, m),
            }
        }
        let o = out.get_or_insert_with(|| Builder::new(s.tag.enc()));
        if let Err((x, y)) = o.push(s.str()) {
            return vm.incompatible(x, y, top);
        }
    }
    let o = out.unwrap_or_else(|| Builder::new(Enc::US_ASCII));
    Ok(Own { b: o.b, tag: Tag::new(fixed.unwrap_or(o.tag.enc()), CR_UNKNOWN) })
}

fn regexp_of(vm: &Vm, v: Value) -> Option<Re> {
    vm.heap.external::<RegexpData>(v).map(|r| Re { prog: r.prog.clone(), enc: r.enc, flags: r.flags })
}

/// The encoding of the Regexp `v`.
pub(crate) fn encoding_of(vm: &Vm, v: Value) -> Option<Enc> { vm.heap.external::<RegexpData>(v).map(|r| r.enc) }

/// `rb_reg_prepare_enc`: `s` can be matched by `re`, and in which encoding.
fn prepare(vm: &mut Vm, re: &Re, s: Str, top: usize) -> Result<Enc> {
    if s.tag.ascii() && (re.enc == Enc::US_ASCII || re.enc.ascii_compat()) {
        return Ok(Enc::BINARY);
    }
    let (e, cr) = (s.enc(), s.cr());
    if cr == enc::CR_BROKEN {
        return crate::strings::broken(e);
    }
    // (CR_VALID may be ASCII too: `"é"[0, 0]`)
    let ascii = s.is_ascii();
    if re.enc == e || ascii && re.enc == Enc::US_ASCII {
        return Ok(if ascii { Enc::BINARY } else { e });
    }
    if !e.ascii_compat() || re.flags & FIXED != 0 && (!re.enc.ascii_compat() || !ascii) {
        let c = vm.encoding_class("CompatibilityError", top)?;
        return err(c, format!("incompatible encoding regexp match ({} regexp with {} string)", re.enc.shown(), e.shown()));
    }
    if re.flags & NOENC != 0 && e != Enc::BINARY && !ascii {
        vm.warn_here(&format!("historical binary regexp match /.../n against {} string", e.name()), top)?;
    }
    Ok(if ascii { Enc::BINARY } else { e })
}

/// The program of no groups, for a match of a String.
fn no_groups() -> Arc<Prog> {
    thread_local! {
        static NONE: Arc<Prog> = Arc::new(Prog { insts: Vec::new(), ncap: 1, nregs: 2, names: Vec::new() });
    }
    NONE.with(Arc::clone)
}

impl Pat {
    fn prog(&self) -> Arc<Prog> {
        match self {
            Pat::Re(r) => r.prog.clone(),
            Pat::Str(_) => no_groups(),
        }
    }

    /// The encoding that `s` is searched in.
    fn prepare(&self, vm: &mut Vm, s: Str, top: usize) -> Result<Enc> {
        match self {
            Pat::Re(r) => prepare(vm, r, s, top),
            Pat::Str(o) => crate::strings::check(vm, s, o.str(), top),
        }
    }

    fn search(&self, s: Sub, from: usize) -> Result<Option<Vec<Option<(usize, usize)>>>> {
        match self {
            Pat::Re(r) => r.prog.search_checked(s, from),
            Pat::Str(o) if o.str().is_broken() => Ok(None),
            Pat::Str(o) => Ok(crate::strings::search(s.b, &o.b, from, s.e).map(|i| vec![Some((i, i + o.b.len()))])),
        }
    }
}

/// `Regexp.union` of the Array at root `r` (`rb_reg_s_union`).
fn union(vm: &mut Vm, a: &Args, r: usize) -> Result {
    let n = vm.array(vm.root(r)).expect("an Array").len();
    let item = |vm: &Vm, i: usize| vm.array(vm.root(r)).unwrap().get(i).copied().unwrap_or(Value::NIL);
    if n == 0 {
        return new_regexp(vm, Own { b: b"(?!)".to_vec(), tag: Tag::ASCII }, 0);
    }
    let mut out = Vec::new();
    let mut fixed: Option<Enc> = None;
    for i in 0..n {
        let x = item(vm, i);
        let (text, enc) = if let Some(d) = vm.heap.external::<RegexpData>(x) {
            if n == 1 {
                return Ok(x);
            }
            (regexp_to_s_bytes(&d.source, d.flags), (d.flags & FIXED != 0).then_some(d.enc))
        } else {
            // (a Symbol by itself only)
            let s = if let (Kind::Symbol(s), 1) = (x.kind(), n) {
                crate::builtins::sym_own(s)
            } else {
                vm.with_item(a, x, |vm, a| own_arg(vm, a, 0))?
            };
            let fixed = !s.str().is_ascii();
            let e = s.tag.enc();
            let q = quote(&s)?;
            if n == 1 {
                return new_regexp(vm, q, 0);
            }
            (q.b, fixed.then_some(e))
        };
        if let Some(e) = enc {
            if let Some(f) = fixed.filter(|f| *f != e) {
                return err(ClassId::ARGUMENT_ERROR, format!("incompatible encodings: {} and {}", f.name(), e.name()));
            }
            fixed = Some(e);
        }
        if i > 0 {
            out.push(b'|');
        }
        out.extend(text);
    }
    new_regexp(vm, Own { b: out, tag: Tag::new(fixed.unwrap_or(Enc::BINARY), CR_UNKNOWN) }, 0)
}

/// `rb_reg_quote`.
fn quote(s: &Own) -> Result<Own> {
    let e = s.tag.enc();
    let mut out = Vec::with_capacity(s.b.len());
    let mut i = 0;
    while let Some((c, n)) = e.char_at(&s.b[i..]) {
        if c & RAW != 0 {
            return err(ClassId::REGEXP_ERROR, "invalid multibyte character");
        }
        let quoted = match u8::try_from(c).unwrap_or(0) {
            b'\n' => 'n' as enc::Ch,
            b'\t' => 't' as enc::Ch,
            b'\r' => 'r' as enc::Ch,
            0x0b => 'v' as enc::Ch,
            0x0c => 'f' as enc::Ch,
            b if b".*?+^$|\\()[]{}-# ".contains(&b) => c,
            _ => 0,
        };
        if quoted != 0 {
            e.put('\\' as enc::Ch, &mut out);
            e.put(quoted, &mut out);
        } else {
            out.extend_from_slice(&s.b[i..i + n]);
        }
        i += n;
    }
    let tag = if s.str().is_ascii() { Tag::ASCII } else { Tag::new(e, CR_UNKNOWN) };
    Ok(Own { b: out, tag })
}

/// Argument 0 as a pattern: a Regexp, or a String (what has `to_str`).
fn pat_arg(vm: &mut Vm, a: &Args) -> Result<Pat> {
    if let Some(r) = regexp_of(vm, vm.arg(a, 0)) {
        return Ok(Pat::Re(r));
    }
    match crate::builtins::check_string_arg(vm, a, 0)? {
        Some(s) => {
            let o = own(vm, s);
            if o.str().is_broken() {
                // (the RegexpError of a pattern that is broken)
                compile_cached(o.str(), 0)?;
            }
            Ok(Pat::Str(o))
        }
        None => err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Regexp)", crate::builtins::operand_name(vm, vm.arg(a, 0)))),
    }
}

fn md_of<'a>(vm: &'a Vm<'_>, v: Value) -> Option<&'a MatchDataData> {
    vm.heap.external::<MatchDataData>(v)
}

/// The text of a String or Symbol argument (nil: None); a TypeError otherwise.
fn subject(vm: &Vm, v: Value) -> Result<Option<Own>> {
    if v == Value::NIL {
        return Ok(None);
    }
    if vm.str(v).is_some() {
        // (counted once, not at each match)
        vm.heap.coderange(v);
        return Ok(Some(own(vm, v)));
    }
    if let Kind::Symbol(s) = v.kind() {
        return Ok(Some(crate::builtins::sym_own(s)));
    }
    err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into String", crate::builtins::operand_name(vm, v)))
}

/// The receiver, copied, a subject of matches (counted in it once, not in each copy).
fn own_recv(vm: &Vm, a: &Args) -> Own {
    vm.heap.coderange(vm.recv(a));
    own(vm, vm.recv(a))
}

/// The byte where character `chars` of `s` is (from the end if negative).
fn byte_index(s: Str, chars: i64) -> Option<usize> {
    let c = if chars < 0 { chars + s.count() as i64 } else { chars };
    match c {
        ..0 => None,
        0 => Some(0),
        // (the end of the character before it)
        _ => Some(crate::strings::char_span(s, c as usize - 1, 1)).filter(|p| p.0 < s.b.len()).map(|p| p.1),
    }
}

/// Sets `$~` to the match `caps` of `prog` in `s`.  A GC point.
fn set_match(vm: &mut Vm, s: Str, caps: &[Option<(usize, usize)>], prog: &Arc<Prog>) -> Value {
    let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData::new(s, caps.to_vec(), prog));
    vm.set_last_match(md);
    md
}

/// `String#start_with?` of argument `i` if it is a Regexp (None: it is not one).  Sets `$~`.
pub(crate) fn start_with(vm: &mut Vm, a: &Args, i: usize) -> Result<Option<bool>> {
    let Some(re) = regexp_of(vm, vm.arg(a, i)) else { return Ok(None) };
    let s = own_recv(vm, a);
    let e = prepare(vm, &re, s.str(), a.top())?;
    let Some(caps) = re.prog.checked(|p| p.match_at(Sub { b: &s.b, e }, 0))? else {
        vm.set_last_match(Value::NIL);
        return Ok(Some(false));
    };
    set_match(vm, s.str(), &caps, &re.prog);
    Ok(Some(true))
}

/// The MatchData of the whole receiver, a String that may be broken.
pub(crate) fn whole_match(vm: &mut Vm, a: &Args) -> Value {
    let s = own(vm, vm.recv(a));
    let n = s.b.len();
    vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s.b, tag: s.tag, caps: vec![Some((0, n))], names: no_groups() })
}

/// Matches and sets `$~`; the MatchData (nil if none) and the match's start in bytes.  A GC point.
fn do_match(vm: &mut Vm, re: &Re, s: Own, from: usize, top: usize) -> Result<(Value, usize)> {
    let e = prepare(vm, re, s.str(), top)?;
    match re.prog.search_checked(Sub { b: &s.b, e }, from)? {
        Some(caps) => {
            let start = caps[0].unwrap().0;
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s.b, tag: s.tag, caps, names: re.prog.clone() });
            vm.set_last_match(md);
            Ok((md, start))
        }
        None => {
            vm.set_last_match(Value::NIL);
            Ok((Value::NIL, 0))
        }
    }
}

/// `Regexp#=~` / `String#=~` (`want_index`) and `match` (MatchData): the receiver and the argument
/// are a Regexp and a subject in either order.
fn match_args(vm: &mut Vm, a: &Args, re_is_recv: bool, pos_arg: Option<usize>) -> Result<Option<(Re, Own, usize)>> {
    let (re_v, s_v) = if re_is_recv { (vm.recv(a), vm.arg(a, 0)) } else { (vm.arg(a, 0), vm.recv(a)) };
    let prog = match regexp_of(vm, re_v) {
        Some(r) => r,
        None => match vm.str(re_v) {
            // `"abc".match("b")` makes a Regexp of the String.
            Some(s) if pos_arg.is_some() => compile_cached(s, 0)?,
            _ => return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Regexp)", crate::builtins::operand_name(vm, re_v))),
        },
    };
    let Some(s) = subject(vm, s_v)? else {
        vm.set_last_match(Value::NIL);
        return Ok(None);
    };
    let mut from = 0;
    if let Some(i) = pos_arg.filter(|&i| i < a.argc) {
        let p = vm.arg(a, i);
        if !p.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
        }
        // (past the end is the end, but for `match?`)
        match byte_index(s.str(), p.as_fixnum()).or_else(|| (p.as_fixnum() > 0).then_some(s.b.len())) {
            Some(b) => from = b,
            None => {
                vm.set_last_match(Value::NIL);
                return Ok(None);
            }
        }
    }
    Ok(Some((prog, s, from)))
}

fn group_string(vm: &mut Vm, md: Value, k: usize) -> Value {
    let part = md_of(vm, md).and_then(|m| m.caps.get(k).copied().flatten().map(|(a, b)| owned(m.part(a, b))));
    match part {
        Some(o) => vm.new_string_tagged(ClassId::STRING, &o.b, o.tag),
        None => Value::NIL,
    }
}

fn owned(s: Str) -> Own { Own { b: s.b.to_vec(), tag: s.tag } }

/// An Array of the strings of groups `ks` of `md` (nil for one that did not match).
fn strings_array(vm: &mut Vm, md: Value, ks: std::ops::Range<usize>) -> Value {
    let mark = vm.ec.roots.len();
    vm.push_root(md);
    let n = ks.len();
    for k in ks {
        let md = vm.root(mark);
        let s = group_string(vm, md, k);
        vm.push_root(s);
    }
    let elems: Vec<Value> = vm.ec.roots[mark + 1..].to_vec();
    debug_assert_eq!(elems.len(), n);
    let arr = vm.new_array(elems);
    // `new_array` may have moved the elements; the Array it made holds the current ones.
    vm.ec.roots.truncate(mark);
    arr
}

fn names_of(m: &MatchDataData) -> &[(String, usize)] { &m.names.names }

/// `m[x]`'s group number: an Integer (negative from the end) or a name.
fn group_index(vm: &Vm, md: Value, x: Value) -> Result<Option<usize>> {
    let m = md_of(vm, md).unwrap();
    if x.is_fixnum() {
        let n = m.caps.len() as i64;
        let i = x.as_fixnum();
        let i = if i < 0 { i + n } else { i };
        return Ok((0..n).contains(&i).then_some(i as usize));
    }
    let name = match x.kind() {
        Kind::Symbol(s) => s.name(),
        _ => match vm.string_bytes(x) {
            Some(b) => String::from_utf8_lossy(b).into_owned(),
            None => return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", crate::builtins::operand_name(vm, x))),
        },
    };
    match names_of(m).iter().rev().find(|(n, k)| *n == name && m.caps.get(*k).is_some_and(|c| c.is_some())).or_else(|| names_of(m).iter().find(|(n, _)| *n == name)) {
        Some((_, k)) => Ok(Some(*k)),
        None => err(ClassId::INDEX_ERROR, format!("undefined group name reference: {name}")),
    }
}

/// The source as `inspect` shows it (`rb_reg_expr_str`) in the encoding `res`.
fn expr_bytes(src: Str, res: Enc) -> Vec<u8> {
    let (b, e) = (src.b, src.enc());
    // (one character that has to be escaped, and the ones that are not ASCII are too)
    let plain = e.chars(b).all(|c| if c < 0x80 { c != b'/' as enc::Ch && (0x20..0x7f).contains(&c) } else { c & RAW == 0 });
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while let Some((c, n)) = e.char_at(&b[i..]) {
        if c == b'\\' as enc::Ch && i + n < b.len() {
            let n = n + e.step(&b[i + n..]);
            out.extend_from_slice(&b[i..i + n]);
            i += n;
            continue;
        }
        match c {
            0x2f => out.extend_from_slice(b"\\/"),
            9..=13 | 0x20..=0x7e => out.extend_from_slice(&b[i..i + n]),
            _ if c & RAW != 0 => out.extend_from_slice(format!("\\x{:02X}", c as u8).as_bytes()),
            0..=0x7f => out.extend_from_slice(format!("\\x{c:02X}").as_bytes()),
            _ if e == res && plain => out.extend_from_slice(&b[i..i + n]),
            _ if e.unicode() => out.extend_from_slice(if c > 0xffff { format!("\\u{{{c:X}}}") } else { format!("\\u{c:04X}") }.as_bytes()),
            _ => out.extend_from_slice(if c > 0xff { format!("\\x{{{c:X}}}") } else { format!("\\x{c:02X}") }.as_bytes()),
        }
        i += n;
    }
    out
}

fn regexp_inspect_bytes(src: Str, flags: u8, res: Enc) -> Vec<u8> {
    let mut out = vec![b'/'];
    out.extend(expr_bytes(src, res));
    out.push(b'/');
    for (bit, ch) in [(MULTILINE, b'm'), (IGNORECASE, b'i'), (EXTENDED, b'x'), (NOENC, b'n')] {
        if flags & bit != 0 {
            out.push(ch);
        }
    }
    out
}

fn regexp_to_s_bytes(src: &[u8], flags: u8) -> Vec<u8> {
    let mut out = b"(?".to_vec();
    let all = [(MULTILINE, b'm'), (IGNORECASE, b'i'), (EXTENDED, b'x')];
    out.extend(all.iter().filter(|(b, _)| flags & b != 0).map(|(_, c)| *c));
    if flags & 7 != 7 {
        out.push(b'-');
        out.extend(all.iter().filter(|(b, _)| flags & b == 0).map(|(_, c)| *c));
    }
    out.push(b':');
    out.extend_from_slice(src);
    out.push(b')');
    out
}

fn flags_arg(vm: &Vm, v: Value) -> Result<u8> {
    if let Some(s) = vm.string_bytes(v) {
        let mut f = 0;
        for &c in s {
            f |= match c {
                b'i' => IGNORECASE,
                b'm' => MULTILINE,
                b'x' => EXTENDED,
                _ => return err(ClassId::ARGUMENT_ERROR, format!("unknown regexp option: {}", String::from_utf8_lossy(s))),
            };
        }
        return Ok(f);
    }
    Ok(if v.is_fixnum() { (v.as_fixnum() & (7 | FIXED | NOENC) as i64) as u8 } else if v.truthy() { IGNORECASE } else { 0 })
}

// ---------------------------------------------------------------- the methods

pub fn define(vm: &mut Vm) {
    let re = ClassId::REGEXP;
    let md = ClassId::MATCH_DATA;
    for (name, v) in [("IGNORECASE", IGNORECASE), ("EXTENDED", EXTENDED), ("MULTILINE", MULTILINE), ("FIXEDENCODING", FIXED), ("NOENCODING", NOENC)] {
        vm.classes[re.0 as usize].constants.insert(intern(name), Value::fixnum(v as i64).unwrap());
    }
    let meta = vm.classes[re.0 as usize].meta.unwrap();
    let new: Builtin = |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1..3)");
        }
        let x = vm.arg(&a, 0);
        if let Some(r) = vm.heap.external::<RegexpData>(x) {
            let (src, flags) = (Own { b: r.source.clone(), tag: Tag::new(r.enc, CR_UNKNOWN) }, r.flags);
            return new_regexp(vm, src, flags);
        }
        let flags = if a.argc > 1 { flags_arg(vm, vm.arg(&a, 1))? } else { 0 };
        vm.str_arg(&a, 0)?;
        let src = own(vm, x);
        new_regexp(vm, src, flags)
    };
    vm.def(meta, "new", -1, new);
    vm.def(meta, "compile", -1, new);
    // A literal with interpolations: the Strings of its pieces, and the flags (compile.rs).
    vm.def_private(meta, "__dynamic", 2, |vm, a| {
        let x = vm.arg(&a, 0);
        if !vm.array(x).is_some_and(|x| x.iter().all(|&s| vm.str(s).is_some())) {
            return err(ClassId::TYPE_ERROR, "not the pieces of a regexp");
        }
        let flags = flags_arg(vm, vm.arg(&a, 1))?;
        let src = dynamic_source(vm, x, flags, a.top())?;
        new_regexp(vm, src, flags)
    });
    let escape: Builtin = |vm, a| {
        let s = match vm.arg(&a, 0).kind() {
            Kind::Symbol(sym) => crate::builtins::sym_own(sym),
            _ => own_arg(vm, &a, 0)?,
        };
        let o = quote(&s)?;
        Ok(vm.new_string_tagged(ClassId::STRING, &o.b, o.tag))
    };
    vm.def(meta, "union", -1, |vm, a| {
        // (the patterns: the arguments, or the elements of the one that is an Array)
        let x = if a.argc == 1 { vm.arg(&a, 0) } else { Value::NIL };
        let list = if vm.array(x).is_some() { x } else if a.argc == 1 && x.is_object() { vm.check_array_type(x, a.top())?.unwrap_or(Value::NIL) } else { Value::NIL };
        let list = if vm.array(list).is_some() { list } else { let v = (0..a.argc).map(|i| vm.arg(&a, i)).collect(); vm.new_array(v) };
        let r = vm.push_root(list);
        let result = union(vm, &a, r);
        vm.pop_root();
        result
    });
    vm.def(meta, "escape", 1, escape);
    vm.def(meta, "quote", 1, escape);
    vm.def(meta, "last_match", -1, |vm, a| {
        let m = vm.last_match();
        if a.argc == 0 || m == Value::NIL {
            return Ok(m);
        }
        let x = vm.arg(&a, 0);
        match group_index(vm, m, x)? {
            Some(k) => Ok(group_string(vm, m, k)),
            None => Ok(Value::NIL),
        }
    });

    vm.def(re, "source", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        let (s, e) = (r.source.clone(), r.enc);
        Ok(vm.new_str(s, e))
    });
    vm.def(re, "options", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        Ok(Value::fixnum(r.flags as i64).unwrap())
    });
    vm.def(re, "fixed_encoding?", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        Ok(Value::bool(r.flags & FIXED != 0))
    });
    vm.def(re, "casefold?", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        Ok(Value::bool(r.flags & IGNORECASE != 0))
    });
    vm.def(re, "inspect", 0, |vm, a| {
        let res = vm.inspect_enc();
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        let (s, e) = (regexp_inspect_bytes(Str { b: &r.source, tag: Tag::new(r.enc, CR_UNKNOWN) }, r.flags, res), if r.enc.ascii_compat() { r.enc } else { Enc::US_ASCII });
        Ok(vm.new_str(s, e))
    });
    vm.def(re, "to_s", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        let (s, e) = (regexp_to_s_bytes(&r.source, r.flags), r.enc);
        Ok(vm.new_str(s, e))
    });
    // `match` of the argument, whose bytes may be broken: the rest of a scanned String (strscan.rb).
    vm.def_private(re, "__match_rest", 1, |vm, a| {
        let re = regexp_of(vm, vm.recv(&a)).unwrap();
        let mut s = own(vm, vm.arg(&a, 0));
        let e = if s.str().is_broken() { s.tag.enc() } else { prepare(vm, &re, s.str(), a.top())? };
        s.tag = Tag::new(s.tag.enc(), s.str().cr());
        match re.prog.search_checked(Sub { b: &s.b, e }, 0)? {
            Some(caps) => Ok(vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s.b, tag: s.tag, caps, names: re.prog })),
            None => Ok(Value::NIL),
        }
    });
    let eq: Builtin = |vm, a| {
        let (x, y) = (vm.recv(&a), vm.arg(&a, 0));
        Ok(Value::bool(match (vm.heap.external::<RegexpData>(x), vm.heap.external::<RegexpData>(y)) {
            (Some(p), Some(q)) => p.source == q.source && p.enc == q.enc && (p.flags ^ q.flags) & !NOENC == 0,
            _ => false,
        }))
    };
    vm.def(re, "==", 1, eq);
    vm.def(re, "eql?", 1, eq);
    vm.def(re, "=~", 1, |vm, a| {
        let Some((re, s, from)) = match_args(vm, &a, true, None)? else { return Ok(Value::NIL) };
        let (m, start) = do_match(vm, &re, s, from, a.top())?;
        if m == Value::NIL {
            return Ok(m);
        }
        Ok(Value::fixnum(md_of(vm, m).unwrap().chars_to(start) as i64).unwrap())
    });
    vm.def(re, "===", 1, |vm, a| {
        // Not a String or Symbol: false, not a TypeError.
        let x = vm.arg(&a, 0);
        if vm.string_bytes(x).is_none() && !matches!(x.kind(), Kind::Symbol(_)) {
            vm.set_last_match(Value::NIL);
            return Ok(Value::FALSE);
        }
        let Some((re, s, from)) = match_args(vm, &a, true, None)? else { return Ok(Value::FALSE) };
        Ok(Value::bool(do_match(vm, &re, s, from, a.top())?.0 != Value::NIL))
    });
    vm.def(re, "match", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let Some((re, s, from)) = match_args(vm, &a, true, Some(1))? else { return Ok(Value::NIL) };
        Ok(do_match(vm, &re, s, from, a.top())?.0)
    });
    vm.def(re, "match?", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let (r, x) = (vm.recv(&a), vm.arg(&a, 0));
        let re = regexp_of(vm, r).unwrap();
        let Some(s) = subject(vm, x)? else { return Ok(Value::FALSE) };
        let mut from = 0;
        if a.argc > 1 {
            match byte_index(s.str(), vm.arg(&a, 1).as_fixnum()) {
                Some(b) => from = b,
                None => return Ok(Value::FALSE),
            }
        }
        let e = prepare(vm, &re, s.str(), a.top())?;
        Ok(Value::bool(re.prog.search_checked(Sub { b: &s.b, e }, from)?.is_some()))
    });

    let string = ClassId::STRING;
    vm.def(string, "=~", 1, |vm, a| {
        if vm.string_bytes(vm.arg(&a, 0)).is_some() {
            return err(ClassId::TYPE_ERROR, "type mismatch: String given");
        }
        let Some((re, s, from)) = match_args(vm, &a, false, None)? else { return Ok(Value::NIL) };
        let (m, start) = do_match(vm, &re, s, from, a.top())?;
        if m == Value::NIL {
            return Ok(m);
        }
        Ok(Value::fixnum(md_of(vm, m).unwrap().chars_to(start) as i64).unwrap())
    });
    vm.def(string, "match", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let Some((re, s, from)) = match_args(vm, &a, false, Some(1))? else { return Ok(Value::NIL) };
        Ok(do_match(vm, &re, s, from, a.top())?.0)
    });
    vm.def(string, "match?", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let x = vm.arg(&a, 0);
        let re = match regexp_of(vm, x) {
            Some(r) => r,
            None => {
                vm.str_arg(&a, 0)?;
                compile_cached(own(vm, x).str(), 0)?
            }
        };
        let s = own_recv(vm, &a);
        let mut from = 0;
        if a.argc > 1 {
            match byte_index(s.str(), vm.arg(&a, 1).as_fixnum()) {
                Some(b) => from = b,
                None => return Ok(Value::FALSE),
            }
        }
        let e = prepare(vm, &re, s.str(), a.top())?;
        Ok(Value::bool(re.prog.search_checked(Sub { b: &s.b, e }, from)?.is_some()))
    });
    // Symbol#match / match? / =~ are String's on `to_s`.
    vm.def(ClassId::SYMBOL, "match", -1, |vm, a| symbol_via_string(vm, &a, "match"));
    vm.def(ClassId::SYMBOL, "match?", -1, |vm, a| symbol_via_string(vm, &a, "match?"));
    vm.def(ClassId::SYMBOL, "=~", 1, |vm, a| symbol_via_string(vm, &a, "=~"));
    vm.def(ClassId::NIL_CLASS, "=~", 1, |_, _| Ok(Value::NIL));
    vm.def(ClassId::KERNEL, "!~", 1, |vm, a| {
        let r = vm.send(vm.recv(&a), intern("=~"), &[vm.arg(&a, 0)], a.top())?;
        Ok(Value::bool(!r.truthy()))
    });

    vm.def(md, "[]", 1, |vm, a| {
        let (m, x) = (vm.recv(&a), vm.arg(&a, 0));
        match group_index(vm, m, x)? {
            Some(k) => Ok(group_string(vm, m, k)),
            None => Ok(Value::NIL),
        }
    });
    vm.def(md, "to_a", 0, |vm, a| {
        let m = vm.recv(&a);
        let n = md_of(vm, m).unwrap().caps.len();
        Ok(strings_array(vm, m, 0..n))
    });
    vm.def(md, "values_at", -1, |vm, a| crate::structs::late_load(vm, a, "MatchData", "values_at"));
    vm.def(md, "captures", 0, |vm, a| {
        let m = vm.recv(&a);
        let n = md_of(vm, m).unwrap().caps.len();
        Ok(strings_array(vm, m, 1..n))
    });
    vm.def(md, "size", 0, |vm, a| Ok(Value::fixnum(md_of(vm, vm.recv(&a)).unwrap().caps.len() as i64).unwrap()));
    vm.def(md, "length", 0, |vm, a| Ok(Value::fixnum(md_of(vm, vm.recv(&a)).unwrap().caps.len() as i64).unwrap()));
    vm.def(md, "to_s", 0, |vm, a| {
        let m = vm.recv(&a);
        Ok(group_string(vm, m, 0))
    });
    vm.def(md, "string", 0, |vm, a| {
        let m = md_of(vm, vm.recv(&a)).unwrap();
        let o = owned(m.part(0, m.string.len()));
        Ok(vm.new_string_tagged(ClassId::STRING, &o.b, o.tag))
    });
    vm.def(md, "pre_match", 0, |vm, a| {
        let m = md_of(vm, vm.recv(&a)).unwrap();
        let o = owned(m.part(0, m.caps[0].unwrap().0));
        Ok(vm.new_string_tagged(ClassId::STRING, &o.b, o.tag))
    });
    vm.def(md, "post_match", 0, |vm, a| {
        let m = md_of(vm, vm.recv(&a)).unwrap();
        let o = owned(m.part(m.caps[0].unwrap().1, m.string.len()));
        Ok(vm.new_string_tagged(ClassId::STRING, &o.b, o.tag))
    });
    vm.def(md, "names", 0, |vm, a| {
        let mut names: Vec<String> = Vec::new();
        for (n, _) in names_of(md_of(vm, vm.recv(&a)).unwrap()) {
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
        let mark = vm.ec.roots.len();
        for n in &names {
            let s = vm.new_text(n.clone());
            vm.push_root(s);
        }
        let elems = vm.ec.roots[mark..].to_vec();
        let arr = vm.new_array(elems);
        vm.ec.roots.truncate(mark);
        Ok(arr)
    });
    for (name, end) in [("begin", false), ("end", true)] {
        let f: Builtin = if end { |vm, a| offset(vm, &a, true) } else { |vm, a| offset(vm, &a, false) };
        vm.def(md, name, 1, f);
    }
    vm.def(md, "inspect", 0, |vm, a| {
        let res = vm.inspect_enc();
        let m = md_of(vm, vm.recv(&a)).unwrap();
        let text = |c: Option<(usize, usize)>| match c {
            Some((x, y)) => crate::builtins::string_inspect(m.part(x, y), res),
            None => "nil".to_string(),
        };
        let mut out = format!("#<MatchData {}", text(m.caps[0]));
        for (k, c) in m.caps.iter().enumerate().skip(1) {
            let label = names_of(m).iter().find(|(_, i)| *i == k).map_or(k.to_string(), |(n, _)| n.clone());
            out += &format!(" {label}:{}", text(*c));
        }
        out.push('>');
        Ok(vm.new_string(out.into_bytes()))
    });
}

fn offset(vm: &mut Vm, a: &Args, end: bool) -> Result {
    let (m, x) = (vm.recv(a), vm.arg(a, 0));
    let Some(k) = group_index(vm, m, x)? else { return err(ClassId::INDEX_ERROR, format!("index {} out of matches", crate::builtins::inspect_plain(vm, x))) };
    let d = md_of(vm, m).unwrap();
    Ok(match d.caps[k] {
        Some((b, e)) => Value::fixnum(d.chars_to(if end { e } else { b }) as i64).unwrap(),
        None => Value::NIL,
    })
}

// ---------------------------------------------------------------- `$~` and the variables made of it

/// `defined?($~)` etc.: `Some(defined)` for a match variable (`$~` always, the others only
/// when the last match has the group), `None` for any other name.
pub fn special_defined(vm: &Vm, name: Sym) -> Option<bool> {
    let n = name.name();
    let b = n.as_bytes();
    if b.len() != 2 || b[0] != b'$' || !matches!(b[1], b'~' | b'&' | b'`' | b'\'' | b'+' | b'1'..=b'9') {
        return None;
    }
    if b[1] == b'~' {
        return Some(true);
    }
    let Some(d) = md_of(vm, vm.last_match()) else { return Some(false) };
    Some(match b[1] {
        b'&' | b'`' | b'\'' => true,
        b'+' => d.caps.iter().skip(1).any(|c| c.is_some()),
        k => d.caps.get((k - b'0') as usize).is_some_and(|c| c.is_some()),
    })
}

/// The special globals `$~ $& $` $' $+ $1..$9` (from the last match of the running method), by
/// `GetGlobal` when no global has the name.  `None`: not one of them.
#[cold]
pub fn special_global(vm: &mut Vm, name: Sym) -> Option<Value> {
    let n = name.name();
    let b = n.as_bytes();
    if b.len() != 2 || b[0] != b'$' {
        return None;
    }
    if b[1] == b'_' {
        return Some(vm.last_line());
    }
    // (until the program sets it: CRuby's rb_default_rs)
    if b[1] == b'/' {
        let s = vm.new_string(b"\n".to_vec());
        vm.freeze(s);
        vm.set_global(name, s);
        return Some(s);
    }
    let m = vm.last_match();
    let group = |vm: &mut Vm, k: usize| if m == Value::NIL { Value::NIL } else { group_string(vm, m, k) };
    Some(match b[1] {
        b'~' => m,
        b'&' => group(vm, 0),
        b'1'..=b'9' => group(vm, (b[1] - b'0') as usize),
        b'`' | b'\'' => {
            if m == Value::NIL {
                return Some(Value::NIL);
            }
            let d = md_of(vm, m).unwrap();
            let (x, y) = d.caps[0].unwrap();
            let o = owned(if b[1] == b'`' { d.part(0, x) } else { d.part(y, d.string.len()) });
            vm.new_string_tagged(ClassId::STRING, &o.b, o.tag)
        }
        b'+' => {
            if m == Value::NIL {
                return Some(Value::NIL);
            }
            let d = md_of(vm, m).unwrap();
            let k = (1..d.caps.len()).rev().find(|&k| d.caps[k].is_some());
            match k {
                Some(k) => group_string(vm, m, k),
                None => Value::NIL,
            }
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------- String#sub / gsub

/// `rb_reg_regsub`: the replacement String `rep` with `\0 \& \1..\9 \+ \k<name> \` \' \\` expanded.
fn expand_replacement(vm: &mut Vm, rep: &Own, s: Str, caps: &[Option<(usize, usize)>], prog: &Prog, top: usize) -> Result<Builder> {
    let re = rep.tag.enc();
    let mut out = Builder::new(Enc::BINARY);
    let mut bad = None;
    let r = &rep.b;
    // The pieces: of `rep`, or of `s`.
    let mut put = |out: &mut Builder, x: &[u8], of: Tag| if let Err(e) = out.push(Str { b: x, tag: of.byte_part() }) { bad = bad.or(Some(e)) };
    let (mut i, mut from) = (0, 0);
    while i < r.len() {
        if r[i] != b'\\' || i + 1 >= r.len() {
            i += re.step(&r[i..]);
            continue;
        }
        put(&mut out, &r[from..i], rep.tag);
        let d = r[i + 1];
        let at = i;
        i += 1 + re.step(&r[i + 1..]);
        from = i;
        let k = match d {
            b'0'..=b'9' => (d - b'0') as usize,
            b'&' => 0,
            b'`' => { put(&mut out, &s.b[..caps[0].unwrap().0], s.tag); continue }
            b'\'' => { put(&mut out, &s.b[caps[0].unwrap().1..], s.tag); continue }
            b'\\' => { put(&mut out, b"\\", rep.tag); continue }
            b'+' => match (1..caps.len()).rev().find(|&k| caps[k].is_some()) {
                Some(k) => k,
                None => continue,
            },
            b'k' if r.get(i) == Some(&b'<') => {
                let Some(len) = r[i + 1..].iter().position(|&x| x == b'>') else {
                    return err(ClassId::RUNTIME_ERROR, "invalid group name reference format");
                };
                let name = crate::vm_str::text(Str { b: &r[i + 1..i + 1 + len], tag: rep.tag });
                let k = prog.names.iter().rev().find(|(n, k)| *n == name && caps.get(*k).is_some_and(|c| c.is_some())).or_else(|| prog.names.iter().find(|(n, _)| *n == name));
                i += len + 2;
                from = i;
                match k {
                    Some((_, k)) => *k,
                    None => return err(ClassId::INDEX_ERROR, format!("undefined group name reference: {name}")),
                }
            }
            _ => { put(&mut out, &r[at..i], rep.tag); continue }
        };
        if let Some(Some((x, y))) = caps.get(k) {
            put(&mut out, &s.b[*x..*y], s.tag);
        }
    }
    if from == 0 {
        out = Builder { b: r.clone(), tag: rep.tag };
    } else {
        put(&mut out, &r[from..], rep.tag);
    }
    match bad {
        Some((x, y)) => vm.incompatible(x, y, top),
        None => Ok(out),
    }
}

/// `sub` / `gsub` / `sub!` / `gsub!`.
fn sub_gsub(vm: &mut Vm, a: &Args, global: bool, bang: bool) -> Result {
    let name = match (global, bang) {
        (false, false) => "sub",
        (false, true) => "sub!",
        (true, false) => "gsub",
        (true, true) => "gsub!",
    };
    if bang {
        vm.recv_mut(a)?;
    }
    let has_block = a.blk != crate::vm::NO_BLOCK;
    if a.argc == 1 && !has_block {
        if global {
            return crate::builtins::enumerator(vm, a, name, Value::NIL);
        }
        return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 1, expected 2)");
    }
    if a.argc == 0 || a.argc > 2 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
    }
    let pat = pat_arg(vm, a)?;
    let prog = pat.prog();
    // The replacement: a String, a Hash (re-read from its register at each match), or the block.
    let mut rep: Option<Own> = None;
    let mut hash = false;
    if a.argc == 2 {
        let r = vm.arg(a, 1);
        if vm.heap.external::<crate::hash::RHash>(r).is_some() {
            hash = true;
        } else {
            rep = Some(own_arg(vm, a, 1)?);
        }
    }
    let own_s = own_recv(vm, a);
    let en = pat.prepare(vm, own_s.str(), a.top())?;
    let (st, s) = (own_s.str(), &own_s.b);
    let sub = Sub { b: s, e: en };
    let part = |x: usize, y: usize| Str { b: &s[x..y], tag: st.tag.part() };
    let mut out = Builder::new(st.enc());
    out.b.reserve(s.len());
    // Appends to `out`, or raises.
    let push = |vm: &mut Vm, out: &mut Builder, p: Str| match out.push(p) {
        Ok(()) => Ok(()),
        // (`sub` puts the replacement into the String: that is what does not go with it)
        Err((x, y)) if !global && y == st.enc() => vm.incompatible(y, x, a.top()),
        Err((x, y)) => vm.incompatible(x, y, a.top()),
    };
    let (mut pos, mut copied) = (0, 0);
    let mut last = None;
    while pos <= s.len() {
        let Some(caps) = pat.search(sub, pos)? else { break };
        let (b, e) = caps[0].unwrap();
        push(vm, &mut out, part(copied, b))?;
        if let Some(rep) = &rep {
            if rep.b.contains(&b'\\') {
                let r = expand_replacement(vm, rep, st, &caps, &prog, a.top())?;
                push(vm, &mut out, r.str())?;
            } else {
                push(vm, &mut out, rep.str())?;
            }
        } else {
            // `$~` is the match while the block (or the Hash's default proc) runs.
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData::new(st, caps.clone(), &prog));
            vm.set_last_match(md);
            let m = vm.new_string_tagged(ClassId::STRING, &s[b..e], st.tag.part());
            let r = if hash { vm.send(vm.arg(a, 1), intern("[]"), &[m], a.top())? } else { vm.yield_block(a, &[m])? };
            // (`to_s` if it is not a String)
            let r = if vm.str(r).is_some() { r } else { crate::builtins::to_s(vm, r, a.top())? };
            crate::strings::add(vm, &mut out, r, a.top())?;
            // CRuby's str_mod_check (non-bang `sub` works on a copy, so it has none); only the length is visible here.
            if (global || bang) && vm.string_bytes(vm.recv(a)).map(<[u8]>::len) != Some(s.len()) {
                return err(ClassId::RUNTIME_ERROR, "string modified");
            }
        }
        copied = e;
        last = Some(caps);
        if !global {
            break;
        }
        if e == b {
            // An empty match consumes one character of the input.
            if e >= s.len() {
                break;
            }
            let w = en.whole_step(&s[e..]);
            push(vm, &mut out, part(e, e + w))?;
            copied = e + w;
            pos = e + w;
        } else {
            pos = e;
        }
    }
    let Some(caps) = last else {
        vm.set_last_match(Value::NIL);
        return Ok(if bang { Value::NIL } else { vm.new_string_tagged(ClassId::STRING, s, st.tag) });
    };
    push(vm, &mut out, part(copied, s.len()))?;
    let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData::new(st, caps, &prog));
    vm.set_last_match(md);
    if bang {
        let r = vm.recv(a);
        crate::strings::set(vm, r, out.b, out.tag);
        return Ok(r);
    }
    Ok(out.finish(vm))
}

/// `String#scan`: the matches (or, with groups, arrays of the groups); with a block, yields each and returns self.
fn scan(vm: &mut Vm, a: &Args) -> Result {
    let pat = pat_arg(vm, a)?;
    let prog = pat.prog();
    let own_s = own_recv(vm, a);
    if own_s.str().is_broken() {
        return crate::strings::broken(own_s.tag.enc());
    }
    let en = pat.prepare(vm, own_s.str(), a.top())?;
    let (st, s) = (own_s.str(), &own_s.b);
    let tag = st.tag.part();
    let has_block = a.blk != crate::vm::NO_BLOCK;
    let out = vm.new_array(Vec::new());
    let ro = vm.push_root(out);
    let mut pos = 0;
    let mut last = None;
    while pos <= s.len() {
        let found = match pat.search(Sub { b: s, e: en }, pos) {
            Ok(f) => f,
            Err(e) => {
                vm.pop_root();
                return Err(e);
            }
        };
        let Some(caps) = found else { break };
        let (b, e) = caps[0].unwrap();
        let item = if caps.len() == 1 {
            vm.new_string_tagged(ClassId::STRING, &s[b..e], tag)
        } else {
            let arr = vm.new_array(Vec::new());
            let ra = vm.push_root(arr);
            for c in &caps[1..] {
                let x = match c { Some((x, y)) => vm.new_string_tagged(ClassId::STRING, &s[*x..*y], tag), None => Value::NIL };
                vm.with_array(vm.root(ra), |o| o.push(x));
            }
            vm.pop_root()
        };
        pos = if e == b {
            // An empty match consumes one character of the input.
            e + if e < s.len() { en.whole_step(&s[e..]) } else { 1 }
        } else { e };
        if has_block {
            let ri = vm.push_root(item);
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData::new(st, caps.clone(), &prog));
            vm.set_last_match(md);
            let y = vm.yield_block(a, &[vm.root(ri)]);
            vm.pop_root();
            if y.is_err() {
                vm.pop_root();
                return y;
            }
        } else {
            vm.with_array(vm.root(ro), |o| o.push(item));
        }
        last = Some(caps);
    }
    match last {
        Some(caps) => {
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData::new(st, caps, &prog));
            vm.set_last_match(md);
        }
        None => vm.set_last_match(Value::NIL),
    }
    // Re-read: a collection may have moved the Array.
    let out = vm.pop_root();
    Ok(if has_block { vm.recv(a) } else { out })
}

/// The Regexp `v` is one that `split` takes as a String (`//` and `/ /`, not awk's): that
/// String.  It does not set `$~` then, as CRuby.
pub(crate) fn split_as_string(vm: &Vm, v: Value) -> Option<Own> { vm.heap.external::<RegexpData>(v).filter(|r| matches!(r.source[..], [] | [b' '])).map(|r| Own { b: r.source.clone(), tag: Tag::new(r.enc, CR_ASCII) }) }

/// `String#split` by the Regexp `arg(0)` (rb_str_split_m's SPLIT_TYPE_REGEXP); `lim` is not 1.
/// Each search sets `$~`, which a block given the pieces sees.
pub(crate) fn split(vm: &mut Vm, a: &Args, lim: i64) -> Result {
    let re = regexp_of(vm, vm.arg(a, 0)).expect("a Regexp");
    let s = own_recv(vm, a);
    let e = if s.b.is_empty() { Enc::BINARY } else { prepare(vm, &re, s.str(), a.top())? };
    let tag = s.tag.part();
    let has_block = a.blk != crate::vm::NO_BLOCK;
    let out = vm.new_array(Vec::new());
    let ro = vm.push_root(out);
    let r = split_pieces(vm, &re.prog, s.str(), e, lim, |vm, piece| {
        let x = vm.new_string_tagged(ClassId::STRING, piece, tag);
        if has_block {
            return vm.yield_block(a, &[x]).map(|_| ());
        }
        vm.with_array(vm.root(ro), |o| o.push(x));
        Ok(())
    });
    let out = vm.pop_root();
    r?;
    Ok(if has_block { vm.recv(a) } else { out })
}

fn split_pieces(vm: &mut Vm, prog: &Arc<Prog>, st: Str, e: Enc, lim: i64, mut emit: impl FnMut(&mut Vm, &[u8]) -> Result<()>) -> Result<()> {
    let s = st.b;
    // Empty pieces not given yet: without a limit the trailing ones never are.
    let mut empties = 0;
    let mut give = |vm: &mut Vm, piece: &[u8]| -> Result<()> {
        if lim == 0 && piece.is_empty() {
            empties += 1;
            return Ok(());
        }
        for _ in 0..std::mem::take(&mut empties) {
            emit(vm, b"")?;
        }
        emit(vm, piece)
    };
    if s.is_empty() {
        vm.set_last_match(Value::NIL);
        return Ok(());
    }
    let (mut beg, mut start, mut after_empty, mut n) = (0, 0, false, 1);
    loop {
        let found = if start <= s.len() { prog.search_checked(Sub { b: s, e }, start)? } else { None };
        let Some(caps) = found else {
            vm.set_last_match(Value::NIL);
            break;
        };
        set_match(vm, st, &caps, prog);
        let (b, end) = caps[0].unwrap();
        if start == b && b == end {
            // An empty match where the search began: the next character is a piece, unless the
            // Regexp matches something else from there.
            if !after_empty {
                start += if start < s.len() { e.step(&s[start..]) } else { 1 };
                after_empty = true;
                continue;
            }
            give(vm, &s[beg..start])?;
            beg = start;
        } else {
            give(vm, &s[beg..b])?;
            (beg, start) = (end, end);
        }
        after_empty = false;
        for &(x, y) in caps[1..].iter().flatten() {
            give(vm, &s[x..y])?;
        }
        n += 1;
        if lim > 0 && lim <= n {
            break;
        }
    }
    if lim != 0 || s.len() > beg {
        give(vm, &s[beg.min(s.len())..])?;
    }
    Ok(())
}

pub fn define_sub(vm: &mut Vm) {
    let string = ClassId::STRING;
    vm.def(string, "sub", -1, |vm, a| sub_gsub(vm, &a, false, false));
    vm.def(string, "gsub", -1, |vm, a| sub_gsub(vm, &a, true, false));
    vm.def(string, "scan", 1, |vm, a| scan(vm, &a));
    vm.def(string, "sub!", -1, |vm, a| sub_gsub(vm, &a, false, true));
    vm.def(string, "gsub!", -1, |vm, a| sub_gsub(vm, &a, true, true));
}

fn symbol_via_string(vm: &mut Vm, a: &Args, name: &str) -> Result<Value> {
    let s = vm.send(vm.recv(a), intern("to_s"), &[], a.top())?;
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(a, i)).collect();
    vm.send(s, intern(name), &args, a.top())
}
