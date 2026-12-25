//! A character class while a pattern is parsed: Onigmo's `CClassNode` (a bit for each single byte character,
//! ranges for the others) and what is done with it.  The steps are Onigmo's, so that what they warn of is too.

use super::uni;
use crate::enc::Enc;

pub const LAST: u32 = !0;
/// More ranges are an error ("too many multibyte code ranges are specified").
const MAX_RANGES: usize = 10000;

#[derive(Clone, Default, Debug)]
pub struct CClass {
    /// By byte, for the characters of one byte.
    pub bs: [u64; 4],
    /// The other characters: sorted, apart from each other.
    pub mb: Option<Vec<(u32, u32)>>,
    pub not: bool,
}

pub enum ClassErr {
    TooManyRanges,
    EmptyRange,
}
pub type R<T> = Result<T, ClassErr>;

/// Set if a character was added twice ("character class has duplicated range").
pub type Dup<'a> = &'a mut bool;

fn add_range(mb: &mut Option<Vec<(u32, u32)>>, mut from: u32, mut to: u32, dup: Option<Dup>) -> R<()> {
    if from > to {
        (from, to) = (to, from);
    }
    let v = mb.get_or_insert_default();
    // (ranges that touch are joined)
    let low = if from == 0 { 0 } else { v.partition_point(|r| from - 1 > r.1) };
    let high = if to == LAST { v.len() } else { v.partition_point(|r| to + 1 >= r.0) }.max(low);
    if v.len() + 1 - (high - low) > MAX_RANGES {
        return Err(ClassErr::TooManyRanges);
    }
    if high > low {
        if let Some(d) = dup && from <= v[low].1 && (v[low].0 <= from || v[low].1 <= to) {
            *d = true;
        }
        from = from.min(v[low].0);
        to = to.max(v[high - 1].1);
    }
    v.splice(low..high, [(from, to)]);
    Ok(())
}

/// The characters of more than one byte: the first codepoint of them.
fn mb_start(e: Enc) -> u32 { if e.min_len() > 1 { 0 } else { 0x80 } }

fn not_ranges(e: Enc, mb: &Option<Vec<(u32, u32)>>) -> Option<Vec<(u32, u32)>> {
    let v = match mb {
        Some(v) if !v.is_empty() => v,
        _ => return Some(vec![(mb_start(e), LAST)]),
    };
    let mut out = None;
    let mut pre = mb_start(e);
    let mut to = 0;
    for &(a, b) in v {
        to = b;
        if pre <= a.wrapping_sub(1) {
            let _ = add_range(&mut out, pre, a.wrapping_sub(1), None);
        }
        if b == LAST {
            break;
        }
        pre = b + 1;
    }
    if to < LAST {
        let _ = add_range(&mut out, to + 1, LAST, None);
    }
    out
}

fn or_ranges(e: Enc, a: &Option<Vec<(u32, u32)>>, not_a: bool, b: &Option<Vec<(u32, u32)>>, not_b: bool, dup: Dup) -> R<Option<Vec<(u32, u32)>>> {
    let (mut a, mut not_a, mut b, mut not_b) = (a, not_a, b, not_b);
    if a.is_none() && b.is_none() {
        return Ok((not_a || not_b).then(|| vec![(mb_start(e), LAST)]));
    }
    if b.is_none() {
        std::mem::swap(&mut a, &mut b);
        std::mem::swap(&mut not_a, &mut not_b);
    }
    if a.is_none() {
        return Ok(if not_a {
            Some(vec![(mb_start(e), LAST)])
        } else if not_b {
            not_ranges(e, b)
        } else {
            b.clone()
        });
    }
    if not_a {
        std::mem::swap(&mut a, &mut b);
        std::mem::swap(&mut not_a, &mut not_b);
    }
    let mut out = if not_a { None } else if not_b { not_ranges(e, b) } else { b.clone() };
    for &(x, y) in a.as_ref().unwrap() {
        add_range(&mut out, x, y, Some(dup))?;
    }
    Ok(out)
}

