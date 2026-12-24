//! Random: MT19937 with CRuby's seeding, `genrand_real` and `limited_rand` (random.c), so a seed gives
//! CRuby's sequence.  Seeds are fixnums (no Bignum).  A Random object is a Plain object whose `@__rng`
//! indexes `Vm::rng.gens` (the table only grows); `gens[0]` is the default generator of Kernel#rand.

use crate::bigint::BigInt;
use crate::builtins::{int_at, keyword_arg, keyword_args, num2long};
use crate::insn::intern;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Result, Vm, err};

const N: usize = 624;

pub struct Gen {
    mt: Box<[u32; N]>,
    idx: usize,
    seed: i64,
}

#[derive(Default)]
pub struct Rng {
    gens: Vec<Gen>,
}

impl Gen {
    fn init_genrand(s: u32) -> ([u32; N], usize) {
        let mut mt = [0u32; N];
        mt[0] = s;
        for j in 1..N {
            mt[j] = 1812433253u32.wrapping_mul(mt[j - 1] ^ (mt[j - 1] >> 30)).wrapping_add(j as u32);
        }
        (mt, N)
    }

    fn init_by_array(key: &[u32]) -> ([u32; N], usize) {
        let (mut mt, idx) = Self::init_genrand(19650218);
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..N.max(key.len()) {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1664525)).wrapping_add(key[j]).wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1566083941)).wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        (mt, idx)
    }

    /// rand_init: the 32-bit words of |seed|; one word is `init_genrand`, more `init_by_array`
    /// (a top word of 1 is dropped, CRuby's "leading-zero-guard").
    fn new(seed: i64) -> Gen {
        let a = seed.unsigned_abs();
        let (lo, hi) = (a as u32, (a >> 32) as u32);
        let (mt, idx) = if hi == 0 {
            Self::init_genrand(lo)
        } else if hi == 1 {
            Self::init_by_array(&[lo])
        } else {
            Self::init_by_array(&[lo, hi])
        };
        Gen { mt: Box::new(mt), idx, seed }
    }

    fn u32(&mut self) -> u32 {
        if self.idx >= N {
            let mt = &mut *self.mt;
            let mix = |u: u32, v: u32| (u & 0x8000_0000) | (v & 0x7fff_ffff);
            let twist = |u: u32, v: u32| (mix(u, v) >> 1) ^ if v & 1 != 0 { 0x9908_b0df } else { 0 };
            for k in 0..N - 397 {
                mt[k] = mt[k + 397] ^ twist(mt[k], mt[k + 1]);
            }
            for k in N - 397..N - 1 {
                mt[k] = mt[k + 397 - N] ^ twist(mt[k], mt[k + 1]);
            }
            mt[N - 1] = mt[396] ^ twist(mt[N - 1], mt[0]);
            self.idx = 0;
        }
        let mut y = self.mt[self.idx];
        self.idx += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    fn real(&mut self, excl: bool) -> f64 {
        let (a, b) = (self.u32(), self.u32());
        pair_to_real(a, b, excl)
    }

    /// limited_rand: [0, limit] by masking and retrying.
    fn limited(&mut self, limit: u64) -> u64 {
        if limit == 0 {
            return 0;
        }
        let mut mask = limit;
        for s in [1, 2, 4, 8, 16, 32] {
            mask |= mask >> s;
        }
        if limit > 0xffff_ffff {
            'retry: loop {
                let mut val = 0u64;
                for i in (0..2).rev() {
                    if (mask >> (i * 32)) & 0xffff_ffff != 0 {
                        val |= (self.u32() as u64) << (i * 32);
                        val &= mask;
                        if limit < val {
                            continue 'retry;
                        }
                    }
                }
                return val;
            }
        }
        loop {
            let v = self.u32() as u64 & mask;
            if v <= limit {
                return v;
            }
        }
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            let r = self.u32().to_le_bytes();
            let take = (n - out.len()).min(4);
            out.extend_from_slice(&r[..take]);
        }
        out
    }
}

/// [0, 1) (excl) or [0, 1] with 53 bits.
fn pair_to_real(a: u32, b: u32, excl: bool) -> f64 {
    if excl {
        ((a >> 5) as f64 * 67108864.0 + (b >> 6) as f64) * (1.0 / 9007199254740992.0)
    } else {
        let x = ((a as u128) << 32) | b as u128;
        ((((x * ((1u128 << 53) | 1)) >> 64) as u64) as f64) * (1.0 / 9007199254740992.0)
    }
}

