//! What encoding.rb is made of: the table of encodings, a String's own, and conversion
//! (docs/encoding.md 3).  An encoding is its number in Ruby (`Encoding#__i`, the index in
//! `Encoding.list`); the methods here are private and defined when encoding.rb is loaded.

use crate::enc::{self, CR_UNKNOWN, Enc, Kind as EncKind, Str, Tag};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Result, Vm, err};

fn fix(i: usize) -> Value { Value::fixnum(i as i64).unwrap() }

fn enc_arg(vm: &Vm, a: &Args, i: usize) -> Enc { Enc::at(vm.arg(a, i).as_fixnum() as usize).expect("an encoding's number") }

/// The encoding of a String, a Symbol or a Regexp, with the String's bytes.
enum Of {
    Str,
    Other(Enc),
}

fn of(vm: &Vm, v: Value) -> Option<Of> {
    if vm.str(v).is_some() {
        return Some(Of::Str);
    }
    if let Kind::Symbol(s) = v.kind() {
        let o = crate::builtins::sym_own(s);
        return Some(Of::Other(o.tag.enc()));
    }
    crate::regexp_stub::encoding_of(vm, v).map(|e| Of::Other(e))
}

pub(crate) fn natives(vm: &mut Vm) {
    let class = vm.encoding.expect("made by make_lazy_classes");
    let sc = vm.singleton_class(Value::class(class)).expect("Encoding has a singleton class");
    // [name, other names (","), ASCII compatible, dummy] of encoding `i`, nil past the last.
    vm.def_private(sc, "__info", 1, |vm, a| {
        let Some(e) = Enc::at(vm.arg(&a, 0).as_fixnum() as usize) else { return Ok(Value::NIL) };
        let out = vm.new_array(vec![Value::NIL, Value::NIL, Value::bool(e.ascii_compat()), Value::bool(e.dummy())]);
        let r = vm.push_root(out);
        for (i, s) in [e.name().to_string(), e.aliases().collect::<Vec<_>>().join(",")].into_iter().enumerate() {
            let s = vm.new_ascii(s);
            vm.with_array(vm.root(r), |x| x[i] = s);
        }
        Ok(vm.pop_root())
    });
    vm.def_private(sc, "__find", 1, |vm, a| {
        let e = vm.str(vm.arg(&a, 0)).filter(|s| s.enc().ascii_compat()).and_then(|s| Enc::find(s.b));
        Ok(e.map_or(Value::NIL, |e| fix(e.index())))
    });
    vm.def_private(sc, "__unicode", 0, |vm, _| Ok(vm.new_ascii(enc::uni::VERSION)));
    vm.def_private(sc, "__external", 0, |vm, _| Ok(fix(vm.default_external().index())));
    vm.def_private(sc, "__internal", 0, |vm, _| Ok(vm.default_internal.map_or(Value::NIL, |e| fix(e.index()))));
    vm.def_private(sc, "__set_external", 1, |vm, a| {
        vm.default_external = Some(enc_arg(vm, &a, 0));
        Ok(Value::NIL)
    });
    vm.def_private(sc, "__set_internal", 1, |vm, a| {
        vm.default_internal = if vm.arg(&a, 0) == Value::NIL { None } else { Some(enc_arg(vm, &a, 0)) };
        Ok(Value::NIL)
    });
    // The number of the encoding of a String, Symbol or Regexp (nil: something else).
    vm.def_private(sc, "__of", 1, |vm, a| {
        let v = vm.arg(&a, 0);
        Ok(match of(vm, v) {
            Some(Of::Str) => fix(vm.heap.tag(v).enc().index()),
            Some(Of::Other(e)) => fix(e.index()),
            None => Value::NIL,
        })
    });
    // `rb_enc_compatible` of two of those.
    vm.def_private(sc, "__compatible", 2, |vm, a| {
        let (x, y) = (vm.arg(&a, 0), vm.arg(&a, 1));
        let e = match (of(vm, x), of(vm, y)) {
            (Some(Of::Str), Some(Of::Str)) => enc::compatible(vm.str(x).unwrap(), vm.str(y).unwrap()),
            (Some(p), Some(q)) => {
                let one = |v: Value, o: &Of| match o { Of::Str => vm.heap.tag(v).enc(), Of::Other(e) => *e };
                let (ex, ey) = (one(x, &p), one(y, &q));
                let text = |v: Value| vm.str(v);
                if ex == ey {
                    Some(ex)
                } else if text(y).is_some_and(|s| s.b.is_empty()) {
                    Some(ex)
                } else if !ex.ascii_compat() || !ey.ascii_compat() {
                    None
                } else if text(y).is_none() && ey == Enc::US_ASCII {
                    Some(ex)
                } else if text(x).is_none() && ex == Enc::US_ASCII {
                    Some(ey)
                } else if text(x).is_some_and(|s| s.is_ascii()) {
                    Some(ey)
                } else if text(y).is_some_and(|s| s.is_ascii()) {
                    // (the second's again: `rb_enc_compatible` turns the two around, but not their encodings)
                    Some(ey)
                } else {
                    None
                }
            }
            _ => None,
        };
        Ok(e.map_or(Value::NIL, |e| fix(e.index())))
    });
    let string = ClassId::STRING;
    vm.def_private(string, "__force", 1, |vm, a| {
        let s = vm.recv_mut(&a)?;
        let (e, t) = (enc_arg(vm, &a, 0), vm.heap.tag(s));
        if e != t.enc() {
            let cr = if t.ascii() && e.ascii_compat() { t.cr() } else { CR_UNKNOWN };
            vm.heap.set_tag(s, Tag::new(e, cr));
        }
        Ok(s)
    });
    vm.def_private(string, "__convert", 4, convert);
    // The byte ranges of a String that are broken (one per maximal invalid part), for `scrub`.
    vm.def_private(string, "__invalid_ranges", 0, |vm, a| {
        let s = vm.recv_str(&a);
        let (b, e) = (s.b, s.enc());
        let mut r = Vec::new();
        let mut i = 0;
        while i < b.len() {
            match e.precise_len(&b[i..]) {
                Some(n) => i += n,
                None => {
                    let n = e.bad_len(&b[i..]).0;
                    r.extend([fix(i), fix(n)]);
                    i += n;
                }
            }
        }
        Ok(vm.new_array(r))
    });
}

