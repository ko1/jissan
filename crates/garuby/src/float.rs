//! The minimal Float (docs/float.md): a flonum or a heap Float object, the arithmetic and the
//! comparisons with Floats and Integers, a few methods, `format` / `String#%`, and the monotonic
//! clock that `Process.clock_gettime` reads.

use crate::enc::{CR_UNKNOWN, Enc, Str, Tag};
use crate::strings::{Own, own};
use crate::vm_str::Builder;
use crate::builtins::operand_name;
use crate::insn::intern;
use crate::value::{ClassId, Value};
use crate::vm::{Args, Builtin, Result, Vm, err};
use std::cmp::Ordering;

impl Vm<'_> {
    /// The double of a Float, `None` if `v` is not one.
    pub(crate) fn float_of(&self, v: Value) -> Option<f64> {
        if v.is_flonum() {
            return Some(v.as_flonum());
        }
        self.heap.float(v)
    }

    pub(crate) fn new_float(&mut self, d: f64) -> Value {
        gc_point!(self);
        match Value::flonum(d) {
            Some(v) => v,
            None => self.new_float_object(d),
        }
    }

    /// An Integer or a Float as a double.
    pub(crate) fn num_of(&self, v: Value) -> Option<f64> {
        if v.is_fixnum() {
            return Some(v.as_fixnum() as f64);
        }
        self.float_of(v).or_else(|| self.bignum_of(v).map(|b| b.to_f64()))
    }

    /// `(b..e)` with a Float bound: the other is a number or nil, and no NaN (CRuby's `<=>` check).
    pub(crate) fn float_range_ok(&self, b: Value, e: Value) -> bool {
        let n = |v: Value| v == Value::NIL || self.num_of(v).is_some_and(|d| !d.is_nan());
        (self.float_of(b).is_some() || self.float_of(e).is_some()) && n(b) && n(e)
    }

    /// The last Integer a Range of Integers up to `e` reaches: `Some(None)` is no limit (nil or
    /// Infinity), `None` is an `e` that is not an Integer, a Float or nil.
    pub(crate) fn range_hi(&self, e: Value, excl: bool) -> Option<Option<i64>> {
        if e == Value::NIL {
            return Some(None);
        }
        if e.is_fixnum() {
            return Some(Some(e.as_fixnum() - excl as i64));
        }
        let f = self.float_of(e)?;
        Some(if f == f64::INFINITY {
            None
        } else if f.is_nan() || f == f64::NEG_INFINITY {
            Some(i64::MIN / 2)
        } else {
            let fl = f.floor();
            Some((fl as i64).saturating_sub((excl && fl == f) as i64))
        })
    }
}

/// The number of steps of a Float `Range#step` (CRuby's ruby_float_step_size).
pub(crate) fn float_step_size(beg: f64, end: f64, unit: f64, excl: bool) -> f64 {
    if unit.is_infinite() {
        return if (unit > 0.0 && beg <= end) || (unit < 0.0 && beg >= end) { 1.0 } else { 0.0 };
    }
    let n = (end - beg) / unit;
    let err = ((beg.abs() + end.abs() + (end - beg).abs()) / unit.abs() * f64::EPSILON).min(0.5);
    if unit == 0.0 {
        return f64::INFINITY;
    }
    // inf.step(inf): (end - beg) is NaN, CRuby's loop `i < n` runs no time.
    if n.is_nan() {
        return 0.0;
    }
    if end.is_infinite() {
        return if unit > 0.0 { if end > 0.0 { f64::INFINITY } else { 0.0 } } else if end < 0.0 { f64::INFINITY } else { 0.0 };
    }
    if excl {
        if n <= 0.0 {
            return 0.0;
        }
        let k = if n < 1.0 { 0.0 } else { (n - err).floor() };
        let d = (k + 1.0) * unit + beg;
        let k = if beg < end && d < end || beg > end && d > end { k + 1.0 } else { k };
        k + 1.0
    } else {
        if n < 0.0 {
            return 0.0;
        }
        let k = (n + err).floor();
        let d = (k + 1.0) * unit + beg;
        (if beg < end && d <= end || beg > end && d >= end { k + 1.0 } else { k }) + 1.0
    }
}

