//! What the VM and the builtins share of Strings with an encoding (docs/encoding.md): reading
//! one with its tag, making one, putting two together, names (Symbols) of Strings.

use crate::enc::{self, CR_ASCII, CR_BROKEN, CR_UNKNOWN, CR_VALID, Enc, Str, Tag};
use crate::heap::Heap;
use crate::insn::{Sym, intern, intern_raw};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Result, Vm, err};

impl Vm<'_> {
    /// The bytes of String `v` with its encoding.
    #[inline]
    pub(crate) fn str(&self, v: Value) -> Option<Str<'_>> { self.heap.str(v) }

    /// The receiver of a method of String.
    #[inline]
    pub(crate) fn recv_str(&self, a: &Args) -> Str<'_> { self.heap.str(self.recv(a)).expect("a String") }

    /// A String with a copy of `bytes` (which are not the heap's).
    #[inline]
    pub(crate) fn new_string_tagged(&mut self, class: ClassId, bytes: &[u8], tag: Tag) -> Value {
        if self.heap.due(Heap::string_bytes(bytes.len())) {
            self.collect(class, &mut ());
        }
        self.heap.new_string_tagged(class, bytes, tag)
    }

    /// A String of the encoding `e`.
    pub(crate) fn new_str(&mut self, bytes: Vec<u8>, e: Enc) -> Value { self.new_string_tagged(ClassId::STRING, &bytes, Tag::new(e, CR_UNKNOWN)) }

    /// A US-ASCII String of an ASCII text.
    pub(crate) fn new_ascii(&mut self, bytes: impl AsRef<[u8]>) -> Value {
        debug_assert!(bytes.as_ref().is_ascii());
        self.new_string_tagged(ClassId::STRING, bytes.as_ref(), Tag::ASCII)
    }

    /// The text `s` as `inspect` and the names of things give it: US-ASCII if it is ASCII.
    pub(crate) fn new_text(&mut self, s: String) -> Value {
        let tag = if s.is_ascii() { Tag::ASCII } else { Tag::new(Enc::UTF8, CR_VALID) };
        self.new_string_tagged(ClassId::STRING, s.as_bytes(), tag)
    }

    /// A text made by a format in C (`rb_sprintf`): BINARY if it is ASCII, as CRuby's.
    pub(crate) fn new_formatted(&mut self, s: String) -> Value {
        let tag = if s.is_ascii() { Tag::new(Enc::BINARY, CR_ASCII) } else { Tag::new(Enc::UTF8, CR_VALID) };
        self.new_string_tagged(ClassId::STRING, s.as_bytes(), tag)
    }

    /// The String of Symbol `s`.
    pub(crate) fn symbol_string(&mut self, s: Sym) -> Value {
        match s.raw() {
            Some((b, e)) => self.new_str(b, e),
            None => self.new_text(s.name()),
        }
    }

    /// Encoding::`name`, an exception class: encoding.rb is loaded for it.
    #[cold]
    #[inline(never)]
    pub(crate) fn encoding_class(&mut self, name: &str, top: usize) -> Result<ClassId> {
        crate::builtins::load_encoding(self, top)?;
        let e = self.encoding.expect("made by make_lazy_classes");
        match self.classes[e.0 as usize].constants.get(&intern(name)).map(|v| v.kind()) {
            Some(Kind::Class(c)) => Ok(c),
            _ => err(ClassId::NAME_ERROR, format!("uninitialized constant Encoding::{name}")),
        }
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn incompatible<T>(&mut self, x: Enc, y: Enc, top: usize) -> Result<T> {
        let c = self.encoding_class("CompatibilityError", top)?;
        err(c, format!("incompatible character encodings: {} and {}", x.shown(), y.shown()))
    }

    /// The encoding of the Strings `x` and `y` together, or a CompatibilityError (`rb_enc_check`).
    /// A GC point if it raises only.
    #[inline]
    pub(crate) fn enc_check(&mut self, x: Value, y: Value, top: usize) -> Result<Enc> {
        let (s, t) = (self.heap.str(x).expect("a String"), self.heap.str(y).expect("a String"));
        if s.tag.same_enc(t.tag) {
            return Ok(s.enc());
        }
        match enc::compatible(s, t) {
            Some(e) => Ok(e),
            None => {
                let (x, y) = (s.enc(), t.enc());
                self.incompatible(x, y, top)
            }
        }
    }

    /// `to << from`, both Strings: a CompatibilityError if they do not go together.
    pub(crate) fn string_concat(&mut self, to: Value, from: Value, top: usize) -> Result<()> {
        let (s, t) = (self.heap.str(to).expect("a String"), self.heap.str(from).expect("a String"));
        match enc::append_tag(s, t) {
            Some(tag) => {
                self.heap.string_append(to, from, tag);
                Ok(())
            }
            None => {
                let (x, y) = (s.enc(), t.enc());
                self.incompatible(x, y, top)
            }
        }
    }

    /// The EncodingError of the broken String `v` as a name.
    #[cold]
    #[inline(never)]
    pub(crate) fn broken_name<T>(&mut self, v: Value) -> Result<T> {
        let res = self.inspect_enc();
        let s = self.heap.str(v).expect("a String");
        let msg = format!("invalid symbol in encoding {} :{}", s.enc().name(), crate::builtins::string_inspect(s, res));
        self.make_lazy_classes();
        let c = self.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("EncodingError")).map(|v| v.kind());
        err(if let Some(Kind::Class(c)) = c { c } else { ClassId::STANDARD_ERROR }, msg)
    }

    /// `v` as a name (`String#to_sym`): an EncodingError if it is broken.
    pub(crate) fn intern_string(&mut self, v: Value) -> Result<Sym> {
        let s = self.heap.str(v).expect("a String");
        if s.is_ascii() || s.b.is_empty() {
            return Ok(intern(std::str::from_utf8(s.b).expect("ASCII bytes")));
        }
        if s.is_broken() && s.enc() != Enc::US_ASCII {
            return self.broken_name(v);
        }
        Ok(match std::str::from_utf8(s.b) {
            Ok(t) if s.enc() == Enc::UTF8 => intern(t),
            _ => intern_raw(s.b, s.enc()),
        })
    }

    /// What `inspect` and the names of files are in, unless `Encoding.default_external=` said otherwise.
    #[inline]
    pub(crate) fn default_external(&mut self) -> Enc {
        *self.default_external.get_or_insert_with(locale_encoding)
    }

    /// The encoding of what `inspect` gives.
    pub(crate) fn inspect_enc(&mut self) -> Enc {
        let e = self.default_internal.unwrap_or_else(|| self.default_external());
        if e.ascii_compat() { e } else { Enc::US_ASCII }
    }

    /// The characters of String `v`; what is learnt of its bytes stays in its header.
    #[inline(always)]
    pub(crate) fn str_size(&self, v: Value) -> usize {
        let s = self.heap.str(v).expect("a String");
        if s.tag.ascii() { s.b.len() } else { self.count_chars(v) }
    }

    #[inline(never)]
    fn count_chars(&self, v: Value) -> usize {
        let s = self.heap.str(v).expect("a String");
        if s.enc().single() {
            return s.b.len();
        }
        match self.heap.coderange(v) {
            CR_ASCII => s.b.len(),
            // (each character has one byte that is no continuation)
            // (counted in bytes, 255 at a time: a loop the compiler makes of vectors)
            CR_VALID if s.enc() == Enc::UTF8 => s.b.chunks(255).map(|c| c.iter().map(|b| (*b as i8 >= -0x40) as u8).sum::<u8>() as usize).sum(),
            _ => s.enc().count(s.b),
        }
    }

    /// A String from outside (a file, the environment, a command).
    pub(crate) fn new_external_string(&mut self, bytes: Vec<u8>) -> Value {
        let e = self.default_external();
        self.new_str(bytes, e)
    }
}

