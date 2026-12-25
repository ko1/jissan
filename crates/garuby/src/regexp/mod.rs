//! Regexp and MatchData (docs/regexp.md): the objects, their methods and the special globals; the methods of
//! String that take a pattern.  The engine is ours, after Onigmo: a pattern goes through re.c's part
//! (pre.rs), the parser (parse.rs, class.rs), the passes over the tree (tree.rs), the compiler
//! (compile.rs) and the matcher (exec.rs); uni.rs has the Unicode tables.
//!
//! `$~` is per method frame (`Vm::matches`, docs/frames.md 1.3).

mod class;
mod compile;
mod exec;
mod parse;
mod pre;
mod tree;
mod uni;

use crate::enc::{self, CR_ASCII, CR_UNKNOWN, Enc, RAW, Str, Tag};
use crate::insn::{Sym, intern};
use crate::strings::{Own, own, own_arg};
use crate::vm_str::Builder;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Builtin, Result, Vm, err};
use compile::{Bad, Prog};
use exec::{Matcher, Stop, UNSET, Utf8};
use pre::expr_bytes;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const IGNORECASE: u8 = 1;
pub const EXTENDED: u8 = 2;
pub const MULTILINE: u8 = 4;
/// It matches Strings of its own encoding, and ASCII ones, only.
pub const FIXED: u8 = 16;
/// `/../n`
pub const NOENC: u8 = 32;

// ---------------------------------------------------------------- the objects

/// What a pattern is compiled to: for its own encoding, and for the others that it met.
struct Core {
    prog: Arc<Prog>,
    enc: Enc,
    flags: u8,
    /// After `preprocess`.
    text: Vec<u8>,
    others: Mutex<Vec<(Enc, Arc<Prog>)>>,
}

pub struct RegexpData {
    /// In the encoding `enc`.
    pub source: Vec<u8>,
    /// The options, `FIXED` and `NOENC` too.
    pub flags: u8,
    pub enc: Enc,
    /// None: `initialize` was not called.
    core: Option<Arc<Core>>,
    timeout: Option<f64>,
}

/// A Regexp out of the heap.
#[derive(Clone)]
struct Re {
    core: Arc<Core>,
    timeout: Option<f64>,
}

/// What `sub`, `scan` and the others look for: a Regexp, or a String as it is.
enum Pat {
    Re(Re),
    Str(Own),
}

/// Where the groups matched, in bytes: the whole match first.
#[derive(Clone)]
pub struct Caps {
    n: u32,
    /// Where the matcher began: `=~` is that (`\K` moves the start of the match only).
    at: u32,
    few: [(u32, u32); 4],
    more: Vec<(u32, u32)>,
}

impl Caps {
    fn new(whole: (u32, u32), groups: impl Iterator<Item = (u32, u32)>, n: usize) -> Caps {
        let mut c = Caps { n: n as u32, at: whole.0, few: [(UNSET, UNSET); 4], more: Vec::new() };
        c.few[0] = whole;
        if n <= 4 {
            groups.enumerate().for_each(|(i, g)| c.few[i + 1] = g);
        } else {
            c.more = std::iter::once(whole).chain(groups).collect();
        }
        c
    }
    fn one(a: usize, b: usize) -> Caps { Caps::new((a as u32, b as u32), std::iter::empty(), 1) }
    fn len(&self) -> usize { self.n as usize }
    fn all(&self) -> &[(u32, u32)] { if self.n <= 4 { &self.few[..self.n as usize] } else { &self.more } }
    fn get(&self, k: usize) -> Option<(usize, usize)> { self.all().get(k).filter(|c| c.0 != UNSET).map(|c| (c.0 as usize, c.1 as usize)) }
    fn whole(&self) -> (usize, usize) { (self.few[0].0 as usize, self.few[0].1 as usize) }
    fn iter(&self) -> impl Iterator<Item = Option<(usize, usize)>> + '_ { (0..self.len()).map(|k| self.get(k)) }
}

pub struct MatchDataData {
    /// None: it is `shown`, the String that was matched itself (it is frozen).
    string: Option<Arc<[u8]>>,
    tag: Tag,
    caps: Caps,
    names: Arc<Prog>,
    /// The Regexp; nil if a String was looked for.
    re: Value,
    /// `MatchData#string`, once it was asked for.
    shown: Value,
}

impl RegexpData {
    pub fn bytes(&self) -> usize { self.source.capacity() }
    fn same(&self, o: &RegexpData) -> bool { self.source == o.source && self.enc == o.enc && (self.flags ^ o.flags) & !NOENC == 0 }
}
impl MatchDataData {
    fn text<'a>(&'a self, vm: &'a Vm) -> &'a [u8] {
        match &self.string {
            Some(s) => s,
            None => vm.str(self.shown).expect("the String that was matched").b,
        }
    }
    fn chars_to(&self, vm: &Vm, byte: usize) -> usize { self.part(vm, 0, byte).count() }
    fn part<'a>(&'a self, vm: &'a Vm, x: usize, y: usize) -> Str<'a> { Str { b: &self.text(vm)[x..y], tag: self.tag.part() } }
    pub fn bytes(&self) -> usize { self.string.as_ref().map_or(0, |s| s.len()) + self.caps.more.capacity() * 8 }
    pub fn trace(&mut self, f: &mut dyn FnMut(&mut Value)) {
        f(&mut self.re);
        f(&mut self.shown);
    }
}

/// `Kernel#dup` of a Regexp or a MatchData; None: `r` is neither.
pub(crate) fn dup(vm: &mut Vm, r: Value, class: ClassId) -> Option<Value> {
    if let Some(d) = vm.heap.external::<RegexpData>(r) {
        let d = RegexpData { source: d.source.clone(), flags: d.flags, enc: d.enc, core: d.core.clone(), timeout: d.timeout };
        return Some(vm.new_external(class, d));
    }
    let m = md_of(vm, r)?;
    let m = MatchDataData { string: m.string.clone(), tag: m.tag, caps: m.caps.clone(), names: m.names.clone(), re: m.re, shown: m.shown };
    Some(vm.new_external(class, m))
}
/// `Regexp.allocate`
pub(crate) fn allocate(vm: &mut Vm, c: ClassId) -> Value { vm.new_external(c, RegexpData { source: Vec::new(), flags: 0, enc: Enc::BINARY, core: None, timeout: None }) }

impl std::fmt::Debug for RegexpData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Regexp({})", String::from_utf8_lossy(&self.source)) }
}
impl std::fmt::Debug for MatchDataData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "MatchData({:?})", self.caps.whole()) }
}

type Cache = HashMap<(Vec<u8>, Enc, u8), Arc<Core>>;
thread_local! {
    static CACHE: std::cell::RefCell<Cache> = std::cell::RefCell::new(HashMap::new());
    /// `Regexp.timeout`
    static TIMEOUT: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}
/// Patterns made of data are many: all are forgotten then.
const CACHED: usize = 2000;

/// The message of a RegexpError.
fn describe(m: &str, src: Str, flags: u8) -> String {
    let shown = expr_bytes(src, Some(Enc::UTF8), Some(b'/'));
    let shown = String::from_utf8(shown).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    let opts: String = [(MULTILINE, 'm'), (IGNORECASE, 'i'), (EXTENDED, 'x')].iter().filter(|o| flags & o.0 != 0).map(|o| o.1).collect();
    format!("{m}: /{shown}/{opts}")
}

fn core_of(src: Str, flags: u8) -> std::result::Result<Arc<Core>, Bad> {
    let key = (src.b.to_vec(), src.enc(), flags);
    if let Some(c) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(c);
    }
    let c = Arc::new(initialize(src, flags).map_err(|b| Bad { msg: describe(&b.msg, src, flags), ..b })?);
    CACHE.with(|t| {
        let mut t = t.borrow_mut();
        if t.len() >= CACHED {
            t.clear();
        }
        t.insert(key, c.clone());
    });
    Ok(c)
}

/// Compiled for the first time by this call: its warnings are to be given.
fn compile_core(vm: &mut Vm, src: Str, flags: u8, top: usize) -> Result<Arc<Core>> {
    match core_of(src, flags) {
        Ok(c) => {
            give_warnings(vm, &c.prog.warnings, top)?;
            Ok(c)
        }
        Err(b) => {
            give_warnings(vm, &b.warnings, top)?;
            err(ClassId::REGEXP_ERROR, b.msg)
        }
    }
}

/// (each time it is made, as CRuby, which compiles it each time)
fn give_warnings(vm: &mut Vm, w: &[(String, bool)], top: usize) -> Result<()> {
    for (m, verbose) in w {
        if !verbose || vm.global(intern("$VERBOSE")) == Value::TRUE {
            vm.warn_here(m, top)?;
        }
    }
    Ok(())
}

/// A literal's pattern is right?  Else the message; its warnings (and whether each is for `$VERBOSE` only).
pub fn check_literal(src: &[u8], tag: Tag, flags: u8) -> std::result::Result<Vec<(String, bool)>, String> { core_of(Str { b: src, tag }, flags).map(|c| c.prog.warnings.clone()).map_err(|b| b.msg) }

/// The Regexp of a literal, frozen.
pub fn literal(vm: &mut Vm, src: &[u8], tag: Tag, flags: u8) -> Result {
    match core_of(Str { b: src, tag }, flags) {
        Ok(c) => Ok(new_from_core(vm, src.to_vec(), c, None)),
        Err(b) => err(ClassId::REGEXP_ERROR, b.msg),
    }
}

