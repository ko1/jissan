//! The encodings of Strings (docs/encoding.md): how bytes are characters, and what two Strings
//! together give (CRuby's encoding.c and the encoding half of string.c).  No heap here: a String
//! is its bytes and its `Tag`.

mod table;
pub mod uni;

use Kind::*;

/// An encoding's number.  UTF-8 is 0, so a header without one says UTF-8; the others have
/// CRuby's (`index`), with ASCII-8BIT in UTF-8's place.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Enc(pub u8);

/// How the bytes of an encoding are characters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Utf8,
    Ascii,
    /// Every byte is a character.
    Single,
    /// Big endian?
    Utf16(bool),
    Utf32(bool),
    EucJp,
    Euc2,
    EucTw,
    Sjis,
    Gbk,
    Cp949,
    Big5,
    Gb18030,
    Cesu8,
    Mule,
    /// A name only: every byte is a character, and it is not ASCII compatible.
    Dummy,
}

/// What is known of the bytes of a String (docs/encoding.md 1), in the bits of `Tag`.
pub const CR_UNKNOWN: u32 = 0;
/// No broken character.  (CRuby's VALID also says that there is a non-ASCII one: here it does not.)
pub const CR_VALID: u32 = 1 << 13;
/// ASCII only, of an ASCII compatible encoding.
pub const CR_ASCII: u32 = 1 << 14 | CR_VALID;
pub const CR_BROKEN: u32 = 1 << 14;
const CR_MASK: u32 = CR_ASCII;
const ENC_SHIFT: u32 = 24;

/// The encoding and the coderange of a String, at their bits of the header's third 32-bit word
/// (heap/object.rs); the other bits are not looked at.
#[derive(Clone, Copy, Debug)]
pub struct Tag(pub u32);

impl Tag {
    pub const UTF8: Tag = Tag(0);
    pub const BINARY: Tag = Tag::new(Enc::BINARY, CR_UNKNOWN);
    /// An ASCII text in US-ASCII: a number's `to_s`.
    pub const ASCII: Tag = Tag::new(Enc::US_ASCII, CR_ASCII);

    #[inline(always)]
    pub const fn new(e: Enc, cr: u32) -> Tag { Tag((e.0 as u32) << ENC_SHIFT | cr) }
    #[inline(always)]
    pub const fn enc(self) -> Enc { Enc((self.0 >> ENC_SHIFT) as u8) }
    #[inline(always)]
    pub const fn cr(self) -> u32 { self.0 & CR_MASK }
    #[inline(always)]
    pub const fn same_enc(self, o: Tag) -> bool { self.0 ^ o.0 < 1 << ENC_SHIFT }
    /// Known to be ASCII only.
    #[inline(always)]
    pub const fn ascii(self) -> bool { self.cr() == CR_ASCII }
    /// Known not to be broken.
    #[inline(always)]
    pub const fn valid(self) -> bool { self.0 & CR_VALID != 0 }

    /// The tag of `self`'s bytes and then `o`'s, if it takes no look at the bytes: the same
    /// encoding, or ASCII after a UTF-8 String.
    #[inline(always)]
    pub fn join(self, o: Tag) -> Option<Tag> {
        if self.same_enc(o) || o.ascii() && self.enc().0 == 0 {
            let cr = if self.valid() && o.valid() { self.0 & o.0 & CR_MASK } else { CR_UNKNOWN };
            return Some(Tag::new(self.enc(), cr));
        }
        None
    }

    /// The tag of a part of the bytes, cut between characters.
    #[inline(always)]
    pub const fn part(self) -> Tag { if self.valid() { self } else { Tag::new(self.enc(), CR_UNKNOWN) } }
    /// The tag of any part of the bytes.
    #[inline(always)]
    pub const fn byte_part(self) -> Tag { if self.ascii() { self } else { Tag::new(self.enc(), CR_UNKNOWN) } }
}