/// `s` as a Rust text; the bytes that are none as `\xNN`.
pub(crate) fn text(s: Str) -> String {
    match std::str::from_utf8(s.b) {
        Ok(t) if s.enc() == Enc::UTF8 || t.is_ascii() => t.to_string(),
        _ => {
            let mut out = String::new();
            for c in s.b.utf8_chunks() {
                out.push_str(c.valid());
                c.invalid().iter().for_each(|b| out.push_str(&format!("\\x{b:02X}")));
            }
            out
        }
    }
}

/// The encoding of the locale (`nl_langinfo(CODESET)`), from the variables that set it.
fn locale_encoding() -> Enc {
    let v = ["LC_ALL", "LC_CTYPE", "LANG"].iter().find_map(|n| std::env::var(n).ok().filter(|v| !v.is_empty())).unwrap_or_default();
    match v.split_once('.') {
        Some((_, cs)) => {
            let cs = cs.split('@').next().unwrap_or("");
            if cs.eq_ignore_ascii_case("utf8") { Enc::UTF8 } else { Enc::find(cs.as_bytes()).unwrap_or(Enc::US_ASCII) }
        }
        None => Enc::US_ASCII,
    }
}

/// Bytes made of the pieces of several Strings, with the encoding they come to (`<<` from an
/// empty String, but for the first piece, whose encoding it takes).
pub(crate) struct Builder {
    pub b: Vec<u8>,
    pub tag: Tag,
}

impl Builder {
    pub fn new(e: Enc) -> Builder { Builder { b: Vec::new(), tag: Tag::new(e, if e.ascii_compat() { CR_ASCII } else { CR_UNKNOWN }) } }
    pub fn str(&self) -> Str<'_> { Str { b: &self.b, tag: self.tag } }

    /// Appends `s`; the two encodings if they do not go together.
    pub fn push(&mut self, s: Str) -> std::result::Result<(), (Enc, Enc)> {
        let Some(tag) = enc::append_tag(self.str(), s) else { return Err((self.tag.enc(), s.enc())) };
        self.b.extend_from_slice(s.b);
        self.tag = tag;
        Ok(())
    }

    /// Appends ASCII text.
    pub fn ascii(&mut self, s: &str) {
        debug_assert!(s.is_ascii());
        self.b.extend_from_slice(s.as_bytes());
    }

    pub fn finish(self, vm: &mut Vm) -> Value {
        // (the bytes of an ASCII text between them are no characters in UTF-16)
        let tag = if self.tag.cr() == CR_BROKEN || !self.tag.enc().ascii_compat() { Tag::new(self.tag.enc(), CR_UNKNOWN) } else { self.tag };
        vm.new_string_tagged(ClassId::STRING, &self.b, tag)
    }
}
