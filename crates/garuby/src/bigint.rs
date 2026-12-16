//! Arbitrary-precision integers for Integer past a Fixnum (docs/bignum.md): sign and magnitude,
//! the magnitude in little-endian 32-bit limbs.  Multiplication is Karatsuba past 48 limbs; division (Knuth's
//! algorithm D) is quadratic, and radix conversion splits by powers of the base.  No heap values here.

use std::cmp::Ordering;

/// `mag` has no high zero limbs; zero is an empty `mag` and not negative.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BigInt {
    pub neg: bool,
    pub mag: Vec<u32>,
}

fn trim(v: &mut Vec<u32>) {
    while v.last() == Some(&0) {
        v.pop();
    }
}

fn mag_cmp(a: &[u32], b: &[u32]) -> Ordering { a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev())) }

fn mag_add(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let mut r = Vec::with_capacity(a.len() + 1);
    let mut c = 0u64;
    for (i, &x) in a.iter().enumerate() {
        let s = x as u64 + *b.get(i).unwrap_or(&0) as u64 + c;
        r.push(s as u32);
        c = s >> 32;
    }
    if c != 0 {
        r.push(c as u32);
    }
    r
}

/// `a - b` for `a >= b`.
fn mag_sub(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut r = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for (i, &x) in a.iter().enumerate() {
        let d = x as i64 - *b.get(i).unwrap_or(&0) as i64 - borrow;
        borrow = (d < 0) as i64;
        r.push(d as u32);
    }
    trim(&mut r);
    r
}

fn mag_mul(a: &[u32], b: &[u32]) -> Vec<u32> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
    if b.len() >= KARATSUBA {
        return karatsuba(a, b);
    }
    let mut r = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut c = 0u64;
        for (j, &y) in b.iter().enumerate() {
            let t = x as u64 * y as u64 + r[i + j] as u64 + c;
            r[i + j] = t as u32;
            c = t >> 32;
        }
        r[i + b.len()] = c as u32;
    }
    trim(&mut r);
    r
}

const KARATSUBA: usize = 48;

/// `a * b` (`a` the longer) as (a1 B + a0)(b1 B + b0) with three half-size products.
fn karatsuba(a: &[u32], b: &[u32]) -> Vec<u32> {
    let h = b.len() / 2;
    let (a0, a1) = a.split_at(h);
    let (b0, b1) = b.split_at(h);
    let (mut a0, mut b0) = (a0.to_vec(), b0.to_vec());
    trim(&mut a0);
    trim(&mut b0);
    let z0 = mag_mul(&a0, &b0);
    let z2 = mag_mul(a1, b1);
    let z1 = mag_sub(&mag_sub(&mag_mul(&mag_add(&a0, a1), &mag_add(&b0, b1)), &z0), &z2);
    let mut r = vec![0u32; a.len() + b.len() + 1];
    for (k, z) in [(0, &z0), (h, &z1), (2 * h, &z2)] {
        let mut c = 0u64;
        let mut i = 0;
        while i < z.len() || c != 0 {
            let t = r[k + i] as u64 + *z.get(i).unwrap_or(&0) as u64 + c;
            r[k + i] = t as u32;
            c = t >> 32;
            i += 1;
        }
    }
    trim(&mut r);
    r
}

/// (quotient, remainder) of a magnitude by one limb `d` (not 0).
fn mag_divrem1(a: &[u32], d: u32) -> (Vec<u32>, u32) {
    let mut q = vec![0u32; a.len()];
    let mut r = 0u64;
    for i in (0..a.len()).rev() {
        let t = r << 32 | a[i] as u64;
        q[i] = (t / d as u64) as u32;
        r = t % d as u64;
    }
    trim(&mut q);
    (q, r as u32)
}

fn shl_bits(a: &[u32], s: u32) -> Vec<u32> {
    if s == 0 {
        return a.to_vec();
    }
    let mut r = Vec::with_capacity(a.len() + 1);
    let mut c = 0u32;
    for &x in a {
        r.push(x << s | c);
        c = x >> (32 - s);
    }
    r.push(c);
    r
}

