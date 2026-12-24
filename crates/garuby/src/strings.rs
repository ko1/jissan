//! String's methods that look at characters, in the String's encoding (docs/encoding.md):
//! pieces (`chars`, `lines`, `split`), searches, `tr` and its family, `succ`, padding.  A piece is
//! a byte range of the receiver, or of a copy of it where a block may change it.

use crate::builtins::{enumerator, int_at, keyword_arg, keyword_args, num2long, str_value_at};
use crate::enc::{self, CR_ASCII, CR_UNKNOWN, Ch, Enc, NoChar, RAW, Str, Tag, uni};
use crate::value::{ClassId, Value};
use crate::vm::{Args, NO_BLOCK, Result, Vm, err};
use crate::vm_str::Builder;

/// The bytes of a String and its tag, copied out of the heap.
#[derive(Clone)]
pub(crate) struct Own {
    pub b: Vec<u8>,
    pub tag: Tag,
}

impl Own {
    pub fn str(&self) -> Str<'_> { Str { b: &self.b, tag: self.tag } }
}

/// The String `v`, copied.
pub(crate) fn own(vm: &Vm, v: Value) -> Own {
    let s = vm.str(v).expect("a String");
    Own { b: s.b.to_vec(), tag: s.tag }
}

/// Argument `i`, a String or what its `to_str` gives, copied.
pub(crate) fn own_arg(vm: &mut Vm, a: &Args, i: usize) -> Result<Own> {
    let v = str_value_at(vm, a, i)?;
    Ok(own(vm, v))
}

/// The encoding of `x` and `y` together, or the CompatibilityError.
pub(crate) fn check(vm: &mut Vm, x: Str, y: Str, top: usize) -> Result<Enc> {
    match enc::compatible(x, y) {
        Some(e) => Ok(e),
        None => vm.incompatible(x.enc(), y.enc(), top),
    }
}

/// `check` of the receiver and `y`.
fn check_recv(vm: &mut Vm, a: &Args, y: Str) -> Result<Enc> {
    let s = vm.recv_str(a);
    let x = s.enc();
    match enc::compatible(s, y) {
        Some(e) => Ok(e),
        None => vm.incompatible(x, y.enc(), a.top()),
    }
}

pub(crate) fn broken<T>(e: Enc) -> Result<T> { err(ClassId::ARGUMENT_ERROR, format!("invalid byte sequence in {}", e.name())) }

/// The characters of `s` read as `e`; an ArgumentError at a broken one (`rb_enc_codepoint_len`).
fn codes(s: &[u8], e: Enc) -> Result<Vec<Ch>> {
    let v: Vec<Ch> = e.chars(s).collect();
    if v.iter().any(|c| c & RAW != 0) { broken(e) } else { Ok(v) }
}

/// The String is read by bytes (`single_byte_optimizable`): a US-ASCII one even if it is broken.
fn by_bytes(s: Str) -> bool { s.enc().single() || s.is_ascii() }

pub fn define(vm: &mut Vm) {
    let string = ClassId::STRING;
    vm.def(string, "lines", -1, |vm, a| {
        if a.blk != NO_BLOCK {
            return each_line(vm, a);
        }
        let (ps, chars) = lines(vm, &a)?;
        Ok(pieces_array(vm, &a, ps, chars))
    });
    vm.def(string, "each_line", -1, each_line);
    vm.def(string, "chars", 0, |vm, a| {
        let ps = char_spans(vm.recv_str(&a));
        if a.blk != NO_BLOCK {
            return each_piece(vm, &a, ps, true);
        }
        Ok(pieces_array(vm, &a, ps, true))
    });
    vm.def(string, "each_char", 0, |vm, a| {
        if a.blk == NO_BLOCK {
            return enumerator(vm, &a, "each_char", Value::symbol(crate::insn::SIZE));
        }
        let ps = char_spans(vm.recv_str(&a));
        each_piece(vm, &a, ps, true)
    });
    for name in ["succ", "next"] {
        vm.def(string, name, 0, |vm, a| {
            let s = vm.recv_str(&a);
            let (b, e) = (succ_bytes(s.b, s.enc()), s.enc());
            Ok(vm.new_str(b, e))
        });
    }
    for name in ["succ!", "next!"] {
        vm.def(string, name, 0, |vm, a| {
            let r = vm.recv_mut(&a)?;
            let s = vm.recv_str(&a);
            let b = succ_bytes(s.b, s.enc());
            vm.with_string(r, |x| x.set(b));
            Ok(r)
        });
    }
    vm.def(string, "clear", 0, |vm, a| {
        let r = vm.recv_mut(&a)?;
        let e = vm.heap.tag(r).enc();
        set(vm, r, Vec::new(), Tag::new(e, if e.ascii_compat() { CR_ASCII } else { CR_UNKNOWN }));
        Ok(r)
    });
    vm.def(string, "replace", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let o = own_arg(vm, &a, 0)?;
        let s = vm.recv_mut(&a)?;
        set(vm, s, o.b, o.tag);
        Ok(s)
    });
    vm.def(string, "b", 0, |vm, a| {
        let s = vm.recv(&a);
        let n = vm.recv_str(&a).b.len();
        let tag = vm.heap.tag(s);
        let r = vm.new_string_part(ClassId::STRING, s, 0, n, true);
        vm.heap.set_tag(r, Tag::new(Enc::BINARY, if tag.ascii() { CR_ASCII } else { CR_UNKNOWN }));
        Ok(r)
    });
    vm.def(string, "ascii_only?", 0, |vm, a| Ok(Value::bool(vm.recv_str(&a).is_ascii())));
    vm.def(string, "valid_encoding?", 0, |vm, a| Ok(Value::bool(vm.heap.coderange(vm.recv(&a)) != enc::CR_BROKEN)));
    // chomp / chop and the whitespace strips (no character-selector arguments yet).  Nothing is frozen here.
    vm.def(string, "chomp", -1, |vm, a| edit(vm, &a, false, Edit::Chomp));
    vm.def(string, "chomp!", -1, |vm, a| edit(vm, &a, true, Edit::Chomp));
    vm.def(string, "chop", 0, |vm, a| edit(vm, &a, false, Edit::Chop));
    vm.def(string, "chop!", 0, |vm, a| edit(vm, &a, true, Edit::Chop));
    vm.def(string, "strip", -1, |vm, a| edit(vm, &a, false, Edit::Strip(true, true)));
    vm.def(string, "strip!", -1, |vm, a| edit(vm, &a, true, Edit::Strip(true, true)));
    vm.def(string, "lstrip", -1, |vm, a| edit(vm, &a, false, Edit::Strip(true, false)));
    vm.def(string, "lstrip!", -1, |vm, a| edit(vm, &a, true, Edit::Strip(true, false)));
    vm.def(string, "rstrip", -1, |vm, a| edit(vm, &a, false, Edit::Strip(false, true)));
    vm.def(string, "rstrip!", -1, |vm, a| edit(vm, &a, true, Edit::Strip(false, true)));
    vm.def(string, "reverse", 0, |vm, a| {
        let s = vm.recv_str(&a);
        let (b, tag) = (reversed(s), if s.tag.valid() { s.tag } else { Tag::new(s.enc(), CR_UNKNOWN) });
        Ok(vm.new_string_tagged(ClassId::STRING, &b, tag))
    });
    vm.def(string, "include?", 1, |vm, a| {
        let o = str_value_at(vm, &a, 0)?;
        Ok(Value::bool(find(vm, vm.recv(&a), o, 0, a.top())?.is_some()))
    });
    vm.def(string, "start_with?", -1, |vm, a| {
        for i in 0..a.argc {
            let hit = match crate::regexp_stub::start_with(vm, &a, i)? {
                Some(hit) => hit,
                None => {
                    let o = str_value_at(vm, &a, i)?;
                    let e = vm.enc_check(vm.recv(&a), o, a.top())?;
                    let (s, o) = (vm.recv_str(&a).b, vm.str(o).unwrap().b);
                    s.starts_with(o) && e.ends_at(s, o.len())
                }
            };
            if hit {
                return Ok(Value::TRUE);
            }
        }
        Ok(Value::FALSE)
    });
    vm.def(string, "end_with?", -1, |vm, a| {
        for i in 0..a.argc {
            let o = str_value_at(vm, &a, i)?;
            let e = vm.enc_check(vm.recv(&a), o, a.top())?;
            let (s, o) = (vm.recv_str(&a).b, vm.str(o).unwrap().b);
            if o.is_empty() || s.ends_with(o) && e.head(s, s.len() - o.len()) == s.len() - o.len() {
                return Ok(Value::TRUE);
            }
        }
        Ok(Value::FALSE)
    });
    vm.def(string, "ljust", -1, |vm, a| pad(vm, &a, false, true));
    vm.def(string, "rjust", -1, |vm, a| pad(vm, &a, true, false));
    vm.def(string, "center", -1, |vm, a| pad(vm, &a, true, true));
    vm.def(string, "split", -1, split);
    vm.def(string, "tr", 2, |vm, a| bang(vm, &a, false, |vm, a| tr(vm, a, false)));
    vm.def(string, "tr!", 2, |vm, a| bang(vm, &a, true, |vm, a| tr(vm, a, false)));
    vm.def(string, "tr_s", 2, |vm, a| bang(vm, &a, false, |vm, a| tr(vm, a, true)));
    vm.def(string, "tr_s!", 2, |vm, a| bang(vm, &a, true, |vm, a| tr(vm, a, true)));
    vm.def(string, "delete", -1, |vm, a| bang(vm, &a, false, |vm, a| delete(vm, a, None)));
    vm.def(string, "delete!", -1, |vm, a| bang(vm, &a, true, |vm, a| delete(vm, a, None)));
    vm.def(string, "squeeze", -1, |vm, a| bang(vm, &a, false, squeeze));
    vm.def(string, "squeeze!", -1, |vm, a| bang(vm, &a, true, squeeze));
    vm.def(string, "count", -1, count);
    natives(vm);
}