/// `rb_reg_initialize_str`: the encoding a Regexp of `src` has, from what is in it.
fn initialize(src: Str, flags: u8) -> std::result::Result<Core, Bad> {
    let mut e = src.enc();
    if flags & NOENC != 0 && e != Enc::BINARY {
        if !src.is_ascii() {
            return Err("/.../n has a non escaped non ASCII character in non ASCII-8BIT script".to_string().into());
        }
        e = Enc::BINARY;
    }
    if e.dummy() {
        return Err("can't make regexp with dummy encoding".to_string().into());
    }
    let p = pre::preprocess(src.b, e, flags)?;
    let mut flags = flags;
    match p.fixed {
        Some(f) => {
            if f != e && flags & FIXED != 0 || f != Enc::BINARY && flags & NOENC != 0 {
                return Err("incompatible character encoding".to_string().into());
            }
            if f != Enc::BINARY {
                e = f;
            }
            flags |= FIXED;
        }
        None if flags & FIXED == 0 => e = Enc::US_ASCII,
        None => {}
    }
    Ok(Core { prog: Arc::new(compile::compile_pattern(&p.text, e, flags)?), enc: e, flags, text: p.text, others: Mutex::new(Vec::new()) })
}

impl Re {
    /// The program for texts of the encoding `e` (`rb_reg_prepare_re`).
    fn prog(&self, e: Enc) -> std::result::Result<Arc<Prog>, String> {
        let c = &self.core;
        if e == c.enc {
            return Ok(c.prog.clone());
        }
        let mut o = c.others.lock().unwrap();
        if let Some(p) = o.iter().find(|p| p.0 == e) {
            return Ok(p.1.clone());
        }
        let p = Arc::new(compile::compile_pattern(&c.text, e, c.flags).map_err(|b| b.msg)?);
        o.push((e, p.clone()));
        Ok(p)
    }
}

fn new_from_core(vm: &mut Vm, source: Vec<u8>, c: Arc<Core>, timeout: Option<f64>) -> Value {
    let v = vm.new_external(ClassId::REGEXP, RegexpData { source, flags: c.flags, enc: c.enc, core: Some(c), timeout });
    vm.freeze(v);
    v
}

fn new_regexp(vm: &mut Vm, src: Own, flags: u8, top: usize) -> Result {
    let c = compile_core(vm, src.str(), flags, top)?;
    Ok(new_from_core(vm, src.b, c, None))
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
            match pre::preprocess(&s.b, e, flags) {
                Ok(p) => {
                    if let Some(f) = p.fixed {
                        if let Some(x) = fixed.filter(|x| *x != f) {
                            return err(ClassId::REGEXP_ERROR, format!("encoding mismatch in dynamic regexp : {} and {}", x.name(), f.name()));
                        }
                        fixed = Some(f);
                    }
                }
                Err(m) => return err(ClassId::ARGUMENT_ERROR, m),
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
    vm.heap.external::<RegexpData>(v).and_then(|r| Some(Re { core: r.core.clone()?, timeout: r.timeout }))
}

/// The receiver, a Regexp.
fn recv_re(vm: &Vm, a: &Args) -> Result<Re> {
    match regexp_of(vm, vm.recv(a)) {
        Some(r) => Ok(r),
        None => err(ClassId::TYPE_ERROR, "uninitialized Regexp"),
    }
}
fn recv_data<'a>(vm: &'a Vm, a: &Args) -> Result<&'a RegexpData> {
    match vm.heap.external::<RegexpData>(vm.recv(a)) {
        Some(r) if r.core.is_some() => Ok(r),
        _ => err(ClassId::TYPE_ERROR, "uninitialized Regexp"),
    }
}

/// The encoding of the Regexp `v`.
pub(crate) fn encoding_of(vm: &Vm, v: Value) -> Option<Enc> { vm.heap.external::<RegexpData>(v).map(|r| r.enc) }

/// How a text is matched: by which program, and by which bytes are characters.
struct How {
    prog: Arc<Prog>,
    /// UTF-8, or ASCII; else the encoding.
    utf8: bool,
    enc: Enc,
}

/// What `prepare` has to know of a text.
struct Seen {
    enc: Enc,
    broken: bool,
    ascii: bool,
}
impl Seen {
    // (CR_VALID may be ASCII too: `"é"[0, 0]`)
    fn of(s: Str) -> Seen { if s.tag.ascii() { Seen { enc: s.enc(), broken: false, ascii: true } } else { Seen { enc: s.enc(), broken: s.is_broken(), ascii: s.is_ascii() } } }
}

/// `rb_reg_prepare_enc`: `s` can be matched by `re`, and in which encoding.
fn prepare(vm: &mut Vm, re: &Re, s: Seen, top: usize) -> Result<How> {
    let c = &re.core;
    let Seen { enc: e, broken, ascii } = s;
    if broken {
        return crate::strings::broken(e);
    }
    let to = if c.enc == e {
        e
    } else if ascii && c.enc == Enc::US_ASCII {
        c.enc
    } else if !e.ascii_compat() || c.flags & FIXED != 0 && (!c.enc.ascii_compat() || !ascii) {
        let k = vm.encoding_class("CompatibilityError", top)?;
        return err(k, format!("incompatible encoding regexp match ({} regexp with {} string)", c.enc.shown(), e.shown()));
    } else if c.flags & FIXED != 0 {
        c.enc
    } else {
        if c.flags & NOENC != 0 && e != Enc::BINARY && !ascii {
            vm.warn_here(&format!("historical binary regexp match /.../n against {} string", e.name()), top)?;
        }
        e
    };
    match re.prog(to) {
        Ok(prog) => Ok(How { prog, utf8: ascii || to == Enc::UTF8, enc: to }),
        Err(m) => err(ClassId::REGEXP_ERROR, describe(&m, Str { b: &c.text, tag: Tag::new(to, CR_UNKNOWN) }, c.flags)),
    }
}

/// The program of no groups, for a match of a String.
fn no_groups() -> Arc<Prog> {
    thread_local! {
        static NONE: Arc<Prog> = Arc::new(compile::compile_pattern(b"", Enc::US_ASCII, 0).unwrap_or_else(|_| unreachable!("the empty pattern")));
    }
    NONE.with(Arc::clone)
}

/// Where in the text a match is looked for.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// From there on.
    On,
    /// From there back.
    Back,
    /// There only.
    Here,
}

/// The text of a match: of a String of the heap that nothing changes meanwhile, or bytes out of it.
#[derive(Clone, Copy)]
enum Text<'a> {
    Of(Value),
    Bytes(&'a [u8]),
}

/// Looks for a match at or after byte `from`.  A GC point: a signal's handler may run in between, and
/// then `copy` is the text that was matched.
#[allow(clippy::too_many_arguments)]
fn find(vm: &mut Vm, re: &Re, how: &How, t: Text, from: usize, way: Way, caps: bool, copy: &mut Option<Vec<u8>>, top: usize) -> Result<Option<Caps>> {
    let mut m = Matcher::new(&how.prog, from, caps);
    match way {
        Way::On => {}
        Way::Back => m = m.back(),
        Way::Here => m = m.once(),
    }
    if let Some(s) = re.timeout.or_else(|| TIMEOUT.get()) {
        m.deadline = Instant::now().checked_add(Duration::try_from_secs_f64(s).unwrap_or(Duration::MAX));
    }
    loop {
        let s = match (&*copy, t) {
            (Some(c), _) => &c[..],
            (None, Text::Bytes(b)) => b,
            (None, Text::Of(v)) => vm.str(v).expect("a String").b,
        };
        match if how.utf8 { m.search(s, Utf8) } else { m.search(s, how.enc) } {
            Stop::Match => {
                let whole = m.whole();
                let mut c = if caps { Caps::new(whole, m.groups(), how.prog.ncap) } else { Caps::one(whole.0 as usize, whole.1 as usize) };
                c.at = m.began() as u32;
                return Ok(Some(c));
            }
            Stop::Fail => return Ok(None),
            Stop::Timeout => {
                let c = crate::builtins::const_class(vm, ClassId::REGEXP, "TimeoutError").unwrap_or(ClassId::REGEXP_ERROR);
                return err(c, "regexp match timeout");
            }
            Stop::Pause => {
                // (the handler may change the String, and a collection moves it)
                if copy.is_none() && matches!(t, Text::Of(_)) {
                    *copy = Some(s.to_vec());
                }
                vm.check_ints_at(top)?;
            }
        }
    }
}

/// How `Pat` is looked for in one text.
enum PatHow {
    Re(How),
    Str(Enc),
}

impl Pat {
    fn names(&self) -> Arc<Prog> {
        match self {
            Pat::Re(r) => r.core.prog.clone(),
            Pat::Str(_) => no_groups(),
        }
    }

    fn prepare(&self, vm: &mut Vm, s: Str, top: usize) -> Result<PatHow> {
        Ok(match self {
            Pat::Re(r) => PatHow::Re(prepare(vm, r, Seen::of(s), top)?),
            Pat::Str(o) => PatHow::Str(crate::strings::check(vm, s, o.str(), top)?),
        })
    }

    fn search(&self, vm: &mut Vm, how: &PatHow, s: &[u8], from: usize, caps: bool, top: usize) -> Result<Option<Caps>> {
        match (self, how) {
            (Pat::Re(r), PatHow::Re(h)) => find(vm, r, h, Text::Bytes(s), from, Way::On, caps, &mut None, top),
            (Pat::Str(o), PatHow::Str(e)) if !o.str().is_broken() => Ok(crate::strings::search(s, &o.b, from, *e).map(|i| Caps::one(i, i + o.b.len()))),
            _ => Ok(None),
        }
    }
}

impl PatHow {
    /// The bytes of the character at the start of `s`.
    fn step(&self, s: &[u8]) -> usize {
        let (utf8, e) = match self {
            PatHow::Re(h) => (h.utf8, h.enc),
            PatHow::Str(e) => (false, *e),
        };
        if utf8 { Enc::UTF8.whole_step(s) } else { e.whole_step(s) }
    }
}