/// A fresh seed (62 bits of /dev/urandom; CRuby's is 128 bits).
fn new_seed() -> i64 {
    let mut buf = [0u8; 8];
    let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf)).is_ok();
    if !ok {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        buf = (t ^ (std::process::id() as u64) << 32).to_le_bytes();
    }
    (u64::from_le_bytes(buf) >> 2) as i64
}

fn seed_value(s: i64) -> Value { Value::fixnum(s).expect("a seed is a fixnum") }

/// Where random numbers come from.
#[derive(Clone, Copy)]
enum Src {
    Gen(usize),
    /// Any other object: `obj.rand(limit + 1)`.  The object is read again at each use (its
    /// `rand` may collect): from a register, or from a root that `end_src` pops.
    Reg(usize),
    Root(usize),
}

/// The object of a source that is not a generator.
fn src_obj(vm: &Vm, s: Src) -> Value {
    match s {
        Src::Reg(i) => vm.ec.regs[i],
        Src::Root(i) => vm.root(i),
        Src::Gen(_) => unreachable!("a generator"),
    }
}

/// Ends a source that `src_of` made (the last root pushed).
fn end_src(vm: &mut Vm, s: Src) {
    if let Src::Root(_) = s {
        vm.pop_root();
    }
}

fn default_idx(vm: &mut Vm) -> usize {
    if vm.rng.gens.is_empty() {
        vm.rng.gens.push(Gen::new(new_seed()));
    }
    0
}

fn random_class(vm: &Vm) -> Option<ClassId> {
    match vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Random"))?.kind() {
        Kind::Class(c) => Some(c),
        _ => None,
    }
}

fn domain_error<T>(vm: &mut Vm) -> Result<T> {
    let c = crate::builtins::errno_class_of(vm, 33);
    err(c.unwrap_or(ClassId::ARGUMENT_ERROR), "Numerical argument out of domain")
}

fn invalid_argument<T>(vm: &mut Vm, v: Value, top: usize) -> Result<T> {
    let s = vm.send(v, intern("to_s"), &[], top)?;
    let s = vm.string_bytes(s).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
    err(ClassId::ARGUMENT_ERROR, format!("invalid argument - {s}"))
}

/// The generator `v` stands for: nil = the default one, the Random class, a Random object, or any
/// object with `rand`.
fn src_of(vm: &mut Vm, v: Value) -> Src {
    if v == Value::NIL {
        return Src::Gen(default_idx(vm));
    }
    match v.kind() {
        Kind::Class(c) if Some(c) == random_class(vm) => return Src::Gen(default_idx(vm)),
        Kind::Object => {
            let i = vm.get_ivar(v, intern("@__rng"));
            if i.is_fixnum() {
                return Src::Gen(i.as_fixnum() as usize);
            }
        }
        _ => {}
    }
    Src::Root(vm.push_root(v))
}

fn recv_src(vm: &mut Vm, a: &Args) -> Src {
    let r = vm.recv(a);
    let s = src_of(vm, r);
    // The receiver has a register of its own.
    end_src(vm, s);
    if let Src::Root(_) = s { Src::Reg(a.at) } else { s }
}

fn limited(vm: &mut Vm, s: Src, limit: u64, top: usize) -> Result<u64> {
    match s {
        Src::Gen(i) => Ok(vm.rng.gens[i].limited(limit)),
        s => {
            let lim = Value::fixnum(limit as i64 + 1).unwrap_or(Value::NIL);
            let v = vm.send(src_obj(vm, s), intern("rand"), &[lim], top)?;
            if !v.is_fixnum() {
                return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer");
            }
            let r = v.as_fixnum();
            if r < 0 {
                return err(ClassId::RANGE_ERROR, format!("random number too small {r}"));
            }
            if r as u64 > limit {
                return err(ClassId::RANGE_ERROR, format!("random number too big {r}"));
            }
            Ok(r as u64)
        }
    }
}

fn real(vm: &mut Vm, s: Src, excl: bool, top: usize) -> Result<f64> {
    match s {
        Src::Gen(i) => Ok(vm.rng.gens[i].real(excl)),
        s => {
            let b = vm.send(src_obj(vm, s), intern("bytes"), &[Value::fixnum(8).unwrap()], top)?;
            let b = vm.string_bytes(b).map(|b| b.to_vec()).unwrap_or_default();
            if b.len() < 8 {
                return err(ClassId::TYPE_ERROR, "bytes must return a String of 8 bytes");
            }
            Ok(pair_to_real(u32::from_le_bytes(b[0..4].try_into().unwrap()), u32::from_le_bytes(b[4..8].try_into().unwrap()), excl))
        }
    }
}