/// What the String methods in Ruby (ext.rb) are made of.
fn natives(vm: &mut Vm) {
    let string = ClassId::STRING;
    // The byte where `sub` is, first at or after `from`, or last starting at or before it.
    vm.def_private(string, "__bindex", 2, |vm, a| {
        let from = num2long(vm, &a, 1)?.max(0) as usize;
        let r = find(vm, vm.recv(&a), vm.arg(&a, 0), from, a.top())?;
        Ok(r.map_or(Value::NIL, |i| Value::fixnum(i as i64).unwrap()))
    });
    vm.def_private(string, "__brindex", 2, |vm, a| {
        let from = num2long(vm, &a, 1)?.max(0) as usize;
        let e = vm.enc_check(vm.recv(&a), vm.arg(&a, 0), a.top())?;
        if vm.heap.coderange(vm.arg(&a, 0)) == enc::CR_BROKEN {
            return Ok(Value::NIL);
        }
        let (s, o) = (vm.recv_str(&a).b, vm.str(vm.arg(&a, 0)).unwrap().b);
        let Some(last) = s.len().checked_sub(o.len()) else { return Ok(Value::NIL) };
        let at = (0..=from.min(last)).rev().find(|&i| s[i..].starts_with(o) && e.head(s, i) == i);
        Ok(at.map_or(Value::NIL, |i| Value::fixnum(i as i64).unwrap()))
    });
    // The characters [i, i + n) become `val`; the result has the encoding of both.
    vm.def_private(string, "__splice", 3, |vm, a| {
        let (i, n) = (num2long(vm, &a, 0)?.max(0) as usize, num2long(vm, &a, 1)?.max(0) as usize);
        let val = str_value_at(vm, &a, 2)?;
        let r = vm.recv_mut(&a)?;
        let e = vm.enc_check(r, val, a.top())?;
        let (from, to) = char_span(vm.recv_str(&a), i, n);
        let val = own(vm, val);
        splice(vm, r, from..to, val, e);
        Ok(r)
    });
    vm.def_private(string, "__ord", 0, |vm, a| {
        let s = vm.recv_str(&a);
        match s.enc().char_at(s.b) {
            Some((c, _)) if c & RAW == 0 => Ok(Value::fixnum(c as i64).unwrap()),
            _ => broken(s.enc()),
        }
    });
    // The codepoints of the receiver.
    vm.def_private(string, "__codepoints", 0, |vm, a| {
        let s = vm.recv_str(&a);
        let c = if by_bytes(s) { s.b.iter().map(|b| *b as Ch).collect() } else { codes(s.b, s.enc())? };
        Ok(vm.new_array(c.into_iter().map(|c| Value::fixnum(c as i64).unwrap()).collect()))
    });
    // `bytesplice(i, n, s, from, len)`, all checked; whether byte `i` is at a character: `__at_char?`.
    vm.def_private(string, "__bsplice", 5, |vm, a| {
        let (i, n, from, len) = (num2long(vm, &a, 0)?, num2long(vm, &a, 1)?, num2long(vm, &a, 3)?, num2long(vm, &a, 4)?);
        let val = str_value_at(vm, &a, 2)?;
        let r = vm.recv_mut(&a)?;
        // (the encoding is of the whole `s`)
        let e = vm.enc_check(r, val, a.top())?;
        let o = vm.str(val).expect("a String");
        let part = (from.max(0) as usize).min(o.b.len())..(from.max(0) as usize).saturating_add(len.max(0) as usize).min(o.b.len());
        let part = Own { b: o.b[part].to_vec(), tag: if from == 0 && len as usize == o.b.len() { o.tag } else { o.tag.part() } };
        let s = vm.recv_str(&a);
        let (from, to) = (i as usize, i.saturating_add(n) as usize);
        if i < 0 || n < 0 || to > s.b.len() || !by_bytes(s) && [from, to].iter().any(|&x| s.enc().head(s.b, x) != x) {
            return err(ClassId::INDEX_ERROR, format!("index {i} out of string"));
        }
        splice(vm, r, from..to, part, e);
        Ok(r)
    });
    vm.def_private(string, "__at_char?", 1, |vm, a| {
        let (s, i) = (vm.recv_str(&a), vm.arg(&a, 0).as_fixnum() as usize);
        Ok(Value::bool(by_bytes(s) || s.enc().head(s.b, i) == i))
    });
    // The clusters of `each_grapheme_cluster`.
    vm.def(string, "grapheme_clusters", 0, |vm, a| {
        let ps = clusters(vm.recv_str(&a));
        if a.blk != NO_BLOCK {
            return each_piece(vm, &a, ps, true);
        }
        Ok(pieces_array(vm, &a, ps, true))
    });
    vm.def(string, "dump", 0, |vm, a| {
        let s = vm.recv_str(&a);
        let e = s.enc();
        let text = dump(s);
        let e = if e.ascii_compat() { e } else { Enc::BINARY };
        Ok(vm.new_string_tagged(ClassId::STRING, text.as_bytes(), Tag::new(e, CR_ASCII)))
    });
    // The character at byte `pos` of the receiver, or the byte that is of none (strscan.rb).
    vm.def_private(string, "__piece", 1, |vm, a| {
        let pos = num2long(vm, &a, 0)?;
        let s = vm.recv_str(&a);
        let Some(rest) = usize::try_from(pos).ok().and_then(|p| s.b.get(p..)).filter(|r| !r.is_empty()) else { return Ok(Value::NIL) };
        let (from, n) = (pos as usize, s.enc().step(rest));
        Ok(vm.new_string_part(ClassId::STRING, vm.recv(&a), from, from + n, false))
    });
    // The MatchData of the whole receiver, which may be broken (strscan.rb).
    vm.def_private(string, "__whole_match", 0, |vm, a| Ok(crate::regexp_stub::whole_match(vm, &a)));
    // The bytes of `s` at byte `pos` of the receiver, whatever the two encodings (an IO's write).
    vm.def_private(string, "__bput", 2, |vm, a| {
        let pos = num2long(vm, &a, 0)?;
        if pos > crate::array::MAX_ALLOC_ELEMS {
            return err(ClassId::ARGUMENT_ERROR, "string size too big");
        }
        let pos = pos.max(0) as usize;
        let r = vm.recv_mut(&a)?;
        let s = vm.str(vm.arg(&a, 1)).expect("a String").b.to_vec();
        vm.with_string(r, |b| {
            if b.len() < pos {
                b.resize(pos, 0);
            }
            let end = (pos + s.len()).min(b.len());
            b.gap(pos..end, s.len()).copy_from_slice(&s);
        });
        Ok(r)
    });
    // The receiver, a number to read (`rb_must_asciicompat`).
    vm.def_private(string, "__number", 0, |vm, a| {
        must_ascii(vm, vm.recv(&a), a.top())?;
        Ok(vm.recv(&a))
    });
    // `x.inspect` as a message has it (`rb_inspect`).
    vm.def_private(ClassId::KERNEL, "__inspected", 1, |vm, a| crate::builtins::rb_inspect(vm, vm.arg(&a, 0), a.top()));
    // A text made by an interpolation, in US-ASCII as CRuby's formatted ones (`Time#to_s`).
    vm.def_private(ClassId::KERNEL, "__ascii", 1, |vm, a| {
        let s = vm.arg(&a, 0);
        if vm.str(s).is_some_and(|s| s.is_ascii()) {
            vm.heap.set_tag(s, Tag::ASCII);
        }
        Ok(s)
    });
    // A String of the byte `c` in the receiver's encoding.
    vm.def_private(string, "__byte", 1, |vm, a| {
        let e = vm.recv_str(&a).enc();
        Ok(vm.new_str(vec![vm.arg(&a, 0).as_fixnum() as u8], e))
    });
    // How many bytes `delete_prefix` / `delete_suffix` take off.
    vm.def_private(string, "__prefix", 1, |vm, a| {
        let p = own_arg(vm, &a, 0)?;
        let s = vm.recv_str(&a);
        let (bad, mut e) = (p.str().is_broken(), s.enc());
        if !bad || !e.ascii_compat() || !p.tag.enc().ascii_compat() {
            e = check_recv(vm, &a, p.str())?;
        }
        let s = vm.recv_str(&a);
        let n = p.b.len();
        let hit = s.b.starts_with(&p.b) && (!bad || s.is_broken() && e.ends_at(s.b, n));
        Ok(Value::fixnum(if hit { n as i64 } else { 0 }).unwrap())
    });
    vm.def_private(string, "__suffix", 1, |vm, a| {
        let p = own_arg(vm, &a, 0)?;
        if p.str().is_broken() {
            return Ok(Value::fixnum(0).unwrap());
        }
        let e = check_recv(vm, &a, p.str())?;
        let (s, n) = (vm.recv_str(&a).b, p.b.len());
        let hit = s.ends_with(&p.b) && e.head(s, s.len() - n) == s.len() - n;
        Ok(Value::fixnum(if hit { n as i64 } else { 0 }).unwrap())
    });
    vm.def_private(string, "__casecmp", 1, |vm, a| {
        let (x, y) = (vm.recv_str(&a), vm.str(vm.arg(&a, 0)).expect("a String"));
        let Some(e) = enc::compatible(x, y) else { return Ok(Value::NIL) };
        // (an ASCII character's number, and the bytes of another)
        let fold = |c: &[u8]| match e.char_at(c) {
            Some((c, _)) if c < 0x80 => (c as u8).to_ascii_lowercase() as i32,
            _ => -1,
        };
        let (mut p, mut q) = (e.pieces(x.b), e.pieces(y.b));
        let o = loop {
            match (p.next(), q.next()) {
                (None, None) => break 0,
                (None, _) => break -1,
                (_, None) => break 1,
                (Some(c), Some(d)) => {
                    let (i, k) = (fold(c), fold(d));
                    let n = c.len().min(d.len());
                    let o = if i >= 0 && k >= 0 { i.cmp(&k) } else { c[..n].cmp(&d[..n]).then(c.len().cmp(&d.len())) };
                    if o.is_ne() {
                        break o as i64;
                    }
                }
            }
        };
        Ok(Value::fixnum(o).unwrap())
    });
}