/// `Regexp.union` of the Array at root `r` (`rb_reg_s_union`).
fn union(vm: &mut Vm, a: &Args, r: usize) -> Result {
    let n = vm.array(vm.root(r)).expect("an Array").len();
    let item = |vm: &Vm, i: usize| vm.array(vm.root(r)).unwrap().get(i).copied().unwrap_or(Value::NIL);
    if n == 0 {
        return new_regexp(vm, Own { b: b"(?!)".to_vec(), tag: Tag::ASCII }, 0, a.top());
    }
    let mut out = Vec::new();
    let (mut ascii, mut fixed, mut wide): (bool, Option<Enc>, Option<Enc>) = (false, None, None);
    for i in 0..n {
        // (a Regexp, or what `to_regexp` gives)
        let found = vm.with_item(a, item(vm, i), |vm, a| {
            let x = vm.arg(a, 0);
            if vm.heap.external::<RegexpData>(x).is_some() || vm.str(x).is_some() || !x.is_object() {
                return Ok(x);
            }
            let r = crate::builtins::check_funcall_arg(vm, a, 0, "to_regexp", |_| [])?.unwrap_or(Value::NIL);
            if r == Value::NIL {
                return Ok(vm.arg(a, 0));
            }
            if vm.heap.external::<RegexpData>(r).is_none() {
                let (x, r) = (crate::builtins::operand_name(vm, vm.arg(a, 0)), crate::builtins::operand_name(vm, r));
                return err(ClassId::TYPE_ERROR, format!("can't convert {x} into Regexp ({x}#to_regexp gives {r})"));
            }
            Ok(r)
        })?;
        let (text, e, any) = if let Some(d) = vm.heap.external::<RegexpData>(found) {
            if n == 1 {
                return Ok(found);
            }
            (pre::to_s(Str { b: &d.source, tag: Tag::new(d.enc, CR_UNKNOWN) }, d.flags, None), d.enc, d.enc.ascii_compat() && d.flags & FIXED == 0)
        } else {
            // (a Symbol by itself only)
            let s = if let (Kind::Symbol(s), 1) = (found.kind(), n) {
                crate::builtins::sym_own(s)
            } else {
                vm.with_item(a, item(vm, i), |vm, a| own_arg(vm, a, 0))?
            };
            let q = quote(&s)?;
            if n == 1 {
                return new_regexp(vm, q, 0, a.top());
            }
            (q.b, s.tag.enc(), s.str().is_ascii() && s.tag.enc().ascii_compat())
        };
        let clash = |x: Enc, y: Enc| err(ClassId::ARGUMENT_ERROR, format!("incompatible encodings: {} and {}", x.name(), y.name()));
        if any {
            ascii = true;
        } else {
            let slot = if e.ascii_compat() { &mut fixed } else { &mut wide };
            if *slot.get_or_insert(e) != e {
                return clash(slot.unwrap(), e);
            }
        }
        if let Some(w) = wide {
            if ascii {
                return err(ClassId::ARGUMENT_ERROR, format!("ASCII incompatible encoding: {}", w.name()));
            }
            if let Some(f) = fixed {
                return clash(w, f);
            }
        }
        if i > 0 {
            wide.unwrap_or(Enc::BINARY).put(b'|' as enc::Ch, &mut out);
        }
        out.extend(text);
    }
    new_regexp(vm, Own { b: out, tag: Tag::new(wide.or(fixed).unwrap_or(Enc::BINARY), CR_UNKNOWN) }, 0, a.top())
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

/// Argument 0 as a pattern: a Regexp, or a String (what has `to_str`).
fn pat_arg(vm: &mut Vm, a: &Args) -> Result<Pat> {
    if vm.heap.external::<RegexpData>(vm.arg(a, 0)).is_some() {
        return arg_re(vm, vm.arg(a, 0)).map(Pat::Re);
    }
    match crate::builtins::check_string_arg(vm, a, 0)? {
        Some(s) => {
            let o = own(vm, s);
            if o.str().is_broken() {
                // (the RegexpError of a pattern that is broken)
                compile_core(vm, o.str(), 0, a.top())?;
            }
            Ok(Pat::Str(o))
        }
        None => wrong_type(vm, vm.arg(a, 0)),
    }
}
fn wrong_type<T>(vm: &Vm, v: Value) -> Result<T> { err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Regexp)", crate::builtins::operand_name(vm, v))) }
fn arg_re(vm: &Vm, v: Value) -> Result<Re> { regexp_of(vm, v).map_or_else(|| err(ClassId::TYPE_ERROR, "uninitialized Regexp"), Ok) }

/// `get_pat`: argument 0 as a Regexp, made of it if it is a String.
fn re_arg(vm: &mut Vm, a: &Args) -> Result<Re> {
    if vm.heap.external::<RegexpData>(vm.arg(a, 0)).is_some() {
        return arg_re(vm, vm.arg(a, 0));
    }
    match crate::builtins::check_string_arg(vm, a, 0)? {
        Some(s) => {
            let o = own(vm, s);
            Ok(Re { core: compile_core(vm, o.str(), 0, a.top())?, timeout: None })
        }
        None => wrong_type(vm, vm.arg(a, 0)),
    }
}

/// What a match is looked for in: the receiver, an argument (a String), or another String.
enum Subject {
    Recv,
    Arg(usize),
    Own(Own),
}

impl Subject {
    fn in_heap(&self, vm: &Vm, a: &Args) -> Option<Value> {
        match self {
            Subject::Recv => Some(vm.recv(a)),
            Subject::Arg(i) => Some(vm.arg(a, *i)),
            Subject::Own(_) => None,
        }
    }
    fn text<'a>(&'a self, vm: &'a Vm, a: &Args) -> Str<'a> {
        match self {
            Subject::Own(o) => o.str(),
            _ => vm.str(self.in_heap(vm, a).unwrap()).expect("a String"),
        }
    }
    /// Counts the characters of a String of the heap once, not at each match.
    fn count(&self, vm: &Vm, a: &Args) {
        if let Some(v) = self.in_heap(vm, a) {
            vm.heap.coderange(v);
        }
    }
}

/// Argument `i` as a subject (`reg_operand`): None is nil.
fn subject(vm: &mut Vm, a: &Args, i: usize) -> Result<Option<Subject>> {
    let v = vm.arg(a, i);
    if vm.str(v).is_some() {
        return Ok(Some(Subject::Arg(i)));
    }
    if v == Value::NIL {
        return Ok(None);
    }
    if let Kind::Symbol(s) = v.kind() {
        return Ok(Some(Subject::Own(crate::builtins::sym_own(s))));
    }
    own_arg(vm, a, i).map(|o| Some(Subject::Own(o)))
}

/// A match in a subject.
struct Found {
    caps: Caps,
    /// Of the text that was matched (a handler may have changed the String).
    tag: Tag,
    how: How,
    copy: Option<Vec<u8>>,
}

fn find_in(vm: &mut Vm, a: &Args, re: &Re, s: &Subject, from: usize, way: Way, caps: bool) -> Result<Option<Found>> {
    s.count(vm, a);
    let t = s.text(vm, a);
    let (seen, tag) = (Seen::of(t), t.tag);
    let how = prepare(vm, re, seen, a.top())?;
    let mut copy = None;
    let r = match s {
        Subject::Own(o) => find(vm, re, &how, Text::Bytes(&o.b), from, way, caps, &mut copy, a.top())?,
        _ => find(vm, re, &how, Text::Of(s.in_heap(vm, a).unwrap()), from, way, caps, &mut copy, a.top())?,
    };
    Ok(r.map(|caps| Found { caps, tag, how, copy }))
}

/// The MatchData of `f`.  `re`: the argument that is the Regexp (the receiver: None), nil in it if it is none.
fn match_data(vm: &mut Vm, a: &Args, s: &Subject, f: Found, re: Option<usize>) -> Value {
    // (a frozen String is the text itself: no copy)
    let held = s.in_heap(vm, a).filter(|&v| f.copy.is_none() && vm.is_frozen(v));
    let string: Option<Arc<[u8]>> = match (&f.copy, held) {
        (Some(c), _) => Some(Arc::from(&c[..])),
        (None, Some(_)) => None,
        (None, None) => Some(Arc::from(s.text(vm, a).b)),
    };
    let re = match re {
        Some(i) => vm.arg(a, i),
        None => vm.recv(a),
    };
    let re = if vm.heap.external::<RegexpData>(re).is_some() { re } else { Value::NIL };
    let names = f.how.prog.clone();
    let md = MatchDataData { string, tag: f.tag, caps: f.caps, names, re, shown: held.unwrap_or(Value::NIL) };
    vm.new_external(ClassId::MATCH_DATA, md)
}

/// Matches, sets `$~`; the MatchData, or nil.
fn do_match(vm: &mut Vm, a: &Args, re: &Re, s: &Subject, from: usize, way: Way, re_at: Option<usize>) -> Result {
    let md = match find_in(vm, a, re, s, from, way, true)? {
        Some(f) => match_data(vm, a, s, f, re_at),
        None => Value::NIL,
    };
    vm.set_last_match(md);
    Ok(md)
}

/// The byte where a match from character position argument `i` starts; None: outside of the String (`clamp`:
/// past its end is the end).
fn from_arg(vm: &mut Vm, a: &Args, i: usize, s: &Subject, clamp: bool) -> Result<Option<usize>> {
    if i >= a.argc {
        return Ok(Some(0));
    }
    let n = crate::builtins::int_at(vm, a, i)?;
    let s = s.text(vm, a);
    Ok(byte_index(s, n).or((clamp && n > 0).then_some(s.b.len())))
}

fn md_of<'a>(vm: &'a Vm<'_>, v: Value) -> Option<&'a MatchDataData> { vm.heap.external::<MatchDataData>(v) }
fn recv_md<'a>(vm: &'a Vm<'_>, a: &Args) -> &'a MatchDataData { md_of(vm, vm.recv(a)).expect("a MatchData") }

/// Sets `$~` to the match `caps` in `string`; `re` is argument 0 if that is a Regexp.  A GC point.
fn set_match(vm: &mut Vm, a: &Args, string: &Arc<[u8]>, tag: Tag, caps: Caps, names: &Arc<Prog>) -> Value {
    let re = vm.arg(a, 0);
    let re = if vm.heap.external::<RegexpData>(re).is_some() { re } else { Value::NIL };
    let md = vm.new_external(ClassId::MATCH_DATA, MatchDataData { string: Some(string.clone()), tag, caps, names: names.clone(), re, shown: Value::NIL });
    vm.set_last_match(md);
    md
}

/// `String#start_with?` of argument `i` if it is a Regexp (None: it is not one).  Sets `$~`.
pub(crate) fn start_with(vm: &mut Vm, a: &Args, i: usize) -> Result<Option<bool>> {
    if vm.heap.external::<RegexpData>(vm.arg(a, i)).is_none() {
        return Ok(None);
    }
    let re = arg_re(vm, vm.arg(a, i))?;
    Ok(Some(do_match(vm, a, &re, &Subject::Recv, 0, Way::Here, Some(i))? != Value::NIL))
}

/// The MatchData of the whole receiver, a String that may be broken.
pub(crate) fn whole_match(vm: &mut Vm, a: &Args) -> Value {
    let s = vm.recv_str(a);
    let md = MatchDataData { string: Some(Arc::from(s.b)), tag: s.tag, caps: Caps::one(0, s.b.len()), names: no_groups(), re: Value::NIL, shown: Value::NIL };
    vm.new_external(ClassId::MATCH_DATA, md)
}

fn part_string(vm: &mut Vm, md: Value, span: Option<(usize, usize)>) -> Value {
    let Some((x, y)) = span else { return Value::NIL };
    let m = md_of(vm, md).expect("a MatchData");
    let tag = m.tag.part();
    match m.string.clone() {
        Some(s) => vm.new_string_tagged(ClassId::STRING, &s[x..y], tag),
        None => {
            let b = m.text(vm)[x..y].to_vec();
            vm.new_string_tagged(ClassId::STRING, &b, tag)
        }
    }
}
fn group_string(vm: &mut Vm, md: Value, k: usize) -> Value {
    let span = md_of(vm, md).and_then(|m| m.caps.get(k));
    part_string(vm, md, span)
}

/// The group of a name: the last of them that matched, or the last (`name_to_backref_number`).
fn named(p: &Prog, caps: &Caps, name: &str) -> Option<usize> {
    let (_, v) = p.names.iter().find(|n| n.0 == name)?;
    v.iter().rev().find(|&&k| caps.get(k).is_some()).or(v.last()).copied()
}

/// `m[x]`'s group number: an Integer (negative from the end) or a name.
fn group_index(vm: &mut Vm, a: &Args, i: usize, md: Value) -> Result<Option<usize>> {
    let x = vm.arg(a, i);
    let name = match x.kind() {
        Kind::Symbol(s) => Some(s.name()),
        _ => vm.str(x).map(crate::vm_str::text),
    };
    if let Some(name) = name {
        let m = md_of(vm, md).unwrap();
        return match named(&m.names, &m.caps, &name).filter(|_| m.re != Value::NIL) {
            Some(k) => Ok(Some(k)),
            None => err(ClassId::INDEX_ERROR, format!("undefined group name reference: {name}")),
        };
    }
    // (the conversion may collect: the MatchData is the receiver or `$~`, and only its size is used after it)
    let n = md_of(vm, md).unwrap().caps.len() as i64;
    let k = crate::builtins::int_at(vm, a, i)?;
    // (`m[-size]` is nil, not the whole match)
    let k = if k < 0 && k + n > 0 { k + n } else { k };
    Ok((0..n).contains(&k).then_some(k as usize))
}

/// `timeout:` of the keywords, the last argument if there are any.
fn timeout_arg(vm: &mut Vm, a: &Args) -> Result<Option<f64>> {
    if !a.kw || a.argc == 0 {
        return Ok(None);
    }
    let h = vm.arg(a, a.argc - 1);
    let keys: Vec<Value> = vm.hash(h).map(|h| h.pairs().map(|(k, _)| k).collect()).unwrap_or_default();
    let key = Value::symbol(intern("timeout"));
    if let Some(k) = keys.iter().find(|k| **k != key) {
        return err(ClassId::ARGUMENT_ERROR, format!("unknown keyword: {}", crate::builtins::inspect_plain(vm, *k)));
    }
    let t = vm.send(h, intern("[]"), &[key], a.top())?;
    seconds(vm, t, a.top())
}

fn seconds(vm: &mut Vm, t: Value, top: usize) -> Result<Option<f64>> {
    if t == Value::NIL {
        return Ok(None);
    }
    let shown = crate::builtins::inspect_plain(vm, t);
    if !vm.subclass_of(vm.class_of(t), ClassId::NUMERIC) {
        return err(ClassId::TYPE_ERROR, format!("{} into Float", if t.is_object() { format!("no implicit conversion of {}", crate::builtins::operand_name(vm, t)) } else { format!("can't convert {shown}") }));
    }
    let r = vm.push_root(t);
    let f = vm.send(vm.main, intern("Float"), &[vm.root(r)], top);
    vm.pop_root();
    let f = f?;
    match vm.float_of(f) {
        // (kept in nanoseconds: at most 2**64 - 1, none if that is 0)
        Some(d) if d > 0.0 => Ok(Some((d * 1e9) as u64).filter(|n| *n > 0).map(|n| n as f64 / 1e9)),
        _ => err(ClassId::ARGUMENT_ERROR, format!("invalid timeout: {shown}")),
    }
}

/// `Regexp.new`'s arguments: what the object gets (`reg_extract_args`).
fn new_data(vm: &mut Vm, a: &Args) -> Result<RegexpData> {
    let n = a.argc - a.kw as usize;
    if n == 0 || n > 2 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {n}, expected 1..2)"));
    }
    let timeout = timeout_arg(vm, a)?;
    if vm.heap.external::<RegexpData>(vm.arg(a, 0)).is_some() {
        if n > 1 && vm.arg(a, 1) != Value::NIL {
            vm.warn_here("flags ignored", a.top())?;
        }
        arg_re(vm, vm.arg(a, 0))?;
        let r = vm.heap.external::<RegexpData>(vm.arg(a, 0)).unwrap();
        return Ok(RegexpData { source: r.source.clone(), flags: r.flags, enc: r.enc, core: r.core.clone(), timeout });
    }
    let flags = if n > 1 { flags_arg(vm, a, 1)? } else { 0 };
    let src = own_arg(vm, a, 0)?;
    let c = compile_core(vm, src.str(), flags, a.top())?;
    Ok(RegexpData { source: src.b, flags: c.flags, enc: c.enc, core: Some(c), timeout })
}