fn and_ranges(e: Enc, a: &Option<Vec<(u32, u32)>>, not_a: bool, b: &Option<Vec<(u32, u32)>>, not_b: bool) -> R<Option<Vec<(u32, u32)>>> {
    let full = |x: &Option<Vec<(u32, u32)>>, n: bool| if n { not_ranges(e, x) } else { x.clone() };
    let (Some(a), Some(b)) = (full(a, not_a), full(b, not_b)) else { return Ok(None) };
    let (mut i, mut j) = (0, 0);
    let mut out = None;
    while i < a.len() && j < b.len() {
        let (x, y) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        if x <= y {
            add_range(&mut out, x, y, None)?;
        }
        if a[i].1 < b[j].1 { i += 1 } else { j += 1 }
    }
    Ok(out)
}

/// Of ASCII.
pub fn ascii_ctype(c: u32, t: u32) -> bool {
    let Ok(b) = u8::try_from(c) else { return false };
    b < 0x80
        && match t {
            uni::ALPHA => b.is_ascii_alphabetic(),
            uni::BLANK => matches!(b, b' ' | b'\t'),
            uni::CNTRL => b.is_ascii_control(),
            uni::DIGIT => b.is_ascii_digit(),
            uni::GRAPH => b.is_ascii_graphic(),
            uni::LOWER => b.is_ascii_lowercase(),
            uni::PRINT => matches!(b, 0x20..=0x7e),
            uni::PUNCT => b.is_ascii_punctuation(),
            uni::SPACE => matches!(b, 9..=13 | 0x20),
            uni::UPPER => b.is_ascii_uppercase(),
            uni::XDIGIT => b.is_ascii_hexdigit(),
            uni::WORD => b.is_ascii_alphanumeric() || b == b'_',
            uni::ALNUM => b.is_ascii_alphanumeric(),
            _ => true,
        }
}

/// The bytes of character `c`, if there is one.
pub fn code_len(e: Enc, c: u32) -> Option<usize> {
    let mut b = Vec::new();
    if e == Enc::UTF8 {
        // (surrogates too: they are checked elsewhere)
        return match c {
            0..=0x7f => Some(1),
            0x80..=0x7ff => Some(2),
            0x800..=0xffff => Some(3),
            0x10000..=0x10ffff => Some(4),
            _ => None,
        };
    }
    e.encode(c, &mut b).ok().map(|_| b.len())
}

/// `ONIGENC_IS_CODE_CTYPE`, the kinds that every encoding has.
pub fn is_ctype(e: Enc, c: u32, t: u32) -> bool {
    if e.unicode() {
        return if c < 0x80 { ascii_ctype(c, t) } else if t == uni::WORD { uni::is_word(c) } else { uni::within(&uni::ranges(t), c) };
    }
    if c < 0x80 { ascii_ctype(c, t) } else { !e.single() && matches!(t, uni::WORD | uni::GRAPH | uni::PRINT) && code_len(e, c).is_some_and(|n| n > 1) }
}

impl CClass {
    pub fn at(&self, i: u32) -> bool { self.bs[i as usize >> 6] >> (i & 63) & 1 != 0 }
    pub fn set(&mut self, i: u32) { self.bs[i as usize >> 6] |= 1 << (i & 63) }
    pub fn set_dup(&mut self, i: u32, dup: Dup) {
        *dup |= self.at(i);
        self.set(i);
    }
    pub fn set_range(&mut self, a: u32, b: u32, dup: Option<Dup>) {
        let mut d = false;
        (a..=b.min(0xff)).for_each(|i| self.set_dup(i, &mut d));
        if let Some(x) = dup {
            *x |= d;
        }
    }
    pub fn no_bits(&self) -> bool { self.bs == [0; 4] }

    /// `add_code_range`: an empty range is an error.
    pub fn add(&mut self, from: u32, to: u32, dup: Option<Dup>) -> R<()> {
        if from > to {
            return Err(ClassErr::EmptyRange);
        }
        add_range(&mut self.mb, from, to, dup)
    }

    /// The members as Onigmo's `CCLASS` ops test them: `c` is a codepoint of the encoding.
    pub fn has(&self, e: Enc, c: u32) -> bool {
        let mb = e.min_len() > 1 || c > 0xff || code_len(e, c).is_some_and(|n| n > 1);
        let found = if mb { self.mb.as_ref().is_some_and(|v| uni::within(v, c)) } else { self.at(c) };
        found != self.not
    }

