//! What CRuby does with a pattern before and after Onigmo has it (re.c): escapes to characters and the
//! encoding they fix, `Regexp#to_s`, `inspect`, `escape`.

use super::{EXTENDED, IGNORECASE, MULTILINE, NOENC};
use crate::enc::{self, Enc, RAW, Str};

type R<T> = Result<T, String>;

fn bad<T>(m: &str) -> R<T> { Err(m.to_string()) }

pub struct Pre {
    pub text: Vec<u8>,
    /// The encoding that something in the pattern asks for.
    pub fixed: Option<Enc>,
}

/// `rb_reg_preprocess`: the escapes that stand for characters over 127 (`\xE3\x81\x82`, `あ`) become
/// those; comments go.
pub fn preprocess(s: &[u8], e: Enc, flags: u8) -> R<Pre> {
    let mut p = Scan { s, e, i: 0, out: Vec::with_capacity(s.len()), fixed: if e.ascii_compat() { None } else { Some(e) }, property: false };
    p.scan(flags & EXTENDED != 0, false, 0)?;
    let fixed = p.fixed.or(p.property.then_some(e));
    Ok(Pre { text: p.out, fixed })
}

struct Scan<'a> {
    s: &'a [u8],
    e: Enc,
    i: usize,
    out: Vec<u8>,
    fixed: Option<Enc>,
    property: bool,
}

/// `\xHH` and the like: at most `max` digits of base `r` at `at`; the number and how many.
fn digits(s: &[u8], at: usize, max: usize, r: u32) -> (u32, usize) {
    let mut n: u32 = 0;
    let mut k = 0;
    while k < max && let Some(d) = s.get(at + k).and_then(|b| (*b as char).to_digit(r)) {
        n = n.saturating_mul(r).saturating_add(d);
        k += 1;
    }
    (n, k)
}