fn flags_arg(vm: &mut Vm, a: &Args, i: usize) -> Result<u8> {
    let v = vm.arg(a, i);
    if v.is_fixnum() {
        if i32::try_from(v.as_fixnum()).is_err() {
            return err(ClassId::RANGE_ERROR, format!("integer {} too {} to convert to 'int'", v.as_fixnum(), if v.as_fixnum() < 0 { "small" } else { "big" }));
        }
        return Ok((v.as_fixnum() & (7 | FIXED | NOENC) as i64) as u8);
    }
    if v == Value::NIL || v == Value::FALSE || v == Value::TRUE {
        return Ok(if v == Value::TRUE { IGNORECASE } else { 0 });
    }
    if let Some(s) = crate::builtins::check_string_arg(vm, a, i)? {
        let s = own(vm, s);
        if s.b.contains(&0) {
            return err(ClassId::ARGUMENT_ERROR, "string contains null byte");
        }
        let mut f = 0;
        for &c in &s.b {
            f |= match c {
                b'i' => IGNORECASE,
                b'm' => MULTILINE,
                b'x' => EXTENDED,
                _ => return err(ClassId::ARGUMENT_ERROR, format!("unknown regexp option: {}", crate::vm_str::text(s.str()))),
            };
        }
        return Ok(f);
    }
    let shown = crate::builtins::inspect_plain(vm, vm.arg(a, i));
    if vm.global(intern("$VERBOSE")) == Value::TRUE {
        vm.warn_here(&format!("expected true or false as ignorecase: {shown}"), a.top())?;
    }
    Ok(IGNORECASE)
}

// ---------------------------------------------------------------- the methods

/// regexp.rb: the methods that few programs call.
#[cold]
#[inline(never)]
pub(crate) fn load(vm: &mut Vm, top: usize) -> Result<()> {
    if !vm.regexp_loaded {
        vm.regexp_loaded = true;
        crate::require::load_source(vm, "<internal:regexp>", include_bytes!("../regexp.rb"), top)?;
    }
    Ok(())
}
fn late(vm: &mut Vm, a: Args, owner: &str, name: &str) -> Result {
    crate::structs::stub_run(vm, a, load, true, owner, name)
}

pub fn define(vm: &mut Vm) {
    let re = ClassId::REGEXP;
    for (name, v) in [("IGNORECASE", IGNORECASE), ("EXTENDED", EXTENDED), ("MULTILINE", MULTILINE), ("FIXEDENCODING", FIXED), ("NOENCODING", NOENC)] {
        vm.classes[re.0 as usize].constants.insert(intern(name), Value::fixnum(v as i64).unwrap());
    }
    vm.new_class(re, intern("TimeoutError"), Some(ClassId::REGEXP_ERROR), false);
    define_class_methods(vm);
    define_regexp(vm);
    define_string(vm);
    define_match_data(vm);
}

