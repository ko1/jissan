//! Integer past a Fixnum (docs/bignum.md): a frozen heap object of class Integer whose body is a
//! `BigInt` (bigint.rs).  The Fixnum fast paths are unchanged: a Fixnum result that overflows,
//! or an operand that is a Bignum, comes here from Integer's builtins.  Results are normalized
//! (a value that fits is a Fixnum).  The arithmetic is on Rust `BigInt`s, which are not heap
//! values: only the result is allocated, at the end.

use crate::bigint::BigInt;
use crate::builtins::{keyword_arg, keyword_args, num2int, to_s as object_to_s};
use crate::insn::intern;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, NO_BLOCK, Result, Vm, err};
use std::cmp::Ordering;

/// CRuby's limit for `**` (bignum.c BIGLEN_LIMIT: 32M words of 64 bits).
const POW_BITS_LIMIT: u64 = 32 * 1024 * 1024 * 64;

impl Vm<'_> {
    /// The value of a Bignum, `None` if `v` is not one.
    pub(crate) fn bignum_of(&self, v: Value) -> Option<&BigInt> {
        self.heap.external::<BigInt>(v)
    }

    /// A Fixnum or a Bignum.
    pub(crate) fn is_integer(&self, v: Value) -> bool { v.is_fixnum() || self.bignum_of(v).is_some() }

    /// An Integer's value as a `BigInt`.
    pub(crate) fn big_of(&self, v: Value) -> Option<BigInt> {
        if v.is_fixnum() {
            return Some(BigInt::from_i64(v.as_fixnum()));
        }
        self.bignum_of(v).cloned()
    }

    /// The Integer of `b`: a Fixnum if it fits.
    pub(crate) fn new_integer(&mut self, b: BigInt) -> Value {
        gc_point!(self);
        if let Some(v) = b.to_i64().and_then(Value::fixnum) {
            return v;
        }
        self.new_external(ClassId::INTEGER, b)
    }

    pub(crate) fn new_integer_i128(&mut self, n: i128) -> Value {
        gc_point!(self);
        match i64::try_from(n).ok().and_then(Value::fixnum) {
            Some(v) => v,
            None => {
                let b = BigInt::from_u64((n.unsigned_abs() >> 64) as u64).shl(64).add(&BigInt::from_u64(n.unsigned_abs() as u64));
                self.new_integer(if n < 0 { b.neg() } else { b })
            }
        }
    }
}

/// The order of an Integer and a Float, exactly; `None` for NaN.
pub fn cmp_big_float(x: &BigInt, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f.is_infinite() {
        return Some(if f > 0.0 { Ordering::Less } else { Ordering::Greater });
    }
    let t = f.trunc();
    match x.cmp(&BigInt::from_f64(t)) {
        Ordering::Equal => 0.0.partial_cmp(&(f - t)),
        o => Some(o),
    }
}

fn zero_div<T>() -> Result<T> { err(ClassId::ZERO_DIVISION_ERROR, "divided by 0") }

/// `x / y` as Integer#fdiv: the quotient to 64 bits and a sticky bit, then rounded once.
pub fn fdiv(x: &BigInt, y: &BigInt) -> f64 {
    if y.is_zero() || x.is_zero() {
        return x.to_f64() / y.to_f64();
    }
    let s = (64 + y.bits() as i64 - x.bits() as i64).max(0) as u64;
    let (mut q, r) = x.abs().shl(s).divrem_trunc(&y.abs());
    if !r.is_zero() {
        q.mag[0] |= 1;
    }
    let mut f = q.to_f64();
    let mut k = s;
    while k > 0 {
        let step = k.min(1000);
        f /= 2f64.powi(step as i32);
        k -= step;
    }
    if x.neg != y.neg { -f } else { f }
}