impl Scan<'_> {
    fn fix(&mut self, to: Enc, m: &str) -> R<()> { if *self.fixed.get_or_insert(to) == to { Ok(()) } else { bad(m) } }

    /// `read_escaped_byte`: the byte of the escape at `self.i`.
    fn escaped_byte(&mut self) -> R<u8> {
        let s = self.s;
        if s.get(self.i) != Some(&b'\\') {
            return bad("too short escaped multibyte character");
        }
        self.i += 1;
        let (mut meta, mut ctrl) = (false, false);
        let code = loop {
            let Some(&c) = s.get(self.i) else { return bad("too short escape sequence") };
            self.i += 1;
            break match c {
                b'\\' => b'\\' as u32,
                b'n' => 10,
                b't' => 9,
                b'r' => 13,
                b'f' => 12,
                b'v' => 11,
                b'a' => 7,
                b'e' => 27,
                b'0'..=b'7' => {
                    let (n, k) = digits(s, self.i - 1, 3, 8);
                    self.i += k - 1;
                    n
                }
                b'x' => {
                    let (n, k) = digits(s, self.i, 2, 16);
                    if k == 0 {
                        return bad("invalid hex escape");
                    }
                    self.i += k;
                    n
                }
                b'M' => {
                    if std::mem::replace(&mut meta, true) {
                        return bad("duplicate meta escape");
                    }
                    if s.get(self.i) == Some(&b'-') && let Some(&c) = s.get(self.i + 1) && c < 0x80 {
                        self.i += 2;
                        if c == b'\\' {
                            continue;
                        }
                        c as u32
                    } else {
                        return bad("too short meta escape");
                    }
                }
                b'C' | b'c' => {
                    if c == b'C' {
                        if s.get(self.i) != Some(&b'-') {
                            return bad("too short control escape");
                        }
                        self.i += 1;
                    }
                    if std::mem::replace(&mut ctrl, true) {
                        return bad("duplicate control escape");
                    }
                    match s.get(self.i) {
                        Some(&c) if c < 0x80 => {
                            self.i += 1;
                            if c == b'\\' {
                                continue;
                            }
                            c as u32
                        }
                        _ => return bad("too short control escape"),
                    }
                }
                _ => return bad("unexpected escape sequence"),
            };
        };
        let Ok(mut b) = u8::try_from(code) else { return bad("invalid escape code") };
        if ctrl {
            b &= 0x1f;
        }
        if meta {
            b |= 0x80;
        }
        Ok(b)
    }

    /// `unescape_escaped_nonascii`: the character that the escapes from here on make.
    fn escaped_char(&mut self) -> R<()> {
        let mut c = vec![self.escaped_byte()?];
        while c.len() < 6 && self.e.precise_len(&c).is_none() && self.e.bad_len(&c).1 {
            c.push(self.escaped_byte()?);
        }
        if self.e.precise_len(&c) != Some(c.len()) {
            return bad("invalid multibyte escape");
        }
        if c.len() > 1 || c[0] >= 0x80 {
            self.out.extend_from_slice(&c);
            return self.fix(self.e, "escaped non ASCII character in UTF-8 regexp");
        }
        self.out.extend_from_slice(format!("\\x{:02X}", c[0]).as_bytes());
        Ok(())
    }

    fn put_unicode(&mut self, c: u32) -> R<()> {
        let Some(ch) = char::from_u32(c) else { return bad("invalid Unicode range") };
        if c < 0x80 {
            self.out.extend_from_slice(format!("\\x{c:02X}").as_bytes());
            return Ok(());
        }
        self.out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
        self.fix(Enc::UTF8, "UTF-8 character in non UTF-8 regexp")
    }

    /// `unescape_nonascii0`.  `group`: up to the `)` of a group that has other options (`depth` of them open).
    fn scan(&mut self, mut extended: bool, group: bool, level: u32) -> R<()> {
        const MULTIBYTE: &str = "invalid multibyte character";
        const NON_ASCII: &str = "non ASCII character in UTF-8 regexp";
        let s = self.s;
        let mut in_class = 0usize;
        let mut parens = 1;
        while self.i < s.len() {
            let start = self.i;
            let Some(n) = self.e.precise_len(&s[start..]) else { return bad(MULTIBYTE) };
            if n > 1 || s[start] >= 0x80 {
                self.out.extend_from_slice(&s[start..start + n]);
                self.i += n;
                self.fix(self.e, NON_ASCII)?;
                continue;
            }
            let c = s[start];
            self.i += 1;
            match c {
                b'\\' => {
                    if self.i == s.len() {
                        return bad("too short escape sequence");
                    }
                    let Some(n) = self.e.precise_len(&s[self.i..]) else { return bad(MULTIBYTE) };
                    if n > 1 {
                        self.out.extend_from_slice(&s[start..self.i + n]);
                        self.i += n;
                        self.fix(self.e, NON_ASCII)?;
                        continue;
                    }
                    let c = s[self.i];
                    self.i += 1;
                    let as_is = match c {
                        b'1'..=b'7' => digits(s, self.i - 1, 3, 8).0 <= 0o177,
                        b'0' | b'x' | b'c' | b'C' | b'M' => false,
                        b'u' => {
                            self.unicode()?;
                            continue;
                        }
                        b'p' | b'P' => {
                            self.property |= self.fixed.is_none();
                            true
                        }
                        _ => true,
                    };
                    if as_is {
                        self.out.extend_from_slice(&[b'\\', c]);
                        continue;
                    }
                    self.i = start;
                    if self.e == Enc::US_ASCII {
                        self.escaped_byte()?;
                        self.out.extend_from_slice(&s[start..self.i]);
                    } else {
                        self.escaped_char()?;
                    }
                }
                b'#' if extended && in_class == 0 => {
                    while self.i < s.len() {
                        let c = s[self.i];
                        self.i += 1;
                        if c == b'\n' {
                            break;
                        }
                        if c >= 0x80 {
                            self.fix(self.e, NON_ASCII)?;
                        }
                    }
                    self.out.extend_from_slice(b"(?#)");
                }
                b'[' => {
                    in_class += 1;
                    self.out.push(c);
                }
                b']' => {
                    in_class = in_class.saturating_sub(1);
                    self.out.push(c);
                }
                b')' => {
                    self.out.push(c);
                    if in_class == 0 && group {
                        parens -= 1;
                        if parens == 0 {
                            return Ok(());
                        }
                    }
                }
                b'(' if in_class == 0 && self.i + 1 < s.len() && s[self.i] == b'?' => {
                    if s[self.i + 1] == b'#' {
                        let back = self.i;
                        let mut closed = false;
                        while !closed && self.i < s.len() {
                            let mut c = s[self.i];
                            self.i += 1;
                            if c == b'\\' || c >= 0x80 {
                                if c >= 0x80 {
                                    self.i -= 1;
                                }
                                let Some(n) = self.e.precise_len(&s[self.i..]) else { return bad(MULTIBYTE) };
                                if s[self.i] >= 0x80 {
                                    self.fix(self.e, NON_ASCII)?;
                                }
                                self.i += n;
                                c = 0;
                            }
                            closed = c == b')';
                        }
                        if closed {
                            self.out.extend_from_slice(b"(?#)");
                        } else {
                            self.i = back;
                            self.out.push(b'(');
                        }
                        continue;
                    }
                    parens += 1;
                    self.out.push(c);
                    // Do the options change `x`?
                    let (mut invert, mut to) = (false, None);
                    for &o in &s[self.i + 1..] {
                        match o {
                            b'x' => to = Some(!invert),
                            b'-' => invert = true,
                            b':' | b')' => {
                                let Some(to) = to.filter(|t| *t != extended) else { break };
                                if o == b')' {
                                    extended = to;
                                    break;
                                }
                                if level > 4000 {
                                    return bad("parse depth limit over");
                                }
                                // (its `)` is that of the inner scan)
                                parens -= 1;
                                self.scan(to, true, level + 1)?;
                                break;
                            }
                            b'i' | b'm' => {}
                            b'a' | b'd' | b'u' if !invert => {}
                            _ => break,
                        }
                    }
                }
                b'(' if in_class == 0 => {
                    parens += 1;
                    self.out.push(c);
                }
                _ => self.out.push(c),
            }
        }
        Ok(())
    }

    /// After `\u`.
    fn unicode(&mut self) -> R<()> {
        let s = self.s;
        if self.i == s.len() {
            return bad("too short escape sequence");
        }
        if s[self.i] != b'{' {
            let (n, k) = digits(s, self.i, 4, 16);
            if k != 4 {
                return bad("invalid Unicode escape");
            }
            self.i += 4;
            return self.put_unicode(n);
        }
        self.i += 1;
        let space = |i: usize| s[i..].iter().take_while(|b| matches!(b, b' ' | 9..=13)).count();
        self.i += space(self.i);
        let mut any = false;
        loop {
            let (n, k) = digits(s, self.i, 9, 16);
            if k == 0 {
                break;
            }
            if k > 6 {
                return bad("invalid Unicode range");
            }
            self.i += k;
            self.put_unicode(n)?;
            any = true;
            self.i += space(self.i);
        }
        if !any || s.get(self.i) != Some(&b'}') {
            return bad("invalid Unicode list");
        }
        self.i += 1;
        Ok(())
    }
}

