//! A stopgap Regexp: a small backtracking matcher plus Regexp / MatchData, until ASTrust's
//! Regexp can replace it (user 2026-11-27).  Everything lives in this file: the engine (`Prog`),
//! the heap bodies' data, the builtins (`define`) and the special globals (`special_global`).
//!
//! Supported: literals, `.`, `[...]` (ranges, `^`, `\d \w \s \h`, `[:alpha:]`), `\A \z \Z \b \B ^ $`,
//! `( ) (?: ) (?<n> ) (?= ) (?! ) (?i-mx: ) (?i)`, `|`, `* + ? {n,m}` and the lazy forms,
//! backreferences `\1`, flags `i m x`.  Not supported (NotImplementedError when the Regexp is
//! made, not when the file is compiled): lookbehind, atomic and possessive, `\p{..}`, `\k<n>`,
//! nested classes, `&&`.  Strings are matched as UTF-8 (bytes that are not are single chars).
//!
//! `$~` is per method frame (`Vm::matches`, docs/frames.md 1.3).
//!
//! Differences from CRuby: a literal makes its Regexp at each evaluation (the compiled program is
//! cached by source and flags) through `Regexp.new`; positions are in characters but computed by
//! counting.

use crate::insn::{Sym, intern};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Builtin, Result, Vm, err};
use std::collections::HashMap;
use std::sync::Arc;

pub const IGNORECASE: u8 = 1;
pub const EXTENDED: u8 = 2;
pub const MULTILINE: u8 = 4;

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

fn decode(s: &[u8], pos: usize) -> Option<(char, usize)> {
    let b = *s.get(pos)?;
    if b < 0x80 {
        return Some((b as char, 1));
    }
    let len = match b {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => return Some((char::REPLACEMENT_CHARACTER, 1)),
    };
    match s.get(pos..pos + len).and_then(|w| std::str::from_utf8(w).ok()).and_then(|t| t.chars().next()) {
        Some(c) => Some((c, len)),
        None => Some((char::REPLACEMENT_CHARACTER, 1)),
    }
}

fn prev_char(s: &[u8], pos: usize) -> Option<char> {
    if pos == 0 {
        return None;
    }
    let mut st = pos - 1;
    while st > 0 && pos - st < 4 && s[st] & 0xc0 == 0x80 {
        st -= 1;
    }
    decode(s, st).map(|c| c.0)
}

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
        "digit" => c.is_ascii_digit(),
        "alnum" => c.is_alphanumeric(),
        "upper" => c.is_uppercase(),
        "lower" => c.is_lowercase(),
        "space" => is_space(c),
        "punct" => c.is_ascii_punctuation(),
        "xdigit" => c.is_ascii_hexdigit(),
        "word" => is_word(c),
        "blank" => c == ' ' || c == '\t',
        "cntrl" => c.is_control(),
        "print" => !c.is_control(),
        "graph" => !c.is_control() && !c.is_whitespace(),
        _ => false,
    }
}