/// Windows-1252's 0x80..=0x9f (0: undefined).
const CP1252: [u16; 32] = [
    0x20ac, 0, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017d, 0, //
    0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0, 0x017e, 0x0178,
];
const LATIN1: &str = "ISO-8859-1";
const WIN1252: &str = "Windows-1252";

/// There is a conversion between `e` and UTF-8.
fn known(e: Enc) -> bool { matches!(e, Enc::UTF8 | Enc::US_ASCII | Enc::BINARY) || matches!(e.kind(), EncKind::Utf16(_) | EncKind::Utf32(_)) || matches!(e.name(), LATIN1 | WIN1252) }

/// The Unicode character of the character `c` of `e`.
fn to_unicode(e: Enc, c: u32) -> Option<u32> {
    if c < 0x80 || e.unicode() || e.name() == LATIN1 {
        return Some(c);
    }
    match e.name() {
        WIN1252 if c >= 0xa0 => Some(c),
        WIN1252 => Some(CP1252[c as usize - 0x80] as u32).filter(|c| *c != 0),
        _ => None,
    }
}

/// Appends the Unicode character `c` in `e`.
fn from_unicode(e: Enc, c: u32, out: &mut Vec<u8>) -> bool {
    let b = match e.name() {
        _ if e.unicode() => return e.encode(c, out).is_ok(),
        _ if c < 0x80 => c,
        LATIN1 if c < 0x100 => c,
        WIN1252 if (0xa0..0x100).contains(&c) => c,
        WIN1252 => match CP1252.iter().position(|x| *x as u32 == c && c != 0) {
            Some(i) => 0x80 + i as u32,
            None => return false,
        },
        _ => return false,
    };
    out.push(b as u8);
    true
}