/// The bytes `at` of String `s`, cut between characters, become `val`'s, and its encoding `e`.
fn splice(vm: &mut Vm, s: Value, at: std::ops::Range<usize>, val: Own, e: Enc) {
    // (known of both: it stays known, or a loop of `s[i] = x` would count all of `s` each time)
    let cr = match (vm.heap.tag(s), val.tag) {
        (x, y) if x.valid() && y.valid() => x.cr() & y.cr(),
        _ => CR_UNKNOWN,
    };
    vm.with_string(s, |b| b.gap(at, val.b.len()).copy_from_slice(&val.b));
    vm.heap.set_tag(s, Tag::new(e, cr));
}

/// A CompatibilityError if the encoding of String `s` is not ASCII compatible.
pub(crate) fn must_ascii(vm: &mut Vm, s: Value, top: usize) -> Result<()> {
    let e = vm.str(s).expect("a String").enc();
    if e.ascii_compat() {
        return Ok(());
    }
    let c = vm.encoding_class("CompatibilityError", top)?;
    err(c, format!("ASCII incompatible encoding: {}", e.name()))
}

/// `s`'s bytes and tag become these.
pub(crate) fn set(vm: &mut Vm, s: Value, b: Vec<u8>, tag: Tag) {
    vm.with_string(s, |x| x.set(b));
    vm.heap.set_tag(s, tag);
}

/// The first byte at or after `from` where `sub` is in `s`, at a character (`rb_strseq_index`).
/// Never if `sub` is broken.
fn find(vm: &mut Vm, s: Value, sub: Value, from: usize, top: usize) -> Result<Option<usize>> {
    let e = vm.enc_check(s, sub, top)?;
    if vm.heap.coderange(sub) == enc::CR_BROKEN {
        return Ok(None);
    }
    let (s, o) = (vm.str(s).unwrap(), vm.str(sub).unwrap());
    let single = s.tag.ascii() || e.single();
    Ok(search(s.b, o.b, from, if single { Enc::BINARY } else { e }))
}

