//! `Array#pack` (CRuby's pack.c, `pack_pack`).  `String#unpack` is in Ruby (pack.rb).  The result is
//! US-ASCII, UTF-8 or BINARY by the directives (`enc_info`).
//!
//! The elements are read from the receiver again after every conversion (`to_int`, `to_str`,
//! `to_f`, `to_s` are calls); the bytes made so far are Rust's.

use crate::enc::{CR_UNKNOWN, Enc, Str, Tag};
use crate::bigint::BigInt;
use crate::builtins::{check_funcall_arg, keyword_arg, keyword_args, operand_name, str_bytes_at, string_inspect, to_int_arg, to_s};
use crate::value::{ClassId, Value};
use crate::vm::{Args, Result, Vm, err};

/// A String longer than this is not built (CRuby fails to allocate it: NoMemoryError).
const MAX_FILL: i64 = u32::MAX as i64;
const SIZED: &[u8] = b"sSiIlLqQjJ";

pub fn define(vm: &mut Vm) { vm.def(ClassId::ARRAY, "pack", -1, pack); }

fn pack(vm: &mut Vm, a: Args) -> Result {
    let argc = keyword_args(vm, &a, &["buffer"])?;
    if argc != 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 1)"));
    }
    let fmt = str_bytes_at(vm, &a, 0)?;
    let buffer = keyword_arg(vm, &a, "buffer");
    if buffer == Value::NIL {
        let mut p = Pack { a, buffered: false, fmt: &fmt, at: 0, idx: 0, out: Vec::new(), base: 0, enc: Enc::US_ASCII };
        p.run(vm)?;
        let (out, e) = (p.out, p.enc);
        return Ok(vm.new_str(out, e));
    }
    let Some(b) = vm.string_bytes(buffer) else {
        return err(ClassId::TYPE_ERROR, format!("buffer must be String, not {}", vm.class_name(vm.real_class(vm.class_of(buffer)))));
    };
    let out = b.to_vec();
    vm.check_frozen(buffer)?;
    let mut p = Pack { a, buffered: true, fmt: &fmt, at: 0, idx: 0, base: out.len(), out, enc: Enc::US_ASCII };
    let r = p.run(vm);
    // (what an exception leaves of it is there too, as in CRuby)
    let e = p.enc;
    let (out, buffer) = (p.out, keyword_arg(vm, &a, "buffer"));
    if vm.string_bytes(buffer) != Some(&out[..]) {
        vm.check_frozen(buffer)?;
        vm.with_string(buffer, |s| s.set(out));
    }
    match e {
        Enc::BINARY => {}
        e => vm.heap.set_tag(buffer, Tag::new(e, CR_UNKNOWN)),
    }
    r?;
    Ok(buffer)
}

struct Pack<'f> {
    a: Args,
    /// `buffer:` was given.
    buffered: bool,
    fmt: &'f [u8],
    at: usize,
    /// The next element.
    idx: usize,
    out: Vec<u8>,
    /// The bytes the buffer had.
    base: usize,
    /// What the directives so far make of the result: US-ASCII, UTF-8 (`U` first) or BINARY.
    enc: Enc,
}

fn too_few<T>() -> Result<T> { err(ClassId::ARGUMENT_ERROR, "too few arguments") }

/// The low 64 bits of the two's complement of an Integer.
fn low64(vm: &Vm, v: Value) -> u64 {
    if v.is_fixnum() {
        return v.as_fixnum() as u64;
    }
    let b = vm.bignum_of(v).expect("an Integer");
    let limb = |i: usize| b.mag.get(i).copied().unwrap_or(0) as u64;
    let n = limb(0) | limb(1) << 32;
    if b.neg { n.wrapping_neg() } else { n }
}

/// The `n` groups of 7 bits of the two's complement of `b`, the lowest first.
fn groups(b: &BigInt, n: u64) -> Vec<u8> {
    // Read from the 32-bit digits: carry of the complement as it goes.
    let (mut carry, mut acc, mut bits) = (b.neg as u64, 0u64, 0);
    let mut digits = b.mag.iter().copied().chain(std::iter::repeat(0));
    (0..n)
        .map(|_| {
            if bits < 7 {
                let d = digits.next().unwrap();
                let d = if b.neg {
                    let t = !d as u64 + carry;
                    carry = t >> 32;
                    t & 0xffff_ffff
                } else {
                    d as u64
                };
                acc |= d << bits;
                bits += 32;
            }
            let g = (acc & 0x7f) as u8;
            acc >>= 7;
            bits -= 7;
            g
        })
        .collect()
}

