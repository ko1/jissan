//! Hash: entries in insertion order; more than `SMALL` of them have an index, a table of their positions by the hash of
//! the key (docs/hash.md).
//!
//! The hash of a key is computed in Rust for Integers, Symbols, Strings and Arrays of them, and
//! from the object id for an object (ids do not change when objects move, heap/).  An object
//! whose class defines `hash` / `eql?` is asked in Ruby, which may collect: the Hash and the key
//! are on `Vm::roots` while that runs, and every entry is read again after it.

use crate::array::Pieces;
use crate::enc::{Enc, Str};
use crate::builtins::{HashWalk, Rec, hash_rec_enter, hash_rec_leave, rec_enter, rec_leave};
use crate::regexp::RegexpData;
use crate::insn::intern;
use crate::value::{ClassId, Kind, Value, symbol_inspect};
use crate::vm::{Args, Builtin, Method, NO_BLOCK, Result, Vm, err};

/// As many entries are looked through one after the other.
const SMALL: usize = 8;
const GONE: u32 = u32::MAX;

#[derive(Debug, Clone)]
pub struct RHash {
    /// (key, value, hash of the key); a deleted entry has the key `Value::UNDEF`.
    entries: Vec<(Value, Value, u64)>,
    /// Empty, or (a power of two) by open addressing the positions + 1 of the entries, 0: free, `GONE`: of an entry that was
    /// deleted, which the next one put there takes.
    index: Vec<u32>,
    /// The places of `index` that are not free: at most half of them, or a search would not end.
    filled: usize,
    live: usize,
    /// No entry before this one is live.
    head: usize,
    /// Changes with every new, deleted or moved entry: what ran Ruby code looks at it before it uses a position from before.
    moves: u32,
    pub default: Value,
    /// `Hash.new { |h, k| }`: a Proc called for a missing key (nil if none).
    pub default_proc: Value,
    /// `compare_by_identity`: keys are the same object, not `eql?`.
    pub identity: bool,
    /// How many iterations (`each` and the like) run over it (CRuby's iter_lev): a new key is then an error.
    iter_lev: IterLev,
    /// The keywords of a call of a `ruby2_keywords` method: as the last of a splat it is keywords again.
    pub keywords: Keywords,
}

/// `RHash::keywords`; a copy has no mark.
#[derive(Debug, Default)]
pub struct Keywords(pub bool);

impl Clone for Keywords {
    fn clone(&self) -> Self { Keywords(false) }
}

/// A copy of a Hash is not being iterated.
#[derive(Debug, Default)]
struct IterLev(u32);

impl Clone for IterLev {
    fn clone(&self) -> Self { IterLev(0) }
}

impl Default for RHash {
    fn default() -> Self { RHash { entries: Vec::new(), index: Vec::new(), filled: 0, live: 0, head: 0, moves: 0, default: Value::NIL, default_proc: Value::NIL, identity: false, iter_lev: IterLev(0), keywords: Keywords(false) } }
}

impl RHash {
    /// The bytes it counts for in the GC's accounting (heap/).
    pub fn bytes(&self) -> usize { self.entries.capacity() * size_of::<(Value, Value, u64)>() + self.index.capacity() * size_of::<u32>() }

    pub fn len(&self) -> usize { self.live }
    pub fn is_empty(&self) -> bool { self.live == 0 }
    /// Entry `i` in order: None past the end, `Some(None)` a deleted one.
    /// Not as a new one, even if it is empty.
    pub(crate) fn special(&self) -> bool { self.identity || self.default != Value::NIL || self.default_proc != Value::NIL }
    pub(crate) fn entry_at(&self, i: usize) -> Option<Option<(Value, Value)>> { (i < self.entries.len()).then(|| self.entry(i)) }
    pub(crate) fn add_iteration(&mut self, by: i32) { self.iter_lev.0 = self.iter_lev.0.wrapping_add_signed(by as _); }
    pub fn iterating(&self) -> bool { self.iter_lev.0 > 0 }

    /// The value of the key `name`.
    pub(crate) fn symbol_value(&self, name: crate::insn::Sym) -> Option<Value> {
        let k = Value::symbol(name);
        if self.index.is_empty() || self.identity {
            return self.entries.iter().find(|e| e.0 == k).map(|e| e.1);
        }
        self.candidates(mix(k.raw())).find(|&i| self.entries[i].0 == k).map(|i| self.entries[i].1)
    }

    /// The live entries, in order.
    pub fn pairs(&self) -> impl Iterator<Item = (Value, Value)> + '_ { self.entries[self.head..].iter().filter(|e| e.0 != Value::UNDEF).map(|e| (e.0, e.1)) }

    /// Entry `i` (a position in `entries`, deleted ones included) if it is live.
    fn entry(&self, i: usize) -> Option<(Value, Value)> { self.entries.get(i).filter(|e| e.0 != Value::UNDEF).map(|e| (e.0, e.1)) }

    pub fn each_value_mut(&mut self, f: &mut impl FnMut(&mut Value)) {
        for e in &mut self.entries {
            if e.0 != Value::UNDEF {
                f(&mut e.0);
                f(&mut e.1);
            }
        }
        f(&mut self.default);
        f(&mut self.default_proc);
    }

    fn insert(&mut self, key: Value, value: Value, hash: u64) {
        self.moves = self.moves.wrapping_add(1);
        if self.entries.len() == self.entries.capacity() && self.entries.len() >= SMALL && 2 * self.live <= self.entries.len() && !self.iterating() {
            self.close_up();
        }
        self.entries.push((key, value, hash));
        self.live += 1;
        let n = self.entries.len();
        // (few again, there may still be a table)
        if n > SMALL || !self.index.is_empty() {
            // (`n` does not grow while the last one comes and goes, the marks do)
            if self.index.len() < 2 * n.max(self.filled + 1) { self.make_index() } else { self.put(hash, n - 1) }
        }
    }

    /// Drops the deleted entries: only while nothing iterates by position.
    #[cold]
    #[inline(never)]
    fn close_up(&mut self) {
        self.entries.retain(|e| e.0 != Value::UNDEF);
        self.head = 0;
        self.moves = self.moves.wrapping_add(1);
        self.make_index();
    }

    /// The table of all live entries, at most half full until there are twice as many.
    #[cold]
    #[inline(never)]
    fn make_index(&mut self) {
        self.index.clear();
        self.filled = 0;
        if self.entries.len() <= SMALL {
            return;
        }
        self.index.resize((4 * self.entries.len()).next_power_of_two(), 0);
        for i in self.head..self.entries.len() {
            if self.entries[i].0 != Value::UNDEF {
                self.put(self.entries[i].2, i);
            }
        }
    }

    fn put(&mut self, hash: u64, i: usize) {
        let mask = self.index.len() - 1;
        let mut at = hash as usize & mask;
        while self.index[at] != 0 && self.index[at] != GONE {
            at = (at + 1) & mask;
        }
        self.filled += (self.index[at] == 0) as usize;
        self.index[at] = u32::try_from(i + 1).ok().filter(|&x| x != GONE).expect("a Hash of 2^32 entries");
    }

    /// The place of the key `k`, if that takes no Ruby code: `k` is a Symbol or another immediate but a Float.  Err: it may.
    #[inline]
    fn quick(&self, k: Value) -> std::result::Result<Option<usize>, ()> {
        // (a Symbol and nil have a class whose `hash` a Hash does not ask, as CRuby)
        if k.is_object() || !(k.is_fixnum() || matches!(k.kind(), Kind::Symbol(_))) {
            return Err(());
        }
        for i in self.candidates(mix(k.raw())) {
            if self.entries[i].0 == k {
                return Ok(Some(i));
            }
            // (an object of the same hash is asked)
            if self.entries[i].0.is_object() {
                return Err(());
            }
        }
        Ok(None)
    }