/// Float#to_s: the shortest digits that read back the same, as CRuby's flo_to_s lays them out.
pub fn to_s(d: f64) -> String {
    if d.is_nan() {
        return "NaN".into();
    }
    if d.is_infinite() {
        return if d > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    // `{:e}` gives the shortest round-trip digits: "d.ddde-x".
    let e = format!("{:e}", d.abs());
    let (mant, exp) = e.split_once('e').unwrap();
    let mut digits: String = mant.chars().filter(|c| *c != '.').collect();
    let decpt = exp.parse::<i32>().unwrap() + 1;
    let n = digits.len() as i32;
    // Rust's shortest formatter rounds halfway up; CRuby chooses the even last digit.
    let bits = d.abs().to_bits();
    let biased = (bits >> 52) as i32;
    let significand = (bits & ((1 << 52) - 1)) | (u64::from(biased != 0) << 52);
    let binary_exp = biased.max(1) - 1075 + significand.trailing_zeros() as i32;
    let decimal_exp = decpt - n;
    if significand != 0 && binary_exp == decimal_exp - 1 && digits.as_bytes()[n as usize - 1] % 2 != 0 {
        // With explicit precision Rust rounds ties to even. Check the round trip at binade boundaries.
        let rounded = format!("{:.*e}", n as usize - 1, d.abs());
        let (mant, rounded_exp) = rounded.split_once('e').unwrap();
        if rounded_exp == exp && rounded.parse::<f64>() == Ok(d.abs()) {
            digits = mant.chars().filter(|c| *c != '.').collect();
        }
    }
    let mut s = String::from(if d.is_sign_negative() { "-" } else { "" });
    if decpt > 0 && decpt < n {
        s.push_str(&digits[..decpt as usize]);
        s.push('.');
        s.push_str(&digits[decpt as usize..]);
    } else if decpt > 0 && decpt <= 15 {
        s.push_str(&digits);
        s.push_str(&"0".repeat((decpt - n) as usize));
        s.push_str(".0");
    } else if decpt <= 0 && decpt > -4 {
        s.push_str("0.");
        s.push_str(&"0".repeat(-decpt as usize));
        s.push_str(&digits);
    } else {
        s.push_str(&digits[..1]);
        s.push('.');
        s.push_str(if n > 1 { &digits[1..] } else { "0" });
        s.push_str(&format!("e{}{:02}", if decpt - 1 < 0 { '-' } else { '+' }, (decpt - 1).abs()));
    }
    s
}

/// The order of an Integer and a Float, exactly (no rounding of the Integer); `None` for NaN.
pub fn cmp_int_float(i: i64, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f >= 9223372036854775808.0 {
        return Some(Ordering::Less);
    }
    if f < -9223372036854775808.0 {
        return Some(Ordering::Greater);
    }
    let t = f.trunc();
    match i.cmp(&(t as i64)) {
        Ordering::Equal => 0.0.partial_cmp(&(f - t)),
        o => Some(o),
    }
}

/// The order of two numbers when one is a Float (`None` if not both are numbers, or NaN).
fn num_cmp(vm: &Vm, x: Value, y: Value) -> Option<Ordering> {
    match (vm.is_integer(x), vm.is_integer(y)) {
        (true, _) => cmp_any_int_float(vm, x, vm.float_of(y)?),
        (_, true) => cmp_any_int_float(vm, y, vm.float_of(x)?).map(Ordering::reverse),
        _ => vm.float_of(x)?.partial_cmp(&vm.float_of(y)?),
    }
}

/// The order of an Integer (a Fixnum or a Bignum) and a Float, exactly; `None` for NaN.
pub fn cmp_any_int_float(vm: &Vm, x: Value, f: f64) -> Option<Ordering> {
    match vm.bignum_of(x) {
        Some(b) => crate::bignum::cmp_big_float(b, f),
        None => cmp_int_float(x.as_fixnum(), f),
    }
}

/// `x == y` when one of them is a Float and the other a number; `None` otherwise.
pub fn num_eq(vm: &Vm, x: Value, y: Value) -> Option<bool> {
    let (fx, fy) = (vm.float_of(x), vm.float_of(y));
    if fx.is_none() && fy.is_none() || !(vm.is_integer(x) || fx.is_some()) || !(vm.is_integer(y) || fy.is_some()) {
        return None;
    }
    Some(num_cmp(vm, x, y) == Some(Ordering::Equal))
}

fn float_remainder(x: f64, y: f64) -> Result<f64> {
    if y == 0.0 {
        return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
    }
    Ok(if y.is_nan() { y } else if x == 0.0 || (y.is_infinite() && !x.is_infinite()) { x } else { x % y })
}

/// Float#% (CRuby's flodivmod): the sign of the divisor.
fn float_mod(x: f64, y: f64) -> Result<f64> {
    let m = float_remainder(x, y)?;
    Ok(if y * m < 0.0 { m + y } else { m })
}

/// `x op y` in doubles, for Float's operators and Integer's with a Float.
pub fn arith(vm: &mut Vm, op: &str, x: f64, y: f64, top: usize) -> Result {
    let r = match op {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "/" => x / y,
        "%" => float_mod(x, y)?,
        _ if x < 0.0 && y != y.round() => return negative_pow(vm, x, y, top),
        _ => x.powf(y),
    };
    Ok(vm.new_float(r))
}

/// A negative base to a fractional power is a Complex (CRuby's rb_dbl_complex_new_polar_pi).
fn negative_pow(vm: &mut Vm, x: f64, y: f64, top: usize) -> Result {
    let abs = (-x).powf(y);
    let (fi, fr) = (y.trunc(), y.fract());
    let pos = fr == 0.5;
    let half = pos || fr == -0.5;
    let (re, im) = if half {
        (0.0, if ((fi / 2.0).fract() != fr) ^ pos { -abs } else { abs })
    } else if fr == 0.0 {
        (if (fi / 2.0).fract() != 0.0 { -abs } else { abs }, 0.0)
    } else {
        (abs * (std::f64::consts::PI * y).cos(), abs * (std::f64::consts::PI * y).sin())
    };
    let re = vm.new_float(re);
    if fr == 0.0 {
        return Ok(re);
    }
    vm.push_root(re);
    let im = vm.new_float(im);
    // The allocation of `im` may have moved `re`.
    let re = vm.pop_root();
    vm.send(Value::NIL, intern("Complex"), &[re, im], top)
}

fn recv_f(vm: &Vm, a: &Args) -> f64 { vm.float_of(vm.recv(a)).unwrap() }

fn float_arith(vm: &mut Vm, a: &Args, op: &str) -> Result {
    let (x, y) = (recv_f(vm, a), vm.arg(a, 0));
    match vm.num_of(y) {
        Some(y) => arith(vm, op, x, y, a.top()),
        None => match crate::builtins::coerce_op(vm, a, op) {
            Some(r) => r,
            None => crate::builtins::coerce_failed(vm, a, "Float"),
        },
    }
}

fn float_cmp(vm: &mut Vm, a: &Args, op: &str, f: fn(Ordering) -> bool) -> Result {
    let (x, y) = (vm.recv(a), vm.arg(a, 0));
    if !vm.is_integer(y) && vm.float_of(y).is_none() {
        if let Some(r) = crate::builtins::coerce_op(vm, a, op) {
            return r;
        }
        return err(ClassId::ARGUMENT_ERROR, format!("{}: coercion was not possible", crate::builtins::cmp_failed_head(vm, vm.recv(a), vm.arg(a, 0))));
    }
    Ok(Value::bool(num_cmp(vm, x, y).is_some_and(f)))
}

/// A Float as an Integer (after rounding it): a Fixnum or a Bignum.
/// Float#floor (dir 0) / ceil (1) / truncate (2) with optional digits (CRuby's rb_float_floor / ceil).
fn float_dir(vm: &mut Vm, a: Args, dir: u8) -> Result {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    let nd = if a.argc == 1 { crate::builtins::int_at(vm, &a, 0)? } else { 0 };
    let x = recv_f(vm, &a);
    let up = match dir {
        0 => false,
        1 => true,
        _ => x < 0.0,
    };
    if nd > 0 {
        if !x.is_finite() {
            return Ok(vm.recv(&a));
        }
        let (_, binexp) = frexp(x);
        let b = binexp as i64;
        if nd >= 17 - if b > 0 { b / 4 } else { b / 3 - 1 } {
            return Ok(vm.recv(&a));
        }
        if x > 0.0 && !up && nd < -(if b > 0 { b / 3 + 1 } else { b / 4 }) {
            return Ok(vm.new_float(0.0));
        }
        let f = 10f64.powi(nd as i32);
        let r = if up {
            let mul = (x * f).ceil();
            let r = (mul - 1.0) / f;
            if r < x { mul / f } else { r }
        } else {
            let mul = (x * f).floor();
            let r = (mul + 1.0) / f;
            if r > x { mul / f } else { r }
        };
        return Ok(vm.new_float(r));
    }
    let d = if up { x.ceil() } else { x.floor() };
    let i = to_integer(vm, d)?;
    if nd == 0 {
        return Ok(i);
    }
    let m = if up { "ceil" } else { "floor" };
    vm.push_root(i);
    let r = vm.send(i, intern(m), &[Value::fixnum(nd).unwrap()], a.top());
    vm.pop_root();
    r
}

fn frexp(x: f64) -> (f64, i32) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let bits = x.to_bits();
    let e = ((bits >> 52) & 0x7ff) as i32;
    if e == 0 {
        let (m, e2) = frexp(x * 2f64.powi(64));
        return (m, e2 - 64);
    }
    (f64::from_bits((bits & !(0x7ffu64 << 52)) | (1022u64 << 52)), e - 1022)
}

