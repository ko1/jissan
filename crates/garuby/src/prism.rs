// prism (C) bridge: pm_serialize_parse → bytes → Rust AST (prism_ast.rs).
// Copied from astrust/sample/saruby/src/prism.rs (with prism_ast.rs, prism_generic.rs, prism_opts.rs, vendor/prism).
use std::os::raw::c_char;
use std::sync::Arc;

#[repr(C)]
pub struct PmBuffer { _p: [u8; 0] }

unsafe extern "C" {
    fn pm_buffer_new() -> *mut PmBuffer;
    fn pm_buffer_free(b: *mut PmBuffer);
    fn pm_buffer_value(b: *const PmBuffer) -> *const c_char;
    fn pm_buffer_length(b: *const PmBuffer) -> usize;
    fn pm_serialize_parse(b: *mut PmBuffer, src: *const u8, size: usize, data: *const c_char);
    fn pm_serialize_lex(b: *mut PmBuffer, src: *const u8, size: usize, data: *const c_char);
    fn pm_serialize_parse_errors_format(b: *mut PmBuffer, src: *const u8, size: usize, data: *const c_char, format: i32) -> i8;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Loc { pub start: u32, pub len: u32 }

#[derive(Debug, Clone)]
pub struct PInt { pub neg: bool, pub words: Vec<u32> }

pub type Cst = u32;

/// A `def` whose body `Reader` passed over (docs/lazy-compile.md): where its node is, and whether its body may have a
/// Regexp literal.
#[derive(Debug, Clone, Copy)]
pub struct Deferred { pub at: u32, pub regexps: bool }

/// What `prism_generic::scan` comes to.
pub enum Seen<'a> {
    /// A node: its type, place and flags, and of one that is a text (a String, Symbol or Regexp literal) that.
    Node(u8, Loc, u32, &'a [u8]),
    /// The name of a CallNode.
    Call(Cst),
}

/// Which `def`s are passed over.
#[derive(Clone, Copy)]
pub enum Defer<'a> {
    None,
    /// In the source (it tells what a body may have), and what it has.
    Of(&'a [u8], Words),
    /// In the body of the one at `.0`, which was itself passed over and is read now: what a body has was looked for then.
    Inner(usize),
}

/// The words of a source that are looked for again in each body.
#[derive(Clone, Copy)]
pub struct Words { retry: bool, yields: bool, percent: bool, shift: bool }

pub struct Reader<'a> { pub buf: &'a [u8], pub pos: usize, defer: Defer<'a>, any: bool }

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8], pos: usize) -> Self { Reader { buf, pos, defer: Defer::None, any: false } }

    /// At the length of the DefNode that starts at `start`: the node without its body, which is passed over, or None if
    /// all of it is to be read.
    pub fn defer(&mut self, start: usize, id: u32, loc: Loc) -> Option<crate::prism_ast::Node> {
        let regexps = match self.defer {
            Defer::None => return None,
            Defer::Inner(at) if at == start => return None,
            Defer::Inner(_) => false,
            Defer::Of(src, words) => {
                let text = src.get(loc.start as usize..)?.get(..loc.len as usize)?;
                // (a SyntaxError of the compiler's, not prism's: `retry` in a block, `class << x; yield; end` in an eval.  The text of a
                // heredoc may be after the node's: with one it is the whole file that has the word or not)
                let shift = words.shift && has(text, "<<");
                let heredoc = shift && may_have_heredoc(text);
                if words.retry && (heredoc || has(text, "retry")) || words.yields && (heredoc || shift && has(text, "yield") && has(text, "class")) {
                    return None;
                }
                heredoc || text.contains(&b'/') || words.percent && has(text, "%r")
            }
        };
        let end = self.pos + self.u32le() as usize;
        let flags = self.varu();
        let name = self.varu() - 1;
        self.loc();
        let receiver = self.opt_node();
        let parameters = self.opt_node();
        self.pos = end;
        self.any = true;
        let deferred = Some(Deferred { at: start as u32, regexps });
        Some(crate::prism_ast::Node { id, loc, flags, kind: crate::prism_ast::Kind::DefNode { name, receiver, parameters, body: None, locals: Vec::new(), deferred } })
    }

    #[inline] pub fn byte(&mut self) -> u8 { let b = self.buf[self.pos]; self.pos += 1; b }
    pub fn skip(&mut self, n: usize) { self.pos += n; }
    pub fn varu(&mut self) -> u32 {
        let mut r: u32 = 0; let mut sh = 0;
        loop { let b = self.byte(); r |= ((b & 0x7f) as u32) << sh; sh += 7; if b & 0x80 == 0 { break; } }
        r
    }
    pub fn vars(&mut self) -> i32 { let v = self.varu(); ((v >> 1) as i32) ^ -((v & 1) as i32) }
    pub fn loc(&mut self) -> Loc { let start = self.varu(); let len = self.varu(); Loc { start, len } }
    pub fn opt_loc(&mut self) -> Option<Loc> { if self.byte() != 0 { Some(self.loc()) } else { None } }
    pub fn string(&mut self) -> Vec<u8> { let n = self.varu() as usize; let s = self.buf[self.pos..self.pos + n].to_vec(); self.pos += n; s }
    pub fn u32le(&mut self) -> u32 { let b = &self.buf[self.pos..self.pos + 4]; self.pos += 4; u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }
    pub fn double(&mut self) -> f64 { let b = &self.buf[self.pos..self.pos + 8]; self.pos += 8; f64::from_ne_bytes(b.try_into().unwrap()) }
    pub fn integer(&mut self) -> PInt {
        let neg = self.byte() != 0;
        let n = self.varu();
        let words = (0..n).map(|_| self.varu()).collect();
        PInt { neg, words }
    }
    pub fn opt_node(&mut self) -> Option<Box<crate::prism_ast::Node>> {
        if self.buf[self.pos] == 0 { self.pos += 1; None } else { Some(Box::new(self.node())) }
    }
}