/// A character as a number: its codepoint in the encoding, or `RAW | byte` for a byte that is
/// part of none (over the 32 bits of a codepoint: GB18030's of 4 bytes take them all).
pub type Ch = u64;
pub const RAW: Ch = 1 << 32;

/// Why a codepoint has no bytes in an encoding.
pub enum NoChar {
    /// "invalid codepoint 0x.. in .."
    Invalid,
    /// ".. out of char range"
    Range,
}

const COUNT: usize = table::TABLE.len();

impl Enc {
    pub const UTF8: Enc = Enc(0);
    pub const BINARY: Enc = Enc(1);
    pub const US_ASCII: Enc = Enc(2);
    pub const UTF16BE: Enc = Enc(3);
    pub const UTF16LE: Enc = Enc(4);
    pub const UTF32BE: Enc = Enc(5);
    pub const UTF32LE: Enc = Enc(6);
    pub const EUC_JP: Enc = Enc(10);
    pub const WINDOWS_31J: Enc = Enc(11);

    /// CRuby's number of the encoding (what `<=>` compares), and back.
    pub const fn index(self) -> usize { if self.0 < 2 { 1 - self.0 as usize } else { self.0 as usize } }
    pub fn at(index: usize) -> Option<Enc> { (index < COUNT).then(|| Enc(if index < 2 { 1 - index as u8 } else { index as u8 })) }
    pub fn all() -> impl Iterator<Item = Enc> { (0..COUNT).filter_map(Enc::at) }

    pub fn name(self) -> &'static str { table::TABLE[self.index()].0 }
    pub fn kind(self) -> Kind { table::TABLE[self.index()].1 }
    pub fn aliases(self) -> impl Iterator<Item = &'static str> { table::TABLE[self.index()].2.split(',').filter(|s| !s.is_empty()) }
    /// As error messages show it.
    pub fn shown(self) -> &'static str { if self == Enc::BINARY { "BINARY (ASCII-8BIT)" } else { self.name() } }

    pub fn find(name: &[u8]) -> Option<Enc> { Enc::all().find(|e| e.name().as_bytes().eq_ignore_ascii_case(name) || e.aliases().any(|a| a.as_bytes().eq_ignore_ascii_case(name))) }

    #[inline]
    pub fn ascii_compat(self) -> bool { self.0 < 3 || !matches!(self.kind(), Utf16(_) | Utf32(_) | Dummy) }
    pub fn dummy(self) -> bool { self.kind() == Dummy }
    pub fn unicode(self) -> bool { matches!(self.kind(), Utf8 | Utf16(_) | Utf32(_) | Cesu8) }
    /// Every byte is a character.
    #[inline]
    pub fn single(self) -> bool { matches!(self.kind(), Single | Ascii | Dummy) }
    /// The fewest bytes of a character.
    pub fn min_len(self) -> usize {
        match self.kind() {
            Utf16(_) => 2,
            Utf32(_) => 4,
            _ => 1,
        }
    }