pub fn to_integer(vm: &mut Vm, d: f64) -> Result {
    gc_point!(vm);
    if d.is_nan() {
        return err(ClassId::FLOAT_DOMAIN_ERROR, "NaN");
    }
    if d.is_infinite() {
        return err(ClassId::FLOAT_DOMAIN_ERROR, if d > 0.0 { "Infinity" } else { "-Infinity" });
    }
    if (Value::FIXNUM_MIN as f64..(Value::FIXNUM_MAX as f64 + 1.0)).contains(&d) {
        return Ok(Value::fixnum(d as i64).unwrap());
    }
    Ok(vm.new_integer(crate::bigint::BigInt::from_f64(d)))
}

pub fn define(vm: &mut Vm) {
    let float = ClassId::FLOAT;
    vm.def(float, "divmod", 1, |vm, a| {
        let x = recv_f(vm, &a);
        let Some(y) = vm.num_of(vm.arg(&a, 0)) else {
            return crate::builtins::coerce_op(vm, &a, "divmod").unwrap_or_else(|| crate::builtins::coerce_failed(vm, &a, "Float"));
        };
        let mut m = float_remainder(x, y)?;
        let mut q = if x.is_infinite() && y.is_finite() { x } else { ((x - m) / y).round() };
        if y * m < 0.0 {
            m += y;
            q -= 1.0;
        }
        let q = to_integer(vm, q)?;
        vm.push_root(q);
        let m = vm.new_float(m);
        let q = vm.pop_root();
        Ok(vm.new_array(vec![q, m]))
    });
    // Only the constants the stopping rubyharness files use (user 2026-11-30); each is stored right after its allocation.
    for (name, d) in [("INFINITY", f64::INFINITY), ("NAN", f64::NAN), ("MAX", f64::MAX), ("MIN", f64::MIN_POSITIVE), ("EPSILON", f64::EPSILON)] {
        let v = vm.new_float(d);
        vm.classes[float.0 as usize].constants.insert(crate::insn::intern(name), v);
    }
    for (name, n) in [("DIG", 15), ("MANT_DIG", 53), ("RADIX", 2), ("MAX_EXP", 1024), ("MIN_EXP", -1021), ("MAX_10_EXP", 308), ("MIN_10_EXP", -307)] {
        vm.classes[float.0 as usize].constants.insert(crate::insn::intern(name), Value::fixnum(n).unwrap());
    }
    vm.def(float, "+", 1,|vm, a| float_arith(vm, &a, "+"));
    vm.def(float, "-", 1, |vm, a| float_arith(vm, &a, "-"));
    vm.def(float, "*", 1, |vm, a| float_arith(vm, &a, "*"));
    vm.def(float, "/", 1, |vm, a| float_arith(vm, &a, "/"));
    vm.def(float, "%", 1, |vm, a| float_arith(vm, &a, "%"));
    vm.def(float, "**", 1, |vm, a| float_arith(vm, &a, "**"));
    vm.def(float, "-@", 0, |vm, a| {
        let x = recv_f(vm, &a);
        Ok(vm.new_float(-x))
    });
    vm.def(float, "<", 1, |vm, a| float_cmp(vm, &a, "<", Ordering::is_lt));
    vm.def(float, "<=", 1, |vm, a| float_cmp(vm, &a, "<=", Ordering::is_le));
    vm.def(float, ">", 1, |vm, a| float_cmp(vm, &a, ">", Ordering::is_gt));
    vm.def(float, ">=", 1, |vm, a| float_cmp(vm, &a, ">=", Ordering::is_ge));
    let eq: Builtin = |vm, a| match num_eq(vm, vm.recv(&a), vm.arg(&a, 0)) {
        Some(b) => Ok(Value::bool(b)),
        None => crate::builtins::coerce_eq(vm, &a),
    };
    vm.def(float, "==", 1, eq);
    vm.def(float, "===", 1, eq);
    vm.def(float, "<=>", 1, |vm, a| {
        let y = vm.arg(&a, 0);
        if !vm.is_integer(y) && vm.float_of(y).is_none() {
            // flo_cmp: an infinite self against an object answering infinite? compares by the signs.
            let x = recv_f(vm, &a);
            if x.is_infinite() && vm.find_method(y, crate::insn::intern("infinite?")).is_ok() {
                let i = vm.send(y, crate::insn::intern("infinite?"), &[], a.top())?;
                let s = if !i.truthy() { 0 } else if i.is_fixnum() { i.as_fixnum().signum() } else { 1 };
                let j = match (x > 0.0, s) {
                    (true, 1) | (false, -1) => 0,
                    (true, _) => 1,
                    (false, _) => -1,
                };
                return Ok(Value::fixnum(j).unwrap());
            }
            return crate::builtins::coerce_op(vm, &a, "<=>").unwrap_or(Ok(Value::NIL));
        }
        Ok(num_cmp(vm, vm.recv(&a), y).map_or(Value::NIL, |o| Value::fixnum(o as i64).unwrap()))
    });
    vm.def(float, "eql?", 1, |vm, a| {
        let (x, y) = (recv_f(vm, &a), vm.float_of(vm.arg(&a, 0)));
        Ok(Value::bool(y == Some(x)))
    });
    vm.def(float, "floor", -1, |vm, a| float_dir(vm, a, 0));
    vm.def(float, "ceil", -1, |vm, a| float_dir(vm, a, 1));
    // C's round(): half away from zero, as CRuby's round_half_up for no digits.
    vm.def(float, "round", -1, |vm, a| {
        let x = recv_f(vm, &a);
        if a.kw {
            return crate::structs::late_load(vm, a, "Float", "__round_kw");
        }
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let nd = if a.argc == 1 {
            crate::builtins::int_at(vm, &a, 0)?
        } else {
            0
        };
        if nd > 0 {
            // CRuby's round_half_up(x, s) / s; too many digits leave the float as it is.
            if !x.is_finite() || nd >= 17 - { let b = frexp(x).1 as i64; if b > 0 { b / 4 } else { b / 3 - 1 } } {
                return Ok(vm.recv(&a));
            }
            if nd > 14 {
                return crate::structs::late_load(vm, a, "Float", "__round_kw");
            }
            let s = 10f64.powi(nd as i32);
            let mut f = (x * s).round();
            if x > 0.0 && (f + 0.5) / s <= x {
                f += 1.0;
            } else if x < 0.0 && (f - 0.5) / s >= x {
                f -= 1.0;
            }
            return Ok(vm.new_float(f / s));
        }
        if nd == 0 {
            return to_integer(vm, x.round());
        }
        if !x.is_finite() {
            return to_integer(vm, x);
        }
        let s = 10f64.powi((-nd).min(400) as i32);
        to_integer(vm, (x / s).round() * s)
    });
    let trunc: Builtin = |vm, a| {
        let d = recv_f(vm, &a).trunc();
        to_integer(vm, d)
    };
    vm.def(float, "to_i", 0, trunc);
    vm.def(float, "to_int", 0, trunc);
    vm.def(float, "truncate", -1, |vm, a| float_dir(vm, a, 2));
    vm.def(float, "to_f", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(ClassId::STRING, "to_f", 0, |vm, a| {
        // The longest decimal prefix (digits with single `_` between them), else 0.0.
        crate::strings::must_ascii(vm, vm.recv(&a), a.top())?;
        let b = vm.string_bytes(vm.recv(&a)).unwrap();
        let mut t = String::new();
        let mut i = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(b.len());
        let digits = |i: &mut usize, t: &mut String| -> bool {
            let start = *i;
            while *i < b.len() && (b[*i].is_ascii_digit() || (b[*i] == b'_' && *i > start && b[*i - 1].is_ascii_digit() && b.get(*i + 1).is_some_and(u8::is_ascii_digit))) {
                if b[*i] != b'_' {
                    t.push(b[*i] as char);
                }
                *i += 1;
            }
            *i > start
        };
        if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
            t.push(b[i] as char);
            i += 1;
        }
        let int = digits(&mut i, &mut t);
        if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
            t.push('.');
            i += 1;
            digits(&mut i, &mut t);
        } else if !int {
            return Ok(vm.new_float(0.0));
        }
        if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            let mut j = i + 1;
            let mut e = String::from("e");
            if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
                e.push(b[j] as char);
                j += 1;
            }
            if digits(&mut j, &mut e) {
                t.push_str(&e);
            }
        }
        Ok(vm.new_float(t.parse::<f64>().unwrap_or(0.0)))
    });
    let to_s: Builtin = |vm, a| Ok(vm.new_ascii(to_s(recv_f(vm, &a))));
    vm.def(float, "to_s", 0, to_s);
    vm.def(float, "inspect", 0, to_s);
    vm.def(float, "nan?", 0, |vm, a| Ok(Value::bool(recv_f(vm, &a).is_nan())));
    vm.def(float, "finite?", 0, |vm, a| Ok(Value::bool(recv_f(vm, &a).is_finite())));
    vm.def(float, "infinite?", 0, |vm, a| {
        let x = recv_f(vm, &a);
        Ok(if x.is_infinite() { Value::fixnum(x.signum() as i64).unwrap() } else { Value::NIL })
    });
    vm.def(float, "zero?", 0, |vm, a| Ok(Value::bool(recv_f(vm, &a) == 0.0)));
    vm.def(float, "positive?", 0, |vm, a| Ok(Value::bool(recv_f(vm, &a) > 0.0)));
    vm.def(float, "negative?", 0, |vm, a| Ok(Value::bool(recv_f(vm, &a) < 0.0)));
    vm.def(float, "abs", 0, |vm, a| {
        let x = recv_f(vm, &a);
        Ok(vm.new_float(x.abs()))
    });

    let int = ClassId::INTEGER;
    vm.def(int, "to_f", 0, |vm, a| {
        let x = vm.num_of(vm.recv(&a)).unwrap();
        Ok(vm.new_float(x))
    });
    vm.def(int, "fdiv", 1, |vm, a| {
        let (x, y) = (vm.num_of(vm.recv(&a)).unwrap(), vm.arg(&a, 0));
        // Two Integers past a double are scaled first ((10**400).fdiv(10**399) is 10.0).
        if (vm.bignum_of(vm.recv(&a)).is_some() || vm.bignum_of(y).is_some())
            && let (Some(p), Some(q)) = (vm.big_of(vm.recv(&a)), vm.big_of(y))
        {
            return Ok(vm.new_float(crate::bignum::fdiv(&p, &q)));
        }
        match vm.num_of(y) {
            Some(y) => arith(vm, "/", x, y, a.top()),
            None => crate::builtins::coerce_op(vm, &a, "fdiv").unwrap_or_else(|| crate::builtins::coerce_failed(vm, &a, "Integer")),
        }
    });
    let eq: Builtin = |vm, a| {
        let (x, y) = (vm.recv(&a), vm.arg(&a, 0));
        if let (Some(p), Some(q)) = (vm.big_of(x), vm.big_of(y)) {
            return Ok(Value::bool(p == q));
        }
        match num_eq(vm, x, y) {
            Some(b) => Ok(Value::bool(b)),
            None => crate::builtins::coerce_eq(vm, &a),
        }
    };
    vm.def(int, "==", 1, eq);
    vm.def(int, "===", 1, eq);

    // The numbers of Process.clock_gettime(Process::CLOCK_MONOTONIC) count from the boot of garuby.
    let start = std::time::Instant::now();
    let _ = START.set(start);
    vm.def_private(ClassId::KERNEL, "__clock_monotonic", 0, |vm, _| {
        let t = START.get().unwrap().elapsed().as_secs_f64();
        Ok(vm.new_float(t))
    });

    // __clock_ns(id): the clock in nanoseconds (Process::CLOCK_*; the CPU times come in ticks of 10 ms).
    vm.def_private(ClassId::KERNEL, "__clock_ns", 1, |vm, a| {
        let id = vm.arg(&a, 0);
        let ns = if !id.is_fixnum() {
            None
        } else {
            match id.as_fixnum() {
                0 | 5 => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_nanos() as i64),
                1 | 4 | 6 | 7 => Some(START.get().unwrap().elapsed().as_nanos() as i64),
                2 | 3 => std::fs::read_to_string("/proc/self/stat").ok().and_then(|s| {
                    let rest = s.rsplit_once(')')?.1;
                    let f: Vec<&str> = rest.split_whitespace().collect();
                    Some((f.get(11)?.parse::<i64>().ok()? + f.get(12)?.parse::<i64>().ok()?) * 10_000_000)
                }),
                _ => None,
            }
        };
        match ns {
            Some(n) => Ok(Value::fixnum(n).unwrap()),
            None => crate::io::errno_error(vm, 22, None, Some(b"clock_gettime")),
        }
    });

    vm.def_private(ClassId::KERNEL, "__float_bits", 2, |vm, a| {
        let (hi, lo) = (vm.arg(&a, 0).as_fixnum() as u64, vm.arg(&a, 1).as_fixnum() as u64);
        Ok(vm.new_float(f64::from_bits(hi << 32 | lo)))
    });

    let format: Builtin = |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "too few arguments");
        }
        vm.str_arg(&a, 0)?;
        let fmt = own(vm, vm.arg(&a, 0));
        let base = vm.ec.roots.len();
        for i in 1..a.argc {
            vm.push_root(vm.arg(&a, i));
        }
        sprintf_rooted(vm, &fmt, base, a.top())
    };
    vm.def_private(ClassId::KERNEL, "format", -1, format);
    vm.def_private(ClassId::KERNEL, "sprintf", -1, format);
    vm.def(ClassId::STRING, "%", 1, |vm, a| {
        let mut x = vm.arg(&a, 0);
        // rb_check_array_type: an object with `to_ary` is the argument list
        if vm.array(x).is_none() && x.is_object() {
            if let Some(arr) = vm.check_array_type(x, a.top())? {
                x = arr;
            } else {
                x = vm.arg(&a, 0);
            }
        }
        let fmt = own(vm, vm.recv(&a));
        let base = vm.ec.roots.len();
        match vm.array(x) {
            Some(elems) => {
                let elems = elems.to_vec();
                for e in elems {
                    vm.push_root(e);
                }
            }
            None => {
                vm.push_root(x);
            }
        }
        sprintf_rooted(vm, &fmt, base, a.top())
    });
}

