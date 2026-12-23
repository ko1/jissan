//! Math (CRuby's math.c): module functions on doubles, made at the first reference to `Math`
//! (vm.rs `lazy_lib_const`).  libm through Rust's `f64` methods; erf, erfc, lgamma and tgamma
//! from fdlibm.rs.

use crate::bigint::BigInt;
use crate::builtins::operand_name;
use crate::fdlibm;
use crate::insn::intern;
use crate::value::{ClassId, Value};
use crate::vm::{Args, Builtin, Method, NO_BLOCK, Result, Vm, err};

/// The VM's Math state.
#[derive(Clone, Copy)]
pub struct MathState {
    /// `Math` (`OBJECT` before it is made).
    pub(crate) module: ClassId,
    pub(crate) domain_error: ClassId,
    /// `Vm::serial` when `int_to_f` was found, and whether Integer#to_f is the builtin.
    to_f_serial: u64,
    int_to_f: bool,
}

impl MathState {
    pub(crate) fn new() -> Self { MathState { module: ClassId::OBJECT, domain_error: ClassId::STANDARD_ERROR, to_f_serial: 0, int_to_f: true } }
    /// Has `define` run (a `defined?(Math)` before is true)?
    pub(crate) fn made(&self) -> bool { self.domain_error != ClassId::STANDARD_ERROR }
}

const FUNCS: &[(&str, i32, Builtin)] = &[
    ("atan2", 2, atan2),
    ("cos", 1, |vm, a| f1(vm, &a, f64::cos)),
    ("sin", 1, |vm, a| f1(vm, &a, f64::sin)),
    ("tan", 1, |vm, a| f1(vm, &a, f64::tan)),
    ("acos", 1, |vm, a| arc(vm, &a, f64::acos, "acos")),
    ("asin", 1, |vm, a| arc(vm, &a, f64::asin, "asin")),
    ("atan", 1, |vm, a| f1(vm, &a, f64::atan)),
    ("cosh", 1, |vm, a| f1(vm, &a, f64::cosh)),
    ("sinh", 1, |vm, a| f1(vm, &a, f64::sinh)),
    ("tanh", 1, |vm, a| f1(vm, &a, f64::tanh)),
    ("acosh", 1, acosh),
    ("asinh", 1, |vm, a| f1(vm, &a, f64::asinh)),
    ("atanh", 1, atanh),
    ("exp", 1, |vm, a| f1(vm, &a, f64::exp)),
    ("expm1", 1, |vm, a| f1(vm, &a, f64::exp_m1)),
    ("log", -1, log),
    ("log2", 1, log2),
    ("log10", 1, log10),
    ("log1p", 1, log1p),
    ("sqrt", 1, sqrt),
    ("cbrt", 1, cbrt),
    ("frexp", 1, frexp),
    ("ldexp", 2, ldexp),
    ("hypot", 2, hypot),
    ("erf", 1, |vm, a| f1(vm, &a, fdlibm::erf::erf)),
    ("erfc", 1, |vm, a| f1(vm, &a, fdlibm::erf::erfc)),
    ("gamma", 1, gamma),
    ("lgamma", 1, lgamma),
];

/// Makes `Math`, `Math::DomainError`, the constants and the module functions.
pub(crate) fn define(vm: &mut Vm) {
    let math = vm.new_class(ClassId::OBJECT, intern("Math"), None, true);
    let de = vm.new_class(math, intern("DomainError"), Some(ClassId::STANDARD_ERROR), false);
    vm.math.domain_error = de;
    vm.math.module = math;
    // Built-in: no "previous definition" place (the line that happened to make them).
    vm.forget_const_place(ClassId::OBJECT, intern("Math"));
    vm.forget_const_place(math, intern("DomainError"));
    vm.classes[math.0 as usize].constants.insert(intern("PI"), Value::flonum(std::f64::consts::PI).unwrap());
    vm.classes[math.0 as usize].constants.insert(intern("E"), Value::flonum(std::f64::consts::E).unwrap());
    let meta = vm.classes[math.0 as usize].meta.expect("Math's singleton class");
    for &(name, arity, f) in FUNCS {
        vm.def(meta, name, arity, f);
        vm.def_private(math, name, arity, f);
    }
    vm.serial += 1;
}