/// The character at the start of `s`, read as `from`.
pub(crate) enum One {
    /// In `to` it was appended; its bytes there.
    Char(usize),
    /// The beginning of one.
    Cut,
    /// So many bytes are wrong, or no character of `to`.
    Bad(usize),
}

/// Appends the first character of `s` to `out`, in `to`.
pub(crate) fn convert_one(from: Enc, to: Enc, s: &[u8], out: &mut Vec<u8>) -> One {
    if s[0] < 0x80 && from.ascii_compat() && to.ascii_compat() {
        out.push(s[0]);
        return One::Char(1);
    }
    if !known(from) || !known(to) {
        return One::Bad(1);
    }
    let Some(n) = from.precise_len(s) else {
        let (n, cut) = from.bad_len(s);
        return if cut { One::Cut } else { One::Bad(n) };
    };
    let c = from.char_at(s).expect("a character").0;
    if to_unicode(from, c as u32).is_some_and(|u| from_unicode(to, u, out)) { One::Char(n) } else { One::Bad(n) }
}

/// `__convert(from, to, pos, partial)`: the bytes from `pos` on, read as `from`, in `to`, up to
/// what cannot be: [String, status, pos after, error bytes, bytes read again].  The status: 0
/// all, 1 invalid, 2 incomplete, 3 undefined, 4 no such conversion.
fn convert(vm: &mut Vm, a: Args) -> Result {
    let (from, to, pos) = (enc_arg(vm, &a, 0), enc_arg(vm, &a, 1), vm.arg(&a, 2).as_fixnum() as usize);
    if !known(from) || !known(to) {
        return Ok(vm.new_array(vec![Value::NIL, fix(4), fix(pos), Value::NIL, Value::NIL]));
    }
    let Str { b: s, .. } = vm.recv_str(&a);
    if pos > s.len() {
        return err(ClassId::ARGUMENT_ERROR, "a position past the end");
    }
    let mut out = Vec::with_capacity(s.len() - pos);
    let mut i = pos;
    let (mut status, mut bad, mut again) = (0, Vec::new(), Vec::new());
    while i < s.len() {
        let Some(n) = from.precise_len(&s[i..]) else {
            let (n, cut) = from.bad_len(&s[i..]);
            bad = s[i..i + n].to_vec();
            status = if cut { 2 } else { 1 };
            i += n;
            // (after the lead of a longer character: the byte that did not go on)
            let leads = match from.kind() {
                EncKind::Utf8 => matches!(bad[0], 0xc2..=0xf4),
                EncKind::EucJp | EncKind::Sjis => i < s.len() && bad[0] != 0xff && bad[0] != 0x80,
                EncKind::Utf16(be) => bad.get(if be { 0 } else { 1 }).is_some_and(|b| b & 0xfc == 0xd8),
                _ => false,
            };
            if !cut && leads && i < s.len() {
                again = s[i..(i + from.min_len()).min(s.len())].to_vec();
            }
            break;
        };
        let c = from.char_at(&s[i..]).expect("a character").0;
        if !to_unicode(from, c as u32).is_some_and(|u| from_unicode(to, u, &mut out)) {
            bad = s[i..i + n].to_vec();
            status = 3;
            i += n;
            break;
        }
        i += n;
    }
    let arr = vm.new_array(vec![Value::NIL, fix(status), fix(i), Value::NIL, Value::NIL]);
    let r = vm.push_root(arr);
    for (k, (b, e)) in [(0, (out, to)), (3, (bad, from)), (4, (again, from))] {
        let v = vm.new_str(b, e);
        vm.with_array(vm.root(r), |x| x[k] = v);
    }
    Ok(vm.pop_root())
}