static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// `format(fmt, *args)` with the arguments in `vm.ec.roots[base..]`, which it pops.
fn sprintf_rooted(vm: &mut Vm, fmt: &Own, base: usize, top: usize) -> Result {
    let r = sprintf(vm, fmt.str(), base, top);
    vm.ec.roots.truncate(base);
    let out = r?;
    Ok(out.finish(vm))
}

#[derive(Default)]
struct Spec {
    minus: bool,
    zero: bool,
    plus: bool,
    space: bool,
    alt: bool,
    width: usize,
    prec: Option<usize>,
}

impl Spec {
    /// `body` (after the sign) padded to the width, with the sign of `neg` and the flags.
    fn pad_num(&self, neg: bool, body: &str, zero_ok: bool) -> String { self.pad_num_p(neg, "", body, zero_ok) }

    /// As `pad_num`, with `prefix` (`0x`) between the sign and the zeros.
    fn pad_num_p(&self, neg: bool, prefix: &str, body: &str, zero_ok: bool) -> String {
        let sign = if neg { "-" } else if self.plus { "+" } else if self.space { " " } else { "" };
        let len = sign.len() + prefix.len() + body.len();
        if len >= self.width {
            return format!("{sign}{prefix}{body}");
        }
        let fill = self.width - len;
        if self.minus {
            format!("{sign}{prefix}{body}{}", " ".repeat(fill))
        } else if self.zero && zero_ok {
            format!("{sign}{prefix}{}{body}", "0".repeat(fill))
        } else {
            format!("{}{sign}{prefix}{body}", " ".repeat(fill))
        }
    }