/// A numeric as a double (Integer or Float), else None.
fn num_f(vm: &Vm, v: Value) -> Option<f64> {
    if v.is_fixnum() { Some(v.as_fixnum() as f64) } else { vm.float_of(v) }
}

/// rand_range: None if `r` is not a Range of numbers, Some(None) if the range is empty (nil).
fn rand_range(vm: &mut Vm, s: Src, r: Value, top: usize) -> Result<Option<Option<Value>>> {
    let Some((beg, end, excl)) = vm.heap.range(r) else { return Ok(None) };
    if beg == Value::NIL || end == Value::NIL {
        return domain_error(vm);
    }
    if beg.is_fixnum() && end.is_fixnum() {
        let max = end.as_fixnum() - beg.as_fixnum() - excl as i64;
        if max < 0 {
            return Ok(Some(None));
        }
        let v = limited(vm, s, max as u64, top)? as i64;
        return Ok(Some(Value::fixnum(beg.as_fixnum() + v)));
    }
    if let (Some(b), Some(e)) = (vm.big_of(beg), vm.big_of(end)) {
        let max = e.sub(&b).sub(&BigInt::from_i64(excl as i64));
        if max.neg {
            return Ok(Some(None));
        }
        let r = match max.to_i64() {
            Some(m) => BigInt::from_i64(limited(vm, s, m as u64, top)? as i64),
            None => limited_big(vm, s, &max, top)?,
        };
        return Ok(Some(Some(vm.new_integer(b.add(&r)))));
    }
    let (Some(b), Some(e)) = (num_f(vm, beg), num_f(vm, end)) else { return Ok(None) };
    let (mut max, mut mid, mut scale) = (e - b, 0.5, 1.0);
    if max.is_infinite() {
        let min = b / 2.0;
        max = e / 2.0;
        scale = 2.0;
        mid = max + min;
        max -= min;
    } else if max.is_nan() {
        return domain_error(vm);
    }
    if max > 0.0 {
        let x = real(vm, s, excl, top)?;
        if scale > 1.0 {
            return Ok(Some(Some(vm.new_float((x - 0.5) * max * scale + mid))));
        }
        return Ok(Some(Some(vm.new_float(x * max + b))));
    }
    if max == 0.0 && !excl {
        return Ok(Some(Some(vm.new_float(0.0 + b))));
    }
    Ok(Some(None))
}

/// limited_big_rand: [0, limit] for a limit past a fixnum, 32 bits at a time from the top.
fn limited_big(vm: &mut Vm, s: Src, limit: &BigInt, top: usize) -> Result<BigInt> {
    if !matches!(s, Src::Gen(_)) {
        let lim = vm.new_integer(limit.add(&BigInt::from_i64(1)));
        let v = vm.send(src_obj(vm, s), intern("rand"), &[lim], top)?;
        let Some(b) = vm.big_of(v) else { return err(ClassId::TYPE_ERROR, "no implicit conversion into Integer") };
        if b.neg || b.cmp(limit) == std::cmp::Ordering::Greater {
            return err(ClassId::RANGE_ERROR, "random number out of range");
        }
        return Ok(b);
    }
    let Src::Gen(g) = s else { unreachable!() };
    let len = limit.mag.len();
    'retry: loop {
        let mut out = vec![0u32; len];
        let (mut mask, mut boundary) = (0u32, true);
        for i in (0..len).rev() {
            let lim = limit.mag[i];
            mask = if mask != 0 { u32::MAX } else if lim == 0 { 0 } else { u32::MAX >> lim.leading_zeros() };
            let r = if mask != 0 {
                let r = vm.rng.gens[g].u32() & mask;
                if boundary {
                    if r > lim {
                        continue 'retry;
                    }
                    if r < lim {
                        boundary = false;
                    }
                }
                r
            } else {
                0
            };
            out[i] = r;
        }
        return Ok(BigInt::from_mag(false, out));
    }
}

/// rand(n) for a Bignum n: [0, |n|-1].
fn rand_big(vm: &mut Vm, s: Src, n: &BigInt, top: usize) -> Result<Value> {
    let limit = n.abs().sub(&BigInt::from_i64(1));
    let r = limited_big(vm, s, &limit, top)?;
    Ok(vm.new_integer(r))
}

