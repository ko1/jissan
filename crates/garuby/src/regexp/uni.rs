//! The Unicode properties and case foldings of the Regexp engine.  `uni.bin` is made from CRuby's
//! tables by tools/gen_regexp_uni.rb (which has the format); a property is read when a pattern
//! names it, the foldings when a pattern first ignores case.

use std::sync::OnceLock;

static BIN: &[u8] = include_bytes!("uni.bin");

/// The properties that every encoding has, at CRuby's numbers (`ONIGENC_CTYPE_*`).
pub const ALPHA: u32 = 1;
pub const BLANK: u32 = 2;
pub const CNTRL: u32 = 3;
pub const DIGIT: u32 = 4;
pub const GRAPH: u32 = 5;
pub const LOWER: u32 = 6;
pub const PRINT: u32 = 7;
pub const PUNCT: u32 = 8;
pub const SPACE: u32 = 9;
pub const UPPER: u32 = 10;
pub const XDIGIT: u32 = 11;
pub const WORD: u32 = 12;
pub const ALNUM: u32 = 13;
pub const ASCII: u32 = 14;

pub const POSIX: [(&str, u32); 14] = [
    ("alnum", ALNUM), ("alpha", ALPHA), ("blank", BLANK), ("cntrl", CNTRL), ("digit", DIGIT), ("graph", GRAPH), ("lower", LOWER),
    ("print", PRINT), ("punct", PUNCT), ("space", SPACE), ("upper", UPPER), ("xdigit", XDIGIT), ("ascii", ASCII), ("word", WORD),
];

fn word(at: usize) -> usize { u32::from_le_bytes(BIN[at..at + 4].try_into().unwrap()) as usize }

struct Rd(usize);
impl Rd {
    fn num(&mut self) -> u32 {
        let (mut n, mut sh) = (0, 0);
        loop {
            let b = BIN[self.0];
            self.0 += 1;
            n |= ((b & 127) as u32) << sh;
            if b < 128 {
                return n;
            }
            sh += 7;
        }
    }
}

/// The number of the property `name` (lower case, without spaces, `-` and `_`).
pub fn property(name: &[u8]) -> Option<u32> {
    let mut r = Rd(word(0));
    for _ in 0..r.num() {
        let n = r.num() as usize;
        let at = r.0;
        r.0 += n;
        let c = r.num();
        if &BIN[at..at + n] == name {
            return Some(c);
        }
    }
    None
}

/// The characters of property `c`: sorted, apart from each other.
pub fn ranges(c: u32) -> Vec<(u32, u32)> {
    assert!((c as usize) < word(16));
    let mut r = Rd(word(8) + word(word(4) + 4 * c as usize));
    let mut at = 0;
    (0..r.num())
        .map(|_| {
            let a = at + r.num();
            at = a + r.num();
            (a, at)
        })
        .collect()
}

pub fn within(t: &[(u32, u32)], c: u32) -> bool {
    let i = t.partition_point(|r| r.1 < c);
    t.get(i).is_some_and(|r| r.0 <= c)
}

/// `\b`'s idea of a word character (`ONIGENC_IS_MBC_WORD`): below 256 it is CRuby's table for ISO-8859-1, which
/// has `²³¹¼½¾` unlike the property `Word`.
pub fn is_word(c: u32) -> bool {
    if c < 0x80 {
        return (c as u8).is_ascii_alphanumeric() || c == b'_' as u32;
    }
    if c < 0x100 {
        return matches!(c, 0xaa | 0xb2 | 0xb3 | 0xb5 | 0xb9 | 0xba | 0xbc..=0xbe | 0xc0..=0xd6 | 0xd8..=0xf6 | 0xf8..);
    }
    static T: OnceLock<Vec<(u32, u32)>> = OnceLock::new();
    within(T.get_or_init(|| ranges(WORD)), c)
}

/// Up to 3 codepoints.
#[derive(Clone, Copy, Debug)]
pub struct Codes {
    pub n: u8,
    pub c: [u32; 3],
}
impl Codes {
    pub fn one(c: u32) -> Codes { Codes { n: 1, c: [c, 0, 0] } }
    pub fn all(&self) -> &[u32] { &self.c[..self.n as usize] }
}