pub struct Diag { pub msg: String, pub loc: Loc, pub level: u8 }

/// `text` has a `<<` that may start a heredoc (`<<A`, `<<~"A"`), not one with a space after it.
fn may_have_heredoc(text: &[u8]) -> bool { text.windows(3).any(|w| w[..2] == *b"<<" && (matches!(w[2], b'~' | b'-' | b'"' | b'\'' | b'`' | b'_') || w[2].is_ascii_alphabetic() || w[2] >= 0x80)) }

/// `text` has `word`.
fn has(text: &[u8], word: &str) -> bool {
    match std::str::from_utf8(text) {
        Ok(s) => s.contains(word),
        Err(_) => text.windows(word.len()).any(|w| w == word.as_bytes()),
    }
}

/// The names of a parse (by `Cst`), in its serialization.
#[derive(Clone)]
pub struct Names { bytes: Arc<Vec<u8>>, off: usize, n: usize }

impl Names {
    pub fn len(&self) -> usize { self.n }
    pub fn is_empty(&self) -> bool { self.n == 0 }
    pub fn iter(&self) -> impl Iterator<Item = &[u8]> { (0..self.n).map(|i| &self[i]) }
}

impl std::ops::Index<usize> for Names {
    type Output = [u8];
    fn index(&self, i: usize) -> &[u8] { name_at(&self.bytes, self.off, i) }
}

fn name_at(bytes: &[u8], off: usize, i: usize) -> &[u8] {
    let mut r = Reader::new(bytes, off + i * 8);
    let (st, n) = (r.u32le() as usize, r.u32le() as usize);
    &bytes[st..st + n]
}

pub struct ParseResult {
    pub root: crate::prism_ast::Node,
    pub constants: Names,
    pub line_offsets: Arc<Vec<u32>>,
    /// `def`s of the tree were passed over (`Kind::DefNode`'s `deferred`).
    pub deferred: bool,
    /// `root` is one of those, read now (`ParseResult::read_def`).
    pub part: bool,
    pub start_line: i32,
    pub errors: Vec<Diag>,
    pub warnings: Vec<Diag>,
    pub data_loc: Option<Loc>,
    pub encoding: String,
}

