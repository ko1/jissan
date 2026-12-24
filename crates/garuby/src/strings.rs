//! String#lines / each_line / chars / each_char / replace / b.  The pieces are made as Rust byte
//! vectors first; each String is allocated while the result Array is on the roots (docs/gc.md).

use crate::builtins::{enumerator, keyword_arg, keyword_args};
use crate::value::{ClassId, Value};
use crate::vm::{Args, NO_BLOCK, Result, Vm, err};

pub fn define(vm: &mut Vm) {
    let string = ClassId::STRING;
    vm.def(string, "lines", -1, |vm, a| {
        let pieces = lines(vm, &a)?;
        Ok(to_array(vm, pieces))
    });
    vm.def(string, "each_line", -1, |vm, a| {
        if a.blk == NO_BLOCK {
            return enumerator(vm, &a, "each_line", Value::NIL);
        }
        let pieces = lines(vm, &a)?;
        each_piece(vm, &a, pieces)
    });
    vm.def(string, "chars", 0, |vm, a| {
        let pieces = chars(vm, &a);
        Ok(to_array(vm, pieces))
    });
    vm.def(string, "each_char", 0, |vm, a| {
        let pieces = chars(vm, &a);
        if a.blk == NO_BLOCK {
            return enumerator(vm, &a, "each_char", Value::fixnum(pieces.len() as i64).unwrap());
        }
        each_piece(vm, &a, pieces)
    });
    vm.def(string, "succ", 0, |vm, a| {
        let b = succ_bytes(vm.string_bytes(vm.recv(&a)).unwrap());
        Ok(vm.new_string(b))
    });
    vm.def(string, "next", 0, |vm, a| {
        let b = succ_bytes(vm.string_bytes(vm.recv(&a)).unwrap());
        Ok(vm.new_string(b))
    });
    vm.def(string, "succ!", 0, |vm, a| {
        vm.recv_mut(&a)?;
        let s = vm.recv(&a);
        let b = succ_bytes(vm.string_bytes(s).unwrap());
        vm.with_string(s, |x| x.set(b));
        Ok(s)
    });
    vm.def(string, "next!", 0, |vm, a| {
        vm.recv_mut(&a)?;
        let s = vm.recv(&a);
        let b = succ_bytes(vm.string_bytes(s).unwrap());
        vm.with_string(s, |x| x.set(b));
        Ok(s)
    });
    vm.def(string, "replace", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let o = vm.bytes_arg(&a, 0)?;
        let s = vm.recv(&a);
        vm.with_string(s, |b| b.set(o));
        Ok(s)
    });
    // No per-String encoding: every String is UTF-8 (docs/todo.md "Encoding").  `b` is a copy of an ASCII-only String.
    vm.def(string, "b", 0, |vm, a| {
        let b = vm.string_bytes(vm.recv(&a)).unwrap().to_vec();
        if !b.is_ascii() {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, "String#b of a non-ASCII String: no ASCII-8BIT Strings yet");
        }
        Ok(vm.new_string(b))
    });
    vm.def(string, "ascii_only?", 0, |vm, a| Ok(Value::bool(vm.string_bytes(vm.recv(&a)).unwrap().is_ascii())));
    vm.def(string, "valid_encoding?", 0, |vm, a| Ok(Value::bool(std::str::from_utf8(vm.string_bytes(vm.recv(&a)).unwrap()).is_ok())));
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
}

#[derive(Clone, Copy)]
enum Edit {
    Chomp,
    Chop,
    /// (left, right)
    Strip(bool, bool),
}