/// Integer `x op y` for two Integers (one a Bignum, or a Fixnum result that overflowed).
pub fn int_op(vm: &mut Vm, op: &str, x: &BigInt, y: &BigInt) -> Result {
    let r = match op {
        "+" => x.add(y),
        "-" => x.sub(y),
        "*" => x.mul(y),
        "/" | "div" | "%" | "modulo" => {
            if y.is_zero() {
                return zero_div();
            }
            let (q, r) = x.divmod_floor(y);
            if matches!(op, "/" | "div") { q } else { r }
        }
        "remainder" => {
            if y.is_zero() {
                return zero_div();
            }
            x.divrem_trunc(y).1
        }
        "divmod" => {
            if y.is_zero() {
                return zero_div();
            }
            let (q, r) = x.divmod_floor(y);
            let q = vm.new_integer(q);
            vm.push_root(q);
            let r = vm.new_integer(r);
            let q = vm.pop_root();
            return Ok(vm.new_array(vec![q, r]));
        }
        "**" => return pow(vm, x, y),
        "&" => x.bitop(y, |p, q| p & q),
        "|" => x.bitop(y, |p, q| p | q),
        "^" => x.bitop(y, |p, q| p ^ q),
        "<<" => return shift(vm, x, y, false),
        ">>" => return shift(vm, x, y, true),
        "<=>" => return Ok(Value::fixnum(x.cmp(y) as i64).unwrap()),
        "==" => return Ok(Value::bool(x == y)),
        "<" => return Ok(Value::bool(x.cmp(y).is_lt())),
        "<=" => return Ok(Value::bool(x.cmp(y).is_le())),
        ">" => return Ok(Value::bool(x.cmp(y).is_gt())),
        ">=" => return Ok(Value::bool(x.cmp(y).is_ge())),
        _ => unreachable!("not an Integer operator: {op}"),
    };
    Ok(vm.new_integer(r))
}

/// `x ** y` for a `y >= 0` (a negative one is a Rational, Integer#** sends it there).
fn pow(vm: &mut Vm, x: &BigInt, y: &BigInt) -> Result {
    if let Some(n) = x.to_i64().filter(|n| (-1..=1).contains(n)) {
        let odd = y.mag.first().is_some_and(|&l| l & 1 == 1);
        return Ok(Value::fixnum(if n == -1 && !odd { 1 } else if y.is_zero() { 1 } else { n }).unwrap());
    }
    let e = match y.to_i64() {
        Some(e) if (x.bits()).saturating_mul(e as u64) <= POW_BITS_LIMIT => e as u64,
        _ => return err(ClassId::ARGUMENT_ERROR, "exponent is too large"),
    };
    // A power of two is a shift.
    let r = if x.mag.iter().filter(|&&l| l != 0).count() == 1 && x.mag.last().unwrap().is_power_of_two() {
        let r = BigInt::from_i64(1).shl((x.bits() - 1) * e);
        if x.neg && e & 1 == 1 { r.neg() } else { r }
    } else {
        x.pow(e)
    };
    Ok(vm.new_integer(r))
}

/// `x << y` (`right`: `x >> y`), rounding toward negative infinity.
pub(crate) fn shift(vm: &mut Vm, x: &BigInt, y: &BigInt, right: bool) -> Result {
    let left = y.neg == right;
    let n = y.abs();
    if !left {
        // Past the bits of `x`: 0 or -1.
        let n = n.to_i64().map_or(u64::MAX, |n| n as u64);
        return Ok(vm.new_integer(x.shr(n)));
    }
    if x.is_zero() {
        return Ok(Value::fixnum(0).unwrap());
    }
    // CRuby raises NoMemoryError past what it can allocate; garuby has no NoMemoryError.
    match n.to_i64() {
        Some(n) if x.bits() + n as u64 <= POW_BITS_LIMIT => Ok(vm.new_integer(x.shl(n as u64))),
        _ => err(ClassId::RANGE_ERROR, "shift width too big"),
    }
}

/// Integer `x op y` with an Integer `y`, when one is a Bignum or a Fixnum `op` overflowed.
pub(crate) fn binop(vm: &mut Vm, a: &Args, op: &str) -> Result {
    let (x, y) = (vm.big_of(vm.recv(a)).unwrap(), vm.big_of(vm.arg(a, 0)).unwrap());
    int_op(vm, op, &x, &y)
}