    fn bits(&self) -> [u64; 4] { if self.not { self.bs.map(|x| !x) } else { self.bs } }

    pub fn and(&mut self, o: &CClass, e: Enc) -> R<()> {
        let (x, y) = (self.bits(), o.bits());
        let b = std::array::from_fn(|i| x[i] & y[i]);
        self.put(b);
        if !e.single() {
            let r = and_ranges(e, &self.mb, self.not, &o.mb, o.not)?;
            self.mb = if self.not { not_ranges(e, &r) } else { r };
        }
        Ok(())
    }
    pub fn or(&mut self, o: &CClass, e: Enc, dup: Dup) -> R<()> {
        let (x, y) = (self.bits(), o.bits());
        let b = std::array::from_fn(|i| x[i] | y[i]);
        self.put(b);
        if !e.single() {
            let r = or_ranges(e, &self.mb, self.not, &o.mb, o.not, dup)?;
            self.mb = if self.not { not_ranges(e, &r) } else { r };
        }
        Ok(())
    }
    fn put(&mut self, b: [u64; 4]) { self.bs = if self.not { b.map(|x| !x) } else { b } }

    /// The one character that is all of the class (`is_onechar_cclass`).
    pub fn only(&self) -> Option<u32> {
        if self.not {
            return None;
        }
        let mut c = None;
        if let Some(v) = &self.mb {
            match v[..] {
                [(a, b)] if a == b => c = (a > 0xff || !self.at(a)).then_some(a),
                _ => return None,
            }
        }
        match self.bs.iter().map(|x| x.count_ones()).sum::<u32>() {
            0 => c,
            1 if c.is_none() => (0..256).find(|&i| self.at(i)),
            _ => None,
        }
    }

    /// `add_ctype_to_cc`.  `ascii`: only what is ASCII is of the kind.
    pub fn add_ctype(&mut self, t: u32, not: bool, ascii: bool, e: Enc, dup: Dup) -> R<()> {
        if !e.unicode() {
            return self.add_ctype_bytes(t, not, ascii, e, dup);
        }
        let r = uni::ranges(t);
        // (where the characters of more than one byte start)
        let sb = mb_start(e);
        if !ascii {
            return self.add_ranges(&r, sb, not, Some(dup));
        }
        let mut w = CClass::default();
        w.add_ranges(&r, sb, not, None)?;
        if not {
            add_range(&mut w.mb, 0x80, LAST, None)?;
        } else {
            let mut a = CClass::default();
            if sb == 0 { a.mb = Some(vec![(0, 0x7f)]) } else { a.set_range(0, 0x7f, None) }
            w.and(&a, e)?;
        }
        self.or(&w, e, dup)
    }

    fn add_ranges(&mut self, r: &[(u32, u32)], sb: u32, not: bool, mut dup: Option<Dup>) -> R<()> {
        let mut unused = false;
        let dup = dup.as_deref_mut().unwrap_or(&mut unused);
        // The parts below `sb` are bits.
        let mut put = |a: u32, b: u32| {
            if a < sb {
                self.set_range(a, b.min(sb - 1), Some(dup));
            }
            if b >= sb { add_range(&mut self.mb, a.max(sb), b, Some(dup)) } else { Ok(()) }
        };
        if !not {
            return r.iter().try_for_each(|&(a, b)| put(a, b));
        }
        let mut prev = 0;
        for &(a, b) in r {
            if prev < a {
                put(prev, a - 1)?;
            }
            prev = b + 1;
        }
        if prev < 0x7fffffff { put(prev, 0x7fffffff) } else { Ok(()) }
    }

    fn add_ctype_bytes(&mut self, t: u32, not: bool, ascii: bool, e: Enc, dup: Dup) -> R<()> {
        let max = if ascii { 0x80 } else { 0x100 };
        let wide = matches!(t, uni::GRAPH | uni::PRINT | uni::WORD);
        for c in 0..256 {
            let is = is_ctype(e, c, t) && !(wide && c >= max);
            if t == uni::WORD && not && code_len(e, c).is_none() {
                continue;
            }
            if is != not {
                self.set_dup(c, dup);
            }
        }
        let all = if wide { not == ascii } else { not };
        if all && !e.single() {
            add_range(&mut self.mb, mb_start(e), LAST, None)?;
        }
        Ok(())
    }
}