/// How many bytes of `s` an `Edit` keeps (a prefix `[from, to)`), as CRuby's chompped_length / rb_str_chop / strip.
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
    let sep: Option<Vec<u8>> = match (how, argc) {
        (Edit::Chomp, 0) => Some(b"\n".to_vec()),
        (Edit::Chomp, _) if vm.arg(a, 0) == Value::NIL => None,
        (Edit::Chomp, _) => Some(crate::builtins::str_bytes_at(vm, a, 0)?),
        _ => None,
    };
    let s = vm.recv(a);
    let b = vm.string_bytes(s).unwrap();
    let (from, to) = match how {
        Edit::Chomp => (0, match &sep {
            None => b.len(),
            Some(sep) if sep.is_empty() => {
                // paragraph mode: every trailing "\n" or "\r\n"
                let mut n = b.len();
                while n > 0 && b[n - 1] == b'\n' {
                    n -= if n >= 2 && b[n - 2] == b'\r' { 2 } else { 1 };
                }
                n
            }
            Some(sep) if sep == b"\n" => match b {
                [.., b'\r', b'\n'] => b.len() - 2,
                [.., b'\n'] | [.., b'\r'] => b.len() - 1,
                _ => b.len(),
            },
            Some(sep) => if b.ends_with(sep) { b.len() - sep.len() } else { b.len() },
        }),
        Edit::Chop => (0, match b {
            [] => 0,
            [.., b'\r', b'\n'] => b.len() - 2,
            _ => {
                // the last character: a UTF-8 sequence if the tail is one, else one byte
                let mut start = b.len() - 1;
                while start > 0 && b.len() - start < 4 && b[start] & 0xC0 == 0x80 {
                    start -= 1;
                }
                if std::str::from_utf8(&b[start..]).is_ok_and(|t| t.chars().count() == 1) { start } else { b.len() - 1 }
            }
        }),
        Edit::Strip(left, right) => {
            let ws = |c: &u8| matches!(c, b'\0' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r' | b' ');
            let from = if left { b.iter().position(|c| !ws(c)).unwrap_or(b.len()) } else { 0 };
            let to = if right { b.iter().rposition(|c| !ws(c)).map_or(from, |i| i + 1).max(from) } else { b.len() };
            (from, to)
        }
    };
    let changed = (from, to) != (0, b.len());
    if !bang {
        let piece = b[from..to].to_vec();
        return Ok(vm.new_string(piece));
    }
    if !changed {
        return Ok(Value::NIL);
    }
    vm.with_string(s, |b| {
        b.truncate(to);
        b.drain(..from);
    });
    Ok(s)
}

fn to_array(vm: &mut Vm, pieces: Vec<Vec<u8>>) -> Value {
    let out = vm.new_array(Vec::new());
    let r = vm.push_root(out);
    for p in pieces {
        let x = vm.new_string(p);
        vm.with_array(vm.root(r), |o| o.push(x));
    }
    vm.pop_root()
}

/// Yields each piece as a new String; the receiver is read again at the end.
fn each_piece(vm: &mut Vm, a: &Args, pieces: Vec<Vec<u8>>) -> Result {
    for p in pieces {
        let x = vm.new_string(p);
        vm.yield_block(a, &[x])?;
    }
    Ok(vm.recv(a))
}

/// The characters (UTF-8; a byte that is not part of one is a piece of its own).
fn chars(vm: &Vm, a: &Args) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for chunk in vm.string_bytes(vm.recv(a)).unwrap().utf8_chunks() {
        let mut buf = [0u8; 4];
        out.extend(chunk.valid().chars().map(|c| c.encode_utf8(&mut buf).as_bytes().to_vec()));
        out.extend(chunk.invalid().iter().map(|&b| vec![b]));
    }
    out
}

/// `lines(sep = "\n", chomp: false)`: nil as the separator is the whole string; "" is not paragraph mode yet.
fn lines(vm: &Vm, a: &Args) -> Result<Vec<Vec<u8>>> {
    // An Enumerator re-sends `chomp: true` as a plain trailing Hash (it keeps no keyword flag).
    let mut a = *a;
    a.kw |= a.argc > 0 && vm.hash(vm.arg(&a, a.argc - 1)).is_some();
    let a = &a;
    let argc = keyword_args(vm, a, &["chomp"])?;
    if argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
    }
    let chomp = keyword_arg(vm, a, "chomp").truthy();
    if argc == 1 && vm.arg(a, 0) == Value::NIL {
        return Ok(vec![vm.string_bytes(vm.recv(a)).unwrap().to_vec()]);
    }
    let sep = if argc == 0 { b"\n".to_vec() } else { vm.bytes_arg(a, 0)? };
    let s = vm.string_bytes(vm.recv(a)).unwrap();
    if sep.is_empty() {
        return Ok(paragraphs(s, chomp));
    }
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let (line, next) = match rest.windows(sep.len()).position(|w| w == sep) {
            Some(i) => rest.split_at(i + sep.len()),
            None => (rest, &rest[rest.len()..]),
        };
        let mut line = line;
        if chomp && line.ends_with(&sep) {
            line = &line[..line.len() - sep.len()];
            if sep == b"\n" && line.ends_with(b"\r") {
                line = &line[..line.len() - 1];
            }
        }
        out.push(line.to_vec());
        rest = next;
    }
    Ok(out)
}