impl ParseResult {
    pub fn line_of(&self, off: u32) -> u32 {
        let i = match self.line_offsets.binary_search(&off) { Ok(i) => i, Err(i) => i - 1 };
        (i as i32 + self.start_line) as u32
    }
    pub fn col_of(&self, off: u32) -> u32 {
        let i = match self.line_offsets.binary_search(&off) { Ok(i) => i, Err(i) => i - 1 };
        off - self.line_offsets[i]
    }
}

impl ParseResult {
    /// Another for `read_def`.
    pub fn share(&self) -> ParseResult { self.with(crate::prism_ast::Node { id: 0, loc: Loc::default(), flags: 0, kind: crate::prism_ast::Kind::NilNode }) }

    fn with(&self, root: crate::prism_ast::Node) -> ParseResult { ParseResult { root, constants: self.constants.clone(), line_offsets: self.line_offsets.clone(), deferred: false, part: true, start_line: self.start_line, errors: Vec::new(), warnings: Vec::new(), data_loc: self.data_loc, encoding: self.encoding.clone() } }

    /// What `read_def` needs, without the tree.
    pub fn without_root(self) -> ParseResult { ParseResult { root: crate::prism_ast::Node { id: 0, loc: Loc::default(), flags: 0, kind: crate::prism_ast::Kind::NilNode }, errors: Vec::new(), warnings: Vec::new(), ..self } }

    /// The `def` passed over at `at`, whole (but for the `def`s in it).  None: its nesting does not fit in the native
    /// stack above `floor`.
    pub fn read_def(&self, at: u32, floor: usize) -> Option<ParseResult> {
        let bytes = &self.constants.bytes;
        let mut r = Reader { defer: Defer::Inner(at as usize), ..Reader::new(bytes, at as usize) };
        if floor != 0 {
            let room = crate::vm::native_sp().saturating_sub(floor) / READ_FRAME;
            if bytes.len() / 5 >= room && crate::prism_generic::deeper_than(bytes, Some(at as usize), room) {
                return None;
            }
        }
        let root = r.node();
        Some(ParseResult { deferred: r.any, ..self.with(root) })
    }

    /// Walks the `def` passed over at `at` (`prism_generic::scan`).
    pub fn scan_def(&self, at: u32, f: &mut dyn FnMut(Seen)) { crate::prism_generic::scan(&self.constants.bytes, at as usize, f) }
}

include!("prism_opts.rs");

pub fn parse(src: &[u8], o: &ParseOpts) -> ParseResult { read_serialized(serialize(src, o), None) }

/// The most native stack `read_serialized` takes for each level of nodes (measured 512 for
/// a receiver, 704 for `and`'s left; more for slack).
/// A debug build has much larger frames (the SEGV of fiber_deep_nest in `cargo test` without --release).
const READ_FRAME: usize = if cfg!(debug_assertions) { 16384 } else { 1024 };

/// `parse`, or None when the tree is nested deeper than `read_serialized`'s recursion can go
/// in the native stack above `floor` (0: unchecked), as in a Fiber's stack.  With `defer` the bodies of `def`s
/// are passed over (docs/lazy-compile.md).
pub fn parse_within(src: &[u8], o: &ParseOpts, floor: usize, defer: bool) -> Option<ParseResult> {
    let bytes = call_within(src, o, 0, floor)?.1;
    if floor != 0 {
        let room = crate::vm::native_sp().saturating_sub(floor) / READ_FRAME;
        // A node is at least 5 bytes: a smaller tree cannot be that deep, and is not looked at.
        if bytes.len() / 5 >= room && crate::prism_generic::deeper_than(&bytes, None, room) {
            return None;
        }
    }
    Some(read_serialized(bytes, defer.then_some(src)))
}

/// pm_serialize_parse's output for `src`.
pub fn serialize(src: &[u8], o: &ParseOpts) -> Vec<u8> { call(src, o, 0).1 }

/// The error level and message prism (pm_errors_format) gives a source's errors, as CRuby's
/// pm_parse_process_error: `format` 1 plain, 2 bold, 3 color.  The source is parsed again (errors only).
pub fn format_errors(src: &[u8], o: &ParseOpts, format: i32) -> (u8, Vec<u8>, String) { format_errors_within(src, o, format, 0) }