    /// The live entries whose key has the hash `hash`.
    #[inline]
    fn candidates(&self, hash: u64) -> impl Iterator<Item = usize> + '_ {
        let mask = self.index.len().wrapping_sub(1);
        let mut at = if self.index.is_empty() { 0 } else { hash as usize & mask };
        std::iter::from_fn(move || {
            if self.index.is_empty() {
                while let Some(e) = self.entries.get(at) {
                    at += 1;
                    if e.2 == hash && e.0 != Value::UNDEF {
                        return Some(at - 1);
                    }
                }
                return None;
            }
            loop {
                // (at most half full: there is a free one)
                let i = self.index[at];
                at = (at + 1) & mask;
                if i == GONE {
                    continue;
                }
                let i = i.checked_sub(1)? as usize;
                if self.entries[i].2 == hash {
                    return Some(i);
                }
            }
        })
    }

    fn remove(&mut self, i: usize) -> Value {
        self.moves = self.moves.wrapping_add(1);
        let v = self.entries[i].1;
        if !self.index.is_empty() {
            let mask = self.index.len() - 1;
            let mut at = self.entries[i].2 as usize & mask;
            while self.index[at] as usize != i + 1 {
                at = (at + 1) & mask;
            }
            self.index[at] = GONE;
            // Free, if no way goes on from it; then so are the marks before it.
            if self.index[(at + 1) & mask] == 0 {
                while self.index[at] == GONE {
                    self.index[at] = 0;
                    self.filled -= 1;
                    at = at.wrapping_sub(1) & mask;
                }
            }
        }
        self.entries[i].0 = Value::UNDEF;
        self.entries[i].1 = Value::NIL;
        self.live -= 1;
        if self.live == 0 {
            self.clear();
        } else if i == self.head {
            // (there is a live one)
            while self.entries[self.head].0 == Value::UNDEF {
                self.head += 1;
            }
        }
        // The deleted ones at the end go at once, no other entry moves; those between when there are many, if none iterates.
        while self.entries.last().is_some_and(|e| e.0 == Value::UNDEF) {
            self.entries.pop();
        }
        if self.entries.len() > 64 && 4 * self.live < self.entries.len() && !self.iterating() {
            self.close_up();
        }
        v
    }

    /// The entries of `new`; the rest of this one stays.
    fn take_entries(&mut self, new: RHash) {
        (self.entries, self.index, self.filled, self.live, self.head, self.identity) = (new.entries, new.index, new.filled, new.live, new.head, new.identity);
        self.moves = self.moves.wrapping_add(1);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
        (self.filled, self.live, self.head) = (0, 0, 0);
        self.moves = self.moves.wrapping_add(1);
    }
}

#[cold]
#[inline(never)]
fn adding_while_iterating(set: bool) -> Result<()> { err(ClassId::RUNTIME_ERROR, if set { "can't add a new item into set during iteration" } else { "can't add a new key into hash during iteration" }) }