/// A unary Integer method on a Bignum receiver.
pub(crate) fn unary(vm: &mut Vm, a: &Args, name: &str) -> Result {
    let recv = vm.recv(a);
    let x = vm.bignum_of(recv).unwrap();
    let one = BigInt::from_i64(1);
    let r = match name {
        "-@" => x.neg(),
        "abs" | "magnitude" if !x.neg => return Ok(recv),
        "abs" | "magnitude" => x.abs(),
        "succ" | "next" => x.add(&one),
        "pred" => x.sub(&one),
        "~" => x.not(),
        "even?" => return Ok(Value::bool(x.mag[0] & 1 == 0)),
        "odd?" => return Ok(Value::bool(x.mag[0] & 1 == 1)),
        "zero?" => return Ok(Value::FALSE),
        "positive?" => return Ok(Value::bool(!x.neg)),
        "negative?" => return Ok(Value::bool(x.neg)),
        "to_f" => return Ok(vm.new_float(x.to_f64())),
        _ => unreachable!("not a unary Integer method: {name}"),
    };
    Ok(vm.new_integer(r))
}

/// Integer#to_s / inspect of any Integer in `base` (checked by the caller).
pub(crate) fn to_s(vm: &Vm, v: Value, base: u32) -> String { vm.big_of(v).unwrap().to_str_radix(base) }

fn round(vm: &mut Vm, a: Args) -> Result {
    let argc = a.argc - usize::from(a.kw);
    if argc == 0 {
        return Ok(vm.recv(&a));
    }
    if argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {argc}, expected 0..1)"));
    }
    let nd = num2int(vm, &a, 0)?;
    keyword_args(vm, &a, &["half"])?;
    let mode = keyword_arg(vm, &a, "half");
    let name = match mode.kind() {
        Kind::Nil => "up".into(),
        Kind::Symbol(s) => s.name(),
        _ => {
            let str = if vm.string_bytes(mode).is_some() {
                mode
            } else if let Some(m) = vm.lookup(vm.class_of(mode), intern("to_str")) {
                vm.call(m, mode, &[], NO_BLOCK, a.top())?
            } else {
                Value::NIL
            };
            String::from_utf8_lossy(vm.string_bytes(str).unwrap_or_default()).into_owned()
        }
    };
    let mode = name.to_ascii_lowercase();
    if !matches!(mode.as_str(), "up" | "down" | "even") {
        let s = object_to_s(vm, keyword_arg(vm, &a, "half"), a.top())?;
        return err(ClassId::ARGUMENT_ERROR, format!("invalid rounding mode: {}", String::from_utf8_lossy(vm.string_bytes(s).unwrap())));
    }
    if nd >= 0 {
        return Ok(vm.recv(&a));
    }
    let n = vm.big_of(vm.recv(&a)).unwrap();
    let digits = u64::from(nd.unsigned_abs());
    // If |n| is below half the unit, avoid constructing a potentially enormous power of ten.
    if n.bits() < 3 * digits {
        return Ok(Value::fixnum(0).unwrap());
    }
    let unit = BigInt::from_i64(10).pow(digits);
    let (q, rem) = n.abs().divrem_trunc(&unit);
    let up = match rem.shl(1).cmp(&unit) {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => mode == "up" || (mode == "even" && q.bit(0)),
    };
    let rounded = if up { q.add(&BigInt::from_i64(1)) } else { q }.mul(&unit);
    Ok(vm.new_integer(if n.neg { rounded.neg() } else { rounded }))
}

fn gcd(mut x: BigInt, mut y: BigInt) -> BigInt {
    while !y.is_zero() {
        let r = x.divrem_trunc(&y).1;
        x = y;
        y = r;
    }
    x
}