/// The first byte at or after `from` where `o` is in `s`, at a character of `e`.
pub(crate) fn search(s: &[u8], o: &[u8], from: usize, e: Enc) -> Option<usize> {
    if from > s.len() || o.len() > s.len() - from {
        return None;
    }
    if o.is_empty() {
        return Some(from);
    }
    let last = s.len() - o.len();
    let mut i = from;
    while i <= last {
        // (the first byte by itself: most places fail there)
        i += s[i..=last].iter().position(|b| *b == o[0])?;
        if s[i..].starts_with(o) && e.head(s, i) == i {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Is `o` in `s`: the same bytes and encodings `find` takes, for `String#[]` of a String.
pub(crate) fn includes(vm: &mut Vm, s: Value, o: Value, top: usize) -> Result<bool> { Ok(find(vm, s, o, 0, top)?.is_some()) }

/// Where in the bytes of `s` the characters `start..start + n` are, as `Str::count` counts them.
pub(crate) fn char_span(s: Str, start: usize, n: usize) -> (usize, usize) {
    let (b, e) = (s.b, s.enc());
    if s.tag.ascii() || e.single() || e == Enc::UTF8 && b.is_ascii() {
        return (start.min(b.len()), start.saturating_add(n).min(b.len()));
    }
    let mut i = 0;
    let mut skip = |mut k: usize| {
        while k > 0 && i < b.len() {
            i += e.step(&b[i..]);
            k -= 1;
        }
        i
    };
    let from = skip(start);
    (from, skip(n))
}

fn char_spans(s: Str) -> Vec<(usize, usize)> {
    if s.tag.ascii() || s.enc().single() {
        return (0..s.b.len()).map(|i| (i, i + 1)).collect();
    }
    let mut at = 0;
    s.pieces().map(|p| { let from = at; at += p.len(); (from, at) }).collect()
}

/// Extended grapheme clusters (UAX 29); outside Unicode's encodings the characters.
fn clusters(s: Str) -> Vec<(usize, usize)> {
    if !s.enc().unicode() {
        return char_spans(s);
    }
    let mut out: Vec<(usize, usize)> = Vec::new();
    let (mut prev, mut state, mut at) = (None, uni::ClusterState::default(), 0);
    for p in s.pieces() {
        let c = s.enc().char_at(p).map_or(RAW, |c| c.0);
        let class = if c & RAW != 0 { 0 } else { uni::cluster_class(c as u32) };
        let joined = prev.is_some_and(|(q, k)| (q, c) == (0x0d, 0x0a) || c & RAW == 0 && q & RAW == 0 && uni::joins(k, class, state));
        match out.last_mut() {
            Some(l) if joined => l.1 = at + p.len(),
            _ => {
                out.push((at, at + p.len()));
                state = uni::ClusterState::default();
            }
        }
        state = state.next(class);
        prev = Some((c, class));
        at += p.len();
    }
    out
}

/// `String#dump`.
fn dump(s: Str) -> String {
    use std::fmt::Write;
    let e = s.enc();
    let mut out = String::from("\"");
    let mut i = 0;
    while i < s.b.len() {
        let c = s.b[i];
        if c >= 0x80 && e == Enc::UTF8 && let Some((c, n)) = e.char_at(&s.b[i..]).filter(|c| c.0 & RAW == 0) {
            if c <= 0xffff { write!(out, "\\u{c:04X}") } else { write!(out, "\\u{{{c:X}}}") }.unwrap();
            i += n;
            continue;
        }
        i += 1;
        match c {
            b'"' | b'\\' => { out.push('\\'); out.push(c as char) }
            b'#' if matches!(s.b.get(i), Some(b'{' | b'$' | b'@')) => out.push_str("\\#"),
            7..=13 | 27 => { out.push('\\'); out.push(b"abtnvfr"[if c == 27 { 0 } else { c as usize - 7 }] as char); if c == 27 { out.pop(); out.push('e') } }
            0x20..=0x7e => out.push(c as char),
            _ => write!(out, "\\x{c:02X}").unwrap(),
        }
    }
    out.push('"');
    if !e.ascii_compat() {
        write!(out, ".dup.force_encoding(\"{}\")", e.name()).unwrap();
    }
    out
}

fn reversed(s: Str) -> Vec<u8> {
    if s.is_ascii() || s.enc().single() {
        return s.b.iter().rev().copied().collect();
    }
    let mut out = Vec::with_capacity(s.b.len());
    char_spans(s).iter().rev().for_each(|&(x, y)| out.extend_from_slice(&s.b[x..y]));
    out
}

#[derive(Clone, Copy)]
enum Edit {
    Chomp,
    Chop,
    /// (left, right)
    Strip(bool, bool),
}

/// The last character before byte `to`: where it starts.
fn prev_char(s: &[u8], to: usize, e: Enc) -> usize { if to == 0 { 0 } else { e.head(s, to - 1) } }

/// `sep` is "\n" (in the encoding `e`, or in ASCII).
fn is_newline(sep: &[u8], e: Enc) -> bool { sep == b"\n" || e.min_len() > 1 && sep.len() == e.min_len() && e.char_at(sep) == Some((b'\n' as Ch, sep.len())) }

/// `smart_chomp`: the length without the last newline; a "\r" alone is one if `cr` (not for a line
/// of `lines`).
fn chomp_newline(s: &[u8], e: Enc, cr: bool) -> usize {
    let m = e.min_len();
    if m > 1 {
        if s.len() < m {
            return s.len();
        }
        let is = |at: usize, c: Ch| e.char_at(&s[at..]).is_some_and(|x| x.0 == c);
        let mut n = s.len();
        let p = e.head(s, n - m);
        if is(p, '\n' as Ch) {
            n = p;
        }
        if n >= m && (cr || n < s.len()) {
            let p = e.head(s, n - m);
            if is(p, '\r' as Ch) {
                n = p;
            }
        }
        return n;
    }
    match s {
        [.., b'\r', b'\n'] => s.len() - 2,
        [.., b'\n'] => s.len() - 1,
        [.., b'\r'] if cr => s.len() - 1,
        _ => s.len(),
    }
}

/// How many bytes of the receiver an `Edit` keeps (`[from, to)`), as CRuby's chompped_length / chopped_length / strip.
fn edit(vm: &mut Vm, a: &Args, bang: bool, how: Edit) -> Result {
    if bang {
        vm.recv_mut(a)?;
    }
    let argc = a.argc;
    if matches!(how, Edit::Strip(..)) && argc > 0 {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, "String#strip with character selectors");
    }
    if argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
    }
    // (`$/`, if the program set it)
    let rs = if matches!(how, Edit::Chomp) && argc == 0 { vm.global(crate::insn::intern("$/")) } else { Value::NIL };
    let sep: Option<Own> = match (how, argc) {
        (Edit::Chomp, 0) if vm.string_bytes(rs).is_some_and(|b| b != b"\n") => vm.str(rs).map(|s| Own { b: s.b.to_vec(), tag: s.tag }),
        (Edit::Chomp, 1) if vm.arg(a, 0) != Value::NIL => Some(own_arg(vm, a, 0)?),
        _ => None,
    };
    if let Some(sep) = sep.as_ref().filter(|p| !p.b.is_empty() && p.b != b"\n" && p.b.len() <= vm.recv_str(a).b.len()) {
        check_recv(vm, a, sep.str())?;
    }
    let s = vm.recv_str(a);
    let (b, e, single) = (s.b, s.enc(), s.tag.ascii() || s.enc().single() || s.b.is_ascii() && s.enc().ascii_compat());
    let (from, to) = match how {
        Edit::Chomp => (0, match &sep {
            None if argc == 1 => b.len(),
            None => chomp_newline(b, e, true),
            Some(sep) if sep.b.is_empty() && e.min_len() > 1 => {
                let mut n = b.len();
                loop {
                    let k = chomp_newline(&b[..n], e, false);
                    if k == n {
                        break n;
                    }
                    n = k;
                }
            }
            Some(sep) if sep.b.is_empty() => {
                // paragraph mode: every trailing "\n" or "\r\n"
                let mut n = b.len();
                while n > 0 && b[n - 1] == b'\n' {
                    n -= if n >= 2 && b[n - 2] == b'\r' { 2 } else { 1 };
                }
                n
            }
            Some(sep) if is_newline(&sep.b, e) => chomp_newline(b, e, true),
            Some(sep) if b.ends_with(&sep.b) && !sep.str().is_broken() && e.head(b, b.len() - sep.b.len()) == b.len() - sep.b.len() => b.len() - sep.b.len(),
            Some(_) => b.len(),
        }),
        Edit::Chop => (0, {
            let p = prev_char(b, b.len(), e);
            let q = prev_char(b, p, e);
            let is = |at: usize, c: Ch| e.char_at(&b[at..]).is_some_and(|x| x.0 == c);
            if p > 0 && is(p, '\n' as Ch) && is(q, '\r' as Ch) { q } else { p }
        }),
        Edit::Strip(_, true) if e == Enc::US_ASCII && s.is_broken() => {
            let c = vm.encoding_class("CompatibilityError", a.top())?;
            return err(c, format!("invalid byte sequence in {}", e.name()));
        }
        Edit::Strip(left, right) if single => {
            let ws = |c: &u8| matches!(c, b'\0' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ');
            let from = if left { b.iter().position(|c| !ws(c)).unwrap_or(b.len()) } else { 0 };
            let to = if right { b.iter().rposition(|c| !ws(c)).map_or(from, |i| i + 1).max(from) } else { b.len() };
            (from, to)
        }
        Edit::Strip(left, right) => {
            let ws = |c: Ch| matches!(c, 0 | 9..=13 | 32);
            let mut from = 0;
            while left && let Some((c, n)) = e.char_at(&b[from..]) {
                if c & RAW != 0 {
                    return broken(e);
                }
                if !ws(c) {
                    break;
                }
                from += n;
            }
            let mut to = b.len();
            if right && s.is_broken() {
                let c = vm.encoding_class("CompatibilityError", a.top())?;
                return err(c, format!("invalid byte sequence in {}", e.name()));
            }
            while right && to > from {
                let p = prev_char(b, to, e);
                if !e.char_at(&b[p..]).is_some_and(|c| ws(c.0)) {
                    break;
                }
                to = p;
            }
            (from, to)
        }
    };
    let changed = (from, to) != (0, b.len());
    let r = vm.recv(a);
    if !bang {
        return Ok(vm.new_string_part(ClassId::STRING, r, from, to, true));
    }
    if !changed {
        return Ok(Value::NIL);
    }
    let tag = vm.heap.tag(r).part();
    vm.with_string(r, |b| {
        b.truncate(to);
        b.drain(..from);
    });
    vm.heap.set_tag(r, tag);
    Ok(r)
}

/// An Array of the pieces of the receiver (`chars`: cut between characters).
fn pieces_array(vm: &mut Vm, a: &Args, ps: Vec<(usize, usize)>, chars: bool) -> Value {
    let out = vm.new_array(Vec::with_capacity(ps.len()));
    let r = vm.push_root(out);
    for (from, to) in ps {
        let x = vm.new_string_part(ClassId::STRING, vm.recv(a), from, to, chars);
        vm.with_array(vm.root(r), |o| o.push(x));
    }
    vm.pop_root()
}

/// Yields each piece as a new String, of a copy of the receiver (the block may change it); the
/// receiver.
fn each_piece(vm: &mut Vm, a: &Args, ps: Vec<(usize, usize)>, chars: bool) -> Result {
    let n = vm.recv_str(a).b.len();
    let copy = vm.new_string_part(ClassId::STRING, vm.recv(a), 0, n, true);
    let r = vm.push_root(copy);
    let mut result = Ok(());
    for (from, to) in ps {
        let x = vm.new_string_part(ClassId::STRING, vm.root(r), from, to, chars);
        if let Err(e) = vm.yield_block(a, &[x]) {
            result = Err(e);
            break;
        }
    }
    vm.pop_root();
    result.map(|()| vm.recv(a))
}

fn each_line(vm: &mut Vm, a: Args) -> Result {
    if a.blk == NO_BLOCK {
        return enumerator(vm, &a, "each_line", Value::NIL);
    }
    let (ps, chars) = lines(vm, &a)?;
    each_piece(vm, &a, ps, chars)
}

/// `lines(sep = "\n", chomp: false)`: nil as the separator is the whole string.  And whether the
/// lines end between characters: a broken separator may end in one.
fn lines(vm: &mut Vm, a: &Args) -> Result<(Vec<(usize, usize)>, bool)> {
    // An Enumerator re-sends `chomp: true` as a plain trailing Hash (it keeps no keyword flag).
    let mut a = *a;
    a.kw |= a.argc > 0 && vm.hash(vm.arg(&a, a.argc - 1)).is_some();
    let a = &a;
    let argc = keyword_args(vm, a, &["chomp"])?;
    if argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
    }
    let chomp = keyword_arg(vm, a, "chomp").truthy();
    let len = vm.recv_str(a).b.len();
    if argc == 1 && vm.arg(a, 0) == Value::NIL {
        return Ok((vec![(0, len)], true));
    }
    let sep = if argc == 0 {
        let e = vm.recv_str(a).enc();
        let mut b = Vec::new();
        if e.ascii_compat() || e.encode('\n' as u32, &mut b).is_err() {
            b = b"\n".to_vec();
        }
        Own { b, tag: Tag::new(e, CR_UNKNOWN) }
    } else if len == 0 {
        return Ok((Vec::new(), true));
    } else {
        let sep = own_arg(vm, a, 0)?;
        check_recv(vm, a, sep.str())?;
        sep
    };
    let s = vm.recv_str(a);
    if sep.b.is_empty() {
        return Ok((paragraphs(s.b, s.enc(), chomp), true));
    }
    let e = if s.tag.ascii() { Enc::BINARY } else { s.enc() };
    // (CRuby's default one in UTF-16 takes no "\r" with it)
    let newline = if argc == 0 { s.enc().min_len() == 1 } else { is_newline(&sep.b, s.enc()) };
    let mut out = Vec::new();
    let mut start = 0;
    while start < s.b.len() {
        let hit = search(s.b, &sep.b, start, e);
        let end = hit.map_or(s.b.len(), |i| i + sep.b.len());
        let line = &s.b[start..end];
        let keep = if !chomp {
            line.len()
        } else if newline {
            chomp_newline(line, s.enc(), false)
        } else if hit.is_some() {
            line.len() - sep.b.len()
        } else {
            line.len()
        };
        out.push((start, start + keep));
        start = end;
    }
    Ok((out, !sep.str().is_broken()))
}

/// The paragraphs of `s` (`lines("")`): each to the first empty line, which it keeps (not with
/// `chomp`); the empty lines after that one are skipped.
fn paragraphs(s: &[u8], e: Enc, chomp: bool) -> Vec<(usize, usize)> {
    let m = e.min_len();
    if m > 1 {
        // The same of the characters as bytes (one that is not ASCII is any other byte).
        let at: Vec<usize> = e.pieces(s).scan(0, |i, p| { let x = *i; *i += p.len(); Some(x) }).chain([s.len()]).collect();
        let t: Vec<u8> = e.pieces(s).map(|p| e.char_at(p).map_or(0xff, |(c, _)| if c < 0x80 { c as u8 } else { 0xff })).collect();
        return paragraphs(&t, Enc::BINARY, chomp).into_iter().map(|(x, y)| (at[x], at[y])).collect();
    }
    let newline = |i: usize| if s[i..].starts_with(b"\n") { 1 } else if s[i..].starts_with(b"\r\n") { 2 } else { 0 };
    let (mut out, mut start) = (Vec::new(), 0);
    while start < s.len() {
        // The newline at `i` with another one at `i + n`.
        let Some((i, n)) = (start..s.len()).map(|i| (i, newline(i))).find(|&(i, n)| n > 0 && newline(i + n) > 0) else {
            out.push((start, s.len()));
            break;
        };
        let mut end = i + n + newline(i + n);
        out.push((start, if chomp { i } else { end }));
        while newline(end) > 0 {
            end += newline(end);
        }
        start = end;
    }
    out
}

/// String#ljust / rjust / center: pad on the left, the right or both to `width` characters.
fn pad(vm: &mut Vm, a: &Args, left: bool, right: bool) -> Result {
    Vm::check_args(a, 1, 2)?;
    // (a Bignum within a long is a width too: a negative one pads nothing)
    let width = match vm.bignum_of(vm.arg(a, 0)).and_then(|b| b.to_i64()) {
        Some(w) => w,
        None => int_at(vm, a, 0)?,
    };
    let own_enc = vm.recv_str(a).enc();
    let (fill, e) = if a.argc > 1 {
        let f = own_arg(vm, a, 1)?;
        let e = check_recv(vm, a, f.str())?;
        (f, e)
    } else {
        let mut b = Vec::new();
        if own_enc.ascii_compat() || own_enc.encode(' ' as u32, &mut b).is_err() {
            b = b" ".to_vec();
        }
        (Own { b, tag: Tag::new(own_enc, if own_enc.ascii_compat() { CR_ASCII } else { CR_UNKNOWN }) }, own_enc)
    };
    let units: Vec<&[u8]> = e.pieces(&fill.b).collect();
    if units.is_empty() {
        return err(ClassId::ARGUMENT_ERROR, "zero width padding");
    }
    let n = vm.str_size(vm.recv(a));
    let s = vm.recv_str(a);
    let total = width.saturating_sub(n as i64).max(0) as usize;
    if total == 0 {
        return Ok(vm.new_string_part(ClassId::STRING, vm.recv(a), 0, s.b.len(), true));
    }
    if total > 1 << 32 {
        return err(ClassId::ARGUMENT_ERROR, "argument too big");
    }
    let (l, r) = match (left, right) {
        (true, true) => (total / 2, total - total / 2),
        (true, false) => (total, 0),
        _ => (0, total),
    };
    // The bytes of `k` characters of the padding, and many of them at once.
    let size = |k: usize| k / units.len() * fill.b.len() + units[..k % units.len()].iter().map(|u| u.len()).sum::<usize>();
    let (l, r) = (size(l), size(r));
    let block = fill.b.repeat((l.max(r).min(1 << 12) / fill.b.len()).max(1));
    let cr = if s.tag.ascii() && fill.tag.ascii() { CR_ASCII } else { CR_UNKNOWN };
    let n = l + s.b.len() + r;
    // (made in the heap: a width of 2 GB is there once)
    if vm.heap.due(crate::heap::Heap::string_bytes(n)) {
        vm.collect(ClassId::STRING, &mut ());
    }
    let recv = vm.recv(a);
    Ok(vm.heap.new_string_filled(ClassId::STRING, n, Tag::new(e, cr), |f| {
        let put = |f: &mut crate::heap::Filler, mut k: usize| {
            while k > 0 {
                let m = k.min(block.len());
                f.bytes(&block[..m]);
                k -= m;
            }
        };
        put(f, l);
        f.string(recv);
        put(f, r);
    }))
}

/// String#split without a Regexp (that is regexp_stub.rs's).
fn split(vm: &mut Vm, a: Args) -> Result {
    if a.argc > 2 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..2)", a.argc));
    }
    let lim = if a.argc > 1 { int_at(vm, &a, 1)? } else { 0 };
    let sep = if a.argc > 0 { vm.arg(&a, 0) } else { Value::NIL };
    let regexp = vm.heap.is_a(sep, crate::heap::Kind::Regexp);
    let plain = crate::regexp_stub::split_as_string(vm, sep);
    if regexp && lim != 1 && plain.is_none() {
        return crate::regexp_stub::split(vm, &a, lim);
    }
    // nil and " " split at runs of whitespace (awk); `$;` is not looked at.
    let sep = if sep == Value::NIL {
        None
    } else if regexp {
        plain
    } else {
        let Some(s) = crate::builtins::check_string_arg(vm, &a, 0)? else {
            return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Regexp)", crate::builtins::operand_name(vm, vm.arg(&a, 0))));
        };
        let s = own(vm, s);
        if lim != 1 && s.str().is_broken() {
            return broken(s.tag.enc());
        }
        (s.b != b" ").then_some(s)
    };
    if let Some(sep) = sep.as_ref().filter(|_| lim != 1) {
        let r = vm.recv(&a);
        if vm.heap.coderange(r) == enc::CR_BROKEN {
            return broken(vm.recv_str(&a).enc());
        }
        if !sep.b.is_empty() {
            check_recv(vm, &a, sep.str())?;
        }
    }
    let ps = split_spans(vm.recv_str(&a), sep.as_ref().map(|s| &s.b[..]), lim)?;
    if a.blk != NO_BLOCK { each_piece(vm, &a, ps, true) } else { Ok(pieces_array(vm, &a, ps, true)) }
}