pub(crate) fn mix(mut x: u64) -> u64 {
    // splitmix64
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn bytes_hash(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &c in b {
        h = (h ^ c as u64).wrapping_mul(0x100_0000_01b3);
    }
    mix(h)
}

/// A String's hash: equal Strings may be of two encodings only if they are ASCII or empty.
/// (`Object#hash` drops the low bits.)
#[inline]
fn str_hash(s: Str) -> u64 {
    let h = bytes_hash(s.b);
    if s.enc() == Enc::UTF8 || s.b.is_empty() || s.is_ascii() { h } else { h ^ (s.enc().0 as u64) << 8 }
}

impl Vm<'_> {
    pub(crate) fn new_hash(&mut self) -> Value { self.new_external(ClassId::HASH, RHash::default()) }

    /// An empty one with room for `n` entries.
    pub(crate) fn new_hash_for(&mut self, n: usize) -> Value { self.new_external(ClassId::HASH, RHash { entries: Vec::with_capacity(n), ..RHash::default() }) }

    pub(crate) fn hash(&self, v: Value) -> Option<&RHash> {
        self.heap.external::<RHash>(v)
    }

    pub(crate) fn hash_mut(&mut self, v: Value) -> &mut RHash {
        self.heap.external_mut::<RHash>(v).expect("not a Hash")
    }

    /// The hash of a key, as `Hash` uses it (and `#hash` returns).
    pub(crate) fn key_hash(&mut self, k: Value, top: usize) -> Result<u64> { self.key_hash_as::<false>(k, top) }

    /// `OWN`: what Kernel#hash is (`super` in the `hash` of a program): the object's own, no `hash` is called for it.
    pub(crate) fn key_hash_as<const OWN: bool>(&mut self, k: Value, top: usize) -> Result<u64> {
        gc_point!(self, k);
        // A Float by its value, -0.0 as 0.0 (they are eql?).
        if let Some(d) = self.float_of(k) {
            return Ok(mix((d + 0.0).to_bits()));
        }
        if !k.is_object() {
            return Ok(mix(k.raw()));
        }
        if let Some(b) = self.bignum_of(k) {
            return Ok(mix(b.hash64()));
        }
        if let Some(s) = self.heap.str(k) {
            return Ok(str_hash(s));
        }
        // A Regexp by source and flags, as Regexp#eql? compares (else a literal evaluated again is a new key).
        if let Some(r) = self.heap.external::<RegexpData>(k) {
            // (the options but `n` and `u`, as CRuby)
            return Ok(mix(bytes_hash(&r.source).wrapping_add(r.flags as u64 & 7)));
        }
        if let Some(m) = self.heap.external::<crate::regexp::MatchDataData>(k) {
            return Ok(mix(crate::regexp::md_hash(self, m)));
        }
        if self.heap.range(k).is_some() && self.class_of(k) == ClassId::RANGE {
            // (as a subclass's, by way of Range#hash)
            return Ok(mix(self.range_hash(k, top)? >> 2));
        }
        if self.array(k).is_some() {
            let walk = hash_rec_enter(self, k);
            if matches!(walk, HashWalk::Recursed) {
                return Ok(mix(0));
            }
            let result = self.array_hash(k, top);
            let recursed = hash_rec_leave(self, matches!(walk, HashWalk::Outermost));
            return if recursed { Ok(mix(0)) } else { result };
        }
        if self.hash(k).is_some() {
            let walk = hash_rec_enter(self, k);
            if matches!(walk, HashWalk::Recursed) {
                return Ok(mix(0));
            }
            let result = self.hash_contents_hash(k, top);
            let recursed = hash_rec_leave(self, matches!(walk, HashWalk::Outermost));
            return if recursed { Ok(mix(0)) } else { result };
        }
        if OWN { Ok(mix(self.heap.identity(k) as u64)) } else { self.key_hash_other(k, top) }
    }

    /// `Range#hash`: from the begin, the end and the exclusion flag, as `eql?` compares them.
    pub(crate) fn range_hash(&mut self, k: Value, top: usize) -> Result<u64> {
        let r = self.push_root(k);
        let Some((b, _, excl)) = self.heap.range(k) else { unreachable!("not a Range") };
        let result = self.key_hash(b, top).and_then(|bh| {
            let Some((_, e, _)) = self.heap.range(self.root(r)) else { unreachable!("not a Range") };
            self.key_hash(e, top).map(|eh| mix(bh.wrapping_mul(31).wrapping_add(eh).wrapping_mul(2).wrapping_add(excl as u64)))
        });
        self.pop_root();
        result
    }

    /// `Hash#hash`: the sum of the entries' hashes, so that the order does not matter.
    fn hash_contents_hash(&mut self, k: Value, top: usize) -> Result<u64> {
        self.check_native_stack()?;
        let r = self.push_root(k);
        let result = self.walking(r, |vm| vm.hash_contents(r, top));
        self.pop_root();
        result.map(mix)
    }

    fn hash_contents(&mut self, r: usize, top: usize) -> Result<u64> {
        let mut h: u64 = self.hash(self.root(r)).unwrap().len() as u64;
        let mut i = 0;
        loop {
            let hh = self.hash(self.root(r)).unwrap();
            if i >= hh.entries.len() {
                break Ok(h);
            }
            let entry = hh.entry(i);
            i += 1;
            let Some((key, val)) = entry else { continue };
            let rv = self.push_root(val);
            let kh = self.key_hash(key, top);
            let vh = match kh {
                Ok(_) => self.key_hash(self.root(rv), top),
                Err(_) => Ok(0),
            };
            self.pop_root();
            match (kh, vh) {
                (Ok(kh), Ok(vh)) => h = h.wrapping_add(mix(kh.wrapping_mul(31).wrapping_add(vh))),
                (Err(e), _) | (_, Err(e)) => break Err(e),
            }
        }
    }

    /// The hash of an Array from its elements (`Array#hash`; `key_hash` adds the recursion check).
    pub(crate) fn array_hash(&mut self, k: Value, top: usize) -> Result<u64> {
        self.check_native_stack()?;
        let r = self.push_root(k);
        let mut h: u64 = 7;
        let mut i = 0;
        let result = loop {
            let Some(&x) = self.array(self.root(r)).unwrap().get(i) else { break Ok(h) };
            match self.key_hash(x, top) {
                Ok(xh) => h = h.wrapping_mul(31).wrapping_add(xh),
                Err(e) => break Err(e),
            }
            i += 1;
        };
        self.pop_root();
        result.map(mix)
    }

    fn key_hash_other(&mut self, k: Value, top: usize) -> Result<u64> {
        let hash = self.hash_sym;
        match self.send_lookup(self.class_of(k), hash) {
            None => Ok(mix(self.heap.identity(k) as u64)),
            Some(Method::Builtin(_, _, ClassId::KERNEL | ClassId::BASIC_OBJECT, m)) if m == hash => Ok(mix(self.heap.identity(k) as u64)),
            Some(_) => {
                let h = self.send(k, hash, &[], top)?;
                if let Some(b) = self.bignum_of(h) {
                    return Ok(mix(b.hash64()));
                }
                if !h.is_fixnum() {
                    let m = if h == Value::NIL { "no implicit conversion from nil to integer".to_string() } else { format!("no implicit conversion of {} into Integer", crate::builtins::operand_name(self, h)) };
                    return err(ClassId::TYPE_ERROR, m);
                }
                Ok(mix(h.as_fixnum() as u64))
            }
        }
    }

    /// `a.eql?(b)` as `Hash` compares keys.
    pub(crate) fn key_eql(&mut self, a: Value, b: Value, top: usize) -> Result<bool> {
        gc_point!(self, a, b);
        if a == b {
            return Ok(true);
        }
        if let (Some(x), Some(y)) = (self.float_of(a), self.float_of(b)) {
            return Ok(x == y);
        }
        if !a.is_object() || !b.is_object() {
            return Ok(false);
        }
        if let (Some(x), Some(y)) = (self.bignum_of(a), self.bignum_of(b)) {
            return Ok(x == y);
        }
        if let (Some(x), Some(y)) = (self.heap.str(a), self.heap.str(b)) {
            return Ok(crate::enc::equal(x, y));
        }
        if let (Some(x), Some(y)) = (self.heap.external::<RegexpData>(a), self.heap.external::<RegexpData>(b)) {
            return Ok(x.source == y.source && x.enc == y.enc && x.flags == y.flags);
        }
        if let Some(r) = crate::regexp::md_eql(self, a, b) {
            return Ok(r);
        }
        if let (Some(x), Some(y)) = (self.array(a), self.array(b)) {
            if x.len() != y.len() {
                return Ok(false);
            }
            let n = x.len();
            // Met again while comparing the same pair: equal (CRuby's recursive_eql).
            if rec_enter(self, Rec::Eql, a, b) {
                return Ok(true);
            }
            let (ra, rb) = (self.push_root(a), self.push_root(b));
            let mut result = Ok(true);
            for i in 0..n {
                let (x, y) = (self.array(self.root(ra)).unwrap()[i], self.array(self.root(rb)).unwrap()[i]);
                match self.key_eql(x, y, top) {
                    // (an `eql?` may have changed one: as long as before, or not eql?, as CRuby)
                    Ok(true) if self.array(self.root(ra)).unwrap().len() == n && self.array(self.root(rb)).unwrap().len() == n => {}
                    Ok(true) => {
                        result = Ok(false);
                        break;
                    }
                    other => {
                        result = other;
                        break;
                    }
                }
            }
            self.pop_root();
            self.pop_root();
            rec_leave(self);
            return result;
        }
        if let (Some(x), Some(y)) = (self.hash(a), self.hash(b)) {
            if x.len() != y.len() {
                return Ok(false);
            }
            if rec_enter(self, Rec::Eql, a, b) {
                return Ok(true);
            }
            let (ra, rb) = (self.push_root(a), self.push_root(b));
            let r = self.walking(ra, |vm| vm.hash_eql_entries(ra, rb, top));
            self.pop_root();
            self.pop_root();
            rec_leave(self);
            return r;
        }
        if self.heap.range(a).is_some() && self.heap.range(b).is_some() && self.class_of(a) == ClassId::RANGE {
            return Ok(crate::array::range_same(self, a, b, top, true)?.truthy());
        }
        let eql = self.eql_sym;
        match self.send_lookup(self.class_of(a), eql) {
            None => Ok(false),
            Some(Method::Builtin(_, _, ClassId::KERNEL | ClassId::BASIC_OBJECT, m)) if m == eql => Ok(false),
            Some(_) => Ok(self.send(a, eql, &[b], top)?.truthy()),
        }
    }

    /// Every entry of the Hash at root `ra` is in that at `rb` with an `eql?` value.
    fn hash_eql_entries(&mut self, ra: usize, rb: usize, top: usize) -> Result<bool> {
        let mut i = 0;
        loop {
            let h = self.hash(self.root(ra)).unwrap();
            if i >= h.entries.len() {
                break Ok(true);
            }
            let entry = h.entry(i);
            i += 1;
            let Some((k, v)) = entry else { continue };
            let rv = self.push_root(v);
            let other = self.hash_get(self.root(rb), k, top);
            let v = self.root(rv);
            self.pop_root();
            match other {
                Ok(Some(w)) => match self.key_eql(v, w, top) {
                    Ok(true) => {}
                    r => break r,
                },
                Ok(None) => break Ok(false),
                Err(e) => break Err(e),
            }
        }
    }

    /// The position of the entry of `k` in Hash `h`.
    fn hash_find(&mut self, h: Value, k: Value, top: usize) -> Result<Option<usize>> {
        let (rh, rk) = (self.push_root(h), self.push_root(k));
        let result = self.hash_find_rooted(rh, rk, top).map(|r| r.0);
        self.pop_root();
        self.pop_root();
        result
    }

    /// The hash of a key in a `compare_by_identity` Hash (no Ruby code runs).
    fn identity_hash(&self, k: Value) -> u64 { if k.is_object() { mix(self.heap.identity(k) as u64) } else { mix(k.raw()) } }

    /// `hash_find` of the roots `rh` and `rk`, and the hash of the key.
    fn hash_find_rooted(&mut self, rh: usize, rk: usize, top: usize) -> Result<(Option<usize>, u64)> {
        gc_point!(self);
        if self.hash(self.root(rh)).unwrap().identity {
            return Ok(self.identity_find(rh, rk));
        }
        let kh = self.key_hash(self.root(rk), top)?;
        let h = self.hash(self.root(rh)).unwrap();
        let first = h.candidates(kh).next();
        match first {
            None if !h.identity => Ok((None, kh)),
            Some(i) if h.entries[i].0 == self.root(rk) => Ok((Some(i), kh)),
            _ => {
                let asked = self.ec.roots.len();
                let r = self.hash_ask(rh, rk, kh, top);
                self.ec.roots.truncate(asked);
                r
            }
        }
    }

    /// The key at root `rk` is the object of an entry.
    fn identity_find(&self, rh: usize, rk: usize) -> (Option<usize>, u64) {
        let (h, k) = (self.hash(self.root(rh)).unwrap(), self.root(rk));
        let kh = self.identity_hash(k);
        (h.candidates(kh).find(|&i| h.entries[i].0 == k), kh)
    }

    /// Asks the keys of the hash `kh` by `eql?`, which may change the Hash: then the candidates are taken anew.  The keys asked
    /// stay on the roots (the caller drops them) and are asked once, so an `eql?` that always changes the Hash ends too.
    fn hash_ask(&mut self, rh: usize, rk: usize, kh: u64, top: usize) -> Result<(Option<usize>, u64)> {
        let asked = self.ec.roots.len();
        'again: loop {
            let h = self.hash(self.root(rh)).unwrap();
            if h.identity {
                return Ok(self.identity_find(rh, rk));
            }
            let moves = h.moves;
            let mut found = h.candidates(kh).filter(|&i| self.ec.roots.len() == asked || !self.ec.roots[asked..].contains(&h.entries[i].0));
            let Some(first) = found.next() else { return Ok((None, kh)) };
            // (most often there is no other one, and no allocation)
            let others: Vec<usize> = found.collect();
            for i in std::iter::once(first).chain(others) {
                let key = self.hash(self.root(rh)).unwrap().entries[i].0;
                let r = self.push_root(key);
                // (the one looked for is asked, as CRuby)
                let same = key == self.root(rk) || self.key_eql(self.root(rk), key, top)?;
                let (h, key) = (self.hash(self.root(rh)).unwrap(), self.root(r));
                if h.moves == moves {
                    if same {
                        return Ok((Some(i), kh));
                    }
                    continue;
                }
                if same && !h.identity && let Some(i) = h.candidates(kh).find(|&i| h.entries[i].0 == key) {
                    return Ok((Some(i), kh));
                }
                continue 'again;
            }
            return Ok((None, kh));
        }
    }

    /// Runs `f`, which goes through the Hash at root `r` by position and may run Ruby code: no new key meanwhile (CRuby's
    /// rb_hash_foreach), so the positions stay.
    pub(crate) fn walking<T>(&mut self, r: usize, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.hash_mut(self.root(r)).iter_lev.0 += 1;
        let x = f(self);
        self.hash_mut(self.root(r)).iter_lev.0 -= 1;
        x
    }

    /// A plain Hash of the entries of `h` (no `hash` is called), `compare_by_identity` as it, without its default.
    pub(crate) fn bare_copy(&mut self, h: Value) -> Value {
        let mut copy = self.hash(h).unwrap().clone();
        (copy.default, copy.default_proc) = (Value::NIL, Value::NIL);
        self.new_external(ClassId::HASH, copy)
    }

    /// `h[k]` of a builtin `Hash#[]` that finds the key and runs no Ruby code.
    #[inline]
    pub(crate) fn hash_quick(&self, h: Value, k: Value) -> Option<Value> {
        let h = if k.is_object() { return None } else { self.hash(h)? };
        h.quick(k).ok()?.map(|i| h.entries[i].1)
    }

    pub(crate) fn hash_get(&mut self, h: Value, k: Value, top: usize) -> Result<Option<Value>> {
        if !k.is_object() && let Ok(found) = self.hash(h).unwrap().quick(k) {
            return Ok(found.map(|i| self.hash(h).unwrap().entries[i].1));
        }
        // (as CRuby: no `hash` for an empty one, but `delete` asks)
        if self.hash(h).unwrap().is_empty() {
            return Ok(None);
        }
        let r = self.push_root(h);
        let found = self.hash_find(h, k, top);
        let h = self.root(r);
        self.pop_root();
        Ok(found?.map(|i| self.hash(h).unwrap().entries[i].1))
    }

    /// `h[k] = v`; a String key is copied (as CRuby does, without freezing it).
    pub(crate) fn hash_set(&mut self, h: Value, k: Value, v: Value, top: usize) -> Result<()> { self.hash_set_as::<true, false>(h, k, v, top) }

    /// `COPY`: a String key is copied; `SET`: Set's message for a new key during iteration.
    /// Const parameters: plain arguments cost `Hash#[]=` about 10 instructions (not inlined).
    pub(crate) fn hash_set_as<const COPY: bool, const SET: bool>(&mut self, h: Value, k: Value, v: Value, top: usize) -> Result<()> {
        if !k.is_object() && let Ok(found) = self.hash(h).unwrap().quick(k) {
            let h = self.hash_mut(h);
            if let Some(i) = found {
                h.entries[i].1 = v;
                return Ok(());
            }
            if h.iterating() {
                return adding_while_iterating(SET);
            }
            let before = h.bytes();
            h.insert(k, v, mix(k.raw()));
            let grown = h.bytes() - before.min(h.bytes());
            if grown > 0 {
                self.heap.charge(grown);
            }
            return Ok(());
        }
        let (rh, rk, rv) = (self.push_root(h), self.push_root(k), self.push_root(v));
        let result = (|| {
            let (found, kh) = self.hash_find_rooted(rh, rk, top)?;
            // (`hash` and `eql?` may have frozen it; a Set does not look)
            if !SET {
                self.check_frozen(self.root(rh))?;
            }
            if let Some(i) = found {
                let v = self.root(rv);
                self.hash_mut(self.root(rh)).entries[i].1 = v;
                return Ok(());
            }
            let identity = self.hash(self.root(rh)).unwrap().identity;
            // A String key is a frozen copy unless it is frozen already or of a subclass (CRuby's rb_hash_key_str).
            let k = self.root(rk);
            let key = match self.string_bytes(k) {
                Some(b) if COPY && !identity && !self.is_frozen(k) && self.real_class(self.class_of(k)) == ClassId::STRING => {
                    let n = b.len();
                    let c = self.new_string_part(ClassId::STRING, k, 0, n, true);
                    self.freeze(c);
                    c
                }
                _ => k,
            };
            let v = self.root(rv);
            let h = self.hash_mut(self.root(rh));
            // Checked here, not before the hashing: no second lookup of the Hash on this path.
            if h.iterating() {
                return adding_while_iterating(SET);
            }
            let before = h.bytes();
            h.insert(key, v, kh);
            let grown = h.bytes().saturating_sub(before);
            self.heap.charge(grown);
            Ok(())
        })();
        self.ec.roots.truncate(rh);
        result
    }

    /// The entries of the Hash at root `from`, which is `walking`, into that at `to`.
    pub(crate) fn put_all(&mut self, from: usize, to: usize, copy: bool, top: usize) -> Result<()> {
        let mut i = 0;
        while let Some(e) = self.hash(self.root(from)).unwrap().entry_at(i) {
            if let Some((k, v)) = e {
                if copy { self.hash_set(self.root(to), k, v, top)? } else { self.hash_set_as::<false, false>(self.root(to), k, v, top)? }
            }
            i += 1;
        }
        Ok(())
    }

    pub(crate) fn hash_delete(&mut self, h: Value, k: Value, top: usize) -> Result<Option<Value>> {
        let r = self.push_root(h);
        let found = self.hash_find(h, k, top);
        let h = self.root(r);
        self.pop_root();
        Ok(found?.map(|i| self.hash_mut(h).remove(i)))
    }
}