pub(crate) fn rational_natives(vm: &mut Vm, class: ClassId) {
    let meta = vm.classes[class.0 as usize].meta.unwrap();
    vm.def(meta, "__reduce", 2, |vm, a| {
        let (n, d) = (vm.arg(&a, 0), vm.arg(&a, 1));
        if n.both_fixnum(d) {
            return make_rational_small(vm, &a, n.as_fixnum() as i128, d.as_fixnum() as i128);
        }
        let (Some(n), Some(d)) = (vm.big_of(n), vm.big_of(d)) else {
            return err(ClassId::TYPE_ERROR, "not an integer");
        };
        make_rational_big(vm, &a, n, d, true)
    });
    vm.def(meta, "__gcd", 2, |vm, a| {
        let (x, y) = (vm.arg(&a, 0), vm.arg(&a, 1));
        if x.both_fixnum(y) {
            let g = gcd_u128(x.as_fixnum().unsigned_abs() as u128, y.as_fixnum().unsigned_abs() as u128);
            return Ok(vm.new_integer_i128(g as i128));
        }
        let (Some(x), Some(y)) = (vm.big_of(x), vm.big_of(y)) else {
            return err(ClassId::TYPE_ERROR, "not an integer");
        };
        Ok(vm.new_integer(gcd(x.abs(), y.abs())))
    });
    for (name, op) in [("+", "+"), ("-", "-"), ("*", "*"), ("/", "/"), ("quo", "/"), ("<=>", "<=>"), ("==", "==")] {
        let f = match op {
            "+" => rat_add,
            "-" => rat_sub,
            "*" => rat_mul,
            "/" => rat_div,
            "<=>" => rat_cmp,
            _ => rat_eq,
        };
        vm.def(class, name, 1, f);
    }
    vm.def(class, "__muldiv", 2, |vm, a| {
        let (n, d) = (vm.arg(&a, 0), vm.arg(&a, 1));
        if !vm.is_integer(n) || !vm.is_integer(d) {
            return err(ClassId::TYPE_ERROR, "not an integer");
        }
        rational_arithmetic(vm, &a, "*", (n, d))
    });
    vm.def(class, "-@", 0, |vm, a| rational_change_sign(vm, &a, false));
    vm.def(class, "abs", 0, |vm, a| rational_change_sign(vm, &a, true));
    vm.def(class, "zero?", 0, |vm, a| Ok(Value::bool(rational_parts(vm, vm.recv(&a)).0 == Value::fixnum(0).unwrap())));
    vm.def(class, "negative?", 0, |vm, a| Ok(Value::bool(integer_sign(vm, rational_parts(vm, vm.recv(&a)).0).is_lt())));
    vm.def(class, "positive?", 0, |vm, a| Ok(Value::bool(integer_sign(vm, rational_parts(vm, vm.recv(&a)).0).is_gt())));
}

fn gcd_u128(mut x: u128, mut y: u128) -> u128 {
    while y != 0 {
        (x, y) = (y, x % y);
    }
    x
}

pub(crate) fn rational_parts(vm: &Vm, v: Value) -> (Value, Value) {
    (vm.get_ivar(v, intern("@numerator")), vm.get_ivar(v, intern("@denominator")))
}

pub(crate) fn integer_sign(vm: &Vm, v: Value) -> Ordering {
    if v.is_fixnum() {
        v.as_fixnum().cmp(&0)
    } else if let Some(n) = vm.bignum_of(v) {
        if n.neg { Ordering::Less } else { Ordering::Greater }
    } else {
        Ordering::Equal
    }
}

fn rational_class(vm: &Vm, a: &Args) -> ClassId {
    match vm.recv(a).kind() {
        Kind::Class(c) => c,
        _ => vm.real_class(vm.class_of(vm.recv(a))),
    }
}

fn make_rational_small(vm: &mut Vm, a: &Args, mut n: i128, mut d: i128) -> Result {
    if d == 0 {
        return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
    }
    if d < 0 {
        (n, d) = (-n, -d);
    }
    let g = gcd_u128(n.unsigned_abs(), d as u128) as i128;
    let n = vm.new_integer_i128(n / g);
    vm.push_root(n);
    let d = vm.new_integer_i128(d / g);
    let n = vm.pop_root();
    vm.send(Value::class(rational_class(vm, a)), intern("__new"), &[n, d], a.top())
}

fn make_rational_big(vm: &mut Vm, a: &Args, mut n: BigInt, mut d: BigInt, reduce: bool) -> Result {
    if d.is_zero() {
        return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
    }
    if d.neg {
        (n, d) = (n.neg(), d.neg());
    }
    if reduce {
        let g = gcd(n.abs(), d.clone());
        (n, d) = (n.divrem_trunc(&g).0, d.divrem_trunc(&g).0);
    }
    let n = vm.new_integer(n);
    vm.push_root(n);
    let d = vm.new_integer(d);
    let n = vm.pop_root();
    vm.send(Value::class(rational_class(vm, a)), intern("__new"), &[n, d], a.top())
}

