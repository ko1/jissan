//! The minimal Float (docs/float.md): a flonum or a heap `Body::Float`, the arithmetic and the
//! comparisons with Floats and Integers, a few methods, `format` / `String#%`, and the monotonic
//! clock that `Process.clock_gettime` reads.

use crate::builtins::{inspect, operand_name};
use crate::heap::{Body, Object};
use crate::value::{ClassId, Value};
use crate::vm::{Args, Builtin, Result, Vm, err};
use std::cmp::Ordering;

impl Vm<'_> {
    /// The double of a Float, `None` if `v` is not one.
    pub(crate) fn float_of(&self, v: Value) -> Option<f64> {
        if v.is_flonum() {
            return Some(v.as_flonum());
        }
        match self.heap_body(v) {
            Some(Body::Float(d)) => Some(*d),
            _ => None,
        }
    }

    pub(crate) fn new_float(&mut self, d: f64) -> Value {
        match Value::flonum(d) {
            Some(v) => v,
            None => self.alloc(Object::new(ClassId::FLOAT, Body::Float(d))),
        }
    }

    /// An Integer or a Float as a double.
    pub(crate) fn num_of(&self, v: Value) -> Option<f64> { if v.is_fixnum() { Some(v.as_fixnum() as f64) } else { self.float_of(v) } }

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
    let n = (end - beg) / unit;
    let err = ((beg.abs() + end.abs() + (end - beg).abs()) / unit.abs() * f64::EPSILON).min(0.5);
    if unit == 0.0 {
        return f64::INFINITY;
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
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let decpt = exp.parse::<i32>().unwrap() + 1;
    let n = digits.len() as i32;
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
    match (x.is_fixnum(), y.is_fixnum()) {
        (true, _) => cmp_int_float(x.as_fixnum(), vm.float_of(y)?),
        (_, true) => cmp_int_float(y.as_fixnum(), vm.float_of(x)?).map(Ordering::reverse),
        _ => vm.float_of(x)?.partial_cmp(&vm.float_of(y)?),
    }
}

/// `x == y` when one of them is a Float and the other a number; `None` otherwise.
pub fn num_eq(vm: &Vm, x: Value, y: Value) -> Option<bool> {
    let (fx, fy) = (vm.float_of(x), vm.float_of(y));
    if fx.is_none() && fy.is_none() || !(x.is_fixnum() || fx.is_some()) || !(y.is_fixnum() || fy.is_some()) {
        return None;
    }
    Some(num_cmp(vm, x, y) == Some(Ordering::Equal))
}

/// Float#% (CRuby's flodivmod): the sign of the divisor.
fn float_mod(x: f64, y: f64) -> Result<f64> {
    if y == 0.0 {
        return err(ClassId::ZERO_DIVISION_ERROR, "divided by 0");
    }
    let m = if y.is_infinite() && !x.is_infinite() { x } else { x % y };
    Ok(if y * m < 0.0 { m + y } else { m })
}

/// `x op y` in doubles, for Float's operators and Integer's with a Float.
pub fn arith(vm: &mut Vm, op: &str, x: f64, y: f64) -> Result {
    let r = match op {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "/" => x / y,
        "%" => float_mod(x, y)?,
        _ => pow(x, y)?,
    };
    Ok(vm.new_float(r))
}

fn pow(x: f64, y: f64) -> Result<f64> {
    if x < 0.0 && y != y.round() {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, "a negative number to a fractional power is a Complex (not implemented)");
    }
    Ok(x.powf(y))
}

fn recv_f(vm: &Vm, a: &Args) -> f64 { vm.float_of(vm.recv(a)).unwrap() }

fn float_arith(vm: &mut Vm, a: &Args, op: &str) -> Result {
    let (x, y) = (recv_f(vm, a), vm.arg(a, 0));
    match vm.num_of(y) {
        Some(y) => arith(vm, op, x, y),
        None => match crate::builtins::coerce_op(vm, a, op) {
            Some(r) => r,
            None => err(ClassId::TYPE_ERROR, format!("{} can't be coerced into Float", operand_name(vm, y))),
        },
    }
}

fn float_cmp(vm: &mut Vm, a: &Args, op: &str, f: fn(Ordering) -> bool) -> Result {
    let (x, y) = (vm.recv(a), vm.arg(a, 0));
    if !y.is_fixnum() && vm.float_of(y).is_none() {
        if let Some(r) = crate::builtins::coerce_op(vm, a, op) {
            return r;
        }
        return err(ClassId::ARGUMENT_ERROR, format!("{}: coercion was not possible", crate::builtins::cmp_failed_head(vm, x, y)));
    }
    Ok(Value::bool(num_cmp(vm, x, y).is_some_and(f)))
}