/// Integer |n| for rand(n): [0, n-1].
fn rand_int(vm: &mut Vm, s: Src, n: i64, top: usize) -> Result<Value> {
    let r = limited(vm, s, n.unsigned_abs() - 1, top)?;
    Ok(Value::fixnum(r as i64).unwrap())
}

fn flt(vm: &mut Vm, d: f64) -> Value { vm.new_float(d) }

/// Kernel#rand / Random.rand-less: rb_f_rand.
fn kernel_rand(vm: &mut Vm, a: Args) -> Result {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    let s = Src::Gen(default_idx(vm));
    let top = a.top();
    if a.argc == 1 && vm.arg(&a, 0) != Value::NIL {
        let v = vm.arg(&a, 0);
        if let Some(r) = rand_range(vm, s, v, top)? {
            return Ok(r.unwrap_or(Value::NIL));
        }
        // rb_to_int: a Float truncates
        let v = if vm.float_of(v).is_some() { vm.send(v, intern("to_i"), &[], top)? } else { v };
        if !v.is_fixnum() {
            if let Some(n) = vm.big_of(v) {
                return rand_big(vm, s, &n, top);
            }
        }
        let n = if v.is_fixnum() { v.as_fixnum() } else { int_at(vm, &a, 0)? };
        if n != 0 {
            return rand_int(vm, s, n, top);
        }
    }
    let x = real(vm, s, true, top)?;
    Ok(flt(vm, x))
}

/// rand_random + check_random_number (Random#rand, Random.rand).
fn random_rand(vm: &mut Vm, a: Args) -> Result {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    let s = recv_src(vm, &a);
    let top = a.top();
    if a.argc == 0 {
        let x = real(vm, s, true, top)?;
        return Ok(flt(vm, x));
    }
    let v = vm.arg(&a, 0);
    if v == Value::NIL {
        return invalid_argument(vm, v, top);
    }
    if let Some(f) = vm.float_of(v) {
        if f.is_nan() || f.is_infinite() {
            return domain_error(vm);
        }
        if f < 0.0 {
            return invalid_argument(vm, v, top);
        }
        let mut x = real(vm, s, true, top)?;
        if f > 0.0 {
            x *= f;
        }
        return Ok(flt(vm, x));
    }
    if let Some(r) = rand_range(vm, s, v, top)? {
        return match r {
            Some(x) => Ok(x),
            None => invalid_argument(vm, v, top),
        };
    }
    if !v.is_fixnum() {
        if let Some(n) = vm.big_of(v) {
            if n.neg {
                return invalid_argument(vm, v, top);
            }
            return rand_big(vm, s, &n, top);
        }
    }
    let n = to_int_at(vm, &a)?;
    if n <= 0 {
        // Read again: `to_int` may have collected.
        return invalid_argument(vm, vm.arg(&a, 0), top);
    }
    rand_int(vm, s, n, top)
}

fn do_srand(vm: &mut Vm, a: &Args) -> Result {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    let seed = if a.argc == 0 { new_seed() } else { to_int_at(vm, a)? };
    let i = default_idx(vm);
    let old = vm.rng.gens[i].seed;
    vm.rng.gens[i] = Gen::new(seed);
    Ok(seed_value(old))
}

/// The generator of Random `v`; an uninitialized one (`Random.allocate`) gets a fresh random seed, as CRuby's.
fn gen_of(vm: &mut Vm, v: Value) -> Result<usize> {
    let i = vm.get_ivar(v, intern("@__rng"));
    if i.is_fixnum() {
        return Ok(i.as_fixnum() as usize);
    }
    vm.rng.gens.push(Gen::new(new_seed()));
    let idx = vm.rng.gens.len() - 1;
    vm.set_ivar(v, intern("@__rng"), Value::fixnum(idx as i64).unwrap())?;
    Ok(idx)
}

/// The first argument by `to_int` (rb_to_int, not NUM2LONG: FloatDomainError of a NaN or an Infinity).
fn to_int_at(vm: &mut Vm, a: &Args) -> Result<i64> {
    match vm.float_of(vm.arg(a, 0)) {
        Some(f) if f.is_nan() => err(ClassId::FLOAT_DOMAIN_ERROR, "NaN"),
        Some(f) if f.is_infinite() => err(ClassId::FLOAT_DOMAIN_ERROR, if f > 0.0 { "Infinity" } else { "-Infinity" }),
        _ => int_at(vm, a, 0),
    }
}