/// rb_str_split_m without a Regexp: `sep` None is awk-style (runs of ASCII whitespace), empty is
/// by character.  `lim` > 0: at most that many pieces; 0: no trailing empty ones; < 0: all.
fn split_spans(st: Str, sep: Option<&[u8]>, lim: i64) -> Result<Vec<(usize, usize)>> {
    let s = st.b;
    if lim == 1 {
        return Ok(if s.is_empty() { Vec::new() } else { vec![(0, s.len())] });
    }
    let e = if st.is_ascii() { Enc::BINARY } else { st.enc() };
    let limited = lim > 0;
    let mut out = Vec::new();
    let (mut i, mut beg) = (1, 0);
    match sep {
        None => {
            let (mut skip, mut end, mut p) = (true, 0, 0);
            while p < s.len() {
                let (c, n) = e.char_at(&s[p..]).expect("not at the end");
                if c & RAW != 0 {
                    return broken(e);
                }
                let space = matches!(c, 9..=13 | 32);
                p += n;
                if skip {
                    if space {
                        beg = p;
                    } else {
                        end = p;
                        skip = false;
                        if limited && lim <= i {
                            break;
                        }
                    }
                } else if space {
                    out.push((beg, end));
                    skip = true;
                    beg = p;
                    i += 1;
                } else {
                    end = p;
                }
            }
        }
        Some([]) => {
            let mut p = 0;
            while p < s.len() {
                let n = e.step(&s[p..]);
                out.push((p, p + n));
                p += n;
                i += 1;
                if limited && lim <= i {
                    break;
                }
            }
            beg = p;
        }
        Some(sep) => {
            while beg < s.len()
                && let Some(at) = search(s, sep, beg, e)
            {
                out.push((beg, at));
                beg = at + sep.len();
                i += 1;
                if limited && lim <= i {
                    break;
                }
            }
        }
    }
    if !s.is_empty() && (limited || s.len() > beg || lim < 0) {
        out.push((beg.min(s.len()), s.len()));
    }
    if lim == 0 {
        while out.last().is_some_and(|p| p.0 == p.1) {
            out.pop();
        }
    }
    Ok(out)
}