impl Pack<'_> {
    fn peek(&self) -> Option<u8> { self.fmt.get(self.at).copied() }

    /// The next element; the count of elements is asked each time, as CRuby does.
    fn next(&mut self, vm: &Vm) -> Result {
        match vm.array(vm.recv(&self.a)).unwrap().get(self.idx) {
            Some(&x) => {
                self.idx += 1;
                Ok(x)
            }
            None => too_few(),
        }
    }

    /// `_` `!` `<` `>` after the directive `t`: (native size, big endian if said).
    fn modifiers(&mut self, t: u8) -> Result<(bool, Option<bool>)> {
        let (mut native, mut big) = (false, None);
        while let Some(c @ (b'_' | b'!' | b'<' | b'>')) = self.peek() {
            if !SIZED.contains(&t) {
                return err(ClassId::ARGUMENT_ERROR, format!("'{}' allowed only after types {}", c as char, String::from_utf8_lossy(SIZED)));
            }
            if matches!(c, b'_' | b'!') {
                native = true;
            } else if big.is_some() {
                return err(ClassId::RANGE_ERROR, "Can't use both '<' and '>'");
            } else {
                big = Some(c == b'>');
            }
            self.at += 1;
        }
        Ok((native, big))
    }

    /// The decimal number here (there is a digit), if it fits.
    fn number(&mut self) -> Option<i64> {
        let mut n = Some(0i64);
        while let Some(c @ b'0'..=b'9') = self.peek() {
            n = n.and_then(|n| n.checked_mul(10)?.checked_add((c - b'0') as i64));
            self.at += 1;
        }
        n
    }

    fn unknown<T>(&self, what: &str, t: u8) -> Result<T> {
        let t = if matches!(t, b' '..=b'~') { (t as char).to_string() } else { format!("\\x{t:02x}") };
        let fmt = match std::str::from_utf8(self.fmt) {
            // (escaped as rb_str_escape does, without quotes)
            Ok(s) => s
                .chars()
                .map(|c| match c {
                    '\0' => "\\0".to_string(),
                    '\x07'..='\r' => format!("\\{}", b"abtnvfr"[c as usize - 7] as char),
                    '\x1b' => "\\e".to_string(),
                    c if c.is_control() => format!("\\u{:04X}", c as u32),
                    c => c.to_string(),
                })
                .collect(),
            _ => string_inspect(Str { b: self.fmt, tag: Tag::UTF8 }, Enc::UTF8),
        };
        err(ClassId::ARGUMENT_ERROR, format!("unknown {what} directive '{t}' in '{fmt}'"))
    }

    /// `x!` and `@!`: the alignment, a number or that of a type.
    fn alignment(&mut self) -> Result<i64> {
        if matches!(self.peek(), Some(b'0'..=b'9')) {
            return match self.number() {
                Some(n) if n > 0 => Ok(n),
                _ => err(ClassId::RANGE_ERROR, "invalid alignment"),
            };
        }
        let Some(t) = self.peek() else { return err(ClassId::ARGUMENT_ERROR, "missing alignment") };
        self.at += 1;
        let (native, big) = self.modifiers(t)?;
        if big.is_some() {
            return err(ClassId::ARGUMENT_ERROR, "endian modifier is not allowed for alignment");
        }
        Ok(match t {
            b'c' | b'C' => 1,
            b's' | b'S' | b'n' | b'v' => 2,
            b'l' | b'L' if native => 8,
            b'i' | b'I' | b'l' | b'L' | b'N' | b'V' | b'f' | b'F' | b'e' | b'g' => 4,
            b'q' | b'Q' | b'j' | b'J' | b'd' | b'D' | b'E' | b'G' | b'p' | b'P' => 8,
            _ => return self.unknown("alignment", t),
        })
    }

    /// `n` more bytes `c`.
    fn fill(&mut self, n: i64, c: u8) -> Result<()> {
        if n > MAX_FILL {
            return err(ClassId::RANGE_ERROR, "pack length too big");
        }
        self.out.resize(self.out.len() + n.max(0) as usize, c);
        Ok(())
    }

    fn shrink(&mut self, n: i64) -> Result<()> {
        if n > self.out.len() as i64 {
            return err(ClassId::ARGUMENT_ERROR, "X outside of string");
        }
        self.out.truncate(self.out.len() - n as usize);
        Ok(())
    }

    fn run(&mut self, vm: &mut Vm) -> Result<()> {
        while let Some(t) = self.peek() {
            self.at += 1;
            match t {
                b' ' | 9..=13 => continue,
                b'#' => {
                    let rest = &self.fmt[self.at..];
                    self.at += rest.iter().position(|c| *c == b'\n').map_or(rest.len(), |i| i + 1);
                    continue;
                }
                b'x' | b'@' if self.peek() == Some(b'!') => {
                    self.at += 1;
                    self.enc = Enc::BINARY;
                    let align = self.alignment()?;
                    let from = if t == b'@' { 0 } else { self.base as i64 };
                    let past = (self.out.len() as i64 - from).rem_euclid(align);
                    self.fill(if past == 0 { 0 } else { align - past }, 0)?;
                    continue;
                }
                _ => {}
            }
            self.enc = match (t, self.enc) {
                (b'U', Enc::US_ASCII) => Enc::UTF8,
                (b'U' | b'm' | b'M' | b'u', e) => e,
                _ => Enc::BINARY,
            };
            let (native, big) = self.modifiers(t)?;
            let mut star = false;
            let len = match self.peek() {
                Some(b'*') => {
                    self.at += 1;
                    star = true;
                    match t {
                        b'@' | b'X' | b'x' | b'u' => 0,
                        b'P' | b'M' | b'm' => 1,
                        _ => vm.array(vm.recv(&self.a)).unwrap().len() as i64 - self.idx as i64,
                    }
                }
                Some(b'0'..=b'9') => match self.number() {
                    Some(n) => n,
                    None => return err(ClassId::RANGE_ERROR, "pack length too big"),
                },
                _ => 1,
            };
            let order = big.unwrap_or(false);
            match t {
                b'c' | b'C' => self.ints::<1>(vm, len, false)?,
                b's' | b'S' => self.ints::<2>(vm, len, order)?,
                b'v' => self.ints::<2>(vm, len, false)?,
                b'n' => self.ints::<2>(vm, len, true)?,
                b'l' | b'L' if native => self.ints::<8>(vm, len, order)?,
                b'i' | b'I' | b'l' | b'L' => self.ints::<4>(vm, len, order)?,
                b'V' => self.ints::<4>(vm, len, false)?,
                b'N' => self.ints::<4>(vm, len, true)?,
                b'q' | b'Q' | b'j' | b'J' => self.ints::<8>(vm, len, order)?,
                b'f' | b'F' | b'e' | b'g' => self.floats(vm, len, true, t == b'g')?,
                b'd' | b'D' | b'E' | b'G' => self.floats(vm, len, false, t == b'G')?,
                b'a' | b'A' | b'Z' | b'b' | b'B' | b'h' | b'H' => self.string(vm, t, len, star)?,
                b'U' | b'w' | b'r' | b'R' => self.varint(vm, t, len)?,
                b'u' | b'm' => {
                    let x = self.next(vm)?;
                    let s = self.str_of(vm, x)?;
                    self.encode(&s, t == b'u', len);
                }
                b'M' => {
                    let x = self.next(vm)?;
                    let s = to_s(vm, x, self.a.top())?;
                    self.not_buffer(vm, s)?;
                    let s = vm.string_bytes(s).unwrap().to_vec();
                    self.printable(&s, if len <= 1 { 72 } else { len });
                }
                b'x' => self.fill(len, 0)?,
                b'X' => self.shrink(len)?,
                b'@' => {
                    let more = len - self.out.len() as i64;
                    if more >= 0 { self.fill(more, 0)? } else { self.shrink(-more)? }
                }
                b'%' => return err(ClassId::ARGUMENT_ERROR, "% is not supported"),
                b'p' | b'P' => return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("pack({}) (pointers) is not implemented", t as char)),
                _ => return self.unknown("pack", t),
            }
        }
        Ok(())
    }

    /// `len` Integers of `N` bytes.
    fn ints<const N: usize>(&mut self, vm: &mut Vm, len: i64, big: bool) -> Result<()> {
        let put = |out: &mut Vec<u8>, n: u64| {
            let n = if big { n.swap_bytes() >> (64 - 8 * N as u32) } else { n };
            out.extend_from_slice(n.to_le_bytes().first_chunk::<N>().unwrap());
        };
        let mut left = len.max(0) as usize;
        loop {
            // The Fixnums up to the next element that is none: nothing is called for them.
            let rest = vm.array(vm.recv(&self.a)).unwrap().get(self.idx..).unwrap_or_default();
            let rest = &rest[..left.min(rest.len())];
            self.out.reserve(rest.len() * N);
            let before = self.idx;
            for x in rest.iter().take_while(|x| x.is_fixnum()) {
                put(&mut self.out, x.as_fixnum() as u64);
                self.idx += 1;
            }
            left -= self.idx - before;
            if left == 0 {
                return Ok(());
            }
            let x = self.next(vm)?;
            let v = vm.with_item(&self.a, x, |vm, a| to_int_arg(vm, a, 0))?;
            put(&mut self.out, low64(vm, v));
            left -= 1;
        }
    }

    fn floats(&mut self, vm: &mut Vm, len: i64, single: bool, big: bool) -> Result<()> {
        for _ in 0..len {
            let x = self.next(vm)?;
            let d = vm.with_item(&self.a, x, |vm, a| crate::math::dbl(vm, a, 0))?;
            if single {
                // (CRuby's VALUE_to_float: past FLT_MAX is infinite, not rounded to it)
                let f = match d {
                    _ if d.is_nan() => f32::NAN,
                    _ if d.abs() > f32::MAX as f64 => f32::INFINITY.copysign(d as f32),
                    _ => d as f32,
                };
                self.out.extend(if big { f.to_be_bytes() } else { f.to_le_bytes() });
            } else {
                self.out.extend(if big { d.to_be_bytes() } else { d.to_le_bytes() });
            }
        }
        Ok(())
    }

    /// The buffer itself is not to be packed into it.
    fn not_buffer(&self, vm: &Vm, s: Value) -> Result<()> {
        if self.buffered && s == keyword_arg(vm, &self.a, "buffer") {
            return err(ClassId::ARGUMENT_ERROR, "cannot pack buffer object into itself");
        }
        Ok(())
    }

    fn str_of(&self, vm: &mut Vm, x: Value) -> Result<Vec<u8>> {
        let s = vm.with_item(&self.a, x, |vm, a| {
            let x = vm.arg(a, 0);
            if vm.string_bytes(x).is_some() {
                return Ok(x);
            }
            let r = check_funcall_arg(vm, a, 0, "to_str", |_| [])?;
            let from = operand_name(vm, vm.arg(a, 0));
            match r {
                Some(s) if vm.string_bytes(s).is_some() => Ok(s),
                Some(s) => err(ClassId::TYPE_ERROR, format!("can't convert {from} into String ({from}#to_str gives {})", operand_name(vm, s))),
                None => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {from} into String")),
            }
        })?;
        self.not_buffer(vm, s)?;
        Ok(vm.string_bytes(s).unwrap().to_vec())
    }

    fn string(&mut self, vm: &mut Vm, t: u8, len: i64, star: bool) -> Result<()> {
        let x = self.next(vm)?;
        let s = if x == Value::NIL { Vec::new() } else { self.str_of(vm, x)? };
        let have = s.len() as i64;
        let len = if star { have } else { len };
        let part = &s[..len.min(have) as usize];
        match t {
            b'a' | b'A' | b'Z' => {
                self.out.extend_from_slice(part);
                self.fill(len - have, if t == b'A' { b' ' } else { 0 })?;
                if star && t == b'Z' {
                    self.out.push(0);
                }
                Ok(())
            }
            b'b' | b'B' => {
                for c in part.chunks(8) {
                    let bits = c.iter().enumerate().map(|(i, c)| (c & 1) << if t == b'b' { i } else { 7 - i });
                    self.out.push(bits.fold(0, |a, b| a | b));
                }
                self.fill(if len > have { (len - have) / 2 + (len - have) % 2 } else { 0 }, 0)
            }
            _ => {
                let nibble = |c: u8| if c.is_ascii_alphabetic() { ((c & 15) + 9) & 15 } else { c & 15 };
                for c in part.chunks(2) {
                    let (x, y) = (nibble(c[0]), c.get(1).map_or(0, |c| nibble(*c)));
                    self.out.push(if t == b'h' { y << 4 | x } else { x << 4 | y });
                }
                self.fill(if len > have { len / 2 + len % 2 - (have + 1) / 2 } else { 0 }, 0)
            }
        }
    }

    /// `U` (UTF-8), `w` (BER), `r` / `R` (signed / unsigned LEB128).
    fn varint(&mut self, vm: &mut Vm, t: u8, len: i64) -> Result<()> {
        for _ in 0..len {
            let x = self.next(vm)?;
            let v = vm.with_item(&self.a, x, |vm, a| to_int_arg(vm, a, 0))?;
            let big = vm.bignum_of(v);
            if t == b'U' {
                let n = match big {
                    None => v.as_fixnum(),
                    Some(b) => match b.to_i64() {
                        Some(n) => n,
                        None => return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'"),
                    },
                };
                self.utf8(n)?;
                continue;
            }
            let own;
            let b = match big {
                Some(b) => b,
                None => {
                    own = BigInt::from_i64(v.as_fixnum());
                    &own
                }
            };
            if b.neg && t != b'r' {
                return err(ClassId::ARGUMENT_ERROR, if t == b'w' { "can't compress negative numbers" } else { "can't encode negative numbers in ULEB128" });
            }
            let bits = b.bits();
            // (a group more for the sign when the number fills its groups)
            let n = bits.div_ceil(7).max(1) + (t == b'r' && bits > 0 && bits.is_multiple_of(7)) as u64;
            let mut g = groups(b, n);
            if t == b'w' {
                g.reverse();
            }
            let last = g.len() - 1;
            g[..last].iter_mut().for_each(|c| *c |= 0x80);
            self.out.extend(g);
        }
        Ok(())
    }

    /// CRuby's rb_uv_to_utf8: up to 31 bits, in up to 6 bytes.
    fn utf8(&mut self, n: i64) -> Result<()> {
        let (more, lead) = match n {
            0..=0x7f => (0, 0),
            0..=0x7ff => (1, 0xc0),
            0..=0xffff => (2, 0xe0),
            0..=0x1f_ffff => (3, 0xf0),
            0..=0x3ff_ffff => (4, 0xf8),
            0..=0x7fff_ffff => (5, 0xfc),
            _ => return err(ClassId::RANGE_ERROR, "pack(U): value out of range"),
        };
        self.out.push(lead | (n >> (6 * more)) as u8);
        self.out.extend((0..more).rev().map(|i| 0x80 | (n >> (6 * i)) as u8 & 0x3f));
        Ok(())
    }

    /// Base64 (`m`; `len` 0: without line feeds) or uuencode, in lines of `len` bytes.
    fn encode(&mut self, s: &[u8], uu: bool, len: i64) {
        const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let lf = uu || len != 0;
        let len = match len {
            0 if !uu => s.len().max(1),
            ..=2 => 45,
            64.. if uu => 63,
            n => (n / 3 * 3) as usize,
        };
        let trans = |n: u8| match n & 63 {
            0 if uu => b'`',
            n if uu => n + b' ',
            n => B64[n as usize],
        };
        let pad = if uu { b'`' } else { b'=' };
        for line in s.chunks(len) {
            if uu {
                self.out.push(line.len() as u8 + b' ');
            }
            for c in line.chunks(3) {
                let (x, y, z) = (c[0], c.get(1).copied().unwrap_or(0), c.get(2).copied().unwrap_or(0));
                self.out.extend([trans(x >> 2), trans(x << 4 | y >> 4), if c.len() > 1 { trans(y << 2 | z >> 6) } else { pad }, if c.len() > 2 { trans(z) } else { pad }]);
            }
            if lf {
                self.out.push(b'\n');
            }
        }
    }

    /// Quoted-printable (CRuby's qpencode), in lines of about `len`.
    fn printable(&mut self, s: &[u8], len: i64) {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let (mut n, mut prev) = (0, None);
        for &c in s {
            if c > 126 || (c < 32 && c != b'\n' && c != b'\t') || c == b'=' {
                self.out.extend([b'=', HEX[(c >> 4) as usize], HEX[(c & 15) as usize]]);
                n += 3;
                prev = None;
            } else {
                if c == b'\n' && matches!(prev, Some(b' ' | b'\t')) {
                    self.out.extend([b'=', c]);
                }
                self.out.push(c);
                n = if c == b'\n' { 0 } else { n + 1 };
                prev = Some(c);
            }
            if n > len {
                self.out.extend(b"=\n");
                n = 0;
                prev = Some(b'\n');
            }
        }
        if n > 0 {
            self.out.extend(b"=\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_of_seven_bits() {
        // against the bits of the two's complement, one by one
        for n in [0, 1, 63, 64, 127, 128, i64::MAX, 0x1234_5678_9abc_def0] {
            for b in [BigInt::from_i64(n), BigInt::from_i64(-n), BigInt::from_i64(n).shl(67), BigInt::from_i64(-n).shl(33)] {
                let want: Vec<u8> = (0..22u64).map(|i| (0..7).map(|k| (b.bit(7 * i + k) as u8) << k).sum()).collect();
                assert_eq!(groups(&b, 22), want, "{n}");
            }
        }
    }
}