fn define_class_methods(vm: &mut Vm) {
    let meta = vm.classes[ClassId::REGEXP.0 as usize].meta.unwrap();
    vm.def(meta, "compile", -1, crate::builtins::class_new);
    vm.def_private(ClassId::REGEXP, "initialize", -1, |vm, a| {
        let r = vm.recv(&a);
        vm.check_frozen(r)?;
        if regexp_of(vm, vm.recv(&a)).is_some() {
            return err(ClassId::TYPE_ERROR, "already initialized regexp");
        }
        let d = new_data(vm, &a)?;
        let r = vm.recv(&a);
        *vm.heap.external_mut::<RegexpData>(r).expect("a Regexp") = d;
        if vm.class_of(r) == ClassId::REGEXP {
            vm.freeze(r);
        }
        Ok(r)
    });
    vm.def_private(ClassId::REGEXP, "initialize_copy", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        let Some(d) = vm.heap.external::<RegexpData>(x) else { return err(ClassId::TYPE_ERROR, "initialize_copy should take same class object") };
        let d = RegexpData { source: d.source.clone(), flags: d.flags, enc: d.enc, core: d.core.clone(), timeout: d.timeout };
        let r = vm.recv(&a);
        *vm.heap.external_mut::<RegexpData>(r).expect("a Regexp") = d;
        if vm.class_of(r) == ClassId::REGEXP {
            vm.freeze(r);
        }
        Ok(r)
    });
    // A literal with interpolations: the Strings of its pieces, and the flags (compile.rs).
    vm.def_private(meta, "__dynamic", 2, |vm, a| {
        let x = vm.arg(&a, 0);
        if !vm.array(x).is_some_and(|x| x.iter().all(|&s| vm.str(s).is_some())) {
            return err(ClassId::TYPE_ERROR, "not the pieces of a regexp");
        }
        let flags = flags_arg(vm, &a, 1)?;
        let src = dynamic_source(vm, vm.arg(&a, 0), flags, a.top())?;
        new_regexp(vm, src, flags, a.top())
    });
    let escape: Builtin = |vm, a| {
        let s = match vm.arg(&a, 0).kind() {
            Kind::Symbol(sym) => crate::builtins::sym_own(sym),
            _ => own_arg(vm, &a, 0)?,
        };
        let o = quote(&s)?;
        Ok(vm.new_string_tagged(ClassId::STRING, &o.b, o.tag))
    };
    vm.def(meta, "escape", 1, escape);
    vm.def(meta, "quote", 1, escape);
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
    vm.def(meta, "last_match", -1, |vm, a| {
        Vm::check_args(&a, 0, 1)?;
        let m = vm.last_match();
        if a.argc == 0 || m == Value::NIL {
            return Ok(m);
        }
        let k = group_index(vm, &a, 0, m)?;
        let m = vm.last_match();
        Ok(k.map_or(Value::NIL, |k| group_string(vm, m, k)))
    });
    vm.def(meta, "linear_time?", -1, |vm, a| Ok(Value::bool(new_data(vm, &a)?.core.expect("made").prog.linear)));
    vm.def(meta, "timeout", 0, |vm, _| Ok(TIMEOUT.get().map_or(Value::NIL, |t| vm.new_float(t))));
    vm.def(meta, "timeout=", 1, |vm, a| {
        let t = seconds(vm, vm.arg(&a, 0), a.top())?;
        TIMEOUT.set(t);
        Ok(vm.arg(&a, 0))
    });
    vm.def(meta, "try_convert", 1, |vm, a| late(vm, a, "Regexp.", "try_convert"));
}

fn define_regexp(vm: &mut Vm) {
    let re = ClassId::REGEXP;
    vm.def(re, "source", 0, |vm, a| {
        let r = recv_data(vm, &a)?;
        let (s, e) = (r.source.clone(), r.enc);
        Ok(vm.new_str(s, e))
    });
    vm.def(re, "options", 0, |vm, a| Ok(Value::fixnum(recv_data(vm, &a)?.flags as i64).unwrap()));
    vm.def(re, "fixed_encoding?", 0, |vm, a| Ok(Value::bool(recv_data(vm, &a)?.flags & FIXED != 0)));
    vm.def(re, "casefold?", 0, |vm, a| Ok(Value::bool(recv_data(vm, &a)?.flags & IGNORECASE != 0)));
    vm.def(re, "timeout", 0, |vm, a| Ok(recv_data(vm, &a)?.timeout.map_or(Value::NIL, |t| vm.new_float(t))));
    vm.def(re, "hash", 0, |vm, a| {
        recv_data(vm, &a)?;
        let r = vm.recv(&a);
        let h = vm.key_hash(r, a.top())?;
        Ok(Value::fixnum((h as i64) >> 2).unwrap())
    });
    vm.def(re, "inspect", 0, |vm, a| {
        let res = vm.inspect_enc();
        if vm.heap.external::<RegexpData>(vm.recv(&a)).is_some_and(|r| r.core.is_none()) {
            return Ok(vm.new_ascii("#<Regexp: uninitialized>"));
        }
        let r = recv_data(vm, &a)?;
        let (s, e) = (pre::inspect(Str { b: &r.source, tag: Tag::new(r.enc, CR_UNKNOWN) }, r.flags, res), if r.enc.ascii_compat() { r.enc } else { Enc::US_ASCII });
        Ok(vm.new_str(s, e))
    });
    vm.def(re, "to_s", 0, |vm, a| {
        let r = recv_data(vm, &a)?;
        let (s, e) = (pre::to_s(Str { b: &r.source, tag: Tag::new(r.enc, CR_UNKNOWN) }, r.flags, Some(b'/')), r.enc);
        Ok(vm.new_str(s, e))
    });
    // `match` for a StringScanner at byte `pos` of the String: there only (`head`), or from there on.  The text
    // begins there but with `fixed`.  The MatchData has the text up to the end of the match, and `$~` stays.
    vm.def_private(re, "__scan", 4, |vm, a| {
        let re = recv_re(vm, &a)?;
        let s = Subject::Arg(0);
        let pos = vm.arg(&a, 1).as_fixnum() as usize;
        let (head, fixed) = (vm.arg(&a, 2).truthy(), vm.arg(&a, 3).truthy());
        s.count(vm, &a);
        let o = s.text(vm, &a);
        let base = if fixed { 0 } else { pos };
        let tag = o.tag;
        let seen = Seen::of(o);
        let mut how = prepare(vm, &re, seen, a.top())?;
        how.utf8 |= how.enc == Enc::UTF8;
        let mut copy: Option<Vec<u8>> = None;
        let mut m = Matcher::new(&how.prog, pos - base, true);
        if head {
            m = m.once();
        }
        if let Some(s) = re.timeout.or_else(|| TIMEOUT.get()) {
            m.deadline = Instant::now().checked_add(Duration::try_from_secs_f64(s).unwrap_or(Duration::MAX));
        }
        loop {
            // (a `Warning.warn` of the program may have made it shorter)
            let Some(t) = copy.as_deref().or_else(|| vm.str(vm.arg(&a, 0)).expect("a String").b.get(base..)) else { return Ok(Value::NIL) };
            match if how.utf8 { m.search(t, Utf8) } else { m.search(t, how.enc) } {
                Stop::Match => {
                    let caps = Caps::new(m.whole(), m.groups(), how.prog.ncap);
                    let end = caps.iter().flatten().map(|c| c.1).max().unwrap_or(0);
                    let string = Arc::from(&t[..end]);
                    drop(m);
                    let md = MatchDataData { string: Some(string), tag: tag.byte_part(), caps, names: how.prog, re: vm.recv(&a), shown: Value::NIL };
                    return Ok(vm.new_external(ClassId::MATCH_DATA, md));
                }
                Stop::Fail => return Ok(Value::NIL),
                Stop::Timeout => return err(crate::builtins::const_class(vm, ClassId::REGEXP, "TimeoutError").unwrap_or(ClassId::REGEXP_ERROR), "regexp match timeout"),
                Stop::Pause => {
                    if copy.is_none() {
                        copy = Some(t.to_vec());
                    }
                    vm.check_ints_at(a.top())?;
                }
            }
        }
    });
    // `match` that looks from character `pos` back (`String#rindex`).
    vm.def_private(re, "__rmatch", 2, |vm, a| {
        let re = recv_re(vm, &a)?;
        let s = Subject::Arg(0);
        s.count(vm, &a);
        let from = byte_index(s.text(vm, &a), vm.arg(&a, 1).as_fixnum()).unwrap_or(s.text(vm, &a).b.len());
        do_match(vm, &a, &re, &s, from, Way::Back, None)
    });
    let eq: Builtin = |vm, a| {
        let (x, y) = (vm.recv(&a), vm.arg(&a, 0));
        if x == y {
            return Ok(Value::TRUE);
        }
        let (Some(p), Some(q)) = (vm.heap.external::<RegexpData>(x), vm.heap.external::<RegexpData>(y)) else { return Ok(Value::FALSE) };
        if p.core.is_none() || q.core.is_none() {
            return err(ClassId::TYPE_ERROR, "uninitialized Regexp");
        }
        Ok(Value::bool(p.same(q)))
    };
    vm.def(re, "==", 1, eq);
    vm.def(re, "eql?", 1, eq);
    vm.def(re, "=~", 1, |vm, a| {
        let Some(s) = subject(vm, &a, 0)? else {
            vm.set_last_match(Value::NIL);
            return Ok(Value::NIL);
        };
        let re = recv_re(vm, &a)?;
        let m = do_match(vm, &a, &re, &s, 0, Way::On, None)?;
        Ok(start_of(vm, m))
    });
    vm.def(re, "===", 1, |vm, a| {
        // Not a String or Symbol: false, not a TypeError.
        let x = vm.arg(&a, 0);
        let s = match x.kind() {
            _ if vm.str(x).is_some() => Subject::Arg(0),
            Kind::Symbol(s) => Subject::Own(crate::builtins::sym_own(s)),
            _ => match crate::builtins::check_string_arg(vm, &a, 0)? {
                Some(s) => Subject::Own(own(vm, s)),
                None => {
                    vm.set_last_match(Value::NIL);
                    return Ok(Value::FALSE);
                }
            },
        };
        let re = recv_re(vm, &a)?;
        Ok(Value::bool(do_match(vm, &a, &re, &s, 0, Way::On, None)? != Value::NIL))
    });
    let of_string: Builtin = |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let Some(s) = subject(vm, &a, 0)? else {
            vm.set_last_match(Value::NIL);
            return Ok(Value::NIL);
        };
        let re = recv_re(vm, &a)?;
        let m = match from_arg(vm, &a, 1, &s, true)? {
            Some(from) => do_match(vm, &a, &re, &s, from, Way::On, None)?,
            None => {
                vm.set_last_match(Value::NIL);
                Value::NIL
            }
        };
        if m != Value::NIL && a.blk != crate::vm::NO_BLOCK { vm.yield_block(&a, &[m]) } else { Ok(m) }
    };
    vm.def(re, "match", -1, of_string);
    // (what the methods of String call: a subclass may have a `match` of its own)
    vm.def_private(re, "__match", -1, of_string);
    vm.def(re, "match?", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let Some(s) = subject(vm, &a, 0)? else { return Ok(Value::FALSE) };
        let re = recv_re(vm, &a)?;
        let Some(from) = from_arg(vm, &a, 1, &s, false)? else { return Ok(Value::FALSE) };
        Ok(Value::bool(find_in(vm, &a, &re, &s, from, Way::On, false)?.is_some()))
    });
    vm.def(re, "~", 0, |vm, a| {
        let line = vm.global(intern("$_"));
        if vm.str(line).is_none() {
            vm.set_last_match(Value::NIL);
            return Ok(Value::NIL);
        }
        let re = recv_re(vm, &a)?;
        let s = Subject::Own(own(vm, line));
        let m = do_match(vm, &a, &re, &s, 0, Way::On, None)?;
        Ok(start_of(vm, m))
    });
    vm.def(re, "names", 0, |vm, a| {
        let p = recv_re(vm, &a)?.core.prog.clone();
        Ok(names_array(vm, &p))
    });
    vm.def(re, "named_captures", 0, |vm, a| late(vm, a, "Regexp", "named_captures"));
    // [[name, [group, ..]], ..]
    vm.def_private(re, "__named", 0, |vm, a| {
        let p = recv_re(vm, &a)?.core.prog.clone();
        let mark = vm.ec.roots.len();
        for (n, ks) in &p.names {
            // (BINARY, as CRuby's `named_captures`)
            let s = vm.new_string_tagged(ClassId::STRING, n.as_bytes(), Tag::BINARY);
            vm.push_root(s);
            let ks = ks.iter().map(|&k| Value::fixnum(k as i64).unwrap()).collect();
            let ks = vm.new_array(ks);
            let s = vm.pop_root();
            let pair = vm.new_array(vec![s, ks]);
            vm.push_root(pair);
        }
        let all = vm.ec.roots[mark..].to_vec();
        let r = vm.new_array(all);
        vm.ec.roots.truncate(mark);
        Ok(r)
    });
}