// ---- tr and its family

/// A set of `tr`'s: what is before a `-` and after it, `\` quotes the next one, `^` first negates.
struct Set {
    neg: bool,
    /// (first, last), in order.
    parts: Vec<(Ch, Ch)>,
}

impl Set {
    fn parse(s: &[u8], e: Enc) -> Result<Set> { Set::parse_as(s, e, true) }

    /// `negates`: a `^` at the start does (not in a replacement).
    fn parse_as(s: &[u8], e: Enc, negates: bool) -> Result<Set> {
        // (a wrong range before a broken character is told first)
        let c: Vec<Ch> = e.chars(s).take_while(|c| c & RAW == 0).collect();
        let whole = e.chars(s).nth(c.len()).is_none();
        let neg = negates && c.len() > 1 && c[0] == '^' as Ch;
        let c = &c[neg as usize..];
        let mut parts = Vec::new();
        let mut i = 0;
        while i < c.len() {
            if c[i] == '\\' as Ch && i + 1 < c.len() {
                i += 1;
            }
            let lo = c[i];
            i += 1;
            let mut hi = lo;
            if i + 1 < c.len() && c[i] == '-' as Ch {
                hi = c[i + 1];
                i += 2;
                if lo > hi {
                    if lo < 0x80 {
                        return err(ClassId::ARGUMENT_ERROR, format!("invalid range \"{}-{}\" in string transliteration", lo as u8 as char, hi as u8 as char));
                    }
                    return err(ClassId::ARGUMENT_ERROR, "invalid range in string transliteration");
                }
            }
            parts.push((lo, hi));
        }
        if !whole {
            return broken(e);
        }
        Ok(Set { neg, parts })
    }

    /// `parse` of a replacement: what is after a broken character is not there, and `true`.
    fn parse_to_broken(s: &[u8], e: Enc) -> Result<(Set, bool)> {
        let mut n = 0;
        while n < s.len() && let Some(k) = e.precise_len(&s[n..]) {
            n += k;
        }
        Ok((Set::parse_as(&s[..n], e, false)?, n < s.len()))
    }

    fn has(&self, c: Ch) -> bool { self.parts.iter().any(|&(x, y)| x <= c && c <= y) }
    fn takes(&self, c: Ch) -> bool { self.has(c) != self.neg }