    fn pad(&self, s: &[u8], e: Enc) -> Vec<u8> {
        let n = e.count(s);
        if n >= self.width {
            return s.to_vec();
        }
        let fill = vec![b' '; self.width - n];
        if self.minus { [s, &fill].concat() } else { [&fill[..], s].concat() }
    }
}

/// `digits` left-padded with zeros to `p` (format!'s `{:0>p$}` panics past u16).
fn zero_pad(digits: &str, p: usize) -> String {
    format!("{}{digits}", "0".repeat(p.saturating_sub(digits.len())))
}

/// How the arguments of a format are numbered so far (CRuby's `posarg`).
#[derive(PartialEq)]
enum Mode {
    None,
    Unnumbered(usize),
    Numbered,
    Named,
}

/// `%e` of `d` (>= 0) with `p` digits: `1.5e+02`.
fn fmt_e(d: f64, p: usize, alt: bool) -> String {
    let s = format!("{:.*e}", p.min(1100), d);
    let (m, e) = s.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap();
    let dot = if alt && p == 0 { "." } else { "" };
    format!("{m}{dot}{}e{}{:02}", "0".repeat(p.saturating_sub(1100)), if e < 0 { '-' } else { '+' }, e.abs())
}

/// `%f` of `d` (>= 0) with `p` digits.
fn fmt_f(d: f64, p: usize, alt: bool) -> String {
    // format!() panics for a precision past u16; the digits past 1100 are zeros.
    let dot = if alt && p == 0 { "." } else { "" };
    format!("{:.*}{dot}{}", p.min(1100), d, "0".repeat(p.saturating_sub(1100)))
}

/// `%g` of `d` (>= 0, finite) with `p` significant digits.
pub(crate) fn fmt_g(d: f64, p: usize, alt: bool) -> String {
    let p = p.max(1);
    let x: i32 = if d == 0.0 { 0 } else { format!("{:.*e}", (p - 1).min(1100), d).split_once('e').unwrap().1.parse().unwrap() };
    let strip = |s: String| -> String {
        if alt {
            return if s.contains('.') { s } else { format!("{s}.") };
        }
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
    };
    if x < -4 || x >= p as i32 {
        let s = fmt_e(d, p - 1, false);
        let (m, e) = s.split_once('e').unwrap();
        format!("{}e{e}", strip(m.to_string()))
    } else {
        strip(fmt_f(d, (p as i32 - 1 - x) as usize, false))
    }
}