/// `Hash#to_h { |k, v| [k2, v2] }` into the Hash at root `rh`.
fn to_h_block(vm: &mut Vm, a: &Args, rh: usize) -> Result<()> {
    let mut i = 0;
    loop {
        let h = vm.hash(vm.recv(a)).unwrap();
        if i >= h.entries.len() {
            return Ok(());
        }
        if let Some((k, v)) = h.entry(i) {
            let e = vm.yield_block(a, &[k, v])?;
            let (k, v) = elem_pair(vm, e, a.top(), None)?;
            vm.hash_set(vm.root(rh), k, v, a.top())?;
        }
        i += 1;
    }
}

/// Read the first key with the builtin getter, then dispatch `dig` on the result.
pub(crate) fn dig(vm: &mut Vm, a: &Args, getter: fn(&mut Vm, Args) -> Result) -> Result {
    if a.argc == 0 {
        return err(ClassId::ARGUMENT_ERROR, "wrong number of arguments (given 0, expected 1+)");
    }
    let v = getter(vm, *a)?;
    if a.argc == 1 || v == Value::NIL {
        return Ok(v);
    }
    let rest: Vec<Value> = (1..a.argc).map(|i| vm.arg(a, i)).collect();
    // A value with no `dig` but a `method_missing` of its own gets the call (CRuby's rb_check_funcall).
    let dig = intern("dig");
    let c = vm.class_of(v);
    if vm.lookup(c, dig).is_none() && vm.is_default(c, intern("method_missing")) {
        let n = vm.class_name(vm.real_class(c)).to_string();
        return err(ClassId::TYPE_ERROR, format!("{n} does not have #dig method"));
    }
    vm.send(v, dig, &rest, a.top())
}