#[cold]
#[inline(never)]
fn domain_error<T>(vm: &Vm, name: &str) -> Result<T> { err(vm.math.domain_error, format!("Numerical argument is out of domain - {name}")) }

/// Is Integer#to_f the builtin (CRuby's `basic_to_f_p(rb_cInteger)`)?
fn int_to_f_basic(vm: &mut Vm) -> bool {
    if vm.math.to_f_serial != vm.serial {
        let to_f = intern("to_f");
        vm.math.int_to_f = matches!(vm.lookup_entry(ClassId::INTEGER, to_f), Some((Method::Builtin(_, _, ClassId::INTEGER, m), _, _)) if m == to_f);
        vm.math.to_f_serial = vm.serial;
    }
    vm.math.int_to_f
}

/// Argument `i` as a double (CRuby's `rb_num_to_dbl`).
#[inline]
fn dbl(vm: &mut Vm, a: &Args, i: usize) -> Result<f64> {
    let v = vm.arg(a, i);
    if v.is_flonum() {
        return Ok(v.as_flonum());
    }
    if let Some(d) = vm.float_of(v) {
        return Ok(d);
    }
    dbl_slow(vm, v, a.top())
}

/// `dbl` past a flonum: an Integer, or `to_f` of a Numeric.  `v` is not used after `to_f` (it is the receiver).
#[cold]
#[inline(never)]
fn dbl_slow(vm: &mut Vm, v: Value, top: usize) -> Result<f64> {
    if let Some(d) = vm.float_of(v) {
        return Ok(d);
    }
    if vm.is_integer(v) && int_to_f_basic(vm) {
        return Ok(vm.num_of(v).unwrap());
    }
    let name = operand_name(vm, v);
    if !vm.subclass_of(vm.class_of(v), ClassId::NUMERIC) {
        return err(ClassId::TYPE_ERROR, format!("can't convert {name} into Float"));
    }
    let Some(m) = vm.lookup(vm.class_of(v), intern("to_f")) else {
        return err(ClassId::TYPE_ERROR, format!("can't convert {name} into Float"));
    };
    let r = vm.call(m, v, &[], NO_BLOCK, top)?;
    match vm.float_of(r) {
        Some(d) => Ok(d),
        None => err(ClassId::TYPE_ERROR, format!("can't convert {name} into Float ({name}#to_f gives {})", operand_name(vm, r))),
    }
}

/// Argument `i` as a double, a positive Integer past a double's range shifted right first
/// (CRuby's `get_double_rshift`): the double and the bits shifted out.
fn dbl_rshift(vm: &mut Vm, a: &Args, i: usize) -> Result<(f64, u64)> {
    if let Some(b) = vm.bignum_of(vm.arg(a, i))
        && !b.neg
        && b.bits() >= f64::MAX_EXP as u64
    {
        let b = b.clone();
        return big_rshift(vm, &b, a.top());
    }
    Ok((dbl(vm, a, i)?, 0))
}

#[cold]
#[inline(never)]
fn big_rshift(vm: &mut Vm, b: &BigInt, top: usize) -> Result<(f64, u64)> {
    let n = b.bits() - f64::MANTISSA_DIGITS as u64;
    let s = b.shr(n);
    if int_to_f_basic(vm) {
        return Ok((s.to_f64(), n));
    }
    let v = vm.new_integer(s);
    Ok((dbl_slow(vm, v, top)?, n))
}

fn f1(vm: &mut Vm, a: &Args, f: fn(f64) -> f64) -> Result {
    let x = dbl(vm, a, 0)?;
    Ok(vm.new_float(f(x)))
}

fn arc(vm: &mut Vm, a: &Args, f: fn(f64) -> f64, name: &str) -> Result {
    let x = dbl(vm, a, 0)?;
    if x < -1.0 || 1.0 < x {
        return domain_error(vm, name);
    }
    Ok(vm.new_float(f(x)))
}