/// `v` as an `int` (CRuby's NUM2INT): an Integer, or what has `to_int`.
fn num2int(vm: &mut Vm, v: Value, top: usize) -> Result<i64> {
    gc_point!(vm, v);
    let n = if v.is_fixnum() {
        v.as_fixnum()
    } else if let Some(d) = vm.float_of(v).filter(|d| d.abs() < 1e15) {
        d as i64
    } else {
        let from = operand_name(vm, v);
        let Some(m) = vm.lookup(vm.class_of(v), intern("to_int")) else {
            return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {from} into Integer"));
        };
        let r = vm.call(m, v, &[], crate::vm::NO_BLOCK, top)?;
        if !r.is_fixnum() {
            return err(ClassId::TYPE_ERROR, format!("can't convert {from} into Integer ({from}#to_int gives {})", operand_name(vm, r)));
        }
        r.as_fixnum()
    };
    if i32::try_from(n).is_err() {
        let side = if n < 0 { "small" } else { "big" };
        return err(ClassId::RANGE_ERROR, format!("integer {n} too {side} to convert to 'int'"));
    }
    Ok(n)
}

/// Kernel#format for the conversions `d i u f e E g G s p x X o b B c %` with the flags `- 0 + space #`,
/// a width and a precision (numbers or `*`), `n$` arguments and `<name>` / `{name}` hash references.
fn sprintf(vm: &mut Vm, format: Str, base: usize, top: usize) -> Result<Builder> {
    let (fmt, fenc) = (format.b, format.enc());
    if !fenc.ascii_compat() {
        let c = vm.encoding_class("CompatibilityError", top)?;
        return err(c, format!("incompatible character encodings: {} and US-ASCII", fenc.shown()));
    }
    let nargs = vm.ec.roots.len() - base;
    let mut mode = Mode::None;
    let mut nextarg = 0usize;
    let mut out = Builder::new(fenc);
    let mut i = 0;
    macro_rules! nth {
        ($n:expr) => {{
            let n: usize = $n;
            if n >= nargs {
                return err(ClassId::ARGUMENT_ERROR, "too few arguments");
            }
            vm.root(base + n)
        }};
    }
    macro_rules! next_arg {
        () => {{
            match mode {
                Mode::Numbered => return err(ClassId::ARGUMENT_ERROR, format!("unnumbered({}) mixed with numbered", nextarg + 1)),
                Mode::Named => return err(ClassId::ARGUMENT_ERROR, format!("unnumbered({}) mixed with named", nextarg + 1)),
                _ => {}
            }
            let n = nextarg;
            nextarg += 1;
            mode = Mode::Unnumbered(nextarg);
            nth!(n)
        }};
    }
    macro_rules! pos_arg {
        ($n:expr) => {{
            let n: usize = $n;
            match mode {
                Mode::Unnumbered(c) => return err(ClassId::ARGUMENT_ERROR, format!("numbered({n}) after unnumbered({c})")),
                Mode::Named => return err(ClassId::ARGUMENT_ERROR, format!("numbered({n}) after named")),
                _ => {}
            }
            if n < 1 {
                return err(ClassId::ARGUMENT_ERROR, format!("invalid index - {n}$"));
            }
            mode = Mode::Numbered;
            nth!(n - 1)
        }};
    }
    // A decimal number at `i`; ArgumentError "<what> too big" past INT_MAX.
    macro_rules! getnum {
        ($what:expr) => {{
            let mut n = 0usize;
            while let Some(d) = fmt.get(i).filter(|d| d.is_ascii_digit()) {
                n = n * 10 + (d - b'0') as usize;
                if n > i32::MAX as usize {
                    return err(ClassId::ARGUMENT_ERROR, format!("{} too big", $what));
                }
                i += 1;
            }
            if i >= fmt.len() {
                return err(ClassId::ARGUMENT_ERROR, "malformed format string - %*[0-9]");
            }
            n
        }};
    }
    // `*` (at `i`) or `*n$`: the number it gives.
    macro_rules! getaster {
        ($what:expr) => {{
            let t = i;
            i += 1;
            let n = getnum!($what);
            let v = if fmt[i] == b'$' {
                pos_arg!(n)
            } else {
                i = t;
                next_arg!()
            };
            num2int(vm, v, top)?
        }};
    }
    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        if c != b'%' {
            out.b.push(c);
            if c >= 0x80 {
                out.tag = Tag::new(out.tag.enc(), CR_UNKNOWN);
            }
            continue;
        }
        let mut spec = Spec::default();
        let (mut fwidth, mut fprec, mut fprec0) = (false, false, false);
        // The root that holds the value given by `n$` / `<name>`: `*`'s `to_int` may collect.
        let mut value: Option<usize> = None;
        let mut named_prev: Option<String> = None;
        let mut conv;
        let mut braced = false;
        loop {
            let Some(&ch) = fmt.get(i) else {
                return err(ClassId::ARGUMENT_ERROR, "incomplete format specifier; use %% (double %) instead");
            };
            conv = ch;
            if matches!(ch, b' ' | b'#' | b'+' | b'-' | b'0') {
                if fwidth {
                    return err(ClassId::ARGUMENT_ERROR, "flag after width");
                }
                if fprec0 {
                    return err(ClassId::ARGUMENT_ERROR, "flag after precision");
                }
                match ch {
                    b' ' => spec.space = true,
                    b'#' => spec.alt = true,
                    b'+' => spec.plus = true,
                    b'-' => spec.minus = true,
                    _ => spec.zero = true,
                }
                i += 1;
            } else if ch.is_ascii_digit() {
                let n = getnum!("width");
                if fmt[i] == b'$' {
                    if value.is_some() {
                        return err(ClassId::ARGUMENT_ERROR, format!("value given twice - {n}$"));
                    }
                    pos_arg!(n);
                    value = Some(base + n - 1);
                    i += 1;
                } else {
                    if fwidth {
                        return err(ClassId::ARGUMENT_ERROR, "width given twice");
                    }
                    if fprec0 {
                        return err(ClassId::ARGUMENT_ERROR, "width after precision");
                    }
                    spec.width = n;
                    fwidth = true;
                }
            } else if ch == b'<' || ch == b'{' {
                let term = if ch == b'<' { b'>' } else { b'}' };
                let start = i;
                let Some(len) = fmt[i..].iter().position(|&b| b == term) else {
                    return err(ClassId::ARGUMENT_ERROR, "malformed name - unmatched parenthesis");
                };
                let whole = String::from_utf8_lossy(&fmt[start..=start + len]).into_owned();
                let name = String::from_utf8_lossy(&fmt[start + 1..start + len]).into_owned();
                i = start + len + 1;
                if let Some(prev) = &named_prev {
                    return err(ClassId::ARGUMENT_ERROR, format!("named{whole} after <{prev}>"));
                }
                match mode {
                    Mode::Unnumbered(c) => return err(ClassId::ARGUMENT_ERROR, format!("named{whole} after unnumbered({c})")),
                    Mode::Numbered => return err(ClassId::ARGUMENT_ERROR, format!("named{whole} after numbered")),
                    _ => {}
                }
                mode = Mode::Named;
                let h = if nargs == 1 { vm.root(base) } else { Value::NIL };
                if vm.hash(h).is_none() {
                    return err(ClassId::ARGUMENT_ERROR, "one hash required");
                }
                let key = Value::symbol(intern(&name));
                let v = match vm.hash_get(h, key, top)? {
                    Some(v) => v,
                    None => {
                        let d = vm.send(vm.root(base), intern("default"), &[key], top)?;
                        if d == Value::NIL {
                            return err(ClassId::KEY_ERROR, format!("key{whole} not found"));
                        }
                        d
                    }
                };
                value = Some(vm.push_root(v));
                named_prev = Some(name);
                if term == b'}' {
                    conv = b's';
                    braced = true;
                    break;
                }
            } else if ch == b'*' {
                if fwidth {
                    return err(ClassId::ARGUMENT_ERROR, "width given twice");
                }
                if fprec0 {
                    return err(ClassId::ARGUMENT_ERROR, "width after precision");
                }
                fwidth = true;
                let w = getaster!("width");
                if w < 0 {
                    spec.minus = true;
                }
                spec.width = w.unsigned_abs() as usize;
                i += 1;
            } else if ch == b'.' {
                if fprec0 {
                    return err(ClassId::ARGUMENT_ERROR, "precision given twice");
                }
                fprec = true;
                fprec0 = true;
                i += 1;
                if fmt.get(i) == Some(&b'*') {
                    let p = getaster!("prec");
                    if p < 0 {
                        fprec = false;
                    }
                    spec.prec = if fprec { Some(p as usize) } else { None };
                    i += 1;
                } else {
                    spec.prec = Some(getnum!("precision"));
                }
            } else {
                break;
            }
        }
        let _ = fprec;
        if !braced {
            i += 1;
        }
        // `value` was given by `n$` / `<name>`, else it is the next argument.
        macro_rules! get_arg {
            () => {
                match value {
                    Some(k) => vm.root(k),
                    None => next_arg!(),
                }
            };
        }
        match conv {
            b'\n' => {
                i -= 1;
                if fwidth || fprec0 || spec.minus || spec.zero || spec.plus || spec.space || spec.alt {
                    return err(ClassId::ARGUMENT_ERROR, "invalid format character - %");
                }
                out.b.push(b'%');
            }
            b'%' => {
                if fwidth || fprec0 || spec.minus || spec.zero || spec.plus || spec.space || spec.alt {
                    return err(ClassId::ARGUMENT_ERROR, "invalid format character - %");
                }
                out.b.push(b'%');
            }
            b'd' | b'i' | b'u' => {
                let n = int_operand(vm, get_arg!(), top)?;
                let mut digits = n.abs().to_str_radix(10);
                if let Some(p) = spec.prec {
                    digits = zero_pad(&digits, p);
                }
                out.b.extend_from_slice(spec.pad_num(n.neg, &digits, spec.prec.is_none()).as_bytes());
            }
            b'x' | b'X' | b'o' | b'b' | b'B' => {
                let big = int_operand(vm, get_arg!(), top)?;
                let bits = match conv {
                    b'o' => 3,
                    b'b' | b'B' => 1,
                    _ => 4,
                };
                let dotted = big.neg && !spec.plus && !spec.space;
                let mut digits = match big.to_i64() {
                    Some(n) if dotted => twos_complement(n, bits),
                    Some(n) => radix_pow2(n.unsigned_abs(), bits),
                    None if dotted => twos_complement_big(&big, bits),
                    None => big.abs().to_str_radix(1 << bits),
                };
                let n = big.to_i64().unwrap_or(if big.neg { -1 } else { 1 });
                if dotted {
                    // `..f01`, filled with the top digit to the precision (or the width with `0`), dots included
                    let target = spec.prec.unwrap_or(if spec.zero && !spec.minus { spec.width } else { 0 });
                    let top_digit = std::char::from_digit((1 << bits) - 1, 1 << bits).unwrap();
                    digits = format!("..{}{}", top_digit.to_string().repeat(target.saturating_sub(digits.len())), &digits[2..]);
                }
                if conv == b'X' {
                    digits = digits.to_ascii_uppercase();
                }
                if let (Some(p), false) = (spec.prec, dotted) {
                    digits = zero_pad(&digits, p);
                }
                let mut prefix = "";
                if spec.alt && n != 0 {
                    prefix = match conv {
                        b'x' => "0x",
                        b'X' => "0X",
                        b'b' => "0b",
                        b'B' => "0B",
                        _ if digits.starts_with('0') => "",
                        _ => "0",
                    };
                }
                let neg = n < 0 && (spec.plus || spec.space);
                out.b.extend_from_slice(spec.pad_num_p(neg, prefix, &digits, spec.prec.is_none() && !dotted).as_bytes());
            }
            b'f' | b'e' | b'E' | b'g' | b'G' => {
                let v = get_arg!();
                let d = match vm.num_of(v) {
                    Some(d) => d,
                    None => {
                        let r = vm.send(Value::NIL, intern("Float"), &[v], top)?;
                        vm.float_of(r).unwrap_or(0.0)
                    }
                };
                let p = spec.prec.unwrap_or(6);
                let body = if d.is_nan() {
                    "NaN".to_string()
                } else if d.is_infinite() {
                    "Inf".to_string()
                } else {
                    match conv {
                        b'f' => fmt_f(d.abs(), p, spec.alt),
                        b'e' => fmt_e(d.abs(), p, spec.alt),
                        b'E' => fmt_e(d.abs(), p, spec.alt).to_ascii_uppercase(),
                        b'g' => fmt_g(d.abs(), p, spec.alt),
                        _ => fmt_g(d.abs(), p, spec.alt).to_ascii_uppercase(),
                    }
                };
                let neg = d.is_sign_negative() && !d.is_nan();
                out.b.extend_from_slice(spec.pad_num(neg, &body, d.is_finite()).as_bytes());
            }
            b's' | b'p' => {
                let v = get_arg!();
                let s = if conv == b's' { crate::builtins::to_s(vm, v, top)? } else { crate::builtins::rb_inspect(vm, v, top)? };
                let s = vm.str(s).unwrap();
                let (e, tag) = (s.enc(), s.tag.part());
                let bytes = match spec.prec {
                    Some(p) => &s.b[..crate::strings::char_span(s, 0, p).1],
                    None => s.b,
                };
                // (the whole String has to go with what is there, and says the encoding)
                if bytes.len() < s.b.len() {
                    let Some(t) = crate::enc::append_tag(out.str(), Str { b: s.b, tag }) else {
                        let x = out.tag.enc();
                        return vm.incompatible(x, e, top);
                    };
                    out.tag = Tag::new(t.enc(), if out.tag.valid() { out.tag.cr() } else { CR_UNKNOWN });
                }
                let r = if e.ascii_compat() { let b = spec.pad(bytes, e); out.push(Str { b: &b, tag }) } else { out.push(Str { b: bytes, tag }) };
                if let Err((x, y)) = r {
                    return vm.incompatible(x, y, top);
                }
            }
            b'c' => {
                let v = get_arg!();
                if vm.str(v).is_some() {
                    let s = vm.str(v).unwrap();
                    let (e, tag) = (s.enc(), s.tag.part());
                    let b = spec.pad(e.pieces(s.b).next().unwrap_or(b""), e);
                    // (the whole String has to go with what is there)
                    let Some(whole) = crate::enc::append_tag(out.str(), Str { b: s.b, tag }) else {
                        let x = out.tag.enc();
                        return vm.incompatible(x, e, top);
                    };
                    out.b.extend_from_slice(&b);
                    out.tag = Tag::new(whole.enc(), CR_UNKNOWN);
                    continue;
                }
                let n = num2int(vm, v, top)?;
                let e = out.tag.enc();
                let mut b = Vec::new();
                if u32::try_from(n).ok().is_none_or(|c| e.encode(c, &mut b).is_err()) {
                    return err(ClassId::ARGUMENT_ERROR, "invalid character");
                }
                let b = spec.pad(&b, e);
                if let Err((x, y)) = out.push(Str { b: &b, tag: Tag::new(e, CR_UNKNOWN) }) {
                    return vm.incompatible(x, y, top);
                }
            }
            b'a' | b'A' if spec.prec.is_none() => {
                let v = get_arg!();
                let d = match vm.num_of(v) {
                    Some(d) => d,
                    None => {
                        let r = vm.send(Value::NIL, intern("Float"), &[v], top)?;
                        vm.float_of(r).unwrap_or(0.0)
                    }
                };
                let body = if d.is_nan() {
                    "NaN".to_string()
                } else if d.is_infinite() {
                    "Inf".to_string()
                } else {
                    let bits = d.abs().to_bits();
                    let (e, m) = ((bits >> 52) as i32, bits & ((1 << 52) - 1));
                    let (lead, e) = if d == 0.0 { (0, 0) } else if e == 0 { (0, -1022) } else { (1, e - 1023) };
                    let frac = format!("{m:013x}");
                    let frac = frac.trim_end_matches('0');
                    let dot = if frac.is_empty() && !spec.alt { "" } else { "." };
                    let s = format!("0x{lead}{dot}{frac}p{}{}", if e < 0 { '-' } else { '+' }, e.abs());
                    if conv == b'A' { s.to_ascii_uppercase() } else { s }
                };
                let neg = d.is_sign_negative() && !d.is_nan();
                // the `0x` stays before the zeros
                let (prefix, rest) = if d.is_finite() { body.split_at(2) } else { ("", &body[..]) };
                out.b.extend_from_slice(spec.pad_num_p(neg, prefix, rest, d.is_finite()).as_bytes());
            }
            b'a' | b'A' => {
                return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("format of %{} with a precision is not implemented", conv as char));
            }
            c if !c.is_ascii_graphic() && c != b' ' && c < 0x80 => return err(ClassId::ARGUMENT_ERROR, "malformed format string"),
            _ => return err(ClassId::ARGUMENT_ERROR, format!("malformed format string - %{}", String::from_utf8_lossy(&fmt[i - 1..i]))),
        }
    }
    Ok(out)
}

