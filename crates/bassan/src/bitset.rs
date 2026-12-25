use std::fmt;

/// A fixed-size set of small integers (value indices).
#[derive(Clone, PartialEq, Eq)]
pub struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    pub fn new(n: usize) -> Self { Self { words: vec![0; n.div_ceil(64)] } }
    pub fn insert(&mut self, i: usize) { self.words[i / 64] |= 1 << (i % 64); }
    pub fn remove(&mut self, i: usize) { self.words[i / 64] &= !(1 << (i % 64)); }
    pub fn contains(&self, i: usize) -> bool { self.words[i / 64] & (1 << (i % 64)) != 0 }
    pub fn clear(&mut self) { self.words.fill(0); }
    pub fn copy_from(&mut self, o: &BitSet) { self.words.copy_from_slice(&o.words); }
    /// Returns whether `self` changed.
    pub fn union_with(&mut self, o: &BitSet) -> bool {
        let mut changed = false;
        for (a, &b) in self.words.iter_mut().zip(&o.words) {
            changed |= *a | b != *a;
            *a |= b;
        }
        changed
    }
    pub fn subtract(&mut self, o: &BitSet) {
        for (a, &b) in self.words.iter_mut().zip(&o.words) {
            *a &= !b;
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(wi, &w)| {
            let mut w = w;
            std::iter::from_fn(move || {
                if w == 0 {
                    return None;
                }
                let bit = w.trailing_zeros() as usize;
                w &= w - 1;
                Some(wi * 64 + bit)
            })
        })
    }
}

impl fmt::Debug for BitSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.debug_set().entries(self.iter()).finish() }
}