pub(crate) fn hash_aref(vm: &mut Vm, a: Args) -> Result {
    let (h, k) = (vm.recv(&a), vm.arg(&a, 0));
    if let Some(v) = vm.hash_get(h, k, a.top())? {
        return Ok(v);
    }
    let (h, k) = (vm.recv(&a), vm.arg(&a, 0));
    if vm.default_defined {
        let name = vm.default_sym;
        if !matches!(vm.lookup(vm.class_of(h), name), Some(Method::Builtin(_, _, ClassId::HASH, mid)) if mid == name) {
            return vm.send(h, name, &[k], a.top());
        }
    }
    let hash = vm.hash(h).unwrap();
    if hash.default_proc != Value::NIL {
        return vm.call_proc(hash.default_proc, &[h, k], a.top());
    }
    Ok(hash.default)
}

/// The key and value of `e` as a pair (an Array or its `to_ary`); `at` is the index in the messages of Enumerable#to_h.
/// No allocation after the values are read: the caller uses them at once.
fn elem_pair(vm: &mut Vm, e: Value, top: usize, at: Option<usize>) -> Result<(Value, Value)> {
    // The class for the message is read first: `to_ary` may collect.
    let c = vm.real_class(vm.class_of(e));
    let arr = if vm.array(e).is_some() { Some(e) } else { vm.check_array_type(e, top)? };
    let Some(arr) = arr else {
        let c = vm.class_name(c).to_string();
        let w = at.map(|i| format!(" at {i}")).unwrap_or_default();
        return err(ClassId::TYPE_ERROR, format!("wrong element type {c}{w} (expected array)"));
    };
    let p = vm.array(arr).unwrap();
    if p.len() != 2 {
        let n = p.len();
        return match at {
            Some(i) => err(ClassId::ARGUMENT_ERROR, format!("wrong array length at {i} (expected 2, was {n})")),
            None => err(ClassId::ARGUMENT_ERROR, format!("element has wrong array length (expected 2, was {n})")),
        };
    }
    Ok((p[0], p[1]))
}

/// `Hash[h]`, `Hash[[[k, v], ...]]`, `Hash[k, v, ...]`: a Hash of the receiver's class, `initialize` not called.
fn hash_s_create(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
    if a.argc == 1 {
        let o = vm.arg(&a, 0);
        let converted = if vm.hash(o).is_some() {
            Some(o)
        } else {
            crate::builtins::check_funcall_arg(vm, &a, 0, "to_hash", |_| [])?
        };
        if let Some(h) = converted.filter(|&h| h != Value::NIL) {
            let Some(src) = vm.hash(h) else {
                let from = crate::builtins::operand_name(vm, vm.arg(&a, 0));
                let got = crate::builtins::operand_name(vm, h);
                return err(ClassId::TYPE_ERROR, format!("can't convert {from} into Hash ({from}#to_hash gives {got})"));
            };
            let copy = RHash { default: Value::NIL, default_proc: Value::NIL, ..src.clone() };
            return Ok(vm.new_external(c, copy));
        }
        let o = vm.arg(&a, 0);
        let arr = if vm.array(o).is_some() { Some(o) } else { vm.check_array_type(o, a.top())? };
        if let Some(arr) = arr {
            let ra = vm.push_root(arr);
            let h = vm.new_external(c, RHash::default());
            let rh = vm.push_root(h);
            let r = (|| {
                let mut i = 0;
                while let Some(&e) = vm.array(vm.root(ra)).unwrap().get(i) {
                    let pair = if vm.array(e).is_some() { Some(e) } else { vm.check_array_type(e, a.top())? };
                    let Some(pair) = pair else {
                        // read again: the to_ary call may have moved it
                        let e = vm.array(vm.root(ra)).unwrap().get(i).copied().unwrap_or(Value::NIL);
                        let n = crate::builtins::operand_name(vm, e);
                        return err(ClassId::ARGUMENT_ERROR, format!("wrong element type {n} at {i} (expected array)"));
                    };
                    let p = vm.array(pair).unwrap();
                    let (k, v) = match p.len() {
                        1 => (p[0], Value::NIL),
                        2 => (p[0], p[1]),
                        n => return err(ClassId::ARGUMENT_ERROR, format!("invalid number of elements ({n} for 1..2)")),
                    };
                    vm.hash_set(vm.root(rh), k, v, a.top())?;
                    i += 1;
                }
                Ok(())
            })();
            let h = vm.root(rh);
            vm.ec.roots.truncate(ra);
            r?;
            return Ok(h);
        }
    }
    if a.argc % 2 == 1 {
        return err(ClassId::ARGUMENT_ERROR, "odd number of arguments for Hash");
    }
    let h = vm.new_external(c, RHash::default());
    let rh = vm.push_root(h);
    let r = (0..a.argc).step_by(2).try_for_each(|i| vm.hash_set(vm.root(rh), vm.arg(&a, i), vm.arg(&a, i + 1), a.top()));
    let h = vm.pop_root();
    r?;
    Ok(h)
}

/// The argument, a Hash (Check_Type).
fn hash_arg(vm: &Vm, a: &Args) -> Result {
    let v = vm.arg(a, 0);
    if vm.hash(v).is_none() {
        return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected Hash)", crate::builtins::operand_name(vm, v)));
    }
    Ok(v)
}