/// `rb_reg_expr_str`: the source as `inspect` (`term` = `/`) and `to_s` (no `res`) show it.
pub fn expr_bytes(src: Str, res: Option<Enc>, term: Option<u8>) -> Vec<u8> {
    let (b, e) = (src.b, src.enc());
    let quoted = |c: enc::Ch| term.is_some_and(|t| c == t as enc::Ch);
    // (one character that has to be escaped, and the ones that are not ASCII are too)
    let plain = e.ascii_compat() && e.chars(b).all(|c| if c < 0x80 { !quoted(c) && (0x20..0x7f).contains(&c) } else { c & RAW == 0 && Some(e) == res });
    if plain {
        return b.to_vec();
    }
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
            _ if quoted(c) => {
                out.push(b'\\');
                out.extend_from_slice(&b[i..i + n]);
            }
            9..=13 | 0x20..=0x7e => out.extend_from_slice(&b[i..i + n]),
            _ if c & RAW != 0 => out.extend_from_slice(format!("\\x{:02X}", c as u8).as_bytes()),
            0..=0x7f => out.extend_from_slice(format!("\\x{c:02X}").as_bytes()),
            _ if res.is_none() => out.extend_from_slice(&b[i..i + n]),
            _ if e.unicode() => out.extend_from_slice(if c > 0xffff { format!("\\u{{{c:X}}}") } else { format!("\\u{c:04X}") }.as_bytes()),
            _ => out.extend_from_slice(if c > 0xff { format!("\\x{{{c:X}}}") } else { format!("\\x{c:02X}") }.as_bytes()),
        }
        i += n;
    }
    out
}

const OPTIONS: [(u8, u8); 3] = [(MULTILINE, b'm'), (IGNORECASE, b'i'), (EXTENDED, b'x')];

pub fn inspect(src: Str, flags: u8, res: Enc) -> Vec<u8> {
    let mut out = vec![b'/'];
    out.extend(expr_bytes(src, Some(res), Some(b'/')));
    out.push(b'/');
    out.extend(OPTIONS.iter().chain(&[(NOENC, b'n')]).filter(|o| flags & o.0 != 0).map(|o| o.1));
    out
}