fn rational_change_sign(vm: &mut Vm, a: &Args, abs: bool) -> Result {
    let (n, _) = rational_parts(vm, vm.recv(a));
    if abs && !integer_sign(vm, n).is_lt() {
        return Ok(vm.recv(a));
    }
    let n = if n.is_fixnum() {
        vm.new_integer_i128(-(n.as_fixnum() as i128))
    } else if let Some(n) = vm.big_of(n) {
        vm.new_integer(n.neg())
    } else {
        return err(ClassId::TYPE_ERROR, "not an integer");
    };
    let (_, d) = rational_parts(vm, vm.recv(a));
    vm.send(Value::class(rational_class(vm, a)), intern("__new"), &[n, d], a.top())
}

fn rat_add(vm: &mut Vm, a: Args) -> Result { rational_binary(vm, &a, "+") }
fn rat_sub(vm: &mut Vm, a: Args) -> Result { rational_binary(vm, &a, "-") }
fn rat_mul(vm: &mut Vm, a: Args) -> Result { rational_binary(vm, &a, "*") }
fn rat_div(vm: &mut Vm, a: Args) -> Result { rational_binary(vm, &a, "/") }
fn rat_cmp(vm: &mut Vm, a: Args) -> Result { rational_binary(vm, &a, "<=>") }
fn rat_eq(vm: &mut Vm, a: Args) -> Result { rational_binary(vm, &a, "==") }

fn rational_binary(vm: &mut Vm, a: &Args, op: &str) -> Result {
    let other = vm.arg(a, 0);
    if vm.is_integer(other) {
        return rational_arithmetic(vm, a, op, (other, Value::fixnum(1).unwrap()));
    }
    if vm.real_class(vm.class_of(other)) == rational_class(vm, a) {
        return rational_arithmetic(vm, a, op, rational_parts(vm, other));
    }
    if let Some(y) = vm.float_of(other) {
        let (n, d) = rational_parts(vm, vm.recv(a));
        let (Some(n), Some(d)) = (vm.big_of(n), vm.big_of(d)) else {
            return err(ClassId::TYPE_ERROR, "not an integer");
        };
        let x = fdiv(&n, &d);
        return match op {
            "==" => Ok(Value::bool(x == y)),
            "<=>" => Ok(x.partial_cmp(&y).map_or(Value::NIL, |o| Value::fixnum(o as i64).unwrap())),
            "/" => Ok(vm.new_float(x / y)),
            _ => crate::float::arith(vm, op, x, y, a.top()),
        };
    }
    if op == "==" {
        let s = vm.recv(a);
        return Ok(Value::bool(vm.send(other, intern("=="), &[s], a.top())?.truthy()));
    }
    if let Some(result) = crate::builtins::coerce_op(vm, a, op) {
        return result;
    }
    if op == "<=>" { Ok(Value::NIL) } else { crate::builtins::coerce_failed(vm, a, "Rational") }
}

fn rational_arithmetic(vm: &mut Vm, a: &Args, op: &str, (b, bd): (Value, Value)) -> Result {
    let (x, xd) = rational_parts(vm, vm.recv(a));
    if x.both_fixnum(xd) && b.both_fixnum(bd) {
        let [x, xd, b, bd] = [x, xd, b, bd].map(|v| v.as_fixnum() as i128);
        let (n, d) = match op {
            "+" => (x * bd + b * xd, xd * bd),
            "-" => (x * bd - b * xd, xd * bd),
            "*" => (x * b, xd * bd),
            "/" => (x * bd, xd * b),
            "<=>" => return Ok(Value::fixnum((x * bd).cmp(&(b * xd)) as i64).unwrap()),
            _ => return Ok(Value::bool(x == b && xd == bd)),
        };
        return make_rational_small(vm, a, n, d);
    }
    let [Some(x), Some(xd), Some(b), Some(bd)] = [x, xd, b, bd].map(|v| vm.big_of(v)) else {
        return err(ClassId::TYPE_ERROR, "not an integer");
    };
    match op {
        "+" => make_rational_big(vm, a, x.mul(&bd).add(&b.mul(&xd)), xd.mul(&bd), true),
        "-" => make_rational_big(vm, a, x.mul(&bd).sub(&b.mul(&xd)), xd.mul(&bd), true),
        "<=>" => Ok(Value::fixnum(x.mul(&bd).cmp(&b.mul(&xd)) as i64).unwrap()),
        "==" => Ok(Value::bool(x == b && xd == bd)),
        _ => {
            let (b, bd) = if op == "/" { (bd, b) } else { (b, bd) };
            if bd.is_zero() {
                return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
            }
            let g1 = gcd(x.abs(), bd.abs());
            let g2 = gcd(b.abs(), xd.abs());
            let n = x.divrem_trunc(&g1).0.mul(&b.divrem_trunc(&g2).0);
            let d = xd.divrem_trunc(&g2).0.mul(&bd.divrem_trunc(&g1).0);
            make_rational_big(vm, a, n, d, false)
        }
    }
}