fn atan2(vm: &mut Vm, a: Args) -> Result {
    // CRuby converts x (the second) first.
    let dx = dbl(vm, &a, 1)?;
    let dy = dbl(vm, &a, 0)?;
    let r = if dx == 0.0 && dy == 0.0 {
        if !dx.is_sign_negative() {
            dy
        } else if !dy.is_sign_negative() {
            std::f64::consts::PI
        } else {
            -std::f64::consts::PI
        }
    } else {
        dy.atan2(dx)
    };
    Ok(vm.new_float(r))
}

fn acosh(vm: &mut Vm, a: Args) -> Result {
    let x = dbl(vm, &a, 0)?;
    if x < 1.0 {
        return domain_error(vm, "acosh");
    }
    Ok(vm.new_float(x.acosh()))
}

fn atanh(vm: &mut Vm, a: Args) -> Result {
    let x = dbl(vm, &a, 0)?;
    if x < -1.0 || 1.0 < x {
        return domain_error(vm, "atanh");
    }
    let r = if x == -1.0 {
        f64::NEG_INFINITY
    } else if x == 1.0 {
        f64::INFINITY
    } else {
        x.atanh()
    };
    Ok(vm.new_float(r))
}

/// CRuby's `math_log_split`.
fn log_split(vm: &mut Vm, a: &Args, i: usize) -> Result<(f64, u64)> {
    let (d, n) = dbl_rshift(vm, a, i)?;
    if d < 0.0 {
        return domain_error(vm, "log");
    }
    Ok((d, n))
}

fn log(vm: &mut Vm, a: Args) -> Result {
    if !(1..=2).contains(&a.argc) {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
    }
    let (d, n) = log_split(vm, &a, 0)?;
    let r = if a.argc == 2 {
        let (b, n2) = log_split(vm, &a, 1)?;
        if d == 0.0 {
            if b != 0.0 { f64::NEG_INFINITY } else { f64::NAN }
        } else if b == 0.0 {
            -0.0
        } else {
            (d.log2() + n as f64) / (b.log2() + n2 as f64)
        }
    } else if d == 0.0 {
        f64::NEG_INFINITY
    } else {
        d.ln() + n as f64 * std::f64::consts::LN_2
    };
    Ok(vm.new_float(r))
}

fn log2(vm: &mut Vm, a: Args) -> Result {
    let (d, n) = dbl_rshift(vm, &a, 0)?;
    if d < 0.0 {
        return domain_error(vm, "log2");
    }
    Ok(vm.new_float(if d == 0.0 { f64::NEG_INFINITY } else { d.log2() + n as f64 }))
}

fn log10(vm: &mut Vm, a: Args) -> Result {
    let (d, n) = dbl_rshift(vm, &a, 0)?;
    if d < 0.0 {
        return domain_error(vm, "log10");
    }
    Ok(vm.new_float(if d == 0.0 { f64::NEG_INFINITY } else { d.log10() + n as f64 * 2f64.log10() }))
}

fn log1p(vm: &mut Vm, a: Args) -> Result {
    let (d, n) = dbl_rshift(vm, &a, 0)?;
    if n != 0 {
        let b = vm.bignum_of(vm.arg(&a, 0)).expect("a Bignum").add(&BigInt::from_i64(1));
        let (d, n) = big_rshift(vm, &b, a.top())?;
        if d < 0.0 {
            return domain_error(vm, "log");
        }
        return Ok(vm.new_float(if d == 0.0 { f64::NEG_INFINITY } else { d.ln() + n as f64 * std::f64::consts::LN_2 }));
    }
    if d < -1.0 {
        return domain_error(vm, "log1p");
    }
    Ok(vm.new_float(if d == -1.0 { f64::NEG_INFINITY } else { d.ln_1p() }))
}

fn sqrt(vm: &mut Vm, a: Args) -> Result {
    let v = vm.arg(&a, 0);
    let d = match vm.float_of(v) {
        Some(d) => d,
        None if is_complex(vm, v) => return sqrt_complex(vm, &a),
        None => dbl_slow(vm, v, a.top())?,
    };
    if d < 0.0 {
        return domain_error(vm, "sqrt");
    }
    Ok(vm.new_float(if d == 0.0 { 0.0 } else { d.sqrt() }))
}