/// Knuth's algorithm D (Hacker's Delight `divmnu`): (quotient, remainder), `v` not zero.
fn mag_divrem(u: &[u32], v: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if mag_cmp(u, v) == Ordering::Less {
        return (Vec::new(), u.to_vec());
    }
    if v.len() == 1 {
        let (q, r) = mag_divrem1(u, v[0]);
        return (q, if r == 0 { Vec::new() } else { vec![r] });
    }
    let n = v.len();
    let m = u.len() - n;
    let s = v[n - 1].leading_zeros();
    let mut vn = shl_bits(v, s);
    vn.truncate(n);
    let mut un = shl_bits(u, s);
    if un.len() == u.len() {
        un.push(0);
    }
    let mut q = vec![0u32; m + 1];
    const B: u64 = 1 << 32;
    for j in (0..=m).rev() {
        let num = (un[j + n] as u64) << 32 | un[j + n - 1] as u64;
        let mut qhat = num / vn[n - 1] as u64;
        let mut rhat = num % vn[n - 1] as u64;
        while qhat >= B || qhat * vn[n - 2] as u64 > (rhat << 32 | un[j + n - 2] as u64) {
            qhat -= 1;
            rhat += vn[n - 1] as u64;
            if rhat >= B {
                break;
            }
        }
        let (mut borrow, mut carry) = (0i64, 0u64);
        for i in 0..n {
            let p = qhat * vn[i] as u64 + carry;
            carry = p >> 32;
            let t = un[i + j] as i64 - borrow - (p & 0xffff_ffff) as i64;
            un[i + j] = t as u32;
            borrow = (t < 0) as i64;
        }
        let t = un[j + n] as i64 - borrow - carry as i64;
        un[j + n] = t as u32;
        if t < 0 {
            qhat -= 1;
            let mut c = 0u64;
            for i in 0..n {
                let s = un[i + j] as u64 + vn[i] as u64 + c;
                un[i + j] = s as u32;
                c = s >> 32;
            }
            un[j + n] = un[j + n].wrapping_add(c as u32);
        }
        q[j] = qhat as u32;
    }
    trim(&mut q);
    un.truncate(n);
    let mut r = if s == 0 { un } else { (0..n).map(|i| un[i] >> s | un.get(i + 1).map_or(0, |&h| h << (32 - s))).collect() };
    trim(&mut r);
    (q, r)
}

/// The base-`pows[0][0]` digits of `m` (below `pows[i]` squared), most significant first, zero-filled to `pad`.
/// Splitting by the powers keeps the slow one-limb divisions to the small pieces (O(n^2) multiply-adds instead).
fn chunks_of(m: &[u32], pows: &[Vec<u32>], i: usize, pad: Option<usize>, out: &mut Vec<u32>) {
    if i == 0 || m.len() <= 32 {
        let mut c = Vec::new();
        let mut m = m.to_vec();
        while !m.is_empty() {
            let (q, r) = mag_divrem1(&m, pows[0][0]);
            c.push(r);
            m = q;
        }
        if let Some(pad) = pad {
            c.resize(c.len().max(pad), 0);
        }
        out.extend(c.iter().rev());
    } else if mag_cmp(m, &pows[i]) == Ordering::Less {
        chunks_of(m, pows, i - 1, pad, out);
    } else {
        let (q, r) = mag_divrem(m, &pows[i]);
        chunks_of(&q, pows, i - 1, pad.map(|p| p.saturating_sub(1 << i)), out);
        chunks_of(&r, pows, i - 1, Some(1 << i), out);
    }
}

/// The largest power of `base` in a limb, and its exponent.
fn chunk(base: u32) -> (u32, usize) {
    let (mut p, mut k) = (base, 1);
    while let Some(n) = p.checked_mul(base) {
        p = n;
        k += 1;
    }
    (p, k)
}

impl BigInt {
    pub fn from_u64(n: u64) -> BigInt {
        let mut mag = vec![n as u32, (n >> 32) as u32];
        trim(&mut mag);
        BigInt { neg: false, mag }
    }

    pub fn from_i64(n: i64) -> BigInt { BigInt::from_u64(n.unsigned_abs()).with_sign(n < 0) }

    pub fn from_mag(neg: bool, mut mag: Vec<u32>) -> BigInt {
        trim(&mut mag);
        BigInt { neg: neg && !mag.is_empty(), mag }
    }

    fn with_sign(self, neg: bool) -> BigInt { BigInt::from_mag(neg, self.mag) }

    pub fn is_zero(&self) -> bool { self.mag.is_empty() }

    pub fn to_i64(&self) -> Option<i64> {
        if self.mag.len() > 2 {
            return None;
        }
        let m = self.mag.iter().rev().fold(0u64, |a, &x| a << 32 | x as u64);
        if self.neg { 0i64.checked_sub_unsigned(m) } else { i64::try_from(m).ok() }
    }

    /// The bits of the magnitude.
    pub fn bits(&self) -> u64 { self.mag.last().map_or(0, |&h| self.mag.len() as u64 * 32 - h.leading_zeros() as u64) }