/// `format_errors` with prism's recursion kept above `floor` (`call_within`).
pub fn format_errors_within(src: &[u8], o: &ParseOpts, format: i32, floor: usize) -> (u8, Vec<u8>, String) {
    let (lv, v) = call_within(src, o, format, floor).unwrap_or_else(|| call(src, o, format));
    // the buffer: the source encoding's name, NUL, the message
    let z = v.iter().position(|&b| b == 0).unwrap_or(0);
    (lv.max(0) as u8, v[(z + 1).min(v.len())..].to_vec(), String::from_utf8_lossy(&v[..z]).into_owned())
}

/// The tokens of pm_serialize_lex (the lexer's callback, in lexing order): (type, start, length, lex state).
pub fn lex(src: &[u8], o: &ParseOpts) -> Vec<(u32, u32, u32, u32)> {
    let v = call(src, o, -1).1;
    let mut r = Reader::new(&v, 0);
    let mut t = vec![];
    loop {
        let ty = r.varu();
        if ty == 0 { break; }
        t.push((ty, r.varu(), r.varu(), r.varu()));
    }
    t
}
/// The messages of a parse's errors, in prism's order.
pub fn error_messages(src: &[u8], o: &ParseOpts) -> Vec<String> {
    let v = serialize(src, o);
    read_prefix(&mut Reader::new(&v, 0)).errors.into_iter().map(|d| d.msg).collect()
}

/// The most native stack prism's recursion takes for a byte of source (pm_serialize_node measured
/// 80 bytes for a level of `v + v + ...`, 2 bytes; a chain prism parses without recursion has
/// at least 2 bytes a level, the others stop at PRISM_DEPTH_MAXIMUM).
const C_FRAME_PER_BYTE: usize = 128;

/// `call`, on a thread with a stack of its own when its recursion might not fit in the native
/// stack above `floor` (0: unchecked), as in a Fiber's.  None: no such thread could be made.
fn call_within(src: &[u8], o: &ParseOpts, format: i32, floor: usize) -> Option<(i8, Vec<u8>)> {
    let need = src.len() * C_FRAME_PER_BYTE + (256 << 10);
    if floor == 0 || crate::vm::native_sp().saturating_sub(floor) > need {
        return Some(call(src, o, format));
    }
    std::thread::scope(|s| {
        let t = std::thread::Builder::new().stack_size(need).spawn_scoped(s, || call(src, o, format)).ok()?;
        Some(t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
    })
}

/// `format` 0: pm_serialize_parse; -1: pm_serialize_lex; else pm_serialize_parse_errors_format.
fn call(src: &[u8], o: &ParseOpts, format: i32) -> (i8, Vec<u8>) {
    let opts = build_options(o);
    // SAFETY: prism reads `src` / `opts` and writes only the buffer it allocated, copied out before it is freed
    unsafe {
        let b = pm_buffer_new();
        let (s, n, d) = (src.as_ptr(), src.len(), opts.as_ptr() as *const c_char);
        let lv = match format { 0 => { pm_serialize_parse(b, s, n, d); 0 } -1 => { pm_serialize_lex(b, s, n, d); 0 } f => pm_serialize_parse_errors_format(b, s, n, d, f) };
        let v = std::slice::from_raw_parts(pm_buffer_value(b) as *const u8, pm_buffer_length(b)).to_vec();
        pm_buffer_free(b);
        (lv, v)
    }
}

/// What a serialization holds before its root node; `r` is left at the root.
pub struct Prefix { pub encoding: String, pub start_line: i32, pub line_offsets: Vec<u32>, pub data_loc: Option<Loc>,
    pub errors: Vec<Diag>, pub warnings: Vec<Diag>, pool_off: usize, pool_n: usize }
pub fn read_prefix(r: &mut Reader) -> Prefix {
    assert!(&r.buf[0..5] == b"PRISM", "prism: bad serialization");
    r.pos = 5;
    let _maj = r.byte(); let _min = r.byte(); let _pat = r.byte();
    let _sem = r.byte();
    let encoding = String::from_utf8_lossy(&r.string()).into_owned();
    let start_line = r.vars();
    let nl = r.varu();
    let line_offsets: Vec<u32> = (0..nl).map(|_| r.varu()).collect();
    let nc = r.varu();
    for _ in 0..nc { r.byte(); r.loc(); }
    let na = r.varu();
    for _ in 0..na { r.varu(); let k = r.varu(); for _ in 0..k { r.varu(); } }
    let nm = r.varu();
    for _ in 0..nm { r.loc(); r.loc(); }
    let data_loc = r.opt_loc();
    let mut errors = vec![];
    for _ in 0..r.varu() {
        r.varu(); let msg = String::from_utf8_lossy(&r.string()).into_owned(); let loc = r.loc(); let level = r.byte();
        errors.push(Diag { msg, loc, level });
    }
    let mut warnings = vec![];
    for _ in 0..r.varu() {
        r.varu(); let msg = String::from_utf8_lossy(&r.string()).into_owned(); let loc = r.loc(); let level = r.byte();
        warnings.push(Diag { msg, loc, level });
    }
    let _continuable = r.byte();
    let pool_off = r.u32le() as usize;
    let pool_n = r.varu() as usize;
    Prefix { encoding, start_line, line_offsets, data_loc, errors, warnings, pool_off, pool_n }
}
impl Prefix {
    /// The constant pool (the names of Cst).
    pub fn names<'b>(&self, bytes: &'b [u8]) -> Vec<&'b [u8]> { (0..self.pool_n).map(|i| name_at(bytes, self.pool_off, i)).collect() }
}

