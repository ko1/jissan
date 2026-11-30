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
    vm.def(string, "replace", 1, |vm, a| {
        let o = vm.bytes_arg(&a, 0)?;
        let s = vm.recv(&a);
        vm.with_string(s, |b| *b = o);
        Ok(s)
    });
    // No encodings yet: a copy.
    vm.def(string, "b", 0, |vm, a| {
        let b = vm.string_bytes(vm.recv(&a)).unwrap().to_vec();
        Ok(vm.new_string(b))
    });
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
    let argc = keyword_args(vm, a, &["chomp"])?;
    if argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
    }
    let chomp = keyword_arg(vm, a, "chomp").truthy();
    let sep = if argc == 0 { b"\n".to_vec() } else if vm.arg(a, 0) == Value::NIL { Vec::new() } else { vm.bytes_arg(a, 0)? };
    let s = vm.string_bytes(vm.recv(a)).unwrap();
    if sep.is_empty() {
        return Ok(if s.is_empty() { Vec::new() } else { vec![s.to_vec()] });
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