    pub fn neg(&self) -> BigInt { BigInt::from_mag(!self.neg, self.mag.clone()) }

    pub fn abs(&self) -> BigInt { BigInt::from_mag(false, self.mag.clone()) }

    pub fn add(&self, o: &BigInt) -> BigInt {
        if self.neg == o.neg {
            return BigInt::from_mag(self.neg, mag_add(&self.mag, &o.mag));
        }
        match mag_cmp(&self.mag, &o.mag) {
            Ordering::Less => BigInt::from_mag(o.neg, mag_sub(&o.mag, &self.mag)),
            _ => BigInt::from_mag(self.neg, mag_sub(&self.mag, &o.mag)),
        }
    }

    pub fn sub(&self, o: &BigInt) -> BigInt { self.add(&o.neg()) }

    pub fn mul(&self, o: &BigInt) -> BigInt { BigInt::from_mag(self.neg != o.neg, mag_mul(&self.mag, &o.mag)) }

    /// Truncating division: (quotient, remainder with the sign of `self`).  `o` is not zero.
    pub fn divrem_trunc(&self, o: &BigInt) -> (BigInt, BigInt) {
        let (q, r) = mag_divrem(&self.mag, &o.mag);
        (BigInt::from_mag(self.neg != o.neg, q), BigInt::from_mag(self.neg, r))
    }

    /// Floor division as Integer#divmod: the remainder has the sign of `o`.  `o` is not zero.
    pub fn divmod_floor(&self, o: &BigInt) -> (BigInt, BigInt) {
        let (q, r) = self.divrem_trunc(o);
        if !r.is_zero() && r.neg != o.neg { (q.sub(&BigInt::from_i64(1)), r.add(o)) } else { (q, r) }
    }

    pub fn pow(&self, mut e: u64) -> BigInt {
        let mut base = self.clone();
        let mut r = BigInt::from_i64(1);
        while e > 0 {
            if e & 1 == 1 {
                r = r.mul(&base);
            }
            e >>= 1;
            if e > 0 {
                base = base.mul(&base);
            }
        }
        r
    }

    /// `self << n`.
    pub fn shl(&self, n: u64) -> BigInt {
        if self.is_zero() {
            return BigInt::default();
        }
        let mut mag = vec![0u32; (n / 32) as usize];
        mag.extend(shl_bits(&self.mag, (n % 32) as u32));
        BigInt::from_mag(self.neg, mag)
    }

    /// `self >> n`, rounding toward negative infinity.
    pub fn shr(&self, n: u64) -> BigInt {
        let (limbs, s) = ((n / 32) as usize, (n % 32) as u32);
        if limbs >= self.mag.len() {
            return BigInt::from_i64(if self.neg { -1 } else { 0 });
        }
        let src = &self.mag[limbs..];
        let mag: Vec<u32> = if s == 0 { src.to_vec() } else { (0..src.len()).map(|i| src[i] >> s | src.get(i + 1).map_or(0, |&h| h << (32 - s))).collect() };
        let r = BigInt::from_mag(self.neg, mag);
        // A negative number that lost a set bit is one less (floor).
        let lost = self.mag[..limbs].iter().any(|&x| x != 0) || (s != 0 && self.mag[limbs] & ((1u32 << s) - 1) != 0);
        if self.neg && lost { r.sub(&BigInt::from_i64(1)) } else { r }
    }

    /// The two's complement in `n` limbs (`n` is more than the magnitude needs).
    fn twos(&self, n: usize) -> Vec<u32> {
        let mut v = self.mag.clone();
        v.resize(n, 0);
        if self.neg {
            let mut c = 1u64;
            for x in v.iter_mut() {
                let t = (!*x) as u64 + c;
                *x = t as u32;
                c = t >> 32;
            }
        }
        v
    }

    fn from_twos(mut v: Vec<u32>) -> BigInt {
        if v.last().is_some_and(|&h| h >> 31 == 1) {
            let mut c = 1u64;
            for x in v.iter_mut() {
                let t = (!*x) as u64 + c;
                *x = t as u32;
                c = t >> 32;
            }
            return BigInt::from_mag(true, v);
        }
        BigInt::from_mag(false, v)
    }

    /// `&` `|` `^` on the two's complements (infinitely sign-extended).
    pub fn bitop(&self, o: &BigInt, f: fn(u32, u32) -> u32) -> BigInt {
        let n = self.mag.len().max(o.mag.len()) + 1;
        let (a, b) = (self.twos(n), o.twos(n));
        BigInt::from_twos(a.iter().zip(&b).map(|(&x, &y)| f(x, y)).collect())
    }