fn count_arg(vm: &mut Vm, a: &Args) -> Result<usize> {
    let n = to_int_at(vm, a)?;
    if n < 0 {
        return err(ClassId::ARGUMENT_ERROR, "negative length");
    }
    Ok(n as usize)
}

pub fn define(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "rand", -1, kernel_rand);
    vm.def_private(ClassId::KERNEL, "srand", -1, |vm, a| do_srand(vm, &a));
    let ary = ClassId::ARRAY;
    vm.def(ary, "shuffle!", -1, |vm, a| {
        let s = shuffle_src(vm, &a)?;
        let n = vm.array(vm.recv(&a)).unwrap().len();
        let swaps = shuffle_swaps(vm, s, n, a.top());
        end_src(vm, s);
        let swaps = swaps?;
        // After the object's `rand`, which may collect.
        let me = vm.recv(&a);
        vm.with_array(me, |arr| {
            for (i, j) in swaps {
                if i < arr.len() && j < arr.len() {
                    arr.swap(i, j);
                }
            }
        });
        Ok(me)
    });
    vm.def(ary, "shuffle", -1, |vm, a| {
        let s = shuffle_src(vm, &a)?;
        let n = vm.array(vm.recv(&a)).unwrap().len();
        let swaps = shuffle_swaps(vm, s, n, a.top());
        end_src(vm, s);
        let swaps = swaps?;
        // After the object's `rand`, which may collect.
        let mut e = vm.array(vm.recv(&a)).unwrap().to_vec();
        for (i, j) in swaps {
            if i < e.len() && j < e.len() {
                e.swap(i, j);
            }
        }
        Ok(vm.new_array(e))
    });
    vm.def(ary, "sample", -1, |vm, a| {
        let argc = keyword_args(vm, &a, &["random"])?;
        if argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
        }
        let count = if argc == 0 {
            None
        } else {
            let n = num2long(vm, &a, 0)?;
            if n < 0 {
                return err(ClassId::ARGUMENT_ERROR, "negative sample number");
            }
            Some(n as usize)
        };
        let rv = keyword_arg(vm, &a, "random");
        let s = src_of(vm, rv);
        let top = a.top();
        let len = vm.array(vm.recv(&a)).unwrap().len();
        // The receiver is read again after the object's `rand`, which may collect.
        let Some(count) = count else {
            let i = if len < 2 { Ok(0) } else { limited(vm, s, len as u64 - 1, top) };
            end_src(vm, s);
            let i = i? as usize;
            return Ok(vm.array(vm.recv(&a)).and_then(|e| e.get(i).copied()).unwrap_or(Value::NIL));
        };
        let idx = sample_indexes(vm, s, len, count.min(len), top);
        end_src(vm, s);
        let idx = idx?;
        let e = vm.array(vm.recv(&a)).unwrap();
        let out: Vec<Value> = idx.into_iter().filter_map(|i| e.get(i).copied()).collect();
        Ok(vm.new_array(out))
    });
}

fn shuffle_src(vm: &mut Vm, a: &Args) -> Result<Src> {
    let argc = keyword_args(vm, a, &["random"])?;
    if argc > 0 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0)"));
    }
    let rv = keyword_arg(vm, a, "random");
    Ok(src_of(vm, rv))
}

fn shuffle_swaps(vm: &mut Vm, s: Src, n: usize, top: usize) -> Result<Vec<(usize, usize)>> {
    let mut v = Vec::new();
    let mut i = n;
    while i > 1 {
        let j = limited(vm, s, i as u64 - 1, top)? as usize;
        i -= 1;
        v.push((i, j));
    }
    Ok(v)
}