fn gcd_or_lcm(vm: &mut Vm, a: Args, lcm: bool) -> Result {
    let Some(y) = vm.big_of(vm.arg(&a, 0)) else {
        return err(ClassId::TYPE_ERROR, "not an integer");
    };
    let (x, y) = (vm.big_of(vm.recv(&a)).unwrap().abs(), y.abs());
    let n = if !lcm {
        gcd(x, y)
    } else if x.is_zero() || y.is_zero() {
        BigInt::from_i64(0)
    } else {
        let d = gcd(x.clone(), y.clone());
        x.divrem_trunc(&d).0.mul(&y)
    };
    Ok(vm.new_integer(n))
}

/// The value of an Integer literal's digits past a Fixnum: `__bignum(neg, w0, w1, ...)` with the
/// 32-bit words, low first (compile.rs).
pub(crate) fn define(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "__bignum", -1, |vm, a| {
        let neg = vm.arg(&a, 0).truthy();
        let mag: Vec<u32> = (1..a.argc).map(|i| vm.arg(&a, i).as_fixnum() as u32).collect();
        Ok(vm.new_integer(BigInt::from_mag(neg, mag)))
    });
    vm.def(ClassId::INTEGER, "eql?", 1, |vm, a| {
        let (x, y) = (vm.recv(&a), vm.arg(&a, 0));
        Ok(Value::bool(x == y || matches!((vm.bignum_of(x), vm.bignum_of(y)), (Some(p), Some(q)) if p == q)))
    });
    vm.def(ClassId::INTEGER, "round", -1, round);
    vm.def(ClassId::INTEGER, "bit_length", 0, |vm, a| {
        let n = vm.recv(&a);
        let bits = if n.is_fixnum() {
            let n = n.as_fixnum();
            let magnitude = if n < 0 { !n } else { n };
            i64::BITS as u64 - magnitude.leading_zeros() as u64
        } else {
            let n = vm.bignum_of(n).unwrap();
            if n.neg { n.not().bits() } else { n.bits() }
        };
        Ok(vm.new_integer_i128(i128::from(bits)))
    });
    vm.def(ClassId::INTEGER, "gcd", 1, |vm, a| gcd_or_lcm(vm, a, false));
    vm.def(ClassId::INTEGER, "lcm", 1, |vm, a| gcd_or_lcm(vm, a, true));
}

/// Integer#upto (`step` 1) / #downto (-1) when the receiver or the limit is a Bignum.
pub(crate) fn count(vm: &mut Vm, a: &Args, step: i64) -> Result {
    let from = vm.big_of(vm.recv(a)).unwrap();
    let to = vm.arg(a, 0);
    // None: no end (an infinite Float limit the right way).
    let limit = match (vm.big_of(to), vm.float_of(to)) {
        (Some(t), _) => Some(t),
        (None, Some(f)) if f.is_nan() => return Ok(vm.recv(a)),
        (None, Some(f)) if f.is_infinite() => ((f > 0.0) != (step > 0)).then(|| from.sub(&BigInt::from_i64(step))),
        (None, Some(f)) => Some(BigInt::from_f64(if step > 0 { f.floor() } else { f.ceil() })),
        (None, None) => return err(ClassId::ARGUMENT_ERROR, format!("comparison of Integer with {} failed", crate::builtins::operand_name(vm, to))),
    };
    if a.blk == crate::vm::NO_BLOCK {
        let size = match &limit {
            Some(t) => {
                let n = t.sub(&from).mul(&BigInt::from_i64(step)).add(&BigInt::from_i64(1));
                vm.new_integer(if n.neg { BigInt::default() } else { n })
            }
            None => vm.new_float(f64::INFINITY),
        };
        return crate::builtins::enumerator(vm, a, if step > 0 { "upto" } else { "downto" }, size);
    }
    let (mut i, d) = (from, BigInt::from_i64(step));
    while limit.as_ref().is_none_or(|t| if step > 0 { i.cmp(t).is_le() } else { i.cmp(t).is_ge() }) {
        let v = vm.new_integer(i.clone());
        vm.yield_block(a, &[v])?;
        i = i.add(&d);
    }
    Ok(vm.recv(a))
}