    /// `~self` = `-self - 1`.
    pub fn not(&self) -> BigInt { self.neg().sub(&BigInt::from_i64(1)) }

    /// Bit `i` of the two's complement.
    pub fn bit(&self, i: u64) -> bool {
        let limb = (i / 32) as usize;
        if limb >= self.mag.len() {
            return self.neg;
        }
        self.twos(self.mag.len() + 1)[limb] >> (i % 32) & 1 == 1
    }

    pub fn cmp(&self, o: &BigInt) -> Ordering {
        match (self.neg, o.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => mag_cmp(&self.mag, &o.mag),
            (true, true) => mag_cmp(&o.mag, &self.mag),
        }
    }

    /// The nearest double (ties to even), infinite past the range.
    pub fn to_f64(&self) -> f64 {
        let bits = self.bits();
        let m = if bits <= 64 {
            self.mag.iter().rev().fold(0u64, |a, &x| a << 32 | x as u64) as f64
        } else {
            // The top 64 bits and a sticky bit for the rest: one correct rounding by `as f64`.
            let sh = bits - 64;
            let top = self.abs().shr(sh);
            let mut t = top.mag.iter().rev().fold(0u64, |a, &x| a << 32 | x as u64);
            if top.shl(sh).mag != self.mag {
                t |= 1;
            }
            let mut f = t as f64;
            let mut k = sh;
            while k > 0 && f.is_finite() {
                let step = k.min(1000);
                f *= 2f64.powi(step as i32);
                k -= step;
            }
            f
        };
        if self.neg { -m } else { m }
    }

    /// The integer part of a finite double.
    pub fn from_f64(d: f64) -> BigInt {
        let d = d.trunc();
        if d == 0.0 {
            return BigInt::default();
        }
        let b = d.to_bits();
        let exp = ((b >> 52) & 0x7ff) as i64;
        let frac = b & ((1 << 52) - 1);
        let (m, e) = if exp == 0 { (frac, -1074) } else { (frac | 1 << 52, exp - 1075) };
        let m = BigInt::from_u64(m);
        let r = if e >= 0 { m.shl(e as u64) } else { m.shr((-e) as u64) };
        r.with_sign(d < 0.0)
    }

    /// The digits in `base` (2..=36), lower case, with `-` if negative.
    pub fn to_str_radix(&self, base: u32) -> String {
        if self.is_zero() {
            return "0".into();
        }
        let (p, k) = chunk(base);
        // pows[i] = p ** (2 ** i), up to the first one past the square root of the value.
        let mut pows = vec![vec![p]];
        while pows.last().unwrap().len() * 2 <= self.mag.len() + 1 {
            let t = pows.last().unwrap();
            pows.push(mag_mul(t, t));
        }
        let mut chunks = Vec::new();
        chunks_of(&self.mag, &pows, pows.len() - 1, None, &mut chunks);
        let mut s = String::with_capacity(chunks.len() * k + 1);
        if self.neg {
            s.push('-');
        }
        for (i, &c) in chunks.iter().enumerate() {
            let mut digits = Vec::with_capacity(k);
            let mut c = c;
            for _ in 0..k {
                digits.push(std::char::from_digit(c % base, base).unwrap());
                c /= base;
            }
            let d: String = digits.iter().rev().collect();
            s.push_str(if i == 0 { d.trim_start_matches('0') } else { &d });
        }
        s
    }

    /// The value of `digits` (all valid in `base`, at least one, no sign or `_`).
    pub fn parse(digits: &str, base: u32) -> Option<BigInt> {
        let (p, k) = chunk(base);
        let mut mag: Vec<u32> = Vec::new();
        let bytes = digits.as_bytes();
        let first = bytes.len() % k;
        let mut at = 0;
        while at < bytes.len() {
            let len = if at == 0 && first != 0 { first } else { k };
            let mut v = 0u32;
            for &c in &bytes[at..at + len] {
                v = v * base + (c as char).to_digit(base)?;
            }
            let mul = if len == k { p } else { base.pow(len as u32) };
            let mut c = v as u64;
            for x in mag.iter_mut() {
                let t = *x as u64 * mul as u64 + c;
                *x = t as u32;
                c = t >> 32;
            }
            if c != 0 {
                mag.push(c as u32);
            }
            at += len;
        }
        if bytes.is_empty() {
            return None;
        }
        Some(BigInt::from_mag(false, mag))
    }