impl ClassSet {
    fn item_matches(&self, c: char) -> bool {
        self.items.iter().any(|it| match *it {
            ClassItem::Range(a, b) => a <= c && c <= b,
            ClassItem::Digit(n) => c.is_ascii_digit() != n,
            ClassItem::Word(n) => is_word(c) != n,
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
    fn compile(src: &[u8], flags: u8) -> PResult<Prog> {
        let text = String::from_utf8_lossy(src);
        let p: Vec<char> = text.chars().collect();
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

    fn run(&self, s: &[u8], pc0: usize, pos0: usize, regs: &mut [usize]) -> Option<usize> {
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
                Inst::Char(c, ic) => match decode(s, pos) {
                    Some((x, l)) if (if *ic { fold(x) } else { x }) == *c => {
                        pos += l;
                        pc += 1;
                        true
                    }
                    _ => false,
                },
                Inst::Any(m) => match decode(s, pos) {
                    Some((x, l)) if *m || x != '\n' => {
                        pos += l;
                        pc += 1;
                        true
                    }
                    _ => false,
                },
                Inst::Class(set) => match decode(s, pos) {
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
                    let a = prev_char(s, pos).is_some_and(is_word);
                    let b = decode(s, pos).is_some_and(|c| is_word(c.0));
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
                        let sub = &s[a..b];
                        let hit = if *ic {
                            let (x, y) = (String::from_utf8_lossy(sub).to_lowercase(), s.get(pos..pos + sub.len()).map(|t| String::from_utf8_lossy(t).to_lowercase()));
                            y.is_some_and(|y| x == y)
                        } else {
                            s.get(pos..pos + sub.len()) == Some(sub)
                        };
                        if hit {
                            pos += sub.len();
                            pc += 1;
                        }
                        hit
                    }
                }
                Inst::Look { neg, end } => {
                    let mut sub = regs.to_vec();
                    let found = self.run(s, pc + 1, pos, &mut sub).is_some();
                    if found != *neg {
                        if found {
                            for (k, v) in sub.iter().enumerate() {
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
    pub fn search_checked(&self, s: &[u8], from: usize) -> Result<Option<Vec<Option<(usize, usize)>>>> {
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
    fn match_at(&self, s: &[u8], st: usize) -> Option<Vec<Option<(usize, usize)>>> {
        let mut regs = vec![UNSET; self.nregs];
        self.run(s, 0, st, &mut regs)?;
        Some(self.caps(&regs))
    }

    fn caps(&self, regs: &[usize]) -> Vec<Option<(usize, usize)>> { (0..self.ncap).map(|k| (regs[2 * k] != UNSET && regs[2 * k + 1] != UNSET).then(|| (regs[2 * k], regs[2 * k + 1]))).collect() }

    /// The first match at or after byte `from`: (start, end) of the whole match and of each group.
    pub fn search(&self, s: &[u8], from: usize) -> Option<Vec<Option<(usize, usize)>>> {
        let anchored = matches!(self.insts.get(1), Some(Inst::StrStart));
        let mut regs = vec![UNSET; self.nregs];
        let mut st = from;
        while st <= s.len() {
            if st < s.len() && s[st] & 0xc0 == 0x80 && st > from {
                st += 1;
                continue;
            }
            regs.fill(UNSET);
            if self.run(s, 0, st, &mut regs).is_some() {
                return Some(self.caps(&regs));
            }
            if anchored {
                break;
            }
            st += 1;
        }
        None
    }
}

// ---------------------------------------------------------------- the objects

pub struct RegexpData {
    pub source: Vec<u8>,
    pub flags: u8,
    prog: Arc<Prog>,
}

pub struct MatchDataData {
    string: Vec<u8>,
    caps: Vec<Option<(usize, usize)>>,
    names: Arc<Prog>,
}

impl RegexpData {
    pub fn bytes(&self) -> usize { self.source.capacity() }
}
impl MatchDataData {
    pub fn bytes(&self) -> usize { self.string.capacity() + self.caps.capacity() * size_of::<Option<(usize, usize)>>() }
}

impl std::fmt::Debug for RegexpData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Regexp({})", String::from_utf8_lossy(&self.source)) }
}
impl std::fmt::Debug for MatchDataData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "MatchData({:?})", self.caps.first()) }
}

thread_local! {
    static CACHE: std::cell::RefCell<HashMap<(Vec<u8>, u8), Arc<Prog>>> = std::cell::RefCell::new(HashMap::new());
}

fn compile_cached(src: &[u8], flags: u8) -> Result<Arc<Prog>> {
    if let Some(p) = CACHE.with(|c| c.borrow().get(&(src.to_vec(), flags)).cloned()) {
        return Ok(p);
    }
    match Prog::compile(src, flags) {
        Ok(p) => {
            let p = Arc::new(p);
            CACHE.with(|c| c.borrow_mut().insert((src.to_vec(), flags), p.clone()));
            Ok(p)
        }
        Err(ParseError::Syntax(m)) => err(ClassId::REGEXP_ERROR, format!("{m}: /{}/", String::from_utf8_lossy(src))),
        Err(ParseError::Unsupported(m)) => err(ClassId::NOT_IMPLEMENTED_ERROR, format!("Regexp stopgap does not support {m}: /{}/", String::from_utf8_lossy(src))),
    }
}

fn new_regexp(vm: &mut Vm, src: Vec<u8>, flags: u8) -> Result {
    let prog = compile_cached(&src, flags)?;
    Ok(vm.new_external(ClassId::REGEXP, RegexpData { source: src, flags, prog }))
}

fn regexp_of(vm: &Vm, v: Value) -> Option<(Arc<Prog>, u8)> {
    vm.heap.external::<RegexpData>(v).map(|r| (r.prog.clone(), r.flags))
}

fn md_of<'a>(vm: &'a Vm<'_>, v: Value) -> Option<&'a MatchDataData> {
    vm.heap.external::<MatchDataData>(v)
}

/// The text of a String or Symbol argument (nil: None); a TypeError otherwise.
fn subject(vm: &Vm, v: Value) -> Result<Option<Vec<u8>>> {
    if v == Value::NIL {
        return Ok(None);
    }
    if let Some(b) = vm.string_bytes(v) {
        return Ok(Some(b.to_vec()));
    }
    if let Kind::Symbol(s) = v.kind() {
        return Ok(Some(s.name().into_bytes()));
    }
    err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into String", crate::builtins::operand_name(vm, v)))
}

fn char_index(s: &[u8], byte: usize) -> usize { s[..byte].iter().filter(|&&b| b & 0xc0 != 0x80).count() }

fn byte_index(s: &[u8], chars: i64) -> Option<usize> {
    let n = char_index(s, s.len()) as i64;
    let c = if chars < 0 { chars + n } else { chars };
    if c < 0 || c > n {
        return None;
    }
    let mut seen = 0;
    for (i, &b) in s.iter().enumerate() {
        if b & 0xc0 != 0x80 {
            if seen == c {
                return Some(i);
            }
            seen += 1;
        }
    }
    Some(s.len())
}

/// Sets `$~` to the match `caps` of `prog` in `s`.  A GC point.
fn set_match(vm: &mut Vm, s: &[u8], caps: &[Option<(usize, usize)>], prog: &Arc<Prog>) -> Value {
    let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s.to_vec(), caps: caps.to_vec(), names: prog.clone() });
    vm.set_last_match(md);
    md
}

/// `String#start_with?` of the Regexp `re` (None: it is not one).  Sets `$~`.
pub(crate) fn start_with(vm: &mut Vm, s: Value, re: Value) -> Result<Option<bool>> {
    let Some((prog, _)) = regexp_of(vm, re) else { return Ok(None) };
    let s = vm.string_bytes(s).unwrap().to_vec();
    let Some(caps) = prog.checked(|p| p.match_at(&s, 0))? else {
        vm.set_last_match(Value::NIL);
        return Ok(Some(false));
    };
    set_match(vm, &s, &caps, &prog);
    Ok(Some(true))
}

/// Matches and sets `$~`; the MatchData (nil if none) and the match's start in bytes.  A GC point.
fn do_match(vm: &mut Vm, prog: &Arc<Prog>, s: Vec<u8>, from: usize) -> Result<(Value, usize)> {
    match prog.search_checked(&s, from)? {
        Some(caps) => {
            let start = caps[0].unwrap().0;
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s, caps, names: prog.clone() });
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
fn match_args(vm: &mut Vm, a: &Args, re_is_recv: bool, pos_arg: Option<usize>) -> Result<Option<(Arc<Prog>, Vec<u8>, usize)>> {
    let (re_v, s_v) = if re_is_recv { (vm.recv(a), vm.arg(a, 0)) } else { (vm.arg(a, 0), vm.recv(a)) };
    let prog = match regexp_of(vm, re_v) {
        Some((p, _)) => p,
        None => match vm.string_bytes(re_v) {
            // `"abc".match("b")` makes a Regexp of the String.
            Some(b) if pos_arg.is_some() => compile_cached(&b.to_vec(), 0)?,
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
        match byte_index(&s, p.as_fixnum()) {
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
    let bytes = md_of(vm, md).and_then(|m| m.caps.get(k).copied().flatten().map(|(a, b)| m.string[a..b].to_vec()));
    match bytes {
        Some(b) => vm.new_string(b),
        None => Value::NIL,
    }
}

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

fn regexp_inspect_bytes(src: &[u8], flags: u8) -> Vec<u8> {
    let mut out = vec![b'/'];
    let mut i = 0;
    while i < src.len() {
        match src[i] {
            b'\\' if i + 1 < src.len() => {
                out.extend_from_slice(&src[i..i + 2]);
                i += 2;
                continue;
            }
            b'/' => out.extend_from_slice(b"\\/"),
            c => out.push(c),
        }
        i += 1;
    }
    out.push(b'/');
    for (bit, ch) in [(MULTILINE, b'm'), (IGNORECASE, b'i'), (EXTENDED, b'x')] {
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
    Ok(if v.is_fixnum() { (v.as_fixnum() & 7) as u8 } else if v.truthy() { IGNORECASE } else { 0 })
}

// ---------------------------------------------------------------- the methods

pub fn define(vm: &mut Vm) {
    let re = ClassId::REGEXP;
    let md = ClassId::MATCH_DATA;
    for (name, v) in [("IGNORECASE", IGNORECASE), ("EXTENDED", EXTENDED), ("MULTILINE", MULTILINE)] {
        vm.classes[re.0 as usize].constants.insert(intern(name), Value::fixnum(v as i64).unwrap());
    }
    let meta = vm.classes[re.0 as usize].meta.unwrap();
    let new: Builtin = |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1..3)");
        }
        let x = vm.arg(&a, 0);
        if let Some(r) = vm.heap.external::<RegexpData>(x) {
            let (src, flags) = (r.source.clone(), r.flags);
            return new_regexp(vm, src, flags);
        }
        let src = vm.bytes_arg(&a, 0)?;
        let flags = if a.argc > 1 { flags_arg(vm, vm.arg(&a, 1))? } else { 0 };
        new_regexp(vm, src, flags)
    };
    vm.def(meta, "new", -1, new);
    vm.def(meta, "compile", -1, new);
    let escape: Builtin = |vm, a| {
        let s = match vm.arg(&a, 0).kind() {
            Kind::Symbol(sym) => sym.name().as_bytes().to_vec(),
            _ => vm.bytes_arg(&a, 0)?,
        };
        let mut out = Vec::new();
        for &b in &s {
            match b {
                b'.' | b'*' | b'?' | b'+' | b'^' | b'$' | b'|' | b'\\' | b'(' | b')' | b'[' | b']' | b'{' | b'}' | b'-' | b'#' => {
                    out.push(b'\\');
                    out.push(b);
                }
                b'\n' => out.extend_from_slice(b"\\n"),
                b'\t' => out.extend_from_slice(b"\\t"),
                b'\r' => out.extend_from_slice(b"\\r"),
                b' ' => out.extend_from_slice(b"\\ "),
                _ => out.push(b),
            }
        }
        Ok(vm.new_string(out))
    };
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
        let s = r.source.clone();
        Ok(vm.new_string(s))
    });
    vm.def(re, "options", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        Ok(Value::fixnum(r.flags as i64).unwrap())
    });
    vm.def(re, "casefold?", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        Ok(Value::bool(r.flags & IGNORECASE != 0))
    });
    vm.def(re, "inspect", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        let s = regexp_inspect_bytes(&r.source, r.flags);
        Ok(vm.new_string(s))
    });
    vm.def(re, "to_s", 0, |vm, a| {
        let Some(r) = vm.heap.external::<RegexpData>(vm.recv(&a)) else { unreachable!() };
        let s = regexp_to_s_bytes(&r.source, r.flags);
        Ok(vm.new_string(s))
    });
    let eq: Builtin = |vm, a| {
        let (x, y) = (vm.recv(&a), vm.arg(&a, 0));
        Ok(Value::bool(match (vm.heap.external::<RegexpData>(x), vm.heap.external::<RegexpData>(y)) {
            (Some(p), Some(q)) => p.source == q.source && p.flags == q.flags,
            _ => false,
        }))
    };
    vm.def(re, "==", 1, eq);
    vm.def(re, "eql?", 1, eq);
    vm.def(re, "=~", 1, |vm, a| {
        let Some((prog, s, from)) = match_args(vm, &a, true, None)? else { return Ok(Value::NIL) };
        let (m, start) = do_match(vm, &prog, s, from)?;
        if m == Value::NIL {
            return Ok(m);
        }
        let s = &md_of(vm, m).unwrap().string;
        Ok(Value::fixnum(char_index(s, start) as i64).unwrap())
    });
    vm.def(re, "===", 1, |vm, a| {
        // Not a String or Symbol: false, not a TypeError.
        let x = vm.arg(&a, 0);
        if vm.string_bytes(x).is_none() && !matches!(x.kind(), Kind::Symbol(_)) {
            vm.set_last_match(Value::NIL);
            return Ok(Value::FALSE);
        }
        let Some((prog, s, from)) = match_args(vm, &a, true, None)? else { return Ok(Value::FALSE) };
        Ok(Value::bool(do_match(vm, &prog, s, from)?.0 != Value::NIL))
    });
    vm.def(re, "match", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let Some((prog, s, from)) = match_args(vm, &a, true, Some(1))? else { return Ok(Value::NIL) };
        Ok(do_match(vm, &prog, s, from)?.0)
    });
    vm.def(re, "match?", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let (r, x) = (vm.recv(&a), vm.arg(&a, 0));
        let (prog, _) = regexp_of(vm, r).unwrap();
        let Some(s) = subject(vm, x)? else { return Ok(Value::FALSE) };
        let mut from = 0;
        if a.argc > 1 {
            match byte_index(&s, vm.arg(&a, 1).as_fixnum()) {
                Some(b) => from = b,
                None => return Ok(Value::FALSE),
            }
        }
        Ok(Value::bool(prog.search_checked(&s, from)?.is_some()))
    });

    let string = ClassId::STRING;
    vm.def(string, "=~", 1, |vm, a| {
        if vm.string_bytes(vm.arg(&a, 0)).is_some() {
            return err(ClassId::TYPE_ERROR, "type mismatch: String given");
        }
        let Some((prog, s, from)) = match_args(vm, &a, false, None)? else { return Ok(Value::NIL) };
        let (m, start) = do_match(vm, &prog, s, from)?;
        if m == Value::NIL {
            return Ok(m);
        }
        let s = &md_of(vm, m).unwrap().string;
        Ok(Value::fixnum(char_index(s, start) as i64).unwrap())
    });
    vm.def(string, "match", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let Some((prog, s, from)) = match_args(vm, &a, false, Some(1))? else { return Ok(Value::NIL) };
        Ok(do_match(vm, &prog, s, from)?.0)
    });
    vm.def(string, "match?", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let x = vm.arg(&a, 0);
        let prog = match regexp_of(vm, x) {
            Some((p, _)) => p,
            None => compile_cached(&vm.bytes_arg(&a, 0)?, 0)?,
        };
        let s = vm.string_bytes(vm.recv(&a)).unwrap().to_vec();
        let mut from = 0;
        if a.argc > 1 {
            match byte_index(&s, vm.arg(&a, 1).as_fixnum()) {
                Some(b) => from = b,
                None => return Ok(Value::FALSE),
            }
        }
        Ok(Value::bool(prog.search_checked(&s, from)?.is_some()))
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
        let s = md_of(vm, vm.recv(&a)).unwrap().string.clone();
        Ok(vm.new_string(s))
    });
    vm.def(md, "pre_match", 0, |vm, a| {
        let m = md_of(vm, vm.recv(&a)).unwrap();
        let s = m.string[..m.caps[0].unwrap().0].to_vec();
        Ok(vm.new_string(s))
    });
    vm.def(md, "post_match", 0, |vm, a| {
        let m = md_of(vm, vm.recv(&a)).unwrap();
        let s = m.string[m.caps[0].unwrap().1..].to_vec();
        Ok(vm.new_string(s))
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
            let s = vm.new_string(n.clone().into_bytes());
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
        let m = md_of(vm, vm.recv(&a)).unwrap();
        let text = |c: Option<(usize, usize)>| match c {
            Some((x, y)) => crate::builtins::string_inspect(&m.string[x..y]),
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
        Some((b, e)) => Value::fixnum(char_index(&d.string, if end { e } else { b }) as i64).unwrap(),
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
            let s = if b[1] == b'`' { d.string[..x].to_vec() } else { d.string[y..].to_vec() };
            vm.new_string(s)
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

/// A String pattern is searched as the Regexp of its escaped text (as CRuby does).
fn literal_prog(b: &[u8]) -> Result<Arc<Prog>> {
    let mut src = Vec::with_capacity(b.len() + 4);
    for &c in b {
        if b".*?+^$|\\()[]{}-#".contains(&c) {
            src.push(b'\\');
        }
        src.push(c);
    }
    compile_cached(&src, 0)
}

/// `rb_reg_regsub`: the replacement String `rep` with `\0 \& \1..\9 \+ \k<name> \` \' \\` expanded.
fn expand_replacement(rep: &[u8], s: &[u8], caps: &[Option<(usize, usize)>], prog: &Prog, out: &mut Vec<u8>) -> Result<()> {
    let group = |k: usize, out: &mut Vec<u8>| {
        if let Some(Some((a, b))) = caps.get(k) {
            out.extend_from_slice(&s[*a..*b]);
        }
    };
    let mut i = 0;
    while i < rep.len() {
        let c = rep[i];
        if c != b'\\' || i + 1 == rep.len() {
            out.push(c);
            i += 1;
            continue;
        }
        let d = rep[i + 1];
        i += 2;
        match d {
            b'0'..=b'9' => group((d - b'0') as usize, out),
            b'&' => group(0, out),
            b'`' => out.extend_from_slice(&s[..caps[0].unwrap().0]),
            b'\'' => out.extend_from_slice(&s[caps[0].unwrap().1..]),
            b'\\' => out.push(b'\\'),
            b'+' => {
                if let Some(k) = (1..caps.len()).rev().find(|&k| caps[k].is_some()) {
                    group(k, out);
                }
            }
            b'k' if rep.get(i) == Some(&b'<') => {
                let Some(len) = rep[i + 1..].iter().position(|&x| x == b'>') else {
                    return err(ClassId::RUNTIME_ERROR, "invalid group name reference format");
                };
                let name = String::from_utf8_lossy(&rep[i + 1..i + 1 + len]).into_owned();
                let k = prog.names.iter().rev().find(|(n, k)| *n == name && caps.get(*k).is_some_and(|c| c.is_some())).or_else(|| prog.names.iter().find(|(n, _)| *n == name));
                match k {
                    Some((_, k)) => group(*k, out),
                    None => return err(ClassId::INDEX_ERROR, format!("undefined group name reference: {name}")),
                }
                i += len + 2;
            }
            _ => {
                out.push(b'\\');
                out.push(d);
            }
        }
    }
    Ok(())
}

/// The text of a block's / Hash's result (`to_s` if it is not a String).
fn result_bytes(vm: &mut Vm, r: Value, top: usize) -> Result<Vec<u8>> {
    if let Some(b) = vm.string_bytes(r) {
        return Ok(b.to_vec());
    }
    let t = vm.send(r, intern("to_s"), &[], top)?;
    Ok(vm.string_bytes(t).map(<[u8]>::to_vec).unwrap_or_default())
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
    let pat = vm.arg(a, 0);
    let prog = match regexp_of(vm, pat) {
        Some((p, _)) => p,
        None if vm.string_bytes(pat).is_some() || vm.lookup(vm.class_of(pat), intern("to_str")).is_some() => literal_prog(&crate::builtins::str_bytes_at(vm, a, 0)?)?,
        None => return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Regexp)", crate::builtins::operand_name(vm, pat))),
    };
    // The replacement: a String, a Hash (re-read from its register at each match), or the block.
    let mut rep: Option<Vec<u8>> = None;
    let mut hash = false;
    if a.argc == 2 {
        let r = vm.arg(a, 1);
        if vm.heap.external::<crate::hash::RHash>(r).is_some() {
            hash = true;
        } else {
            rep = Some(crate::builtins::str_bytes_at(vm, a, 1)?);
        }
    }
    let s = vm.string_bytes(vm.recv(a)).unwrap().to_vec();
    let mut out = Vec::with_capacity(s.len());
    let (mut pos, mut copied) = (0, 0);
    let mut last = None;
    while pos <= s.len() {
        let Some(caps) = prog.search_checked(&s, pos)? else { break };
        let (b, e) = caps[0].unwrap();
        out.extend_from_slice(&s[copied..b]);
        if let Some(rep) = &rep {
            expand_replacement(rep, &s, &caps, &prog, &mut out)?;
        } else {
            // `$~` is the match while the block (or the Hash's default proc) runs.
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s.clone(), caps: caps.clone(), names: prog.clone() });
            vm.set_last_match(md);
            let m = vm.new_string(s[b..e].to_vec());
            let r = if hash { vm.send(vm.arg(a, 1), intern("[]"), &[m], a.top())? } else { vm.yield_block(a, &[m])? };
            out.extend(result_bytes(vm, r, a.top())?);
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
            let w = match s[e] { 0xc0..=0xdf => 2, 0xe0..=0xef => 3, 0xf0..=0xf7 => 4, _ => 1 }.min(s.len() - e);
            out.extend_from_slice(&s[e..e + w]);
            copied = e + w;
            pos = e + w;
        } else {
            pos = e;
        }
    }
    let Some(caps) = last else {
        vm.set_last_match(Value::NIL);
        return Ok(if bang { Value::NIL } else { vm.new_string(s) });
    };
    out.extend_from_slice(&s[copied..]);
    let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s, caps, names: prog });
    vm.set_last_match(md);
    if bang {
        let r = vm.recv(a);
        vm.with_string(r, |b| b.set(out));
        return Ok(r);
    }
    Ok(vm.new_string(out))
}