/// `rb_reg_str_with_term`: `(?m-ix:..)`.  A source that is one such group already gives its options.
pub fn to_s(src: Str, flags: u8, term: Option<u8>) -> Vec<u8> {
    let e = src.enc();
    let bit = |b: u8| OPTIONS.iter().find(|o| o.1 == b).map(|o| o.0);
    let (mut opts, mut b, mut kind) = (flags & 7, src.b, None);
    while b.len() >= 4 && b.starts_with(b"(?") && e.ascii_compat() {
        let mut p = &b[2..];
        while let Some(&c) = p.first() {
            if let Some(o) = bit(c) {
                opts |= o;
            } else if matches!(c, b'a' | b'd' | b'u') {
                kind = Some(c);
            } else {
                break;
            }
            p = &p[1..];
        }
        if p.len() > 1 && p[0] == b'-' {
            p = &p[1..];
            while let Some(o) = p.first().and_then(|c| bit(*c)) {
                opts &= !o;
                p = &p[1..];
            }
        }
        if p.first() == Some(&b')') {
            b = &p[1..];
            continue;
        }
        if p.len() >= 2 && p[0] == b':' && p.last() == Some(&b')') {
            let inner = &p[1..p.len() - 1];
            let ok = preprocess(inner, e, opts).is_ok_and(|q| q.fixed.is_none_or(|f| f == e) && super::compile::compile_pattern(&q.text, e, opts).is_ok());
            if ok {
                b = inner;
                break;
            }
        }
        (opts, b, kind) = (flags & 7, src.b, None);
        break;
    }
    let mut out = b"(?".to_vec();
    out.extend(OPTIONS.iter().filter(|o| opts & o.0 != 0).map(|o| o.1));
    out.extend(kind);
    if opts != 7 {
        out.push(b'-');
        out.extend(OPTIONS.iter().filter(|o| opts & o.0 == 0).map(|o| o.1));
    }
    out.push(b':');
    // (a comment that the end of the source ends gets a newline)
    let cut = trailing_comment(b, e, opts & EXTENDED != 0);
    let part = |b: &[u8]| expr_bytes(Str { b, tag: src.tag.byte_part() }, None, term);
    out.extend(part(&b[..cut]));
    if cut < b.len() {
        out.extend(part(&b[cut..]));
        out.push(b'\n');
    }
    out.push(b')');
    out
}

/// `rb_reg_trailing_comment_start`: where the comment that has no end begins.
fn trailing_comment(b: &[u8], e: Enc, mut extended: bool) -> usize {
    if !b.contains(&b'#') {
        return b.len();
    }
    let mut at = Vec::new();
    let mut i = 0;
    while i < b.len() {
        at.push(i);
        i += e.step(&b[i..]).max(1);
    }
    // (by characters; one that is not ASCII is 0x80)
    let cs: Vec<u8> = at.iter().map(|&i| e.char_at(&b[i..]).and_then(|c| u8::try_from(c.0).ok()).map_or(0x80, |c| c.min(0x80))).collect();
    let get = |i: usize| cs.get(i).copied().unwrap_or(0);
    let mut groups = Vec::new();
    let (mut class, mut class_start) = (0, 0);
    let mut p = 0;
    while p < cs.len() {
        let start = p;
        let c = cs[p];
        p += 1;
        match c {
            0x80 => class_start = 0,
            b'\\' => {
                while p < cs.len() {
                    let c = get(p);
                    p += 1;
                    let more = c == b'c' || matches!(c, b'C' | b'M') && { p += 1; get(p - 1) == b'-' };
                    if more {
                        p += 1;
                        if get(p - 1) == b'\\' {
                            continue;
                        }
                    }
                    break;
                }
                class_start = 0;
            }
            b'[' => {
                class += 1;
                class_start = 1;
            }
            b']' if class > 0 && class_start == 0 => class -= 1,
            b'^' if class > 0 && class_start == 1 => class_start = 2,
            _ if class > 0 => class_start = 0,
            b'#' if extended => match cs[p..].iter().position(|c| *c == b'\n') {
                Some(k) => p += k + 1,
                None => return at[start],
            },
            b'(' => {
                let mut next = extended;
                if get(p) == b'?' && p + 1 < cs.len() {
                    if get(p + 1) == b'#' {
                        p += 2;
                        while p < cs.len() && cs[p] != b')' {
                            p += 1 + (cs[p] == b'\\') as usize;
                        }
                        p += 1;
                        continue;
                    }
                    let (mut q, mut neg, mut any) = (p + 1, false, false);
                    loop {
                        match get(q) {
                            b'-' => neg = true,
                            b'x' => next = !neg,
                            b'i' | b'm' => {}
                            b'a' | b'd' | b'u' if !neg => {}
                            _ => break,
                        }
                        any = true;
                        q += 1;
                    }
                    match get(q) {
                        b':' => p = q + 1,
                        b')' if any => {
                            p = q + 1;
                            extended = next;
                            continue;
                        }
                        _ => next = extended,
                    }
                }
                groups.push(std::mem::replace(&mut extended, next));
            }
            b')' => {
                if let Some(x) = groups.pop() {
                    extended = x;
                }
            }
            _ => {}
        }
    }
    b.len()
}