    /// The bytes of the character that starts at `s`, none if there is no whole one.
    pub fn precise_len(self, s: &[u8]) -> Option<usize> {
        let b = *s.first()?;
        let at = |i: usize| s.get(i).copied().unwrap_or(0);
        let in_ = |i: usize, lo: u8, hi: u8| s.get(i).is_some_and(|c| (lo..=hi).contains(c));
        let two = |ok: bool| ok.then_some(2);
        match self.kind() {
            Single | Dummy => Some(1),
            Utf16(be) => {
                let unit = |i: usize| (s.len() >= i + 2).then(|| if be { u16::from_be_bytes([s[i], s[i + 1]]) } else { u16::from_le_bytes([s[i], s[i + 1]]) });
                match unit(0)? {
                    0xd800..=0xdbff => matches!(unit(2), Some(0xdc00..=0xdfff)).then_some(4),
                    0xdc00..=0xdfff => None,
                    _ => Some(2),
                }
            }
            Utf32(be) => {
                let w: [u8; 4] = s.get(..4)?.try_into().unwrap();
                char::from_u32(if be { u32::from_be_bytes(w) } else { u32::from_le_bytes(w) }).map(|_| 4)
            }
            _ if b < 0x80 => Some(1),
            Ascii => None,
            Utf8 => utf8_len(s),
            EucJp => match b {
                0x8e | 0xa1..=0xfe => two(in_(1, 0xa1, 0xfe)),
                0x8f => (in_(1, 0xa1, 0xfe) && in_(2, 0xa1, 0xfe)).then_some(3),
                _ => None,
            },
            Euc2 => two((0xa1..=0xfe).contains(&b) && in_(1, 0xa1, 0xfe)),
            EucTw if b == 0x8e => (in_(1, 0xa1, 0xb0) && in_(2, 0xa1, 0xfe) && in_(3, 0xa1, 0xfe)).then_some(4),
            EucTw => two((0xa1..=0xfe).contains(&b) && in_(1, 0xa1, 0xfe)),
            Sjis => match b {
                0xa1..=0xdf => Some(1),
                0x81..=0x9f | 0xe0..=0xfc => two(matches!(at(1), 0x40..=0x7e | 0x80..=0xfc)),
                _ => None,
            },
            Gbk | Cp949 if b == 0x80 => Some(1),
            Gbk => two(b != 0xff && matches!(at(1), 0x40..=0x7e | 0x80..=0xfe)),
            Cp949 => two(b != 0xff && matches!(at(1), 0x41..=0x5a | 0x61..=0x7a | 0x81..=0xfe)),
            Big5 => two((0xa1..=0xfe).contains(&b) && matches!(at(1), 0x40..=0x7e | 0xa1..=0xfe)),
            Gb18030 => match (b, at(1)) {
                (0x80 | 0xff, _) => None,
                (_, 0x40..=0x7e | 0x80..=0xfe) => Some(2),
                (_, 0x30..=0x39) => (in_(2, 0x81, 0xfe) && in_(3, 0x30, 0x39)).then_some(4),
                _ => None,
            },
            // (UTF-8 up to U+FFFF; above, a surrogate pair of 3 bytes each)
            Cesu8 => match b {
                0xed if in_(1, 0xa0, 0xaf) => (in_(2, 0x80, 0xbf) && at(3) == 0xed && in_(4, 0xb0, 0xbf) && in_(5, 0x80, 0xbf)).then_some(6),
                0xf0.. => None,
                _ => utf8_len(s),
            },
            Mule => {
                let n = match b {
                    0x81..=0x8f => 2,
                    0x90..=0x9b => 3,
                    0x9c | 0x9d => 4,
                    _ => return None,
                };
                (s.len() >= n && s[1..n].iter().all(|c| *c >= 0xa0)).then_some(n)
            }
        }
    }

    /// The bytes to the next character (`rb_enc_mbclen`): of a broken one, the least.  `s` is not empty.
    #[inline]
    pub fn step(self, s: &[u8]) -> usize {
        if self.0 == 0 && s[0] < 0x80 {
            return 1;
        }
        self.precise_len(s).unwrap_or_else(|| self.min_len().min(s.len()))
    }

    /// `step` as `rb_enc_fast_mbclen` counts it: a character that the end of `s` cuts is one.
    pub fn whole_step(self, s: &[u8]) -> usize { if s.len() < 6 && self.precise_len(s).is_none() && self.bad_len(s).1 { s.len() } else { self.step(s) } }