/// The character where the match `m` was found (`=~`); nil of nil.
fn start_of(vm: &Vm, m: Value) -> Value { md_of(vm, m).map_or(Value::NIL, |d| Value::fixnum(d.chars_to(vm, d.caps.at as usize) as i64).unwrap()) }

fn names_array(vm: &mut Vm, p: &Prog) -> Value {
    let mark = vm.ec.roots.len();
    for (n, _) in &p.names {
        let s = vm.new_text(n.clone());
        vm.push_root(s);
    }
    let elems = vm.ec.roots[mark..].to_vec();
    let arr = vm.new_array(elems);
    vm.ec.roots.truncate(mark);
    arr
}

fn define_string(vm: &mut Vm) {
    let string = ClassId::STRING;
    vm.def(string, "=~", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        if vm.str(x).is_some() {
            return err(ClassId::TYPE_ERROR, "type mismatch: String given");
        }
        if vm.heap.external::<RegexpData>(x).is_none() {
            return vm.send(x, intern("=~"), &[vm.recv(&a)], a.top());
        }
        let re = arg_re(vm, x)?;
        let m = do_match(vm, &a, &re, &Subject::Recv, 0, Way::On, Some(0))?;
        Ok(start_of(vm, m))
    });
    vm.def(string, "match", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let x = vm.arg(&a, 0);
        if vm.heap.external::<RegexpData>(x).is_some() && !matches!(vm.lookup(vm.class_of(x), intern("match")), Some(crate::vm::Method::Builtin(..))) {
            let args: Vec<Value> = std::iter::once(vm.recv(&a)).chain((1..a.argc).map(|i| vm.arg(&a, i))).collect();
            let m = vm.send(x, intern("match"), &args, a.top())?;
            return if m != Value::NIL && a.blk != crate::vm::NO_BLOCK { vm.yield_block(&a, &[m]) } else { Ok(m) };
        }
        let re = re_arg(vm, &a)?;
        let m = match from_arg(vm, &a, 1, &Subject::Recv, true)? {
            Some(from) => do_match(vm, &a, &re, &Subject::Recv, from, Way::On, Some(0))?,
            None => {
                vm.set_last_match(Value::NIL);
                Value::NIL
            }
        };
        // (a Regexp made of a String here is the match's too)
        if m != Value::NIL && md_of(vm, m).unwrap().re == Value::NIL {
            let r = vm.push_root(m);
            let made = new_from_core(vm, re.core.text.clone(), re.core.clone(), None);
            let m = vm.root(r);
            vm.heap.external_mut::<MatchDataData>(m).unwrap().re = made;
            vm.pop_root();
        }
        let m = if m == Value::NIL { m } else { vm.last_match() };
        if m != Value::NIL && a.blk != crate::vm::NO_BLOCK { vm.yield_block(&a, &[m]) } else { Ok(m) }
    });
    vm.def(string, "match?", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let re = re_arg(vm, &a)?;
        let Some(from) = from_arg(vm, &a, 1, &Subject::Recv, false)? else { return Ok(Value::FALSE) };
        Ok(Value::bool(find_in(vm, &a, &re, &Subject::Recv, from, Way::On, false)?.is_some()))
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
}

fn symbol_via_string(vm: &mut Vm, a: &Args, name: &str) -> Result<Value> {
    let s = vm.send(vm.recv(a), intern("to_s"), &[], a.top())?;
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(a, i)).collect();
    vm.send_with_block(s, intern(name), &args, a.blk, a.top())
}

/// The same match of the same text by the same Regexp (None: not two MatchData).
pub(crate) fn md_eql(vm: &Vm, x: Value, y: Value) -> Option<bool> {
    let (m, n) = (md_of(vm, x)?, md_of(vm, y)?);
    let re = match (vm.heap.external::<RegexpData>(m.re), vm.heap.external::<RegexpData>(n.re)) {
        (Some(p), Some(q)) => p.same(q),
        (None, None) => m.part(vm, m.caps.whole().0, m.caps.whole().1).b == n.part(vm, n.caps.whole().0, n.caps.whole().1).b,
        _ => false,
    };
    Some(re && enc::equal(m.part(vm, 0, m.text(vm).len()), n.part(vm, 0, n.text(vm).len())) && m.caps.all() == n.caps.all())
}
pub(crate) fn md_hash(vm: &Vm, m: &MatchDataData) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (m.text(vm), m.caps.all()).hash(&mut h);
    if let Some(r) = vm.heap.external::<RegexpData>(m.re) {
        r.source.hash(&mut h);
    }
    h.finish()
}