/// `String#scan`: the matches (or, with groups, arrays of the groups); with a block, yields each and returns self.
fn scan(vm: &mut Vm, a: &Args) -> Result {
    let pat = vm.arg(a, 0);
    let prog = match regexp_of(vm, pat) {
        Some((p, _)) => p,
        None => match crate::builtins::check_string_arg(vm, a, 0)? {
            Some(s) => literal_prog(vm.string_bytes(s).unwrap())?,
            None => return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Regexp)", crate::builtins::operand_name(vm, vm.arg(a, 0)))),
        },
    };
    let s = vm.string_bytes(vm.recv(a)).unwrap().to_vec();
    let has_block = a.blk != crate::vm::NO_BLOCK;
    let out = vm.new_array(Vec::new());
    let ro = vm.push_root(out);
    let mut pos = 0;
    let mut last = None;
    while pos <= s.len() {
        let found = match prog.search_checked(&s, pos) {
            Ok(f) => f,
            Err(e) => {
                vm.pop_root();
                return Err(e);
            }
        };
        let Some(caps) = found else { break };
        let (b, e) = caps[0].unwrap();
        let item = if caps.len() == 1 {
            vm.new_string(s[b..e].to_vec())
        } else {
            let arr = vm.new_array(Vec::new());
            let ra = vm.push_root(arr);
            for c in &caps[1..] {
                let x = match c { Some((x, y)) => vm.new_string(s[*x..*y].to_vec()), None => Value::NIL };
                vm.with_array(vm.root(ra), |o| o.push(x));
            }
            vm.pop_root()
        };
        pos = if e == b {
            // An empty match consumes one character of the input.
            e + match s.get(e) { Some(0xc0..=0xdf) => 2, Some(0xe0..=0xef) => 3, Some(0xf0..=0xf7) => 4, _ => 1 }.min(s.len() - e).max(1)
        } else { e };
        if has_block {
            let ri = vm.push_root(item);
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s.clone(), caps: caps.clone(), names: prog.clone() });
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
            let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: s, caps, names: prog });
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
pub(crate) fn split_as_string(vm: &Vm, v: Value) -> Option<Vec<u8>> { vm.heap.external::<RegexpData>(v).filter(|r| matches!(r.source[..], [] | [b' '])).map(|r| r.source.clone()) }