pub fn define(vm: &mut Vm) {
    let class = ClassId::HASH;
    let meta = vm.classes[class.0 as usize].meta.unwrap();
    vm.def(meta, "[]", -1, hash_s_create);
    vm.def(meta, "ruby2_keywords_hash?", 1, |vm, a| {
        let h = hash_arg(vm, &a)?;
        Ok(Value::bool(vm.hash(h).unwrap().keywords.0))
    });
    vm.def(meta, "ruby2_keywords_hash", 1, |vm, a| {
        let h = hash_arg(vm, &a)?;
        let copy = vm.keyword_hash(h, true);
        vm.heap.copy_slots(vm.arg(&a, 0), copy);
        Ok(copy)
    });
    vm.def(class, "initialize", -1, |vm, mut a| {
        vm.recv_mut(&a)?;
        if a.kw {
            // (`capacity:` is a hint)
            let h = vm.hash(vm.arg(&a, a.argc - 1)).expect("keywords that are not a Hash");
            let capacity = Value::symbol(intern("capacity"));
            let unknown: Vec<String> = h.entries.iter().filter(|e| e.0 != Value::UNDEF).map(|e| e.0).filter(|&k| k != capacity).map(|k| crate::builtins::inspect_plain(vm, k)).collect();
            if !unknown.is_empty() {
                return err(ClassId::ARGUMENT_ERROR, format!("unknown keyword{}: {}", if unknown.len() > 1 { "s" } else { "" }, unknown.join(", ")));
            }
            a.argc -= 1;
        }
        if a.blk != NO_BLOCK {
            let p = vm.block_to_proc(a.blk);
            vm.hash_mut(vm.recv(&a)).default_proc = p;
            return Ok(Value::NIL);
        }
        let d = if a.argc > 0 { vm.arg(&a, 0) } else { Value::NIL };
        vm.hash_mut(vm.recv(&a)).default = d;
        Ok(Value::NIL)
    });
    vm.def(class, "[]", 1, hash_aref);
    // The entries of a Hash put into this one (`update` without a block).
    vm.def(class, "__put_all", 1, |vm, a| {
        // (`to_hash` may have frozen this one)
        if !vm.hash(hash_arg(vm, &a)?).unwrap().is_empty() {
            vm.recv_mut(&a)?;
        }
        let (to, from) = (vm.push_root(vm.recv(&a)), vm.push_root(vm.arg(&a, 0)));
        let r = vm.walking(from, |vm| vm.put_all(from, to, true, a.top()));
        vm.pop_root();
        vm.pop_root();
        r.map(|()| Value::NIL)
    });
    // `__sweep(what) { |k, v| }`: the block for each entry, which `what` 0 deletes if that is true, 1 unless; 2 makes it the
    // value; 3 nothing.  By position: no `hash` and no `eql?`.
    vm.def(class, "__sweep", 1, |vm, a| {
        let what = vm.arg(&a, 0).as_fixnum();
        let r = vm.push_root(vm.recv(&a));
        let x = vm.walking(r, |vm| {
            let mut i = vm.hash(vm.recv(&a)).unwrap().head;
            while let Some(e) = vm.hash(vm.recv(&a)).unwrap().entry_at(i) {
                if let Some((k, v)) = e {
                    let x = vm.yield_block(&a, &[k, v])?;
                    if !(what == 2 || what < 2 && x.truthy() == (what == 0)) {
                        i += 1;
                        continue;
                    }
                    // (the block may have frozen it: `x` stays, nothing is allocated unless it is an error)
                    let h = vm.recv_mut(&a)?;
                    let h = vm.hash_mut(h);
                    // (deleted by the block)
                    if h.entry(i).is_some() {
                        if what == 2 { h.entries[i].1 = x } else { h.remove(i); }
                    }
                }
                i += 1;
            }
            Ok(Value::NIL)
        });
        vm.pop_root();
        x
    });
    // The entry of a key in the other Hash, if it has one, into this one (`slice`).
    vm.def(class, "__pick", 2, |vm, a| {
        if vm.hash(vm.arg(&a, 1)).is_none() {
            return err(ClassId::TYPE_ERROR, "not a Hash");
        }
        if let Some(v) = vm.hash_get(vm.arg(&a, 1), vm.arg(&a, 0), a.top())? {
            vm.hash_set(vm.recv(&a), vm.arg(&a, 0), v, a.top())?;
        }
        Ok(Value::NIL)
    });
    // The entries and the default of `other` instead of these (`replace`).
    vm.def_private(class, "__take", 1, |vm, a| {
        let new = vm.hash(hash_arg(vm, &a)?).unwrap().clone();
        let h = vm.recv_mut(&a)?;
        let old = vm.hash_mut(h);
        (old.default, old.default_proc) = (new.default, new.default_proc);
        old.take_entries(new);
        Ok(vm.recv(&a))
    });
    vm.def(class, "__copy", 0, |vm, a| Ok(vm.bare_copy(vm.recv(&a))));
    vm.def_private(class, "__aref", 1, hash_aref);
    // `delete` for `transform_keys!`: no block, whatever a subclass has.
    vm.def_private(class, "__del", 1, |vm, a| {
        vm.recv_mut(&a)?;
        vm.hash_delete(vm.recv(&a), vm.arg(&a, 0), a.top()).map(|_| Value::NIL)
    });
    let store: Builtin = |vm, a| {
        vm.recv_mut(&a)?;
        let (h, k, v) = (vm.recv(&a), vm.arg(&a, 0), vm.arg(&a, 1));
        vm.hash_set(h, k, v, a.top())?;
        Ok(vm.arg(&a, 1))
    };
    vm.def(class, "[]=", 2, store);
    vm.def(class, "store", 2, store);
    // A new Hash for some entries of this one: `compare_by_identity` as it, no default.
    vm.def_private(class, "__empty", 0, |vm, a| {
        let identity = vm.hash(vm.recv(&a)).unwrap().identity;
        Ok(vm.new_external(ClassId::HASH, RHash { identity, ..RHash::default() }))
    });
    vm.def(class, "__put", 2, store);
    vm.def(class, "__get", 1, |vm, a| Ok(vm.hash_get(vm.recv(&a), vm.arg(&a, 0), a.top())?.unwrap_or(Value::NIL)));
    vm.def(class, "__has", 1, |vm, a| Ok(Value::bool(vm.hash_get(vm.recv(&a), vm.arg(&a, 0), a.top())?.is_some())));
    vm.def(class, "fetch", -1, |vm, a| {
        if !(1..=2).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        }
        let (h, k) = (vm.recv(&a), vm.arg(&a, 0));
        if let Some(v) = vm.hash_get(h, k, a.top())? {
            return Ok(v);
        }
        if a.blk != NO_BLOCK {
            let k = vm.arg(&a, 0);
            return vm.yield_block(&a, &[k]);
        }
        if a.argc > 1 {
            return Ok(vm.arg(&a, 1));
        }
        let k = vm.arg(&a, 0);
        let s = crate::builtins::rb_inspect(vm, k, a.top())?;
        err(ClassId::KEY_ERROR, format!("key not found: {}", String::from_utf8_lossy(vm.string_bytes(s).unwrap_or(b"?"))))
    });
    let has: Builtin = |vm, a| {
        let (h, k) = (vm.recv(&a), vm.arg(&a, 0));
        Ok(Value::bool(vm.hash_get(h, k, a.top())?.is_some()))
    };
    vm.def(class, "key?", 1, has);
    vm.def(class, "has_key?", 1, has);
    vm.def(class, "include?", 1, has);
    vm.def(class, "member?", 1, has);
    vm.def(class, "delete", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let (h, k) = (vm.recv(&a), vm.arg(&a, 0));
        match vm.hash_delete(h, k, a.top())? {
            Some(v) => Ok(v),
            None if a.blk != NO_BLOCK => vm.yield_block(&a, &[vm.arg(&a, 0)]),
            None => Ok(Value::NIL),
        }
    });
    vm.def(class, "shift", 0, |vm, a| {
        vm.recv_mut(&a)?;
        // By the entry's position: no #hash / #eql? call, so no Ruby runs between the read and the remove.
        let h = vm.hash(vm.recv(&a)).unwrap();
        let i = h.head;
        if h.is_empty() {
            return Ok(Value::NIL);
        }
        let (k, v) = (h.entries[i].0, h.entries[i].1);
        let pair = vm.new_array(vec![k, v]);
        vm.hash_mut(vm.recv(&a)).remove(i);
        Ok(pair)
    });
    let size: Builtin = |vm, a| Ok(Value::fixnum(vm.hash(vm.recv(&a)).unwrap().len() as i64).unwrap());
    vm.def(class, "size", 0, size);
    vm.def(class, "length", 0, size);
    vm.def(class, "empty?", 0, |vm, a| Ok(Value::bool(vm.hash(vm.recv(&a)).unwrap().is_empty())));
    vm.def(class, "keys", 0, |vm, a| {
        let k = vm.hash(vm.recv(&a)).unwrap().pairs().map(|p| p.0).collect();
        Ok(vm.new_array(k))
    });
    vm.def(class, "values", 0, |vm, a| {
        let v = vm.hash(vm.recv(&a)).unwrap().pairs().map(|p| p.1).collect();
        Ok(vm.new_array(v))
    });
    vm.def(class, "to_a", 0, |vm, a| {
        // One allocation per pair: each pair is read from the receiver (a root) just before it.
        let out = vm.new_array(Vec::new());
        let r = vm.push_root(out);
        let mut i = 0;
        while let Some(&(k, v, _)) = vm.hash(vm.recv(&a)).unwrap().entries.get(i) {
            if k != Value::UNDEF {
                let pair = vm.new_array(vec![k, v]);
                vm.with_array(vm.root(r), |o| o.push(pair));
            }
            i += 1;
        }
        Ok(vm.pop_root())
    });
    vm.def(class, "to_h", 0, |vm, a| {
        if a.blk == NO_BLOCK {
            let s = vm.recv(&a);
            if vm.real_class(vm.class_of(s)) == ClassId::HASH {
                return Ok(s);
            }
            // A subclass (or a Hash with a singleton class): a plain Hash with the same entries and defaults.
            let body = vm.hash(s).unwrap().clone();
            return Ok(vm.new_external(ClassId::HASH, body));
        }
        // The Hash being built is a root; the receiver is read again after each yield.
        let h = vm.new_hash();
        let rh = vm.push_root(h);
        vm.hash_mut(vm.recv(&a)).iter_lev.0 += 1;
        let r = to_h_block(vm, &a, rh);
        vm.hash_mut(vm.recv(&a)).iter_lev.0 -= 1;
        let h = vm.root(rh);
        vm.ec.roots.truncate(rh);
        r.map(|()| h)
    });
    vm.def(class, "dig", -1, |vm, a| dig(vm, &a, hash_aref));
    // Enumerable#to_h's per-element step (hidden): `self[e[0]] = e[1]`, `e` as CRuby's rb_check_array_type gives it.
    vm.def(class, "__add_pair", 2, |vm, a| {
        let (e, at) = (vm.arg(&a, 0), vm.arg(&a, 1).as_fixnum() as usize);
        let (k, v) = elem_pair(vm, e, a.top(), Some(at))?;
        vm.hash_set(vm.recv(&a), k, v, a.top())?;
        Ok(Value::NIL)
    });
    vm.def(class, "deconstruct_keys", 1, |vm, a| Ok(vm.recv(&a)));
    vm.def(class, "default", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let h = vm.recv(&a);
        let p = vm.hash(h).unwrap().default_proc;
        // With a key, the default proc (if any) is called as `Hash#[]` would.
        if a.argc == 1 && p != Value::NIL {
            let k = vm.arg(&a, 0);
            return vm.call_proc(p, &[h, k], a.top());
        }
        Ok(vm.hash(h).unwrap().default)
    });
    vm.def(class, "default=", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let d = vm.arg(&a, 0);
        let h = vm.hash_mut(vm.recv(&a));
        h.default = d;
        h.default_proc = Value::NIL;
        Ok(d)
    });
    vm.def(class, "clear", 0, |vm, a| {
        vm.recv_mut(&a)?;
        vm.hash_mut(vm.recv(&a)).clear();
        Ok(vm.recv(&a))
    });
    // Iteration: entry by entry, the Hash read again after each `yield`.  Every exit (break,
    // throw, an exception) comes back here as an Err, so the level always goes down again.
    fn each(vm: &mut Vm, a: &Args, what: u8) -> Result {
        if a.blk == NO_BLOCK {
            let name = ["each", "each_key", "each_value"][what as usize];
            return crate::builtins::enumerator(vm, a, name, Value::symbol(intern("size")));
        }
        vm.hash_mut(vm.recv(a)).iter_lev.0 += 1;
        let r = each_entries(vm, a, what);
        vm.hash_mut(vm.recv(a)).iter_lev.0 -= 1;
        r
    }
    #[inline(always)]
    fn each_entries(vm: &mut Vm, a: &Args, what: u8) -> Result {
        let mut i = vm.hash(vm.recv(a)).unwrap().head;
        loop {
            let h = vm.hash(vm.recv(a)).unwrap();
            if i >= h.entries.len() {
                break;
            }
            if let Some((k, v)) = h.entry(i) {
                match what {
                    0 => {
                        let pair = vm.new_array(vec![k, v]);
                        vm.yield_block(a, &[pair])?
                    }
                    1 => vm.yield_block(a, &[k])?,
                    _ => vm.yield_block(a, &[v])?,
                };
            }
            i += 1;
        }
        Ok(vm.recv(a))
    }
    vm.def(class, "each", 0, |vm, a| each(vm, &a, 0));
    vm.def(class, "each_pair", 0, |vm, a| each(vm, &a, 0));
    vm.def(class, "each_key", 0, |vm, a| each(vm, &a, 1));
    vm.def(class, "each_value", 0, |vm, a| each(vm, &a, 2));
    vm.def(class, "rehash", 0, |vm, a| {
        vm.recv_mut(&a)?;
        if vm.hash(vm.recv(&a)).unwrap().iterating() {
            return err(ClassId::RUNTIME_ERROR, "rehash during iteration");
        }
        // Into another one first: a `hash` or `eql?` may look at this one, or raise.
        let h = vm.bare_copy(vm.recv(&a));
        vm.hash_mut(h).clear();
        let (to, from) = (vm.push_root(h), vm.push_root(vm.recv(&a)));
        let r = vm.walking(from, |vm| vm.put_all(from, to, false, a.top()));
        vm.pop_root();
        let h = vm.pop_root();
        r?;
        let new = std::mem::take(vm.hash_mut(h));
        vm.hash_mut(vm.recv(&a)).take_entries(new);
        Ok(vm.recv(&a))
    });
    vm.def(class, "__iterating?", 0, |vm, a| Ok(Value::bool(vm.hash(vm.recv(&a)).unwrap().iterating())));
    // `__iter { }`: the block runs as if inside `each` (for methods that iterate a snapshot, prelude.rb / set.rb).
    vm.def(class, "__iter", 0, |vm, a| {
        vm.hash_mut(vm.recv(&a)).iter_lev.0 += 1;
        let r = vm.yield_block(&a, &[]);
        vm.hash_mut(vm.recv(&a)).iter_lev.0 -= 1;
        r
    });
    // Set#add (set.rb), with CRuby's message for a Set.
    vm.def(class, "__set_add", 1, |vm, a| {
        vm.hash_set_as::<true, true>(vm.recv(&a), vm.arg(&a, 0), Value::TRUE, a.top())?;
        Ok(Value::NIL)
    });
    let inspect: Builtin = |vm, a| {
        if rec_enter(vm, Rec::Inspect, vm.recv(&a), Value::NIL) {
            return Ok(vm.new_ascii(b"{...}"));
        }
        let h = vm.push_root(vm.recv(&a));
        let r = vm.walking(h, |vm| inspect_entries(vm, a));
        vm.pop_root();
        rec_leave(vm);
        r
    };
    vm.def(class, "inspect", 0, inspect);
    vm.def(class, "to_s", 0, inspect);
    vm.def(class, "==", 1, |vm, a| {
        let o = vm.arg(&a, 0);
        let Some(oh) = vm.hash(o) else { return Ok(Value::FALSE) };
        if oh.len() != vm.hash(vm.recv(&a)).unwrap().len() {
            return Ok(Value::FALSE);
        }
        if vm.recv(&a) == o {
            return Ok(Value::TRUE);
        }
        // Met again while comparing the same pair: equal (CRuby's recursive_eql).
        if rec_enter(vm, Rec::Eq, vm.recv(&a), o) {
            return Ok(Value::TRUE);
        }
        let h = vm.push_root(vm.recv(&a));
        let r = vm.walking(h, |vm| equal_entries(vm, a));
        vm.pop_root();
        rec_leave(vm);
        r
    });
    vm.def(class, "eql?", 1, |vm, a| {
        let o = vm.arg(&a, 0);
        if vm.hash(o).is_none() {
            return Ok(Value::FALSE);
        }
        Ok(Value::bool(vm.key_eql(vm.recv(&a), o, a.top())?))
    });
    vm.def(class, "hash", 0, |vm, a| {
        let h = vm.key_hash(vm.recv(&a), a.top())?;
        Ok(Value::fixnum((h >> 2) as i64).unwrap())
    });
    let dup: Builtin = |vm, a| {
        let copy = vm.hash(vm.recv(&a)).unwrap().clone();
        let copy = vm.new_external(ClassId::HASH, copy);
        crate::builtins::subclass_dup(vm, &a, copy)
    };
    vm.def(class, "dup", 0, dup);
    vm.def_private(class, "__dup", 0, dup);
    // A plain Hash copy for the methods written in Ruby that walk a snapshot (a subclass's `each` is not theirs to call).
    vm.def(class, "__dup0", 0, |vm, a| {
        let copy = vm.hash(vm.recv(&a)).unwrap().clone();
        Ok(vm.new_external(ClassId::HASH, copy))
    });
    // Optcarrot needs these (docs/optcarrot.md 4).
    vm.def(class, "compare_by_identity", 0, |vm, a| {
        let h = vm.recv(&a);
        // Already identity: self, even if frozen (CRuby).
        if vm.hash(h).unwrap().identity {
            return Ok(h);
        }
        vm.recv_mut(&a)?;
        let rh = vm.hash(h).unwrap();
        if rh.iterating() {
            return err(ClassId::RUNTIME_ERROR, "compare_by_identity during iteration");
        }
        let hashes: Vec<u64> = vm.hash(h).unwrap().entries.iter().map(|e| if e.0 == Value::UNDEF { 0 } else { vm.identity_hash(e.0) }).collect();
        let rh = vm.hash_mut(h);
        rh.identity = true;
        rh.moves = rh.moves.wrapping_add(1);
        for (e, kh) in rh.entries.iter_mut().zip(hashes) {
            e.2 = kh;
        }
        rh.make_index();
        Ok(h)
    });
    vm.def(class, "compare_by_identity?", 0, |vm, a| Ok(Value::bool(vm.hash(vm.recv(&a)).unwrap().identity)));
}