/// An argument of `%d` and the like: an Integer, or a Float truncated, or what `Integer()` makes of it.
fn int_operand(vm: &mut Vm, v: Value, top: usize) -> Result<crate::bigint::BigInt> {
    gc_point!(vm, v);
    if let Some(b) = vm.big_of(v) {
        return Ok(b);
    }
    if let Some(d) = vm.float_of(v) {
        if !d.is_finite() {
            to_integer(vm, d)?;
        }
        return Ok(crate::bigint::BigInt::from_f64(d));
    }
    let r = vm.send(Value::NIL, intern("Integer"), &[v], top)?;
    Ok(vm.big_of(r).unwrap_or_default())
}

fn radix_pow2(mut n: u64, bits: u32) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(std::char::from_digit((n & ((1 << bits) - 1)) as u32, 1 << bits).unwrap());
        n >>= bits;
        if n == 0 {
            break;
        }
    }
    digits.iter().rev().collect()
}

/// A negative number in base 2^bits as CRuby shows it without a sign: `..f01` for -255.
/// `twos_complement` of a negative Bignum: the low digits until only sign bits are left.
fn twos_complement_big(n: &crate::bigint::BigInt, bits: u32) -> String {
    use crate::bigint::BigInt;
    // Whole digits at a time.
    let per = (30 / bits) * bits;
    let (mask, minus_one) = (BigInt::from_i64((1 << per) - 1), BigInt::from_i64(-1));
    let mut digits = Vec::new();
    let mut n = n.clone();
    while n != minus_one {
        let mut d = n.bitop(&mask, |p, q| p & q).to_i64().unwrap();
        n = n.shr(per as u64);
        for _ in 0..per / bits {
            digits.push(std::char::from_digit((d & ((1 << bits) - 1)) as u32, 1 << bits).unwrap());
            d >>= bits;
        }
    }
    let max = std::char::from_digit((1 << bits) - 1, 1 << bits).unwrap();
    while digits.last() == Some(&max) {
        digits.pop();
    }
    digits.push(max);
    format!("..{}", digits.iter().rev().collect::<String>())
}

fn twos_complement(mut n: i64, bits: u32) -> String {
    let max = std::char::from_digit((1 << bits) - 1, 1 << bits).unwrap();
    let mut digits = Vec::new();
    while n != -1 {
        digits.push(std::char::from_digit((n & ((1 << bits) - 1)) as u32, 1 << bits).unwrap());
        n >>= bits;
    }
    while digits.last() == Some(&max) {
        digits.pop();
    }
    digits.push(max);
    format!("..{}", digits.iter().rev().collect::<String>())
}