    /// How many bytes at the start of `s`, where there is no character, are one error, and whether
    /// they are the beginning of a character that the end of `s` cuts.
    pub fn bad_len(self, s: &[u8]) -> (usize, bool) {
        match self.kind() {
            Utf8 => match std::str::from_utf8(s) {
                Err(x) if x.valid_up_to() == 0 => x.error_len().map_or((s.len(), true), |n| (n, false)),
                _ => (1, false),
            },
            Utf16(be) => {
                if s.len() < 2 {
                    return (s.len(), true);
                }
                let hi = if be { s[0] } else { s[1] };
                if hi & 0xfc == 0xd8 && s.len() < 4 { (s.len(), true) } else { (2, false) }
            }
            Utf32(_) => if s.len() < 4 { (s.len(), true) } else { (4, false) },
            EucJp => match s {
                [0x8e | 0xa1..=0xfe] => (1, true),
                [0x8f] | [0x8f, 0xa1..=0xfe] => (s.len(), true),
                [0x8f, 0xa1..=0xfe, ..] => (2, false),
                _ => (1, false),
            },
            Sjis => (1, s.len() == 1 && matches!(s[0], 0x81..=0x9f | 0xe0..=0xfc)),
            _ => (1, false),
        }
    }

    /// The character at the start of `s`, and its bytes.
    #[inline]
    pub fn char_at(self, s: &[u8]) -> Option<(Ch, usize)> {
        let b = *s.first()?;
        if b < 0x80 && self.ascii_compat() {
            return Some((b as Ch, 1));
        }
        Some(match self.precise_len(s) {
            Some(n) => (self.code(&s[..n]) as Ch, n),
            None => (RAW | b as Ch, 1),
        })
    }

    /// The codepoint of the one character `c`.
    fn code(self, c: &[u8]) -> u32 {
        match self.kind() {
            Utf8 => std::str::from_utf8(c).ok().and_then(|t| t.chars().next()).map_or(0, |c| c as u32),
            Utf16(be) => {
                let u = |i: usize| if be { u16::from_be_bytes([c[i], c[i + 1]]) } else { u16::from_le_bytes([c[i], c[i + 1]]) } as u32;
                if c.len() == 4 { 0x10000 + ((u(0) - 0xd800) << 10) + (u(2) - 0xdc00) } else { u(0) }
            }
            Utf32(be) => { let w = c.try_into().unwrap(); if be { u32::from_be_bytes(w) } else { u32::from_le_bytes(w) } }
            Cesu8 => {
                let three = |c: &[u8]| (c[0] as u32 & 15) << 12 | (c[1] as u32 & 63) << 6 | c[2] as u32 & 63;
                match c.len() {
                    6 => 0x10000 + ((three(c) - 0xd800) << 10) + (three(&c[3..]) - 0xdc00),
                    3 => three(c),
                    _ => std::str::from_utf8(c).ok().and_then(|t| t.chars().next()).map_or(0, |c| c as u32),
                }
            }
            _ => c.iter().fold(0, |a, &b| a << 8 | b as u32),
        }
    }

    /// Appends the character `c` (`RAW`: its byte).
    pub fn put(self, c: Ch, out: &mut Vec<u8>) {
        if c & RAW != 0 {
            return out.push(c as u8);
        }
        if self.encode(c as u32, out).is_err() {
            debug_assert!(false, "{c:#x} is no character of {}", self.name());
        }
    }

    /// Appends the character of the codepoint `c` (`rb_enc_uint_chr`).
    pub fn encode(self, c: u32, out: &mut Vec<u8>) -> Result<(), NoChar> {
        let uni = |c: u32| char::from_u32(c).ok_or(if c > 0x10ffff { NoChar::Range } else { NoChar::Invalid });
        match self.kind() {
            Utf8 | Cesu8 => {
                let ch = uni(c)?;
                if self.kind() == Cesu8 && c > 0xffff {
                    for u in ch.encode_utf16(&mut [0; 2]) {
                        out.extend([0xe0 | (*u >> 12) as u8, 0x80 | (*u >> 6 & 63) as u8, 0x80 | (*u & 63) as u8]);
                    }
                    return Ok(());
                }
                out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
            }
            Utf16(be) => {
                for u in uni(c)?.encode_utf16(&mut [0; 2]) {
                    out.extend(if be { u.to_be_bytes() } else { u.to_le_bytes() });
                }
            }
            Utf32(be) => {
                let c = uni(c)? as u32;
                out.extend(if be { c.to_be_bytes() } else { c.to_le_bytes() });
            }
            Ascii => match c {
                0..=0x7f => out.push(c as u8),
                0x80..=0xff => return Err(NoChar::Invalid),
                _ => return Err(NoChar::Range),
            },
            Single | Dummy => out.push(u8::try_from(c).map_err(|_| NoChar::Range)?),
            _ => {
                let b = c.to_be_bytes();
                let b = &b[b.iter().position(|b| *b != 0).unwrap_or(3)..];
                if self.precise_len(b) != Some(b.len()) {
                    return Err(NoChar::Invalid);
                }
                out.extend_from_slice(b);
            }
        }
        Ok(())
    }