fn inspect_entries(vm: &mut Vm, a: Args) -> Result {
    let rv = vm.push_root(Value::NIL);
    let r = inspect_entries_rooted(vm, a, rv);
    vm.ec.roots.truncate(rv);
    r
}

/// `rv`: a root for the value of an entry (the `inspect` of the key may delete it, or move it).
fn inspect_entries_rooted(vm: &mut Vm, a: Args, rv: usize) -> Result {
    let mut out = Pieces::default();
    out.text("{");
    let mut i = 0;
    let mut first = true;
    loop {
        let h = vm.hash(vm.recv(&a)).unwrap();
        if i >= h.entries.len() {
            break;
        }
        if let Some((k, v)) = h.entry(i) {
            vm.ec.roots[rv] = v;
            if !first {
                out.text(", ");
            }
            first = false;
            match k.kind() {
                // `name: v` if `name:` is a label, else `"+": v`.
                Kind::Symbol(s) => {
                    let name = s.name();
                    let ins = symbol_inspect(&name);
                    let body = name.strip_suffix(['?', '!']).unwrap_or(&name);
                    let label = !body.is_empty() && !body.starts_with(|c: char| c.is_ascii_digit()) && body.chars().all(|c| c.is_alphanumeric() || c == '_');
                    let shown = if s.raw().is_some() {
                        let res = vm.inspect_enc();
                        vm.new_text(crate::builtins::string_inspect(crate::builtins::sym_own(s).str(), res))
                    } else if label {
                        vm.symbol_string(s)
                    } else if let Some(q) = ins.strip_prefix(':').filter(|q| q.starts_with('"')) {
                        vm.new_text(q.to_string())
                    } else {
                        let res = vm.inspect_enc();
                        vm.new_text(crate::builtins::string_inspect(crate::builtins::sym_own(s).str(), res))
                    };
                    out.inspected(vm, shown, a.top())?;
                    out.text(": ");
                }
                _ => {
                    let s = vm.send(k, intern("inspect"), &[], a.top())?;
                    out.inspected(vm, s, a.top())?;
                    out.text(" => ");
                }
            }
            let s = vm.send(vm.root(rv), intern("inspect"), &[], a.top())?;
            out.inspected(vm, s, a.top())?;
        }
        i += 1;
    }
    out.text("}");
    Ok(out.finish(vm))
}