fn is_complex(vm: &Vm, v: Value) -> bool { !v.is_fixnum() && vm.class_name(vm.real_class(vm.class_of(v))) == "Complex" }

/// `Math.sqrt` of a Complex (CRuby's `rb_math_sqrt`).
#[cold]
#[inline(never)]
fn sqrt_complex(vm: &mut Vm, a: &Args) -> Result {
    let top = a.top();
    let im = vm.send(vm.arg(a, 0), intern("imaginary"), &[], top)?;
    let neg = match vm.float_of(im) {
        Some(f) => !f.is_nan() && f.is_sign_negative(),
        None if im.is_fixnum() => im.as_fixnum() < 0,
        None => vm.send(im, intern("<"), &[Value::fixnum(0).unwrap()], top)?.truthy(),
    };
    let re = vm.send(vm.arg(a, 0), intern("real"), &[], top)?;
    let re = dbl_slow(vm, re, top)?;
    let abs = vm.send(vm.arg(a, 0), intern("abs"), &[], top)?;
    let d = dbl_slow(vm, abs, top)?;
    let im = ((d - re) / 2.0).sqrt();
    let re = ((d + re) / 2.0).sqrt();
    let re = vm.new_float(re);
    vm.push_root(re);
    let im = vm.new_float(if neg { -im } else { im });
    let re = vm.pop_root();
    let complex = vm.real_class(vm.class_of(vm.arg(a, 0)));
    vm.send(Value::class(complex), intern("rect"), &[re, im], top)
}

fn cbrt(vm: &mut Vm, a: Args) -> Result {
    let f = dbl(vm, &a, 0)?;
    let mut r = f.cbrt();
    // CRuby's correction of glibc's cbrt.
    if r.is_finite() && !(f == 0.0 && r == 0.0) {
        r = (2.0 * r + (f / r / r)) / 3.0;
    }
    Ok(vm.new_float(r))
}

fn frexp(vm: &mut Vm, a: Args) -> Result {
    let x = dbl(vm, &a, 0)?;
    let (m, e) = if x == 0.0 || !x.is_finite() {
        (x, 0)
    } else {
        // A subnormal is scaled into the normal range first.
        let (y, adj) = if x.abs() < f64::MIN_POSITIVE { (x * f64::from_bits(0x43f0_0000_0000_0000), -64) } else { (x, 0) };
        let bits = y.to_bits();
        let e = ((bits >> 52) & 0x7ff) as i64;
        (f64::from_bits(bits & !(0x7ffu64 << 52) | (1022u64 << 52)), e - 1022 + adj)
    };
    let m = vm.new_float(m);
    Ok(vm.new_array(vec![m, Value::fixnum(e).unwrap()]))
}

/// `NUM2INT` of argument `i`.
fn num2int(vm: &mut Vm, a: &Args, i: usize) -> Result<i32> {
    let v = vm.arg(a, i);
    let n = if v.is_fixnum() {
        v.as_fixnum()
    } else if let Some(d) = vm.float_of(v) {
        // CRuby's `rb_num2long`: the range of a long, then truncated.
        if !(d < 9223372036854775808.0 && d > -9223372036854777856.0) {
            let s = if d.is_nan() {
                "NaN".to_string()
            } else if d.is_infinite() {
                (if d < 0.0 { "-Inf" } else { "Inf" }).to_string()
            } else {
                format!("{}{}", if d < 0.0 { "-" } else { "" }, crate::float::fmt_g(d.abs(), 10, false))
            };
            return err(ClassId::RANGE_ERROR, format!("float {s} out of range of integer"));
        }
        d as i64
    } else if vm.bignum_of(v).is_some() {
        return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
    } else {
        let from = operand_name(vm, v);
        let m = match v.kind() {
            crate::value::Kind::Nil | crate::value::Kind::True | crate::value::Kind::False => None,
            _ => vm.lookup(vm.class_of(v), intern("to_int")),
        };
        let Some(m) = m else {
            return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {from} into Integer"));
        };
        let r = vm.call(m, v, &[], NO_BLOCK, a.top())?;
        if r.is_fixnum() {
            r.as_fixnum()
        } else if vm.bignum_of(r).is_some() {
            return err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'");
        } else {
            return err(ClassId::TYPE_ERROR, format!("can't convert {from} to Integer ({from}#to_int gives {})", operand_name(vm, r)));
        }
    };
    match i32::try_from(n) {
        Ok(n) => Ok(n),
        Err(_) => err(ClassId::RANGE_ERROR, format!("integer {n} too {} to convert to 'int'", if n < 0 { "small" } else { "big" })),
    }
}