    /// For `Hash`: the value's (so equal Integers hash alike).
    pub fn hash64(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ self.neg as u64;
        for &x in &self.mag {
            h = (h ^ x as u64).wrapping_mul(0x100_0000_01b3);
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> BigInt {
        let (neg, d) = match s.strip_prefix('-') {
            Some(d) => (true, d),
            None => (false, s),
        };
        BigInt::parse(d, 10).unwrap().with_sign(neg)
    }

    #[test]
    fn arithmetic() {
        let x = b("18446744073709551616");
        assert_eq!(x.to_str_radix(10), "18446744073709551616");
        assert_eq!(x.to_str_radix(16), "10000000000000000");
        assert_eq!(b("-18446744073709551616").to_str_radix(36), "-3w5e11264sgsg");
        assert_eq!(x.mul(&x).to_str_radix(10), "340282366920938463463374607431768211456");
        assert_eq!(x.sub(&x), BigInt::default());
        // The split conversion against the one-chunk-at-a-time parse, with zero runs inside.
        for (base, e) in [(10, 3000), (7, 1500), (2, 2000), (36, 800)] {
            let y = BigInt::from_i64(10).pow(e).add(&BigInt::from_i64(base as i64 - 1)).mul(&BigInt::from_i64(3).pow(e));
            let s = y.to_str_radix(base);
            assert_eq!(BigInt::parse(&s, base).unwrap(), y);
            assert_eq!(y.neg().to_str_radix(base), format!("-{s}"));
        }
        assert_eq!(BigInt::from_i64(10).pow(1000).to_str_radix(10), format!("1{}", "0".repeat(1000)));
        // Karatsuba (balanced, unbalanced, with zero limbs) against the division.
        let y = BigInt::from_i64(3).pow(9000);
        for z in [BigInt::from_i64(7).pow(4000), BigInt::from_i64(5).pow(700), BigInt::from_i64(1).shl(4000).add(&BigInt::from_i64(1)), y.clone()] {
            let (q, r) = y.mul(&z).add(&BigInt::from_i64(5)).divrem_trunc(&z);
            assert_eq!((q, r), (y.clone(), BigInt::from_i64(5)));
        }
        assert_eq!(b("-18446744073709551616").divmod_floor(&BigInt::from_i64(3)).0.to_str_radix(10), "-6148914691236517206");
        assert_eq!(b("-18446744073709551616").divmod_floor(&BigInt::from_i64(3)).1.to_i64(), Some(2));
        let (q, r) = x.divmod_floor(&BigInt::from_i64(-7));
        assert_eq!((q.to_str_radix(10).as_str(), r.to_i64()), ("-2635249153387078803", Some(-5)));
        let big = BigInt::from_i64(3).pow(200);
        let small = BigInt::from_i64(3).pow(100);
        let (q, r) = big.divmod_floor(&small);
        assert!(q == small && r.is_zero());
        let (q, r) = big.add(&BigInt::from_i64(12345)).divmod_floor(&small.add(&BigInt::from_i64(7)));
        assert_eq!(q.mul(&small.add(&BigInt::from_i64(7))).add(&r), big.add(&BigInt::from_i64(12345)));
        assert_eq!(x.not().to_str_radix(10), "-18446744073709551617");
        assert_eq!(x.bitop(&b("36893488147419103232"), |p, q| p ^ q).to_str_radix(10), "55340232221128654848");
        assert_eq!(b("-18446744073709551616").bitop(&BigInt::from_i64(7), |p, q| p | q).to_str_radix(10), "-18446744073709551609");
        assert_eq!(x.bitop(&BigInt::from_i64(-1), |p, q| p & q), x);
        assert_eq!(BigInt::from_i64(-1).shr(100).to_i64(), Some(-1));
        assert_eq!(BigInt::from_i64(-5).shr(1).to_i64(), Some(-3));
        assert_eq!(BigInt::from_i64(1).shl(64), x);
        assert_eq!(x.to_f64(), 18446744073709551616.0);
        assert_eq!(b("1000000000000000019884624838656"), BigInt::from_f64(1e30));
        assert_eq!(BigInt::from_i64(10).pow(400).to_f64(), f64::INFINITY);
        assert_eq!(b("9007199254740993").to_f64(), 9007199254740992.0);
        let tie = BigInt::from_i64((1 << 53) + 1).shl(20);
        assert_eq!(tie.to_f64(), (1u128 << 73) as f64);
        assert_eq!(tie.add(&BigInt::from_i64(1)).to_f64(), (((1u128 << 53) + 2) << 20) as f64);
        assert!(x.bit(64) && !x.bit(63) && b("-18446744073709551616").bit(1000));
        assert_eq!(BigInt::from_i64(i64::MIN).to_i64(), Some(i64::MIN));
        assert_eq!(b("9223372036854775808").to_i64(), None);
    }
}