/// The paragraphs of `s` (`lines("")`): each to the first empty line, which it keeps (not with
/// `chomp`); the empty lines after that one are skipped.
fn paragraphs(s: &[u8], chomp: bool) -> Vec<Vec<u8>> {
    let newline = |i: usize| if s[i..].starts_with(b"\n") { 1 } else if s[i..].starts_with(b"\r\n") { 2 } else { 0 };
    let (mut out, mut start) = (Vec::new(), 0);
    while start < s.len() {
        // The newline at `i` with another one at `i + n`.
        let Some((i, n)) = (start..s.len()).map(|i| (i, newline(i))).find(|&(i, n)| n > 0 && newline(i + n) > 0) else {
            out.push(s[start..].to_vec());
            break;
        };
        let mut end = i + n + newline(i + n);
        out.push(s[start..if chomp { i } else { end }].to_vec());
        while newline(end) > 0 {
            end += newline(end);
        }
        start = end;
    }
    out
}

/// String#succ for ASCII (the rightmost alphanumeric is incremented, carrying leftwards over the other
/// alphanumerics; with none, the last byte is, carrying with 0x01 prepended).
pub(crate) fn succ_bytes(s: &[u8]) -> Vec<u8> {
    let mut b = s.to_vec();
    if b.is_empty() {
        return b;
    }
    let Some(mut i) = b.iter().rposition(u8::is_ascii_alphanumeric) else {
        let mut k = b.len();
        while k > 0 {
            k -= 1;
            if b[k] != 0xff {
                b[k] += 1;
                return b;
            }
            b[k] = 0;
        }
        b.insert(0, 1);
        return b;
    };
    loop {
        let carry = match b[i] {
            b'z' => { b[i] = b'a'; b'a' }
            b'Z' => { b[i] = b'A'; b'A' }
            b'9' => { b[i] = b'0'; b'1' }
            c => {
                b[i] = c + 1;
                return b;
            }
        };
        match b[..i].iter().rposition(u8::is_ascii_alphanumeric) {
            Some(j) => i = j,
            None => {
                b.insert(i, carry);
                return b;
            }
        }
    }
}

/// The Strings of `b..e` (`b...e` when `excl`) as Range#each yields them (CRuby's rb_str_upto_each).
pub(crate) fn str_upto(b: &[u8], e: &[u8], excl: bool) -> Result<Vec<Vec<u8>>> {
    const MAX: usize = 1 << 24;
    let mut out = Vec::new();
    if let ([x], [y]) = (b, e)
        && x.is_ascii() && y.is_ascii()
    {
        let end = if excl { (*y as i32) - 1 } else { *y as i32 };
        out.extend((*x as i32..=end).map(|c| vec![c as u8]));
        return Ok(out);
    }
    let n = b.cmp(e);
    if n.is_gt() || (excl && n.is_eq()) {
        return Ok(out);
    }
    let mut cur = b.to_vec();
    loop {
        out.push(cur.clone());
        if out.len() >= MAX {
            return err(ClassId::ARGUMENT_ERROR, "array size too big");
        }
        if !excl && cur == e {
            break;
        }
        cur = succ_bytes(&cur);
        if excl && cur == e {
            break;
        }
        if cur.len() > e.len() || cur.is_empty() {
            break;
        }
    }
    Ok(out)
}