fn ldexp(vm: &mut Vm, a: Args) -> Result {
    // CRuby converts n first.
    let mut n = num2int(vm, &a, 1)?;
    let mut y = dbl(vm, &a, 0)?;
    // musl's scalbn: one rounding for a subnormal result.
    let (p1023, p_969) = (f64::from_bits(0x7fe0_0000_0000_0000), f64::from_bits(0x0360_0000_0000_0000));
    if n > 1023 {
        y *= p1023;
        n -= 1023;
        if n > 1023 {
            y *= p1023;
            n = (n - 1023).min(1023);
        }
    } else if n < -1022 {
        y *= p_969;
        n += 1022 - 53;
        if n < -1022 {
            y *= p_969;
            n = (n + 1022 - 53).max(-1022);
        }
    }
    Ok(vm.new_float(y * f64::from_bits(((0x3ff + n) as u64) << 52)))
}

fn hypot(vm: &mut Vm, a: Args) -> Result {
    // CRuby (gcc) converts the second first.
    let y = dbl(vm, &a, 1)?;
    let x = dbl(vm, &a, 0)?;
    Ok(vm.new_float(x.hypot(y)))
}

fn gamma(vm: &mut Vm, a: Args) -> Result {
    const FACT: [f64; 23] = [
        1.0,
        1.0,
        2.0,
        6.0,
        24.0,
        120.0,
        720.0,
        5040.0,
        40320.0,
        362880.0,
        3628800.0,
        39916800.0,
        479001600.0,
        6227020800.0,
        87178291200.0,
        1307674368000.0,
        20922789888000.0,
        355687428096000.0,
        6402373705728000.0,
        121645100408832000.0,
        2432902008176640000.0,
        51090942171709440000.0,
        1124000727777607680000.0,
    ];
    let d = dbl(vm, &a, 0)?;
    let r = if d.is_infinite() {
        if d < 0.0 {
            return domain_error(vm, "gamma");
        }
        f64::INFINITY
    } else if d == 0.0 {
        if d.is_sign_negative() { f64::NEG_INFINITY } else { f64::INFINITY }
    } else if d == d.floor() && d < 0.0 {
        return domain_error(vm, "gamma");
    } else if d == d.floor() && (1.0..=FACT.len() as f64).contains(&d) {
        FACT[d as usize - 1]
    } else if d == d.floor() && d <= 171.0 {
        // (d-1)! rounded once, as glibc's correctly rounded tgamma (fdlibm's is off by an ulp).
        (2..d as u64).fold(BigInt::from_i64(1), |p, i| p.mul(&BigInt::from_u64(i))).to_f64()
    } else {
        fdlibm::tgamma::tgamma(d)
    };
    Ok(vm.new_float(r))
}

fn lgamma(vm: &mut Vm, a: Args) -> Result {
    let d = dbl(vm, &a, 0)?;
    let (r, sign) = if d.is_infinite() {
        if d < 0.0 {
            return domain_error(vm, "lgamma");
        }
        (f64::INFINITY, 1)
    } else if d == 0.0 {
        (f64::INFINITY, if d.is_sign_negative() { -1 } else { 1 })
    } else if d < 0.0 && d == d.floor() {
        // glibc's sign at a pole (fdlibm's is 1).
        (f64::INFINITY, -1)
    } else {
        fdlibm::lgamma_r::lgamma_r(d)
    };
    // The pending array is a root in its allocation (vm.rs `alloc`).
    let r = vm.new_float(r);
    Ok(vm.new_array(vec![r, Value::fixnum(sign as i64).unwrap()]))
}