    /// Every character of it, in order: those that are one in `e`.
    fn list(&self, e: Enc) -> Vec<Ch> {
        let mut tmp = Vec::new();
        self.parts.iter().flat_map(|&(x, y)| x..=y).filter(|&c| c < 0x80 || { tmp.clear(); e.encode(c as u32, &mut tmp).is_ok() }).collect()
    }
}

/// A method and its bang form of `f`, which gives the new bytes and encoding, or None if
/// nothing changes: the bang form then gives nil.
fn bang(vm: &mut Vm, a: &Args, bang: bool, f: impl FnOnce(&mut Vm, &Args) -> Result<Option<(Vec<u8>, Tag)>>) -> Result {
    // (what is wrong with the arguments comes before a frozen receiver, and an empty one is not changed)
    let new = f(vm, a)?;
    if !bang {
        return Ok(match new {
            Some((b, tag)) => vm.new_string_tagged(ClassId::STRING, &b, tag),
            None => {
                let n = vm.recv_str(a).b.len();
                vm.new_string_part(ClassId::STRING, vm.recv(a), 0, n, true)
            }
        });
    }
    if new.is_none() && vm.recv_str(a).b.is_empty() {
        return Ok(Value::NIL);
    }
    let r = vm.recv_mut(a)?;
    let Some((b, tag)) = new else { return Ok(Value::NIL) };
    set(vm, r, b, tag);
    Ok(r)
}

/// `tr`, and `tr_s` (`squeeze`: a run of the same replacement is one).
fn tr(vm: &mut Vm, a: &Args, squeeze: bool) -> Result<Option<(Vec<u8>, Tag)>> {
    let (from, to) = (own_arg(vm, a, 0)?, own_arg(vm, a, 1)?);
    if vm.recv_str(a).b.is_empty() {
        return Ok(None);
    }
    if to.b.is_empty() {
        return delete(vm, a, Some(from));
    }
    let (e1, e2) = (check_recv(vm, a, from.str())?, check_recv(vm, a, to.str())?);
    let e = if e1 == e2 { e1 } else { check(vm, from.str(), to.str(), a.top())? };
    // (the replacement is read as far as it is needed)
    let (from, (to, cut)) = (Set::parse(&from.b, e)?, Set::parse_to_broken(&to.b, e)?);
    if cut && (from.neg || to.parts.is_empty()) {
        return broken(e);
    }
    let last = to.parts.last().expect("not empty").1;
    // A character's replacement: the last one wins when it is in `from` twice (CRuby's table).
    let mut table = [None; 256];
    let mut far = std::collections::HashMap::new();
    if from.neg {
        (0..256).for_each(|c| table[c as usize] = (!from.has(c)).then_some(last));
    } else {
        let to = to.list(e);
        let from = from.list(e);
        if cut && from.len() > to.len() {
            return broken(e);
        }
        for (k, c) in from.into_iter().enumerate() {
            let r = to.get(k).copied().unwrap_or(last);
            if c < 256 { table[c as usize] = Some(r) } else { _ = far.insert(c, r) }
        }
    }
    let s = vm.recv_str(a);
    if (squeeze || !by_bytes(s)) && s.is_broken() {
        return broken(s.enc());
    }
    let own_enc = s.enc();
    let mut out = Vec::with_capacity(s.b.len());
    let (mut changed, mut prev, mut ascii) = (false, None, e.ascii_compat());
    for c in own_enc.chars(s.b) {
        // (a byte of a broken US-ASCII String is itself)
        let c = c & !RAW;
        let r = if c < 256 { table[c as usize] } else if from.neg { (!from.has(c)).then_some(last) } else { far.get(&c).copied() };
        let put = match r {
            Some(r) => {
                changed = true;
                if squeeze && prev == Some(r) {
                    continue;
                }
                prev = Some(r);
                r
            }
            None => {
                prev = None;
                c
            }
        };
        ascii &= put < 0x80;
        if put < 0x80 && e.ascii_compat() {
            out.push(put as u8);
        } else if e.encode(put as u32, &mut out).is_err() {
            if e == Enc::US_ASCII { out.push(put as u8) } else { return err(ClassId::ARGUMENT_ERROR, format!("invalid character in {}", e.name())) }
        }
    }
    Ok(changed.then(|| (out, Tag::new(e, if ascii { CR_ASCII } else { CR_UNKNOWN }))))
}

/// The sets of the arguments, read in the encoding each has with the receiver.
fn sets(vm: &mut Vm, a: &Args, given: Option<Own>) -> Result<Vec<Set>> {
    let mut out = Vec::new();
    let one = given.is_some();
    let mut given = given;
    for i in 0..if one { 1 } else { a.argc } {
        let o = match given.take() {
            Some(o) => o,
            None => own_arg(vm, a, i)?,
        };
        let e = check_recv(vm, a, o.str())?;
        out.push(Set::parse(&o.b, e)?);
    }
    Ok(out)
}

/// Is `c` in all the sets (`squeeze` without one: every character is).
fn in_all(sets: &[Set], c: Ch) -> bool { sets.iter().all(|s| s.takes(c)) }

/// `delete`: without the characters in all of the sets (or in `given`, for `tr(x, "")`).
fn delete(vm: &mut Vm, a: &Args, given: Option<Own>) -> Result<Option<(Vec<u8>, Tag)>> {
    if vm.recv_str(a).b.is_empty() && given.is_none() && a.argc > 0 {
        return Ok(None);
    }
    if a.argc == 0 {
        return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
    }
    let sets = sets(vm, a, given)?;
    let s = vm.recv_str(a);
    filter(s, |c, _| !in_all(&sets, c))
}

fn squeeze(vm: &mut Vm, a: &Args) -> Result<Option<(Vec<u8>, Tag)>> {
    let sets = sets(vm, a, None)?;
    let s = vm.recv_str(a);
    // (US-ASCII: by bytes)
    let s = if s.enc() == Enc::US_ASCII && s.is_broken() { Str { b: s.b, tag: Tag::BINARY } } else { s };
    let e = vm.recv_str(a).enc();
    Ok(filter(s, |c, prev| prev != Some(c) || !in_all(&sets, c))?.map(|(b, tag)| (b, Tag::new(e, tag.cr()))))
}

/// The characters that `keep(c, the last one kept)` says; None if all are.
fn filter(s: Str, keep: impl Fn(Ch, Option<Ch>) -> bool) -> Result<Option<(Vec<u8>, Tag)>> {
    let e = s.enc();
    let mut out = Vec::with_capacity(s.b.len());
    let (mut i, mut prev) = (0, None);
    while let Some((c, n)) = e.char_at(&s.b[i..]) {
        if c & RAW != 0 {
            return broken(e);
        }
        if keep(c, prev) {
            out.extend_from_slice(&s.b[i..i + n]);
            prev = Some(c);
        }
        i += n;
    }
    Ok((out.len() != s.b.len()).then(|| (out, Tag::new(e, if s.tag.ascii() { CR_ASCII } else { CR_UNKNOWN }))))
}

fn count(vm: &mut Vm, a: Args) -> Result {
    if a.argc == 0 {
        return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
    }
    let sets = sets(vm, &a, None)?;
    let s = vm.recv_str(&a);
    let e = s.enc();
    let mut n = 0;
    // (one ASCII character is counted by bytes: a broken byte raises only for more)
    for c in e.chars(s.b) {
        if c & RAW != 0 {
            return broken(e);
        }
        n += in_all(&sets, c) as i64;
    }
    Ok(Value::fixnum(n).unwrap())
}

// ---- succ

#[derive(PartialEq)]
enum Near {
    NotChar,
    Found,
    Wrapped,
}

fn is_char(p: &[u8], e: Enc) -> bool { e.precise_len(p) == Some(p.len()) }