/// The result of a parse from its serialization (pm_serialize_parse's output).  `defer`: the source, if the bodies of
/// `def`s are to be passed over; not if the file may call `using`, which the compiler looks for in all of it.
pub fn read_serialized(bytes: Vec<u8>, defer: Option<&[u8]>) -> ParseResult {
    let mut r = Reader::new(&bytes, 0);
    let p = read_prefix(&mut r);
    if let Some(src) = defer
        && !(has(src, "using") && names_using(src, &bytes, &p, r.pos))
    {
        r.defer = Defer::Of(src, Words { retry: has(src, "retry"), yields: has(src, "yield") && has(src, "class"), percent: has(src, "%r"), shift: has(src, "<<") });
    }
    let root = r.node();
    let deferred = r.any;
    let Prefix { encoding, start_line, line_offsets, data_loc, errors, warnings, pool_off, pool_n } = p;
    let constants = Names { bytes: Arc::new(bytes), off: pool_off, n: pool_n };
    ParseResult { root, constants, line_offsets: Arc::new(line_offsets), deferred, part: false, start_line, errors, warnings, data_loc, encoding }
}

/// The tree at `at` has a call `using`, a literal `:using` or `"using"`, or a label `using:` and a call that may be given
/// its name (`send(h.keys[0], m)`).
fn names_using(src: &[u8], bytes: &[u8], p: &Prefix, at: usize) -> bool {
    let names = p.names(bytes);
    let named = |word: &[u8]| names.iter().position(|n| *n == word).map(|i| i as Cst);
    let using = named(b"using");
    let sends = [named(b"send"), named(b"__send__"), named(b"public_send"), named(b"method")];
    let (mut found, mut label, mut send) = (false, false, false);
    // 1: after the name of a `send`, whose arguments come next; 2: its first argument comes next.
    let mut args = 0;
    crate::prism_generic::scan(bytes, at, &mut |n| match n {
        Seen::Call(name) => {
            found |= Some(name) == using;
            args = sends.contains(&Some(name)) as u8;
        }
        Seen::Node(t, loc, _, text) => {
            use crate::prism_ast::{T_ARGUMENTS, T_STRING, T_SYMBOL};
            if text == b"using" {
                let is_label = t == T_SYMBOL && src.get((loc.start + loc.len).saturating_sub(1) as usize) == Some(&b':');
                found |= !is_label;
                label |= is_label;
            }
            // (a literal is what it says)
            send |= args == 2 && t != T_SYMBOL && t != T_STRING;
            args = if args == 1 && t == T_ARGUMENTS { 2 } else { 0 };
        }
    });
    found || label && send
}