    /// The coderange of `s`.
    pub fn scan(self, s: &[u8]) -> u32 {
        if self.ascii_compat() && s.is_ascii() {
            return CR_ASCII;
        }
        let ok = match self.kind() {
            Single | Dummy => true,
            Ascii => false,
            _ if self.0 == 0 => std::str::from_utf8(s).is_ok(),
            _ => {
                let mut i = 0;
                while i < s.len() && let Some(n) = self.precise_len(&s[i..]) {
                    i += n;
                }
                i == s.len()
            }
        };
        if ok { CR_VALID } else { CR_BROKEN }
    }

    /// The characters of `s` (`rb_enc_strlen`).
    pub fn count(self, s: &[u8]) -> usize {
        if self.0 == 0 {
            return utf8_count(s);
        }
        if self.single() {
            return s.len();
        }
        self.pieces(s).count()
    }

    /// The characters of `s` as slices.
    pub fn pieces(self, s: &[u8]) -> Pieces<'_> { Pieces { enc: self, s } }

    /// The characters of `s` as numbers.
    pub fn chars(self, s: &[u8]) -> impl Iterator<Item = Ch> + '_ {
        let mut rest = s;
        std::iter::from_fn(move || {
            let (c, n) = self.char_at(rest)?;
            rest = &rest[n..];
            Some(c)
        })
    }

    /// A character of `s` ends before byte `i` (`at_char_right_boundary`): one starts there, or the
    /// one before is whole.
    pub fn ends_at(self, s: &[u8], i: usize) -> bool {
        let h = self.head(s, i);
        h == i || h + self.whole_step(&s[h..]) == i
    }

    /// Where the character that has byte `i` of `s` starts (`rb_enc_left_char_head`).
    pub fn head(self, s: &[u8], i: usize) -> usize {
        if i >= s.len() || self.single() || self.ascii_compat() && s[i] < 0x80 && matches!(self.kind(), Utf8 | EucJp | Euc2 | EucTw | Cesu8 | Mule) {
            return i;
        }
        match self.kind() {
            Utf8 | Cesu8 => {
                let mut h = i;
                while h > 0 && s[h] & 0xc0 == 0x80 {
                    h -= 1;
                }
                h
            }
            Utf32(_) => i & !3,
            Utf16(be) => {
                let u = |i: usize| s.get(if be { i } else { i + 1 }).copied().unwrap_or(0) & 0xfc;
                let h = i & !1;
                if h >= 2 && u(h) == 0xdc && u(h - 2) == 0xd8 { h - 2 } else { h }
            }
            _ => {
                // No byte says where it is: from the last ASCII control or space before.
                let mut h = s[..i].iter().rposition(|b| *b < 0x30).map_or(0, |p| p + 1);
                loop {
                    let n = self.step(&s[h..]);
                    if h + n > i {
                        return h;
                    }
                    h += n;
                }
            }
        }
    }
}

pub struct Pieces<'a> {
    enc: Enc,
    s: &'a [u8],
}

impl<'a> Iterator for Pieces<'a> {
    type Item = &'a [u8];
    fn next(&mut self) -> Option<&'a [u8]> {
        if self.s.is_empty() {
            return None;
        }
        let (c, rest) = self.s.split_at(self.enc.step(self.s));
        self.s = rest;
        Some(c)
    }
}