/// The indexes `Array#sample(n)` picks, in CRuby's order (ary_sample).
fn sample_indexes(vm: &mut Vm, s: Src, len: usize, n: usize, top: usize) -> Result<Vec<usize>> {
    if n == 0 {
        return Ok(Vec::new());
    }
    if n <= 10 {
        let mut rnds = Vec::with_capacity(n);
        for i in 0..n {
            rnds.push(limited(vm, s, (len - i) as u64 - 1, top)? as usize);
        }
        return Ok(match n {
            1 => vec![rnds[0]],
            2 => {
                let (i, mut j) = (rnds[0], rnds[1]);
                if j >= i {
                    j += 1;
                }
                vec![i, j]
            }
            3 => {
                let (i, mut j, mut k) = (rnds[0], rnds[1], rnds[2]);
                let (mut l, mut g) = (j, i);
                if j >= i {
                    l = i;
                    j += 1;
                    g = j;
                }
                if k >= l {
                    k += 1;
                    if k >= g {
                        k += 1;
                    }
                }
                vec![i, j, k]
            }
            _ => {
                let mut sorted: Vec<usize> = vec![rnds[0]];
                let mut idx = vec![rnds[0]];
                for &r in &rnds[1..] {
                    let mut k = r;
                    let mut j = 0;
                    while j < sorted.len() {
                        if k < sorted[j] {
                            break;
                        }
                        k += 1;
                        j += 1;
                    }
                    sorted.insert(j, k);
                    idx.push(k);
                }
                idx
            }
        });
    }
    let memo_threshold = if len < 2560 { len / 128 } else if len < 5120 { len / 64 } else if len < 10240 { len / 32 } else { len / 16 };
    if n <= memo_threshold / 2 {
        let mut picks = Vec::with_capacity(n);
        for i in 0..n {
            picks.push(limited(vm, s, (len - i) as u64 - 1, top)? as usize + i);
        }
        let mut memo = std::collections::HashMap::new();
        let mut out = Vec::with_capacity(n);
        for (i, &j) in picks.iter().enumerate() {
            let i2 = memo.get(&i).copied().unwrap_or(i);
            let j2 = memo.get(&j).copied().unwrap_or(j);
            memo.insert(j, i2);
            out.push(j2);
        }
        return Ok(out);
    }
    let mut perm: Vec<usize> = (0..len).collect();
    for i in 0..n {
        let j = limited(vm, s, (len - i) as u64 - 1, top)? as usize + i;
        perm.swap(i, j);
    }
    perm.truncate(n);
    Ok(perm)
}

/// The class methods and instance methods of Random (made with the class, `time_stub`).
pub fn define_class(vm: &mut Vm, random: ClassId) {
    let rsc = vm.singleton_class(Value::class(random)).expect("Random has a singleton class");
    vm.def(rsc, "new", -1, |vm, a| {
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let seed = if a.argc == 0 { new_seed() } else { to_int_at(vm, &a)? };
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let o = vm.new_object(c);
        vm.rng.gens.push(Gen::new(seed));
        let idx = Value::fixnum(vm.rng.gens.len() as i64 - 1).unwrap();
        vm.set_ivar(o, intern("@__rng"), idx)?;
        Ok(o)
    });
    vm.def(rsc, "rand", -1, random_rand);
    vm.def(rsc, "srand", -1, |vm, a| do_srand(vm, &a));
    vm.def(rsc, "new_seed", 0, |_, _| Ok(seed_value(new_seed())));
    vm.def(rsc, "seed", 0, |vm, _| {
        let i = default_idx(vm);
        Ok(seed_value(vm.rng.gens[i].seed))
    });
    vm.def(rsc, "bytes", 1, |vm, a| {
        let n = count_arg(vm, &a)?;
        let i = default_idx(vm);
        let b = vm.rng.gens[i].bytes(n);
        Ok(vm.new_str(b, crate::enc::Enc::BINARY))
    });
    vm.def(random, "rand", -1, random_rand);
    vm.def(random, "seed", 0, |vm, a| {
        let i = gen_of(vm, vm.recv(&a))?;
        Ok(seed_value(vm.rng.gens[i].seed))
    });
    vm.def(random, "bytes", 1, |vm, a| {
        let n = count_arg(vm, &a)?;
        let i = gen_of(vm, vm.recv(&a))?;
        let b = vm.rng.gens[i].bytes(n);
        Ok(vm.new_str(b, crate::enc::Enc::BINARY))
    });
    vm.def(random, "initialize_copy", 1, |vm, a| {
        let me = vm.recv(&a);
        let from = gen_of(vm, vm.arg(&a, 0))?;
        let g = &vm.rng.gens[from];
        let copy = Gen { mt: g.mt.clone(), idx: g.idx, seed: g.seed };
        vm.rng.gens.push(copy);
        let idx = Value::fixnum(vm.rng.gens.len() as i64 - 1).unwrap();
        vm.set_ivar(me, intern("@__rng"), idx)?;
        Ok(me)
    });
}