pub struct Folds {
    /// Sorted by the first.
    fold: Vec<(u32, Codes)>,
    /// (what a character folds to, the characters that do), in the order of CRuby's tables.
    pub un1: Vec<(u32, Vec<u32>)>,
    pub un2: Vec<([u32; 2], Vec<u32>)>,
    pub un3: Vec<([u32; 3], Vec<u32>)>,
    /// `un1` sorted.
    by1: Vec<(u32, u32)>,
    /// (the first character of what one folds to, the one), sorted.
    heads: Vec<(u32, u32)>,
}

pub fn folds() -> &'static Folds {
    static T: OnceLock<Folds> = OnceLock::new();
    T.get_or_init(|| {
        let mut r = Rd(word(12));
        let list = |r: &mut Rd| -> Vec<u32> { (0..r.num()).map(|_| r.num()).collect() };
        let mut fold: Vec<_> = (0..r.num())
            .map(|_| {
                let from = r.num();
                let to = list(&mut r);
                let mut c = [0; 3];
                c[..to.len()].copy_from_slice(&to);
                (from, Codes { n: to.len() as u8, c })
            })
            .collect();
        fold.sort_by_key(|f| f.0);
        let un1: Vec<_> = (0..r.num()).map(|_| (r.num(), list(&mut r))).collect();
        let un2 = (0..r.num()).map(|_| ([r.num(), r.num()], list(&mut r))).collect();
        let un3 = (0..r.num()).map(|_| ([r.num(), r.num(), r.num()], list(&mut r))).collect();
        let mut by1: Vec<_> = un1.iter().enumerate().map(|(i, u): (usize, &(u32, Vec<u32>))| (u.0, i as u32)).collect();
        by1.sort();
        let mut heads: Vec<_> = fold.iter().map(|f| (f.1.c[0], f.0)).collect();
        heads.sort();
        Folds { fold, un1, un2, un3, by1, heads }
    })
}

impl Folds {
    /// What `c` folds to, if that is something else.
    pub fn fold(&self, c: u32) -> Option<Codes> {
        if c < 0x80 {
            return (c as u8).is_ascii_uppercase().then(|| Codes::one(c + 32));
        }
        self.fold.binary_search_by_key(&c, |f| f.0).ok().map(|i| self.fold[i].1)
    }
    /// The characters that fold to `c`.
    pub fn unfold(&self, c: u32) -> &[u32] {
        match self.by1.binary_search_by_key(&c, |f| f.0) {
            Ok(i) => &self.un1[self.by1[i].1 as usize].1,
            Err(_) => &[],
        }
    }
    /// The characters whose folding starts with `c`, but `c` itself.
    pub fn heads(&self, c: u32) -> impl Iterator<Item = u32> + '_ { self.heads[self.heads.partition_point(|h| h.0 < c)..].iter().take_while(move |h| h.0 == c).map(|h| h.1) }
    pub fn unfold2(&self, c: &[u32]) -> &[u32] { self.un2.iter().find(|u| u.0 == c).map_or(&[], |u| &u.1) }
    pub fn unfold3(&self, c: &[u32]) -> &[u32] { self.un3.iter().find(|u| u.0 == c).map_or(&[], |u| &u.1) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables() {
        assert_eq!(property(b"alpha"), Some(ALPHA));
        assert_eq!(property(b"nothing"), None);
        for p in 0..word(16) as u32 {
            let r = ranges(p);
            assert!(r.iter().all(|x| x.0 <= x.1) && r.windows(2).all(|w| w[0].1 < w[1].0), "{p}");
        }
        let hira = ranges(property(b"hiragana").unwrap());
        assert!(within(&hira, 'あ' as u32) && !within(&hira, 'ア' as u32));
        let f = folds();
        assert_eq!(f.fold(0xdf).unwrap().all(), [0x73, 0x73]);
        assert_eq!(f.unfold(b'k' as u32), [b'K' as u32, 0x212a]);
        assert_eq!(f.unfold2(&[0x73, 0x73]), [0xdf, 0x1e9e, 0x1df95]);
    }
}