fn utf8_len(s: &[u8]) -> Option<usize> {
    let n = match s[0] {
        0..=0x7f => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return None,
    };
    s.get(..n).filter(|c| std::str::from_utf8(c).is_ok()).map(|_| n)
}

/// The characters of a UTF-8 text: a byte of a broken sequence is one.
#[inline]
fn utf8_count(b: &[u8]) -> usize {
    if b.is_ascii() {
        return b.len();
    }
    match std::str::from_utf8(b) {
        Ok(s) => s.chars().count(),
        Err(_) => b.utf8_chunks().map(|c| c.valid().chars().count() + c.invalid().len()).sum(),
    }
}

/// A String's bytes and what its header says of them.
#[derive(Clone, Copy)]
pub struct Str<'a> {
    pub b: &'a [u8],
    pub tag: Tag,
}

impl<'a> Str<'a> {
    pub fn enc(&self) -> Enc { self.tag.enc() }
    /// The coderange, counted if it is not known.
    pub fn cr(&self) -> u32 { if self.tag.cr() == CR_UNKNOWN { self.enc().scan(self.b) } else { self.tag.cr() } }
    pub fn is_ascii(&self) -> bool { self.tag.ascii() || self.tag.cr() != CR_BROKEN && self.enc().ascii_compat() && self.b.is_ascii() }
    pub fn is_broken(&self) -> bool { self.cr() == CR_BROKEN }
    pub fn pieces(&self) -> Pieces<'a> { self.enc().pieces(self.b) }

    /// The number of characters.
    #[inline]
    pub fn count(&self) -> usize { if self.tag.ascii() { self.b.len() } else { self.enc().count(self.b) } }
}

/// The encoding of the two together, none if they are incompatible (`rb_enc_compatible` of two Strings).
pub fn compatible(x: Str, y: Str) -> Option<Enc> {
    let (ex, ey) = (x.enc(), y.enc());
    if ex == ey || y.b.is_empty() {
        return Some(ex);
    }
    if x.b.is_empty() {
        return Some(if ex.ascii_compat() && y.is_ascii() { ex } else { ey });
    }
    if !ex.ascii_compat() || !ey.ascii_compat() {
        return None;
    }
    if y.is_ascii() {
        return Some(ex);
    }
    x.is_ascii().then_some(ey)
}

/// The tag of `x << y` (`rb_enc_cr_str_buf_cat`), none if they are incompatible.
pub fn append_tag(x: Str, y: Str) -> Option<Tag> {
    if let Some(t) = x.tag.join(y.tag) {
        return Some(t);
    }
    let (ex, ey) = (x.enc(), y.enc());
    if !ex.ascii_compat() || !ey.ascii_compat() {
        return if y.b.is_empty() { Some(x.tag) } else { x.b.is_empty().then_some(y.tag) };
    }
    if y.is_ascii() {
        return Some(Tag::new(ex, if x.tag.valid() { x.tag.cr() } else { CR_UNKNOWN }));
    }
    x.is_ascii().then(|| Tag::new(ey, if y.tag.valid() { CR_VALID } else { CR_UNKNOWN }))
}

/// Whether two Strings of the same bytes are equal (`rb_str_comparable`).
#[inline]
pub fn comparable(x: Str, y: Str) -> bool { x.tag.same_enc(y.tag) || comparable_slow(x, y) }

#[cold]
#[inline(never)]
fn comparable_slow(x: Str, y: Str) -> bool {
    x.b.is_empty() || y.b.is_empty() || x.is_ascii() && y.enc().ascii_compat() || y.is_ascii() && x.enc().ascii_compat()
}

/// `x == y`.
#[inline]
pub fn equal(x: Str, y: Str) -> bool { x.b == y.b && comparable(x, y) }

/// `x <=> y`.
pub fn compare(x: Str, y: Str) -> std::cmp::Ordering {
    x.b.cmp(y.b).then_with(|| if comparable(x, y) { std::cmp::Ordering::Equal } else if x.enc().index() > y.enc().index() { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less })
}