fn define_match_data(vm: &mut Vm) {
    let md = ClassId::MATCH_DATA;
    vm.def(md, "[]", -1, |vm, a| {
        Vm::check_args(&a, 1, 2)?;
        let x = vm.arg(&a, 0);
        if a.argc == 2 || !(x.is_fixnum() || matches!(x.kind(), Kind::Symbol(_)) || vm.str(x).is_some()) {
            return late(vm, a, "MatchData", "__aref");
        }
        let k = group_index(vm, &a, 0, vm.recv(&a))?;
        Ok(k.map_or(Value::NIL, |k| group_string(vm, vm.recv(&a), k)))
    });
    vm.def(md, "to_a", 0, |vm, a| {
        let n = recv_md(vm, &a).caps.len();
        Ok(strings_array(vm, vm.recv(&a), 0..n))
    });
    let captures: Builtin = |vm, a| {
        let n = recv_md(vm, &a).caps.len();
        Ok(strings_array(vm, vm.recv(&a), 1..n))
    };
    vm.def(md, "captures", 0, captures);
    vm.def(md, "deconstruct", 0, captures);
    for name in ["size", "length"] {
        vm.def(md, name, 0, |vm, a| Ok(Value::fixnum(recv_md(vm, &a).caps.len() as i64).unwrap()));
    }
    vm.def(md, "to_s", 0, |vm, a| Ok(group_string(vm, vm.recv(&a), 0)));
    vm.def(md, "string", 0, |vm, a| {
        let m = recv_md(vm, &a);
        if m.shown == Value::NIL {
            let n = m.text(vm).len();
            let s = part_string(vm, vm.recv(&a), Some((0, n)));
            vm.freeze(s);
            let r = vm.recv(&a);
            vm.heap.external_mut::<MatchDataData>(r).unwrap().shown = s;
        }
        Ok(recv_md(vm, &a).shown)
    });
    vm.def(md, "pre_match", 0, |vm, a| {
        let x = recv_md(vm, &a).caps.whole().0;
        Ok(part_string(vm, vm.recv(&a), Some((0, x))))
    });
    vm.def(md, "post_match", 0, |vm, a| {
        let m = recv_md(vm, &a);
        let span = (m.caps.whole().1, m.text(vm).len());
        Ok(part_string(vm, vm.recv(&a), Some(span)))
    });
    vm.def(md, "names", 0, |vm, a| {
        let p = recv_md(vm, &a).names.clone();
        Ok(names_array(vm, &p))
    });
    vm.def(md, "regexp", 0, |vm, a| {
        let m = recv_md(vm, &a);
        if m.re != Value::NIL {
            return Ok(m.re);
        }
        // (that of the String that was looked for)
        let (x, y) = m.caps.whole();
        let s = m.part(vm, x, y);
        let q = quote(&Own { b: s.b.to_vec(), tag: s.tag })?;
        let re = new_regexp(vm, q, 0, a.top())?;
        let m = vm.recv(&a);
        vm.heap.external_mut::<MatchDataData>(m).unwrap().re = re;
        Ok(re)
    });
    // The place `what` of a group: 0 its start, 1 its end; + 2 in bytes.
    fn place(vm: &mut Vm, a: &Args, what: usize) -> Result {
        let m = vm.recv(a);
        let Some(k) = group_index(vm, a, 0, m)?.filter(|_| !vm.arg(a, 0).is_fixnum() || vm.arg(a, 0).as_fixnum() >= 0) else {
            let k = crate::builtins::int_at(vm, a, 0)?;
            return err(ClassId::INDEX_ERROR, format!("index {k} out of matches"));
        };
        let d = recv_md(vm, a);
        Ok(d.caps.get(k).map_or(Value::NIL, |(x, y)| {
            let b = if what & 1 == 0 { x } else { y };
            Value::fixnum(if what & 2 == 0 { d.chars_to(vm, b) } else { b } as i64).unwrap()
        }))
    }
    vm.def(md, "begin", 1, |vm, a| place(vm, &a, 0));
    vm.def(md, "end", 1, |vm, a| place(vm, &a, 1));
    vm.def(md, "bytebegin", 1, |vm, a| place(vm, &a, 2));
    vm.def(md, "byteend", 1, |vm, a| place(vm, &a, 3));
    vm.def(md, "offset", 1, |vm, a| {
        let x = place(vm, &a, 0)?;
        let y = place(vm, &a, 1)?;
        Ok(vm.new_array(vec![x, y]))
    });
    vm.def(md, "byteoffset", 1, |vm, a| {
        let x = place(vm, &a, 2)?;
        let y = place(vm, &a, 3)?;
        Ok(vm.new_array(vec![x, y]))
    });
    let eq: Builtin = |vm, a| {
        let (x, y) = (vm.recv(&a), vm.arg(&a, 0));
        Ok(Value::bool(x == y || md_eql(vm, x, y).unwrap_or(false)))
    };
    vm.def(md, "==", 1, eq);
    vm.def(md, "eql?", 1, eq);
    vm.def(md, "inspect", 0, |vm, a| {
        let res = vm.inspect_enc();
        let class = vm.real_class(vm.class_of(vm.recv(&a)));
        let m = recv_md(vm, &a);
        let text = |c: Option<(usize, usize)>| match c {
            Some((x, y)) => crate::builtins::string_inspect(m.part(vm, x, y), res),
            None => "nil".to_string(),
        };
        let mut out = format!("#<{}", vm.class_name(class));
        if m.re == Value::NIL {
            let (x, y) = m.caps.whole();
            out += &format!(": {}>", crate::vm_str::text(m.part(vm, x, y)));
            return Ok(vm.new_text(out));
        }
        for (k, c) in m.caps.iter().enumerate() {
            out.push(' ');
            if k > 0 {
                let label = m.names.names.iter().find(|n| n.1.contains(&k)).map_or(k.to_string(), |n| n.0.clone());
                out += &format!("{label}:");
            }
            out += &text(c);
        }
        out.push('>');
        Ok(vm.new_string(out.into_bytes()))
    });
    macro_rules! late {
        ($($n:literal),*) => { $( vm.def(md, $n, -1, |vm, a| late(vm, a, "MatchData", $n)); )* };
    }
    late!("values_at", "named_captures", "deconstruct_keys", "match_length", "integer_at");
    vm.def(md, "match", 1, |vm, a| {
        if place(vm, &a, 0)? == Value::NIL {
            return Ok(Value::NIL);
        }
        let k = group_index(vm, &a, 0, vm.recv(&a))?;
        Ok(k.map_or(Value::NIL, |k| group_string(vm, vm.recv(&a), k)))
    });
    vm.def(md, "hash", 0, |vm, a| {
        let h = md_hash(vm, recv_md(vm, &a));
        Ok(Value::fixnum(h as i64 >> 2).unwrap())
    });
    let meta = vm.classes[md.0 as usize].meta.expect("made with the class");
    for name in ["allocate", "new"] {
        vm.set_method(meta, intern(name), crate::vm::Method::Undef, crate::vm::Visibility::Public);
    }
}

// ---------------------------------------------------------------- `$~` and the variables made of it

/// Group `k` of the last match, or nil.
pub(crate) fn last_group(vm: &mut Vm, k: usize) -> Value {
    let m = vm.last_match();
    if m == Value::NIL { m } else { group_string(vm, m, k) }
}

/// `$1`, `$12`: the number.
fn nth(b: &[u8]) -> Option<usize> { if b.first() == Some(&b'$') && b.get(1).is_some_and(|c| matches!(c, b'1'..=b'9')) { std::str::from_utf8(&b[1..]).ok()?.parse().ok() } else { None } }

/// `defined?($~)` etc.: `Some(defined)` for a match variable (`$~` always, the others only
/// when the last match has the group), `None` for any other name.
pub fn special_defined(vm: &Vm, name: Sym) -> Option<bool> {
    let n = name.name();
    let b = n.as_bytes();
    if b.len() != 2 && nth(b).is_none() || b[0] != b'$' || !matches!(b[1], b'~' | b'&' | b'`' | b'\'' | b'+' | b'1'..=b'9') {
        return None;
    }
    if b[1] == b'~' {
        return Some(true);
    }
    let Some(d) = md_of(vm, vm.last_match()) else { return Some(false) };
    Some(match b[1] {
        b'&' | b'`' | b'\'' => true,
        b'+' => d.caps.iter().skip(1).any(|c| c.is_some()),
        _ => nth(b).is_some_and(|k| d.caps.get(k).is_some()),
    })
}

/// The special globals `$~ $& $` $' $+ $1..$9` (from the last match of the running method), by
/// `GetGlobal` when no global has the name.  `None`: not one of them.
#[cold]
pub fn special_global(vm: &mut Vm, name: Sym) -> Option<Value> {
    let n = name.name();
    let b = n.as_bytes();
    if b.len() != 2 && nth(b).is_none() || b[0] != b'$' {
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
        b'1'..=b'9' => group(vm, nth(b)?),
        b'`' | b'\'' => {
            if m == Value::NIL {
                return Some(Value::NIL);
            }
            let d = md_of(vm, m).unwrap();
            let (x, y) = d.caps.whole();
            let span = if b[1] == b'`' { (0, x) } else { (y, d.text(vm).len()) };
            part_string(vm, m, Some(span))
        }
        b'+' => {
            if m == Value::NIL {
                return Some(Value::NIL);
            }
            let d = md_of(vm, m).unwrap();
            let k = (1..d.caps.len()).rev().find(|&k| d.caps.get(k).is_some());
            match k {
                Some(k) => group_string(vm, m, k),
                None => Value::NIL,
            }
        }
        _ => return None,
    })
}

// ---------------------------------------------------------------- String#sub / gsub

// ---------------------------------------------------------------- String#sub / gsub