fn equal_entries(vm: &mut Vm, a: Args) -> Result {
    let mut i = 0;
    loop {
        let h = vm.hash(vm.recv(&a)).unwrap();
        if i >= h.entries.len() {
            break;
        }
        if let Some((k, v)) = h.entry(i) {
            let r = vm.push_root(v);
            let other = vm.hash_get(vm.arg(&a, 0), k, a.top());
            let v = vm.root(r);
            vm.pop_root();
            match other? {
                Some(w) => {
                    if !crate::array::equal(vm, v, w, a.top())? {
                        return Ok(Value::FALSE);
                    }
                }
                None => return Ok(Value::FALSE),
            }
        }
        i += 1;
    }
    Ok(Value::TRUE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a search relies on: half of the places are free, as many as `filled` says are not, and each live entry is found.
    fn sound(h: &RHash) {
        assert_eq!(h.live, h.entries.iter().filter(|e| e.0 != Value::UNDEF).count());
        assert!(h.entries[..h.head].iter().all(|e| e.0 == Value::UNDEF) && h.entries.last().is_none_or(|e| e.0 != Value::UNDEF));
        assert!(h.index.is_empty() || h.index.len().is_power_of_two() && 2 * h.filled <= h.index.len());
        assert_eq!(h.filled, h.index.iter().filter(|&&x| x != 0).count());
        assert_eq!(h.index.is_empty(), h.index.iter().all(|&x| x == 0) && h.index.is_empty());
        for (i, e) in h.entries.iter().enumerate().filter(|(_, e)| e.0 != Value::UNDEF) {
            assert_eq!(h.candidates(e.2).filter(|&j| j == i).count(), 1);
        }
    }

    /// Entries in and out in every order, with few and many of one hash, against a list.
    #[test]
    fn the_index() {
        let mut x: u64 = 1;
        let mut rnd = |n: usize| {
            x = mix(x);
            x as usize % n
        };
        for (keys, hashes) in [(3, 3), (9, 1), (12, 12), (12, 2), (40, 40), (40, 5), (200, 200), (100_000, 100_000)] {
            for what in 0..4 {
                let (mut h, mut list): (RHash, Vec<usize>) = (RHash::default(), Vec::new());
                let hash = |k: usize| mix((k % hashes) as u64);
                let at = |h: &RHash, k: usize| h.candidates(hash(k)).find(|&i| h.entries[i].0 == Value::fixnum(k as i64).unwrap());
                for step in 0..3000 {
                    let k = rnd(keys);
                    let place = at(&h, k);
                    assert_eq!(place.is_some(), list.contains(&k));
                    let iterating = step % 50 > 40;
                    h.iter_lev.0 = iterating as _;
                    // (0: any, 1: the last goes, 2: the first, 3: few stay)
                    match (rnd(4), place) {
                        (0..=1, None) if !iterating => {
                            h.insert(Value::fixnum(k as i64).unwrap(), Value::NIL, hash(k));
                            list.push(k);
                            if what == 1 && rnd(2) == 0 {
                                let i = at(&h, k).unwrap();
                                h.remove(i);
                                list.pop();
                            }
                        }
                        (_, Some(i)) => {
                            h.remove(i);
                            list.retain(|&y| y != k);
                        }
                        _ if what == 2 && !list.is_empty() => {
                            h.remove(h.head);
                            list.remove(0);
                        }
                        _ if what == 3 && list.len() > 5 => {
                            let k = list.remove(rnd(list.len()));
                            let i = at(&h, k).unwrap();
                            h.remove(i);
                        }
                        _ => {}
                    }
                    let keys: Vec<Value> = h.pairs().map(|p| p.0).collect();
                    assert_eq!(keys, list.iter().map(|&k| Value::fixnum(k as i64).unwrap()).collect::<Vec<_>>());
                    sound(&h);
                }
            }
        }
    }
}