/// A Range of Integers with a Bignum end: (begin, the last Integer in it; `None` if endless).
/// `None` if it is not one (a Fixnum Range goes the Fixnum way).
pub(crate) fn big_range(vm: &Vm, b: Value, e: Value, excl: bool) -> Option<(BigInt, Option<BigInt>)> {
    if vm.bignum_of(b).is_none() && vm.bignum_of(e).is_none() {
        return None;
    }
    let from = vm.big_of(b)?;
    let last = if e == Value::NIL {
        None
    } else if let Some(x) = vm.big_of(e) {
        Some(if excl { x.sub(&BigInt::from_i64(1)) } else { x })
    } else {
        let f = vm.float_of(e)?;
        if f == f64::INFINITY {
            None
        } else if f.is_nan() || f == f64::NEG_INFINITY {
            Some(from.sub(&BigInt::from_i64(1)))
        } else {
            Some(BigInt::from_f64(f.floor()).sub(&BigInt::from_i64((excl && f.floor() == f) as i64)))
        }
    };
    Some((from, last))
}

/// The number of Integers from `from` to `last` (0 if none).
pub(crate) fn range_count(from: &BigInt, last: &BigInt) -> BigInt {
    let n = last.sub(from).add(&BigInt::from_i64(1));
    if n.neg { BigInt::default() } else { n }
}

/// Range#each on a `big_range`.
pub(crate) fn range_each(vm: &mut Vm, a: &Args, from: BigInt, last: Option<BigInt>) -> Result {
    let (mut i, one) = (from, BigInt::from_i64(1));
    while last.as_ref().is_none_or(|l| i.cmp(l).is_le()) {
        let v = vm.new_integer(i.clone());
        vm.yield_block(a, &[v])?;
        i = i.add(&one);
    }
    Ok(vm.recv(a))
}

/// The first `n` (at most) Integers of a `big_range`, as an Array.
pub(crate) fn range_take(vm: &mut Vm, from: BigInt, last: Option<BigInt>, n: Option<u64>) -> Result {
    let count = last.as_ref().map(|l| range_count(&from, l));
    let cnt = match (count.and_then(|c| c.to_i64()), n) {
        (Some(c), Some(n)) => (c as u64).min(n),
        (Some(c), None) => c as u64,
        (None, Some(n)) => n,
        (None, None) if last.is_none() => return err(ClassId::RANGE_ERROR, "cannot convert endless range to an array"),
        (None, None) => u64::MAX,
    };
    if cnt >= crate::array::MAX_ALLOC_ELEMS as u64 {
        return err(ClassId::ARGUMENT_ERROR, "array size too big");
    }
    let arr = vm.new_array(Vec::with_capacity(cnt.min(1024) as usize));
    let r = vm.push_root(arr);
    let (mut i, one) = (from, BigInt::from_i64(1));
    for _ in 0..cnt {
        let v = vm.new_integer(i.clone());
        vm.with_array(vm.root(r), |o| o.push(v));
        i = i.add(&one);
    }
    Ok(vm.pop_root())
}

/// The last `n` Integers of a `big_range`, from the largest (Range#max(n)).
pub(crate) fn range_take_last(vm: &mut Vm, from: BigInt, last: BigInt, n: u64) -> Result {
    let start = last.sub(&BigInt::from_u64(n)).add(&BigInt::from_i64(1));
    let start = if start.cmp(&from).is_lt() { from } else { start };
    let arr = range_take(vm, start, Some(last), None)?;
    vm.with_array(arr, |o| o.reverse());
    Ok(arr)
}