/// A Float as an Integer (after rounding it), as Integer's: a Fixnum or NotImplementedError.
pub fn to_integer(d: f64) -> Result {
    if d.is_nan() {
        return err(ClassId::FLOAT_DOMAIN_ERROR, "NaN");
    }
    if d.is_infinite() {
        return err(ClassId::FLOAT_DOMAIN_ERROR, if d > 0.0 { "Infinity" } else { "-Infinity" });
    }
    if (Value::FIXNUM_MIN as f64..(Value::FIXNUM_MAX as f64 + 1.0)).contains(&d) {
        return Ok(Value::fixnum(d as i64).unwrap());
    }
    err(ClassId::NOT_IMPLEMENTED_ERROR, "the result is not a Fixnum (Bignum is not implemented)")
}

pub fn define(vm: &mut Vm) {
    let float = ClassId::FLOAT;
    // Only the constants the stopping rubyharness files use (user 2026-11-30); each is stored right after its allocation.
    for (name, d) in [("INFINITY", f64::INFINITY), ("NAN", f64::NAN), ("MAX", f64::MAX)] {
        let v = vm.new_float(d);
        vm.classes[float.0 as usize].constants.insert(crate::insn::intern(name), v);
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
    vm.def(float, "==", 1, |vm, a| match num_eq(vm, vm.recv(&a), vm.arg(&a, 0)) {
        Some(b) => Ok(Value::bool(b)),
        None => crate::builtins::coerce_eq(vm, &a),
    });
    vm.def(float, "<=>", 1, |vm, a| {
        let y = vm.arg(&a, 0);
        if !y.is_fixnum() && vm.float_of(y).is_none() {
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
    vm.def(float, "floor", 0, |vm, a| to_integer(recv_f(vm, &a).floor()));
    vm.def(float, "ceil", 0, |vm, a| to_integer(recv_f(vm, &a).ceil()));
    // C's round(): half away from zero, as CRuby's round_half_up for no digits.
    vm.def(float, "round", -1, |vm, a| {
        let x = recv_f(vm, &a);
        if a.argc > 1 {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
        }
        let nd = if a.argc == 1 {
            let v = vm.arg(&a, 0);
            if !v.is_fixnum() {
                return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", crate::builtins::operand_name(vm, v)));
            }
            v.as_fixnum()
        } else {
            0
        };
        if nd > 0 {
            // CRuby's round_half_up(x, s) / s; too many digits leave the float as it is.
            if !x.is_finite() || nd >= 17 {
                return Ok(vm.recv(&a));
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
            return to_integer(x.round());
        }
        if !x.is_finite() {
            return to_integer(x);
        }
        let s = 10f64.powi((-nd).min(400) as i32);
        to_integer((x / s).round() * s)
    });
    let trunc: Builtin = |vm, a| to_integer(recv_f(vm, &a).trunc());
    vm.def(float, "to_i", 0, trunc);
    vm.def(float, "to_int", 0, trunc);
    vm.def(float, "truncate", 0, trunc);
    vm.def(float, "to_f", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(ClassId::STRING, "to_f", 0, |vm, a| {
        // The longest decimal prefix (digits with single `_` between them), else 0.0.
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
    let to_s: Builtin = |vm, a| Ok(vm.new_string(to_s(recv_f(vm, &a)).into_bytes()));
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
        let x = vm.recv(&a).as_fixnum() as f64;
        Ok(vm.new_float(x))
    });
    vm.def(int, "fdiv", 1, |vm, a| {
        let (x, y) = (vm.recv(&a).as_fixnum() as f64, vm.arg(&a, 0));
        match vm.num_of(y) {
            Some(y) => arith(vm, "/", x, y),
            None => crate::builtins::coerce_op(vm, &a, "fdiv").unwrap_or_else(|| err(ClassId::TYPE_ERROR, format!("{} can't be coerced into Float", operand_name(vm, y)))),
        }
    });
    vm.def(int, "==", 1, |vm, a| {
        let (x, y) = (vm.recv(&a), vm.arg(&a, 0));
        match num_eq(vm, x, y) {
            Some(b) => Ok(Value::bool(b)),
            None => crate::builtins::coerce_eq(vm, &a),
        }
    });

    // The numbers of Process.clock_gettime(Process::CLOCK_MONOTONIC) count from the boot of garuby.
    let start = std::time::Instant::now();
    let _ = START.set(start);
    vm.def_private(ClassId::KERNEL, "__clock_monotonic", 0, |vm, _| {
        let t = START.get().unwrap().elapsed().as_secs_f64();
        Ok(vm.new_float(t))
    });

    vm.def_private(ClassId::KERNEL, "__float_bits", 2, |vm, a| {
        let (hi, lo) = (vm.arg(&a, 0).as_fixnum() as u64, vm.arg(&a, 1).as_fixnum() as u64);
        Ok(vm.new_float(f64::from_bits(hi << 32 | lo)))
    });

    let format: Builtin = |vm, a| {
        if a.argc == 0 {
            return err(ClassId::ARGUMENT_ERROR, "too few arguments");
        }
        let fmt = vm.bytes_arg(&a, 0)?;
        let base = vm.ec.roots.len();
        for i in 1..a.argc {
            vm.push_root(vm.arg(&a, i));
        }
        sprintf_rooted(vm, &fmt, base, a.top())
    };
    vm.def_private(ClassId::KERNEL, "format", -1, format);
    vm.def_private(ClassId::KERNEL, "sprintf", -1, format);
    vm.def(ClassId::STRING, "%", 1, |vm, a| {
        let fmt = vm.string_bytes(vm.recv(&a)).unwrap().to_vec();
        let base = vm.ec.roots.len();
        let x = vm.arg(&a, 0);
        match vm.array(x) {
            Some(elems) => {
                let elems = elems.clone();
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
fn sprintf_rooted(vm: &mut Vm, fmt: &[u8], base: usize, top: usize) -> Result {
    let r = sprintf(vm, fmt, base, top);
    vm.ec.roots.truncate(base);
    let out = r?;
    Ok(vm.new_string(out))
}

#[derive(Default)]
struct Spec {
    minus: bool,
    zero: bool,
    plus: bool,
    space: bool,
    width: usize,
    prec: Option<usize>,
}

impl Spec {
    /// `body` (after the sign) padded to the width, with the sign of `neg` and the flags.
    fn pad_num(&self, neg: bool, body: &str, zero_ok: bool) -> String {
        let sign = if neg { "-" } else if self.plus { "+" } else if self.space { " " } else { "" };
        let len = sign.len() + body.len();
        if len >= self.width {
            return format!("{sign}{body}");
        }
        let fill = self.width - len;
        if self.minus {
            format!("{sign}{body}{}", " ".repeat(fill))
        } else if self.zero && zero_ok {
            format!("{sign}{}{body}", "0".repeat(fill))
        } else {
            format!("{}{sign}{body}", " ".repeat(fill))
        }
    }

    fn pad(&self, s: &[u8]) -> Vec<u8> {
        let n = String::from_utf8_lossy(s).chars().count();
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

/// Kernel#format for the conversions `d i u f e E s p x X o b c %` with the flags `- 0 + space`,
/// a width and a precision (numbers or `*`).
fn sprintf(vm: &mut Vm, fmt: &[u8], base: usize, top: usize) -> Result<Vec<u8>> {
    let nargs = vm.ec.roots.len() - base;
    let mut next = 0;
    let mut take = |vm: &Vm| -> Result {
        if next >= nargs {
            return err(ClassId::ARGUMENT_ERROR, "too few arguments");
        }
        next += 1;
        Ok(vm.root(base + next - 1))
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < fmt.len() {
        let c = fmt[i];
        i += 1;
        if c != b'%' {
            out.push(c);
            continue;
        }
        let mut spec = Spec::default();
        let start = i - 1;
        loop {
            match fmt.get(i) {
                Some(b'-') => spec.minus = true,
                Some(b'0') => spec.zero = true,
                Some(b'+') => spec.plus = true,
                Some(b' ') => spec.space = true,
                _ => break,
            }
            i += 1;
        }
        // Past INT_MAX is an ArgumentError, as CRuby's sprintf.c (a width of 10^20 tried to allocate it).
        let mut number = |i: &mut usize, vm: &Vm, what: &str| -> Result<usize> {
            let n = if fmt.get(*i) == Some(&b'*') {
                *i += 1;
                let v = take(vm)?;
                if !v.is_fixnum() {
                    return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", operand_name(vm, v)));
                }
                if i32::try_from(v.as_fixnum()).is_err() {
                    let side = if v.as_fixnum() < 0 { "small" } else { "big" };
                    return err(ClassId::RANGE_ERROR, format!("integer {} too {side} to convert to 'int'", v.as_fixnum()));
                }
                v.as_fixnum().unsigned_abs() as usize
            } else {
                let mut n = 0usize;
                while let Some(d) = fmt.get(*i).filter(|d| d.is_ascii_digit()) {
                    n = n.saturating_mul(10).saturating_add((d - b'0') as usize);
                    *i += 1;
                }
                n
            };
            if n > i32::MAX as usize {
                return err(ClassId::ARGUMENT_ERROR, format!("{what} too big"));
            }
            Ok(n)
        };
        spec.width = number(&mut i, vm, "width")?;
        if fmt.get(i) == Some(&b'.') {
            i += 1;
            spec.prec = Some(number(&mut i, vm, "precision")?);
        }
        let Some(&conv) = fmt.get(i) else {
            return err(ClassId::ARGUMENT_ERROR, "incomplete format specifier; use %% (double %) instead");
        };
        i += 1;
        match conv {
            b'%' if i - start == 2 => out.push(b'%'),
            b'd' | b'i' | b'u' => {
                let n = int_operand(vm, take(vm)?)?;
                let mut digits = n.unsigned_abs().to_string();
                if let Some(p) = spec.prec {
                    digits = zero_pad(&digits, p);
                }
                out.extend_from_slice(spec.pad_num(n < 0, &digits, spec.prec.is_none()).as_bytes());
            }
            b'x' | b'X' | b'o' | b'b' => {
                let n = int_operand(vm, take(vm)?)?;
                let bits = match conv {
                    b'o' => 3,
                    b'b' => 1,
                    _ => 4,
                };
                let mut digits = if n < 0 && !spec.plus && !spec.space { twos_complement(n, bits) } else { radix_pow2(n.unsigned_abs(), bits) };
                if conv == b'X' {
                    digits = digits.to_ascii_uppercase();
                }
                if let Some(p) = spec.prec {
                    digits = zero_pad(&digits, p);
                }
                let neg = n < 0 && (spec.plus || spec.space);
                out.extend_from_slice(spec.pad_num(neg, &digits, spec.prec.is_none() && n >= 0).as_bytes());
            }
            b'f' | b'e' | b'E' => {
                let v = take(vm)?;
                let Some(d) = vm.num_of(v) else {
                    return err(ClassId::TYPE_ERROR, format!("can't convert {} into Float", operand_name(vm, v)));
                };
                let p = spec.prec.unwrap_or(6);
                let body = if d.is_nan() {
                    "NaN".to_string()
                } else if d.is_infinite() {
                    "Inf".to_string()
                } else if conv == b'f' {
                    // format!() panics for a precision past u16; the digits past 1100 are zeros.
                    format!("{:.*}{}", p.min(1100), d.abs(), "0".repeat(p.saturating_sub(1100)))
                } else {
                    let s = format!("{:.*e}", p.min(1100), d.abs());
                    let (m, e) = s.split_once('e').unwrap();
                    let e: i32 = e.parse().unwrap();
                    let s = format!("{m}{}e{}{:02}", "0".repeat(p.saturating_sub(1100)), if e < 0 { '-' } else { '+' }, e.abs());
                    if conv == b'E' { s.to_ascii_uppercase() } else { s }
                };
                let neg = d.is_sign_negative() && !d.is_nan();
                out.extend_from_slice(spec.pad_num(neg, &body, d.is_finite()).as_bytes());
            }
            b's' | b'p' => {
                let v = take(vm)?;
                let s = if conv == b's' { crate::builtins::to_s(vm, v, top)? } else { inspect(vm, v, top)? };
                let mut bytes = vm.string_bytes(s).unwrap().to_vec();
                if let Some(p) = spec.prec {
                    bytes = String::from_utf8_lossy(&bytes).chars().take(p).collect::<String>().into_bytes();
                }
                out.extend(spec.pad(&bytes));
            }
            b'c' => {
                let v = take(vm)?;
                let bytes = match vm.string_bytes(v) {
                    Some(b) => String::from_utf8_lossy(b).chars().next().map(String::from).unwrap_or_default().into_bytes(),
                    None => {
                        let n = int_operand(vm, v)?;
                        match u32::try_from(n).ok().and_then(char::from_u32) {
                            Some(ch) => ch.to_string().into_bytes(),
                            None => return err(ClassId::RANGE_ERROR, format!("{n} out of char range")),
                        }
                    }
                };
                out.extend(spec.pad(&bytes));
            }
            b'g' | b'G' | b'a' | b'A' | b'B' | b'<' | b'{' => {
                return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("format of %{} is not implemented", conv as char));
            }
            _ => return err(ClassId::ARGUMENT_ERROR, format!("malformed format string - %{}", String::from_utf8_lossy(&fmt[i - 1..i]))),
        }
    }
    Ok(out)
}

/// An argument of `%d` and the like: an Integer, or a Float truncated.
fn int_operand(vm: &Vm, v: Value) -> Result<i64> {
    if v.is_fixnum() {
        return Ok(v.as_fixnum());
    }
    match vm.float_of(v) {
        Some(d) => Ok(to_integer(d.trunc())?.as_fixnum()),
        None => err(ClassId::TYPE_ERROR, format!("can't convert {} into Integer", operand_name(vm, v))),
    }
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