/// `rb_reg_regsub`: the replacement String `rep` with `\0 \& \1..\9 \+ \k<name> \` \' \\` expanded.
fn expand_replacement(vm: &mut Vm, rep: &Own, s: Str, caps: &Caps, prog: &Prog, top: usize) -> Result<Builder> {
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
            // (no numbers where groups have names)
            b'1'..=b'9' if !prog.names.is_empty() => continue,
            b'0'..=b'9' => (d - b'0') as usize,
            b'&' => 0,
            b'`' => { put(&mut out, &s.b[..caps.whole().0], s.tag); continue }
            b'\'' => { put(&mut out, &s.b[caps.whole().1..], s.tag); continue }
            b'\\' => { put(&mut out, b"\\", rep.tag); continue }
            b'+' => match (1..caps.len()).rev().find(|&k| caps.get(k).is_some()) {
                Some(k) => k,
                None => continue,
            },
            b'k' if r.get(i) == Some(&b'<') => {
                let Some(len) = r[i + 1..].iter().position(|&x| x == b'>') else {
                    return err(ClassId::RUNTIME_ERROR, "invalid group name reference format");
                };
                let name = crate::vm_str::text(Str { b: &r[i + 1..i + 1 + len], tag: rep.tag });
                i += len + 2;
                from = i;
                match named(prog, caps, &name) {
                    Some(k) => k,
                    None => return err(ClassId::INDEX_ERROR, format!("undefined group name reference: {name}")),
                }
            }
            _ => { put(&mut out, &r[at..i], rep.tag); continue }
        };
        if let Some((x, y)) = caps.get(k) {
            put(&mut out, &s.b[x..y], s.tag);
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

/// The receiver out of the heap, a text that matches share.
fn shared_recv(vm: &Vm, a: &Args) -> (Arc<[u8]>, Tag) {
    vm.heap.coderange(vm.recv(a));
    let s = vm.recv_str(a);
    (Arc::from(s.b), s.tag)
}

/// `sub` / `gsub` / `sub!` / `gsub!`.
fn sub_gsub(vm: &mut Vm, a: &Args, global: bool, bang: bool) -> Result {
    let r = if a.argc == 2 { vm.arg(a, 1) } else { Value::NIL };
    if r.is_object() && vm.str(r).is_none() && vm.heap.external::<crate::hash::RHash>(r).is_none() {
        // (`to_hash` is asked before `to_str`)
        let h = crate::builtins::check_funcall_arg(vm, a, 1, "to_hash", |_| [])?.unwrap_or(Value::NIL);
        if vm.hash(h).is_some() {
            let at = vm.push_root(h);
            let r = sub_gsub_by(vm, a, global, bang, Some(at));
            vm.pop_root();
            return r;
        }
    }
    sub_gsub_by(vm, a, global, bang, None)
}

/// `made`: the root of the Hash that argument 1 was converted to.
fn sub_gsub_by(vm: &mut Vm, a: &Args, global: bool, bang: bool, made: Option<usize>) -> Result {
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
        // (without a block `sub` wants both)
        let want = if global || has_block { "1..2" } else { "2" };
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected {want})", a.argc));
    }
    // The replacement: a String, a Hash (re-read from its register at each match), or the block.
    let mut rep: Option<Own> = None;
    let mut hash = false;
    if a.argc == 2 {
        let r = vm.arg(a, 1);
        if vm.heap.external::<crate::hash::RHash>(r).is_some() {
            hash = true;
        } else if made.is_some() {
            hash = true;
        } else {
            rep = Some(own_arg(vm, a, 1)?);
        }
    }
    let pat = pat_arg(vm, a)?;
    let prog = pat.names();
    let (s, tag) = shared_recv(vm, a);
    let st = Str { b: &s, tag };
    let how = pat.prepare(vm, st, a.top())?;
    let part = |x: usize, y: usize| Str { b: &s[x..y], tag: tag.part() };
    let mut out = Builder::new(st.enc());
    // Appends to `out`, or raises.
    let push = |vm: &mut Vm, out: &mut Builder, p: Str| match out.push(p) {
        Ok(()) => Ok(()),
        // (`sub` puts the replacement into the String: that is what does not go with it)
        Err((x, y)) if !global && y == st.enc() => vm.incompatible(y, x, a.top()),
        Err((x, y)) => vm.incompatible(x, y, a.top()),
    };
    let (mut pos, mut copied) = (0, 0);
    let mut last = None;
    // A Hash that runs nothing of the program when it is asked.
    let quiet = hash && {
        let h = made.map_or_else(|| vm.arg(a, 1), |i| vm.root(i));
        vm.class_of(h) == ClassId::HASH && vm.hash(h).is_some_and(|h| h.default_proc == Value::NIL) && matches!(vm.lookup(ClassId::HASH, intern("[]")), Some(crate::vm::Method::Builtin(..)))
    };
    let plain = rep.as_ref().is_some_and(|r| !r.b.contains(&b'\\'));
    while pos <= s.len() {
        let Some(caps) = pat.search(vm, &how, &s, pos, true, a.top())? else { break };
        if last.is_none() {
            out.b.reserve(s.len());
        }
        let (b, e) = caps.whole();
        push(vm, &mut out, part(copied, b))?;
        if let Some(rep) = &rep {
            if plain {
                push(vm, &mut out, rep.str())?;
            } else {
                let r = expand_replacement(vm, rep, st, &caps, &prog, a.top())?;
                push(vm, &mut out, r.str())?;
            }
        } else {
            // `$~` is the match while the block (or the Hash's default proc) runs.
            if !quiet {
                set_match(vm, a, &s, tag, caps.clone(), &prog);
            }
            let m = vm.new_string_tagged(ClassId::STRING, &s[b..e], tag.part());
            let r = if hash { vm.send(made.map_or_else(|| vm.arg(a, 1), |i| vm.root(i)), intern("[]"), &[m], a.top())? } else { vm.yield_block(a, &[m])? };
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
            let w = how.step(&s[e..]);
            push(vm, &mut out, part(e, e + w))?;
            copied = e + w;
            pos = e + w;
        } else {
            pos = e;
        }
    }
    let Some(caps) = last else {
        vm.set_last_match(Value::NIL);
        return Ok(if bang { Value::NIL } else { vm.new_string_tagged(ClassId::STRING, &s, tag) });
    };
    push(vm, &mut out, part(copied, s.len()))?;
    // (`sub` leaves the `$~` that the block left)
    if global || rep.is_some() || quiet {
        set_match(vm, a, &s, tag, caps, &prog);
    }
    if bang {
        let r = vm.recv_mut(a)?;
        crate::strings::set(vm, r, out.b, out.tag);
        return Ok(r);
    }
    Ok(out.finish(vm))
}

/// `String#scan`: the matches (or, with groups, arrays of the groups); with a block, yields each and returns self.
fn scan(vm: &mut Vm, a: &Args) -> Result {
    let pat = pat_arg(vm, a)?;
    let prog = pat.names();
    let (s, tag) = shared_recv(vm, a);
    let st = Str { b: &s, tag };
    if st.is_broken() {
        return crate::strings::broken(tag.enc());
    }
    let how = pat.prepare(vm, st, a.top())?;
    let ptag = tag.part();
    let has_block = a.blk != crate::vm::NO_BLOCK;
    let out = vm.new_array(Vec::new());
    let ro = vm.push_root(out);
    let r = (|| -> Result<()> {
        let mut pos = 0;
        let mut last = None;
        while pos <= s.len() {
            let Some(caps) = pat.search(vm, &how, &s, pos, true, a.top())? else { break };
            let (b, e) = caps.whole();
            let item = if caps.len() == 1 {
                vm.new_string_tagged(ClassId::STRING, &s[b..e], ptag)
            } else {
                let mark = vm.ec.roots.len();
                for c in caps.iter().skip(1) {
                    let x = match c { Some((x, y)) => vm.new_string_tagged(ClassId::STRING, &s[x..y], ptag), None => Value::NIL };
                    vm.push_root(x);
                }
                let elems = vm.ec.roots[mark..].to_vec();
                let arr = vm.new_array(elems);
                vm.ec.roots.truncate(mark);
                arr
            };
            pos = if e == b {
                // An empty match consumes one character of the input.
                e + if e < s.len() { how.step(&s[e..]) } else { 1 }
            } else { e };
            if has_block {
                let ri = vm.push_root(item);
                set_match(vm, a, &s, tag, caps.clone(), &prog);
                let y = vm.yield_block(a, &[vm.root(ri)]);
                vm.pop_root();
                y?;
                if vm.string_bytes(vm.recv(a)).map(<[u8]>::len) != Some(s.len()) {
                    return err(ClassId::RUNTIME_ERROR, "string modified");
                }
            } else {
                vm.with_array(vm.root(ro), |o| o.push(item));
            }
            last = Some(caps);
        }
        match last {
            Some(caps) => {
                set_match(vm, a, &s, tag, caps, &prog);
            }
            None => vm.set_last_match(Value::NIL),
        }
        Ok(())
    })();
    // Re-read: a collection may have moved the Array.
    let out = vm.pop_root();
    r?;
    Ok(if has_block { vm.recv(a) } else { out })
}

/// The Regexp `v` is one that `split` takes as a String (`//` and `/ /`, not awk's): that
/// String.  It does not set `$~` then, as CRuby.
pub(crate) fn split_as_string(vm: &Vm, v: Value) -> Option<Own> { vm.heap.external::<RegexpData>(v).filter(|r| r.core.is_some() && matches!(r.source[..], [] | [b' '])).map(|r| Own { b: r.source.clone(), tag: Tag::new(r.enc, CR_ASCII) }) }

/// `String#split` by the Regexp `arg(0)` (rb_str_split_m's SPLIT_TYPE_REGEXP); `lim` is not 1.
/// Each search sets `$~`, which a block given the pieces sees.
pub(crate) fn split(vm: &mut Vm, a: &Args, lim: i64) -> Result {
    let pat = Pat::Re(arg_re(vm, vm.arg(a, 0))?);
    let (s, tag) = shared_recv(vm, a);
    let has_block = a.blk != crate::vm::NO_BLOCK;
    let out = vm.new_array(Vec::new());
    let ro = vm.push_root(out);
    let r = split_pieces(vm, a, &pat, &s, tag, lim, |vm, piece| {
        let x = vm.new_string_tagged(ClassId::STRING, piece, tag.part());
        if has_block {
            vm.yield_block(a, &[x])?;
            if vm.string_bytes(vm.recv(a)).map(<[u8]>::len) != Some(s.len()) {
                return err(ClassId::RUNTIME_ERROR, "string modified");
            }
            return Ok(());
        }
        vm.with_array(vm.root(ro), |o| o.push(x));
        Ok(())
    });
    let out = vm.pop_root();
    r?;
    Ok(if has_block { vm.recv(a) } else { out })
}

fn split_pieces(vm: &mut Vm, a: &Args, pat: &Pat, s: &Arc<[u8]>, tag: Tag, lim: i64, mut emit: impl FnMut(&mut Vm, &[u8]) -> Result<()>) -> Result<()> {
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
    let how = pat.prepare(vm, Str { b: s, tag }, a.top())?;
    let names = pat.names();
    let has_block = a.blk != crate::vm::NO_BLOCK;
    let (mut beg, mut start, mut after_empty, mut n) = (0, 0, false, 1);
    let last = loop {
        let found = if start <= s.len() { pat.search(vm, &how, s, start, true, a.top())? } else { None };
        let Some(caps) = found else {
            vm.set_last_match(Value::NIL);
            break None;
        };
        // (only a block sees the ones before the last)
        if has_block {
            set_match(vm, a, s, tag, caps.clone(), &names);
        }
        let (b, end) = caps.whole();
        if start == b && b == end {
            // An empty match where the search began: the next character is a piece, unless the
            // Regexp matches something else from there.
            if !after_empty {
                start += if start < s.len() { how.step(&s[start..]) } else { 1 };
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
        for (x, y) in caps.iter().skip(1).flatten() {
            give(vm, &s[x..y])?;
        }
        n += 1;
        if lim > 0 && lim <= n {
            break Some(caps);
        }
    };
    if let Some(caps) = last.filter(|_| !has_block) {
        set_match(vm, a, s, tag, caps, &names);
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