/// The width of the character at `i` (1 at the end of `s`).
fn char_width(s: &[u8], i: usize) -> usize {
    match s.get(i) {
        Some(0xc0..=0xdf) => 2,
        Some(0xe0..=0xef) => 3,
        Some(0xf0..=0xf7) => 4,
        _ => 1,
    }
    .min(s.len() - i)
    .max(1)
}

/// `String#split` by the Regexp `arg(0)` (rb_str_split_m's SPLIT_TYPE_REGEXP); `lim` is not 1.
/// Each search sets `$~`, which a block given the pieces sees.
pub(crate) fn split(vm: &mut Vm, a: &Args, lim: i64) -> Result {
    let (prog, _) = regexp_of(vm, vm.arg(a, 0)).expect("a Regexp");
    let s = vm.string_bytes(vm.recv(a)).unwrap().to_vec();
    let has_block = a.blk != crate::vm::NO_BLOCK;
    let out = vm.new_array(Vec::new());
    let ro = vm.push_root(out);
    let r = split_pieces(vm, &prog, &s, lim, |vm, piece| {
        let x = vm.new_string(piece.to_vec());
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

fn split_pieces(vm: &mut Vm, prog: &Arc<Prog>, s: &[u8], lim: i64, mut emit: impl FnMut(&mut Vm, &[u8]) -> Result<()>) -> Result<()> {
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
        let found = if start <= s.len() { prog.search_checked(s, start)? } else { None };
        let Some(caps) = found else {
            vm.set_last_match(Value::NIL);
            break;
        };
        set_match(vm, s, &caps, prog);
        let (b, e) = caps[0].unwrap();
        if start == b && b == e {
            // An empty match where the search began: the next character is a piece, unless the
            // Regexp matches something else from there.
            if !after_empty {
                start += char_width(s, start);
                after_empty = true;
                continue;
            }
            give(vm, &s[beg..start])?;
            beg = start;
        } else {
            give(vm, &s[beg..b])?;
            (beg, start) = (e, e);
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