/// `enc_succ_char` (`up`) and `enc_pred_char`: the character of as many bytes after or before `p`.
fn near(p: &mut [u8], e: Enc, up: bool) -> Near {
    if e.min_len() > 1 {
        let Some((c, _)) = e.char_at(p).filter(|c| c.0 & RAW == 0) else { return Near::NotChar };
        let mut out = Vec::new();
        let c = if up { c + 1 } else { c.wrapping_sub(1) };
        return match e.encode(c as u32, &mut out) {
            Ok(()) if out.len() == p.len() => {
                p.copy_from_slice(&out);
                Near::Found
            }
            Ok(()) => Near::Wrapped,
            Err(_) => Near::NotChar,
        };
    }
    let (end, start) = if up { (0xff, 0) } else { (0, 0xff) };
    let len = p.len();
    // (a character of a wider form at the most: 2 ** 16 steps are never reached)
    loop {
        let Some(i) = p.iter().rposition(|b| *b != end) else {
            p.fill(start);
            return Near::Wrapped;
        };
        p[i + 1..].fill(start);
        p[i] = if up { p[i] + 1 } else { p[i] - 1 };
        match e.precise_len(p) {
            Some(n) if n == len => return Near::Found,
            // A shorter character is a prefix: every longer text with it is skipped.
            Some(n) => p[n..].fill(end),
            None => {
                if i + 1 < len {
                    // The longest prefix that could go on; what is after it is skipped.
                    let k = (1..len).rev().find(|&k| could_go_on(&p[..k], e)).unwrap_or(0);
                    if k + 1 < len {
                        p[k + 1..].fill(end);
                    }
                }
            }
        }
    }
}

/// More bytes could make a character of `p` (`MBCLEN_NEEDMORE`), or it is one.
fn could_go_on(p: &[u8], e: Enc) -> bool {
    let mut q = [0u8; 8];
    q[..p.len()].copy_from_slice(p);
    e.precise_len(p).is_some()
        || (1..=6 - p.len().min(5)).any(|more| {
            [0x80, 0x90, 0xa1, 0xb0, 0x30, 0x40].iter().any(|b| {
                q[p.len()..p.len() + more].fill(*b);
                e.precise_len(&q[..p.len() + more]) == Some(p.len() + more)
            })
        })
}

/// A decimal digit, or a letter, as the encoding has them.
fn ctype(c: Ch, e: Enc, digit: bool) -> bool {
    let ch = if c < 0x80 || e.unicode() { char::from_u32(c as u32) } else { None };
    ch.is_some_and(|ch| if digit { uni::digit(c as u32) } else { ch.is_alphabetic() })
}

/// `enc_succ_alnum_char`: the next letter or digit of its kind; wrapped to the first of them, and
/// `carry` is what goes before it.
fn succ_alnum(p: &mut [u8], e: Enc, carry: &mut Vec<u8>) -> Near {
    let code = |p: &[u8]| e.char_at(p).map_or(RAW, |c| c.0);
    let c = code(p);
    let digit = ctype(c, e, true);
    if !digit && !ctype(c, e, false) {
        return Near::NotChar;
    }
    let save = p.to_vec();
    // (a gap of one: U+03A2 between the Greek capitals)
    for _ in 0..2 {
        if near(p, e, true) == Near::Found && ctype(code(p), e, digit) {
            return Near::Found;
        }
    }
    p.copy_from_slice(&save);
    let mut range = 1;
    loop {
        let save = p.to_vec();
        if near(p, e, false) != Near::Found || !ctype(code(p), e, digit) {
            p.copy_from_slice(&save);
            break;
        }
        range += 1;
    }
    if range == 1 {
        return Near::NotChar;
    }
    *carry = p.to_vec();
    if digit {
        near(carry, e, true);
    }
    Near::Wrapped
}

/// String#succ (`str_succ`): the rightmost alphanumeric is incremented, carrying leftwards over the
/// other ones; with none, the last character is.
pub(crate) fn succ_bytes(s: &[u8], e: Enc) -> Vec<u8> {
    let mut b = s.to_vec();
    let n = b.len();
    let (mut last, mut carry, mut carry_at, mut near_is) = (None::<u8>, vec![1], 0, Near::Found);
    let mut to = n;
    while to > 0 {
        let at = prev_char(&b, to, e);
        to = at;
        if near_is == Near::NotChar && let Some(l) = last {
            let c = b[at];
            if l.is_ascii_alphabetic() && c.is_ascii_digit() || l.is_ascii_digit() && c.is_ascii_alphabetic() {
                break;
            }
        }
        let Some(l) = e.precise_len(&b[at..]) else { continue };
        near_is = succ_alnum(&mut b[at..at + l], e, &mut carry);
        match near_is {
            Near::NotChar => continue,
            Near::Found => return b,
            Near::Wrapped => (last, carry_at) = (Some(b[at]), at),
        }
    }
    if last.is_none() {
        let mut to = n;
        while to > 0 {
            let at = prev_char(&b, to, e);
            to = at;
            let Some(l) = e.precise_len(&b[at..]) else { continue };
            let mut tmp = b[at..at + l].to_vec();
            match near(&mut tmp, e, true) {
                Near::Found => {
                    b[at..at + l].copy_from_slice(&tmp);
                    return b;
                }
                Near::Wrapped => b[at..at + l].copy_from_slice(&tmp),
                Near::NotChar => {}
            }
            if !is_char(&b[at..at + l], e) {
                near(&mut b[at..at + l], e, true);
            }
            if !e.ascii_compat() {
                carry = b[at..at + l].to_vec();
            }
            carry_at = at;
        }
        if n == 0 {
            return b;
        }
    }
    b.splice(carry_at..carry_at, carry);
    b
}

/// The Strings of `b..e` (`b...e` when `excl`) as Range#each yields them (CRuby's
/// rb_str_upto_each), made one by one.
pub(crate) struct Upto {
    next: Option<Vec<u8>>,
    /// The one after `end`, at which it stops too.
    after: Vec<u8>,
    end: Vec<u8>,
    excl: bool,
    /// Both ends are one ASCII character.
    chars: bool,
    /// The encoding of each.
    pub enc: Enc,
}

impl Iterator for Upto {
    type Item = Vec<u8>;
    fn next(&mut self) -> Option<Vec<u8>> {
        let cur = self.next.take().filter(|c| self.chars || *c != self.after)?;
        if cur != self.end {
            let next = if self.chars { vec![cur[0] + 1] } else { succ_bytes(&cur, self.enc) };
            if !(self.excl && next == self.end) && next.len() <= self.end.len() && !next.is_empty() {
                self.next = Some(next);
            }
        }
        Some(cur)
    }
}

pub(crate) fn str_upto(vm: &mut Vm, b: Str, e: Str, excl: bool, top: usize) -> Result<Upto> {
    let both = check(vm, b, e, top)?;
    let chars = b.b.len() == 1 && e.b.len() == 1 && b.is_ascii() && e.is_ascii();
    let n = b.b.cmp(e.b);
    let none = n.is_gt() || excl && n.is_eq() || e.b.is_empty();
    Ok(Upto { next: (!none).then(|| b.b.to_vec()), after: if chars { Vec::new() } else { succ_bytes(e.b, e.enc()) }, end: e.b.to_vec(), excl, chars, enc: if chars { both } else { b.enc() } })
}

/// The bytes of the codepoint `c` in `e`, or the RangeError (`rb_enc_uint_chr`).
pub(crate) fn chr(c: u32, e: Enc) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    match e.encode(c, &mut b) {
        Ok(()) => Ok(b),
        Err(NoChar::Invalid) => err(ClassId::RANGE_ERROR, format!("invalid codepoint 0x{c:X} in {}", e.name())),
        Err(NoChar::Range) => err(ClassId::RANGE_ERROR, format!("{c} out of char range")),
    }
}

/// Appends String `v` to `out`; the CompatibilityError if it does not go with what is there.
pub(crate) fn add(vm: &mut Vm, out: &mut Builder, v: Value, top: usize) -> Result<()> {
    let s = vm.heap.str(v).expect("a String");
    match out.push(s) {
        Ok(()) => Ok(()),
        Err((x, y)) => vm.incompatible(x, y, top),
    }
}
