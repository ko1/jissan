//! Array and Range methods written in Rust (the Enumerable ones are in prelude.rb).  A method
//! that calls Ruby code (`yield`, `==`, `<=>`, `inspect`) reads the receiver again after each
//! call, and keeps other heap values in `Vm::roots` (docs/gc.md).

use crate::enc::{self, Enc};
use crate::strings::{Own, own};
use crate::vm_str::Builder;
use crate::builtins::{Rec, check_funcall_arg, int_at, num2long, operand_name, rec_enter, rec_leave};
use crate::regexp::RegexpData;
use crate::insn::{BinaryOp, intern};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Builtin, Method, NO_BLOCK, Result, Vm, err};
use std::cmp::Ordering;

pub fn define(vm: &mut Vm) {
    array(vm);
    array_more(vm);
    range(vm);
}

/// The elements of the receiver (a copy).
/// The elements of the argument of `+`, `-`, `&` and `|`: an Array, or what its `to_ary` gives
/// (a call: the receiver is read after it).
fn other(vm: &mut Vm, a: &Args) -> Result<Vec<Value>> {
    let o = crate::builtins::implicit(vm, a, 0, "to_ary", "Array")?;
    Ok(vm.array(o).unwrap().to_vec())
}

fn elems(vm: &Vm, a: &Args) -> Vec<Value> { vm.array(vm.recv(a)).unwrap().to_vec() }

fn len(vm: &Vm, v: Value) -> usize { vm.array(v).unwrap().len() }

fn at(vm: &mut Vm, a: Args) -> Result {
    let i = num2long(vm, &a, 0)?;
    let s = vm.recv(&a);
    Ok(index(i, len(vm, s)).map_or(Value::NIL, |i| vm.array(s).unwrap()[i]))
}

fn int(vm: &Vm, v: Value) -> Result<i64> {
    if v.is_fixnum() {
        return Ok(v.as_fixnum());
    }
    if let Some(b) = vm.bignum_of(v) {
        // NUM2LONG: a Bignum within a long is that number
        return b.to_i64().map_or_else(|| err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'"), Ok);
    }
    err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", crate::builtins::operand_name(vm, v)))
}

/// A Ruby index (negative from the end) into a length: `None` if it is out of range.
fn index(i: i64, len: usize) -> Option<usize> {
    let i = if i < 0 { i + len as i64 } else { i };
    (0..len as i64).contains(&i).then_some(i as usize)
}

/// Largest element count a builtin materializes at once (above it: ArgumentError, not an allocator abort).
pub(crate) const MAX_ALLOC_ELEMS: i64 = 1 << 32;

fn array(vm: &mut Vm) {
    let class = ClassId::ARRAY;
    vm.def(class, "initialize", -1, |vm, a| {
        vm.recv_mut(&a)?;
        if a.argc > 2 {
            return wrong_args(a.argc, "0..2");
        }
        // Array.new(ary): a copy
        if a.argc == 1 && !vm.arg(&a, 0).is_fixnum() {
            let x = vm.arg(&a, 0);
            let src = if vm.array(x).is_some() { Some(x) } else { vm.check_array_type(x, a.top())? };
            if let Some(src) = src {
                let src = vm.array(src).unwrap().to_vec();
                let s = vm.recv(&a);
                vm.with_array(s, |arr| arr.set(src));
                return Ok(Value::NIL);
            }
        }
        let n = if a.argc > 0 { int_at(vm, &a, 0)? } else { 0 };
        if n < 0 {
            return err(ClassId::ARGUMENT_ERROR, "negative array size");
        }
        if a.blk != NO_BLOCK {
            for i in 0..n {
                let v = vm.yield_block(&a, &[Value::fixnum(i).unwrap()])?;
                {
                    let s = vm.recv(&a);
                    vm.with_array(s, |arr| arr.push(v));
                }
            }
        } else {
            // CRuby raises NoMemoryError here (not defined in garuby); don't abort in the allocator
            if n > MAX_ALLOC_ELEMS {
                return err(ClassId::ARGUMENT_ERROR, "array size too big");
            }
            let fill = if a.argc > 1 { vm.arg(&a, 1) } else { Value::NIL };
            let s = vm.recv(&a);
            vm.with_array(s, |arr| arr.set(vec![fill; n as usize]));
        }
        Ok(Value::NIL)
    });
    let size: Builtin = |vm, a| Ok(Value::fixnum(len(vm, vm.recv(&a)) as i64).unwrap());
    vm.def(class, "size", 0, size);
    vm.def(class, "length", 0, size);
    vm.def(class, "empty?", 0, |vm, a| Ok(Value::bool(len(vm, vm.recv(&a)) == 0)));
    let aref: Builtin = |vm, a| {
        if !(1..=2).contains(&a.argc) {
            return wrong_args(a.argc, "1..2");
        }
        let s = vm.recv(&a);
        let n = len(vm, s);
        let i = vm.arg(&a, 0);
        if a.argc == 2 {
            let (start, count) = (num2long(vm, &a, 0)?, num2long(vm, &a, 1)?);
            return Ok(slice(vm, vm.recv(&a), start, count));
        }
        if vm.heap.range(i).is_some() {
            return Ok(match range_beg_len(vm, i, n, true)? {
                Some((b, l)) => slice(vm, s, b as i64, l as i64),
                None => Value::NIL,
            });
        }
        let i = num2long(vm, &a, 0)?;
        let s = vm.recv(&a);
        Ok(index(i, len(vm, s)).map_or(Value::NIL, |i| vm.array(s).unwrap()[i]))
    };
    vm.def(class, "[]", -1, aref);
    vm.def(class, "slice", -1, aref);
    vm.def(class, "at", 1, at);
    vm.def(class, "fetch", -1, |vm, a| {
        if !(1..=2).contains(&a.argc) {
            return wrong_args(a.argc, "1..2");
        }
        let i = num2long(vm, &a, 0)?;
        let s = vm.recv(&a);
        match index(i, len(vm, s)) {
            Some(i) => Ok(vm.array(s).unwrap()[i]),
            None if a.blk != NO_BLOCK => vm.yield_block(&a, &[vm.arg(&a, 0)]),
            None if a.argc > 1 => Ok(vm.arg(&a, 1)),
            None => err(ClassId::INDEX_ERROR, format!("index {i} outside of array bounds: {}...{}", -(len(vm, s) as i64), len(vm, s))),
        }
    });
    vm.def(class, "[]=", -1, |vm, a| {
        vm.recv_mut(&a)?;
        if !(2..=3).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 2..3)", a.argc));
        }
        if a.argc == 3 || vm.heap.range(vm.arg(&a, 0)).is_some() {
            return aset_part(vm, &a);
        }
        // `to_int` may run first (a Float index), so the receiver is read after it.
        let i = num2long(vm, &a, 0)?;
        let (s, v) = (vm.recv(&a), vm.arg(&a, 1));
        let n = len(vm, s) as i64;
        let i = if i < 0 { i + n } else { i };
        if i < 0 {
            return index_too_small(i - n, -n);
        }
        if i >= MAX_ALLOC_ELEMS {
            return err(ClassId::INDEX_ERROR, format!("index {i} too big"));
        }
        vm.with_array(s, |arr| {
            if i as usize >= arr.len() {
                arr.resize(i as usize + 1, Value::NIL);
            }
            arr[i as usize] = v;
        });
        Ok(v)
    });
    let push: Builtin = |vm, a| {
        vm.recv_mut(&a)?;
        let vals: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        let s = vm.recv(&a);
        vm.with_array(s, |arr| arr.extend(vals));
        Ok(s)
    };
    vm.def(class, "push", -1, push);
    vm.def(class, "append", -1, push);
    vm.def(class, "<<", 1, push);
    vm.def(class, "pop", -1, |vm, a| {
        vm.recv_mut(&a)?;
        let s = vm.recv(&a);
        if a.argc == 0 {
            return Ok(vm.with_array(s, |arr| arr.pop()).unwrap_or(Value::NIL));
        }
        if a.argc > 1 {
            return wrong_args(a.argc, "0..1");
        }
        let n = count_arg(vm, vm.arg(&a, 0))?;
        let tail = vm.with_array(s, |arr| arr.split_off(arr.len() - n.min(arr.len())));
        Ok(vm.new_array(tail))
    });
    vm.def(class, "shift", -1, |vm, a| {
        vm.recv_mut(&a)?;
        let s = vm.recv(&a);
        if a.argc == 0 {
            return Ok(vm.with_array(s, |arr| if arr.is_empty() { Value::NIL } else { arr.remove(0) }));
        }
        if a.argc > 1 {
            return wrong_args(a.argc, "0..1");
        }
        let n = count_arg(vm, vm.arg(&a, 0))?;
        let head: Vec<Value> = vm.with_array(s, |arr| arr.drain(..n.min(arr.len())).collect());
        Ok(vm.new_array(head))
    });
    let unshift: Builtin = |vm, a| {
        vm.recv_mut(&a)?;
        let vals: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        let s = vm.recv(&a);
        vm.with_array(s, |arr| {
            arr.splice(0..0, vals);
        });
        Ok(s)
    };
    vm.def(class, "unshift", -1, unshift);
    vm.def(class, "prepend", -1, unshift);
    vm.def(class, "insert", -1, |vm, a| {
        Vm::check_args(&a, 1, u32::MAX)?;
        vm.recv_mut(&a)?;
        if a.argc == 1 {
            return Ok(vm.recv(&a));
        }
        let i = num2long(vm, &a, 0)?;
        let s = vm.recv(&a);
        let n = len(vm, s) as i64;
        if i < -n - 1 {
            return index_too_small(i, -n - 1);
        }
        if i >= MAX_ALLOC_ELEMS {
            return err(ClassId::INDEX_ERROR, format!("index {i} too big"));
        }
        let at = if i < 0 { i + n + 1 } else { i } as usize;
        let vals: Vec<Value> = (1..a.argc).map(|k| vm.arg(&a, k)).collect();
        vm.with_array(s, |arr| {
            if at > arr.len() {
                arr.resize(at, Value::NIL);
            }
            arr.splice(at..at, vals);
        });
        Ok(s)
    });
    vm.def(class, "concat", -1, |vm, a| {
        vm.recv_mut(&a)?;
        // Convert every argument first (to_ary may allocate), keeping the results rooted.
        let mut n = 0;
        let mut conv = Ok(());
        for i in 0..a.argc {
            match crate::builtins::implicit(vm, &a, i, "to_ary", "Array") {
                Ok(x) => {
                    vm.push_root(x);
                    n += 1;
                }
                Err(e) => {
                    conv = Err(e);
                    break;
                }
            }
        }
        let mut add = Vec::new();
        if conv.is_ok() {
            let roots = vm.ec.roots.len() - n;
            for k in 0..n {
                let x = vm.ec.roots[roots + k];
                add.extend_from_slice(vm.array(x).unwrap());
            }
        }
        for _ in 0..n {
            vm.pop_root();
        }
        conv?;
        let s = vm.recv(&a);
        vm.with_array(s, |arr| arr.extend(add));
        Ok(s)
    });
    vm.def(class, "first", -1, |vm, a| array_end(vm, &a, true));
    vm.def(class, "last", -1, |vm, a| array_end(vm, &a, false));
    vm.def(class, "each", 0, |vm, a| {
        if a.blk == NO_BLOCK { return sized_enumerator(vm, &a, "each"); }
        let mut i = 0;
        if let Some(mut c) = vm.block_call(&a) {
            while let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) {
                vm.block_yield(&mut c, &a, x)?;
                i += 1;
            }
            return Ok(vm.recv(&a));
        }
        while let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) {
            vm.yield_block(&a, &[x])?;
            i += 1;
        }
        Ok(vm.recv(&a))
    });
    vm.def(class, "each_index", 0, |vm, a| {
        if a.blk == NO_BLOCK { return sized_enumerator(vm, &a, "each_index"); }
        let mut i = 0;
        while i < len(vm, vm.recv(&a)) {
            vm.yield_block(&a, &[Value::fixnum(i as i64).unwrap()])?;
            i += 1;
        }
        Ok(vm.recv(&a))
    });
    vm.def(class, "map", 0, |vm, a| {
        if a.blk == NO_BLOCK { return sized_enumerator(vm, &a, "map"); }
        let out = vm.new_array(Vec::new());
        let r = vm.push_root(out);
        let mut i = 0;
        let mut c = vm.block_call(&a);
        let result = loop {
            let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) else { break Ok(()) };
            let y = match &mut c {
                Some(c) => vm.block_yield(c, &a, x),
                None => vm.yield_block(&a, &[x]),
            };
            match y {
                Ok(v) => vm.with_array(vm.root(r), |arr| arr.push(v)),
                Err(e) => break Err(e),
            }
            i += 1;
        };
        let out = vm.pop_root();
        result.map(|()| out)
    });
    vm.def_private(class, "__sum_head", 1, sum_head);
    let map_bang: Builtin = |vm, a| {
        if a.blk == NO_BLOCK { return sized_enumerator(vm, &a, "map!"); }
        vm.recv_mut(&a)?;
        let mut i = 0;
        // Elements stay in the receiver (a root) until the block's result replaces them.
        while let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) {
            let v = vm.yield_block(&a, &[x])?;
            vm.recv_mut(&a)?;
            // rb_ary_store: a block that shrank the Array still has its value stored (the gap is nil).
            vm.with_array(vm.recv(&a), |arr| {
                if let Some(slot) = arr.get_mut(i) {
                    *slot = v;
                } else {
                    while arr.len() < i {
                        arr.push(Value::NIL);
                    }
                    arr.push(v);
                }
            });
            i += 1;
        }
        Ok(vm.recv(&a))
    };
    vm.def(class, "map!", 0, map_bang);
    vm.def(class, "collect!", 0, map_bang);
    vm.def(class, "to_a", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(class, "min", -1, |vm, a| ary_best(vm, &a, true));
    vm.def(class, "max", -1, |vm, a| ary_best(vm, &a, false));
    vm.def(class, "minmax", 0, |vm, a| {
        let lo = ary_best(vm, &a, true)?;
        vm.push_root(lo);
        let hi = ary_best(vm, &a, false);
        let lo = vm.pop_root();
        let hi = hi?;
        Ok(vm.new_array(vec![lo, hi]))
    });
    vm.def(class, "entries", 0, |vm, a| Ok(vm.recv(&a)));
    vm.def(class, "deconstruct", 0, |vm, a| Ok(vm.recv(&a)));
    let dup: Builtin = |vm, a| {
        let e = elems(vm, &a);
        let copy = vm.new_array(e);
        crate::builtins::subclass_dup(vm, &a, copy)
    };
    vm.def(class, "dup", 0, dup);
    vm.def(class, "+", 1, |vm, a| {
        let o = other(vm, &a)?;
        let mut e = elems(vm, &a);
        e.extend(o);
        Ok(vm.new_array(e))
    });
    vm.def(class, "-", 1, |vm, a| set_op(vm, &a, SetOp::Diff));
    vm.def(class, "*", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        if vm.str(x).is_some() {
            let sep = own(vm, x);
            return join(vm, &a, &sep);
        }
        if let Some(sep) = check_funcall_arg(vm, &a, 0, "to_str", |_| [])? && sep != Value::NIL {
            if vm.str(sep).is_none() {
                let from = operand_name(vm, vm.arg(&a, 0));
                let got = operand_name(vm, sep);
                return err(ClassId::TYPE_ERROR, format!("can't convert {from} into String ({from}#to_str gives {got})"));
            }
            let sep = own(vm, sep);
            return join(vm, &a, &sep);
        }
        let n = num2long(vm, &a, 0)?;
        if n < 0 {
            return err(ClassId::ARGUMENT_ERROR, "negative argument");
        }
        // CRuby's check against ARY_MAX_SIZE (2**60); below it, a size garuby will not allocate (as Array.new)
        let len = len(vm, vm.recv(&a)) as i64;
        if len > 0 && n > (1i64 << 60) / len {
            return err(ClassId::ARGUMENT_ERROR, "argument too big");
        }
        if len == 0 {
            return Ok(vm.new_array(Vec::new()));
        }
        if len * n > MAX_ALLOC_ELEMS {
            return err(ClassId::ARGUMENT_ERROR, "array size too big");
        }
        let e = elems(vm, &a).repeat(n as usize);
        Ok(vm.new_array(e))
    });
    vm.def(class, "join", -1, |vm, a| {
        let sep = if a.argc > 0 && vm.arg(&a, 0) != Value::NIL {
            crate::strings::own_arg(vm, &a, 0)?
        } else {
            Own { b: Vec::new(), tag: crate::enc::Tag::ASCII }
        };
        join(vm, &a, &sep)
    });
    let inspect: Builtin = |vm, a| {
        if rec_enter(vm, Rec::Inspect, vm.recv(&a), Value::NIL) {
            return Ok(vm.new_ascii(b"[...]"));
        }
        let r = inspect_elements(vm, a);
        rec_leave(vm);
        r
    };
    vm.def(class, "inspect", 0, inspect);
    vm.def(class, "to_s", 0, inspect);
    vm.def(class, "==", 1, |vm, a| {
        let o = vm.arg(&a, 0);
        if vm.array(o).is_none() {
            return Ok(Value::FALSE);
        }
        if vm.recv(&a) == o {
            return Ok(Value::TRUE);
        }
        if len(vm, vm.recv(&a)) != len(vm, o) {
            return Ok(Value::FALSE);
        }
        // Met again while comparing the same pair: equal (CRuby's recursive_equal).
        if rec_enter(vm, Rec::Eq, vm.recv(&a), o) {
            return Ok(Value::TRUE);
        }
        let r = equal_elements(vm, a);
        rec_leave(vm);
        r
    });
    // `Array[1, 2]`: an Array of the receiver's class, `initialize` not called.
    let meta = vm.classes[class.0 as usize].meta.unwrap();
    vm.def(meta, "[]", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let all = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        Ok(vm.new_array_of(c, all))
    });
    vm.def(class, "<=>", 1, |vm, a| {
        let mut o = vm.arg(&a, 0);
        if vm.array(o).is_none() {
            let Some(c) = vm.check_array_type(o, a.top())? else { return Ok(Value::NIL) };
            o = c;
        }
        if vm.recv(&a) == o {
            return Ok(Value::fixnum(0).unwrap());
        }
        let r = vm.push_root(o);
        // Met again while comparing the same pair: go on to the lengths (CRuby's recursive_cmp).
        let walked = if rec_enter(vm, Rec::Cmp, vm.recv(&a), o) {
            Ok(None)
        } else {
            let w = cmp_elements(vm, &a, r);
            rec_leave(vm);
            w
        };
        let o = vm.pop_root();
        if let Some(v) = walked? {
            return Ok(v);
        }
        let ord = len(vm, vm.recv(&a)).cmp(&len(vm, o));
        Ok(Value::fixnum(ord as i64).unwrap())
    });
    vm.def(class, "dig", -1, |vm, a| crate::hash::dig(vm, &a, at));
    vm.def(class, "eql?", 1, |vm, a| {
        // Elements by their own eql? (a user's too), as Hash keys are.
        // (asked for another kind of object, `key_eql` calls this)
        let (s, o) = (vm.recv(&a), vm.arg(&a, 0));
        Ok(Value::bool(vm.array(o).is_some() && vm.key_eql(s, o, a.top())?))
    });
    vm.def(class, "include?", 1, |vm, a| Ok(Value::bool(find(vm, &a)?.is_some())));
    vm.def(class, "index", -1, |vm, a| {
        if a.argc == 0 {
            need_block(&a, "index")?;
            let mut i = 0;
            while let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) {
                if vm.yield_block(&a, &[x])?.truthy() {
                    return Ok(Value::fixnum(i as i64).unwrap());
                }
                i += 1;
            }
            return Ok(Value::NIL);
        }
        Ok(find(vm, &a)?.map_or(Value::NIL, |i| Value::fixnum(i as i64).unwrap()))
    });
    // rindex(obj) / rindex { } (no `offset:` yet); the receiver may shrink in a block or ==.
    vm.def(class, "rindex", -1, |vm, a| {
        if a.argc == 0 {
            need_block(&a, "rindex")?;
        }
        let mut i = len(vm, vm.recv(&a));
        while i > 0 {
            i -= 1;
            let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) else { i = len(vm, vm.recv(&a)); continue };
            let hit = if a.argc == 0 { vm.yield_block(&a, &[x])?.truthy() } else { equal(vm, x, vm.arg(&a, 0), a.top())? };
            if hit {
                return Ok(Value::fixnum(i as i64).unwrap());
            }
        }
        Ok(Value::NIL)
    });
    vm.def(class, "delete", 1, delete);
    vm.def(class, "delete_at", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let i = int_at(vm, &a, 0)?;
        let s = vm.recv(&a);
        match index(i, len(vm, s)) {
            Some(i) => Ok(vm.with_array(s, |arr| arr.remove(i))),
            None => Ok(Value::NIL),
        }
    });
    vm.def(class, "clear", 0, |vm, a| {
        vm.recv_mut(&a)?;
        let s = vm.recv(&a);
        vm.with_array(s, |arr| arr.clear());
        Ok(s)
    });
    vm.def(class, "replace", 1, |vm, a| {
        vm.recv_mut(&a)?;
        let x = crate::builtins::implicit(vm, &a, 0, "to_ary", "Array")?;
        let o = vm.array(x).map(<[Value]>::to_vec).unwrap_or_default();
        let s = vm.recv(&a);
        vm.with_array(s, |arr| arr.set(o));
        Ok(s)
    });
    vm.def(class, "reverse", 0, |vm, a| {
        let mut e = elems(vm, &a);
        e.reverse();
        Ok(vm.new_array(e))
    });
    vm.def(class, "reverse!", 0, |vm, a| {
        vm.recv_mut(&a)?;
        let s = vm.recv(&a);
        vm.with_array(s, |arr| arr.reverse());
        Ok(s)
    });
    vm.def(class, "rotate", -1, |vm, a| {
        if a.argc > 1 {
            return wrong_args(a.argc, "0..1");
        }
        let n = if a.argc > 0 { num2long(vm, &a, 0)? } else { 1 };
        let mut e = elems(vm, &a);
        rotate(&mut e, n);
        Ok(vm.new_array(e))
    });
    vm.def(class, "compact", 0, |vm, a| {
        let e: Vec<Value> = elems(vm, &a).into_iter().filter(|&x| x != Value::NIL).collect();
        Ok(vm.new_array(e))
    });
    vm.def(class, "compact!", 0, |vm, a| {
        vm.recv_mut(&a)?;
        let s = vm.recv(&a);
        let n = vm.array(s).unwrap().len();
        vm.with_array(s, |arr| arr.retain(|&x| x != Value::NIL));
        Ok(if vm.array(s).unwrap().len() == n { Value::NIL } else { s })
    });
    vm.def(class, "flatten", -1, |vm, a| {
        let depth = flatten_depth(vm, &a)?;
        Ok(flatten(vm, &a, depth, false)?.0)
    });
    vm.def(class, "flatten!", -1, |vm, a| {
        if a.argc <= 1 {
            vm.recv_mut(&a)?;
        }
        let depth = flatten_depth(vm, &a)?;
        if depth == 0 {
            return Ok(Value::NIL);
        }
        let (flat, changed) = flatten(vm, &a, depth, true)?;
        if !changed {
            return Ok(Value::NIL);
        }
        // The receiver is checked again: a to_ary may have frozen it.
        let s = vm.recv_mut(&a)?;
        let elems = vm.array(flat).unwrap().to_vec();
        vm.with_array(s, |arr| arr.set(elems));
        Ok(s)
    });
    vm.def(class, "uniq", 0, |vm, a| {
        // Keys by hash / eql?, as CRuby; the receiver is read again after each yield (a block may change it).
        let rs = vm.push_root(vm.recv(&a));
        let seen = vm.new_hash();
        let rh = vm.push_root(seen);
        let kept = uniq_kept(vm, &a, rs, rh);
        vm.ec.roots.truncate(rs);
        let kept = kept?;
        let out = {
            let arr = vm.array(vm.recv(&a)).unwrap();
            kept.iter().filter(|&&j| j < arr.len()).map(|&j| arr[j]).collect()
        };
        Ok(vm.new_array(out))
    });
    vm.def(class, "&", 1, |vm, a| set_op(vm, &a, SetOp::And));
    vm.def(class, "|", 1, |vm, a| set_op(vm, &a, SetOp::Or));
    vm.def(class, "sort", 0, |vm, a| sort(vm, &a, false));
    // Enumerable#min/max/min_by/max_by(n) call this on `to_a`: (n, dir, by)
    vm.def(class, "__nbest", 3, |vm, a| {
        let n = int(vm, vm.arg(&a, 0))?;
        let dir = if int(vm, vm.arg(&a, 1))? < 0 { -1 } else { 1 };
        let by = vm.arg(&a, 2).truthy();
        nbest(vm, &a, Src::Array, n, dir, by)
    });
    vm.def(class, "sort!", 0, |vm, a| sort(vm, &a, true));
    vm.def(class, "transpose", 0, |vm, a| {
        let rows: Vec<Vec<Value>> = elems(vm, &a).into_iter().map(|r| vm.array(r).map(<[Value]>::to_vec).unwrap_or_default()).collect();
        let width = rows.first().map_or(0, Vec::len);
        if rows.iter().any(|r| r.len() != width) {
            return err(ClassId::INDEX_ERROR, "element size differs");
        }
        // Each column is an allocation, which may move the rows: they are read again from the
        // receiver (a root) for each one, and the result is rooted.
        let out = vm.new_array(Vec::new());
        let r = vm.push_root(out);
        for j in 0..width {
            let rows = elems(vm, &a);
            let col: Vec<Value> = rows.iter().map(|&row| vm.array(row).unwrap()[j]).collect();
            let c = vm.new_array(col);
            vm.with_array(vm.root(r), |o| o.push(c));
        }
        Ok(vm.pop_root())
    });
}

/// Element `k` (any number, modulo the length) becomes the first.
pub(crate) fn rotate(e: &mut [Value], k: i64) {
    if !e.is_empty() {
        let n = e.len();
        // (a division only for what needs one)
        let k = if (0..n as i64).contains(&k) { k } else { k.rem_euclid(n as i64) } as usize;
        e.rotate_left(k);
    }
}

/// The count of `pop(n)` / `shift(n)`: a non-negative Integer.
fn count_arg(vm: &Vm, v: Value) -> Result<usize> {
    let n = int(vm, v)?;
    usize::try_from(n).or_else(|_| err(ClassId::ARGUMENT_ERROR, "negative array size"))
}

fn wrong_args(given: usize, expected: &str) -> Result { err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {given}, expected {expected})")) }

fn index_too_small(index: i64, minimum: i64) -> Result {
    err(ClassId::INDEX_ERROR, format!("index {index} too small for array; minimum: {minimum}"))
}

fn array_end(vm: &mut Vm, a: &Args, first: bool) -> Result {
    if a.argc > 1 {
        return wrong_args(a.argc, "0..1");
    }
    if a.argc == 0 {
        let e = vm.array(vm.recv(a)).unwrap();
        return Ok((if first { e.first() } else { e.last() }).copied().unwrap_or(Value::NIL));
    }
    let count = num2long(vm, a, 0)?;
    if count < 0 {
        return err(ClassId::ARGUMENT_ERROR, "negative array size");
    }
    let e = vm.array(vm.recv(a)).unwrap();
    let count = (count as usize).min(e.len());
    let part = if first { &e[..count] } else { &e[e.len() - count..] };
    Ok(vm.new_array(part.to_vec()))
}

fn delete(vm: &mut Vm, a: Args) -> Result {
    let last = vm.push_root(vm.arg(&a, 0));
    let eq = BinaryOp::Eq.sym();
    let result = (|| {
        let (mut read, mut write) = (0, 0);
        while let Some(&element) = vm.array(vm.recv(&a)).unwrap().get(read) {
            let target = vm.arg(&a, 0);
            let (element, matches) = match delete_equal(vm, element, target) {
                Some(matches) => (element, matches),
                None => {
                    vm.push_root(element);
                    let result = vm.send(element, eq, &[target], a.top());
                    (vm.pop_root(), result?.truthy())
                }
            };
            if matches {
                vm.ec.roots[last] = element;
            } else {
                if write != read {
                    let s = vm.recv_mut(&a)?;
                    vm.with_array(s, |arr| {
                        if write >= arr.len() {
                            arr.resize(write + 1, Value::NIL);
                        }
                        arr[write] = element;
                    });
                }
                write += 1;
            }
            read += 1;
        }
        if write == len(vm, vm.recv(&a)) {
            return if a.blk == NO_BLOCK { Ok(Value::NIL) } else { vm.yield_block(&a, &[vm.arg(&a, 0)]) };
        }
        let s = vm.recv_mut(&a)?;
        vm.with_array(s, |arr| arr.truncate(write));
        Ok(vm.root(last))
    })();
    vm.ec.roots.truncate(last);
    result
}

/// `x == y` when it needs no call (rb_equal_opt): the same object, two Fixnums, two Strings.
fn delete_equal(vm: &Vm, x: Value, y: Value) -> Option<bool> {
    if x == y {
        return Some(true);
    }
    let class = if x.is_fixnum() && y.is_fixnum() {
        ClassId::INTEGER
    } else if x.is_object() && y.is_object()
        && vm.class_of(x) == ClassId::STRING && vm.class_of(y) == ClassId::STRING
    {
        ClassId::STRING
    } else {
        return None;
    };
    builtin_op(vm, class, BinaryOp::Eq).then(|| class == ClassId::STRING && enc::equal(vm.str(x).unwrap(), vm.str(y).unwrap()))
}

/// Whether instances of `class` find its own builtin method `op` (not redefined).
fn builtin_op(vm: &Vm, class: ClassId, op: BinaryOp) -> bool {
    use crate::jit::kassan::Num;
    let num = match class {
        ClassId::INTEGER => Num::Fix,
        ClassId::FLOAT => Num::Flo,
        _ => return matches!(vm.lookup(class, op.sym()), Some(Method::Builtin(_, _, owner, mid)) if owner == class && mid == op.sym()),
    };
    !vm.jit_is_redefined(op as u8, Vm::jit_redef_bit(num))
}

/// The methods Optcarrot needs (docs/optcarrot.md 4).
fn array_more(vm: &mut Vm) {
    let class = ClassId::ARRAY;
    vm.def(class, "fill", -1, |vm, a| {
        vm.recv_mut(&a)?;
        // With a block the arguments are (start, length) or (range), without the value.
        let block = a.blk != NO_BLOCK;
        let o = block as usize;
        if !(1 - o..=3 - o).contains(&a.argc) {
            return wrong_args(a.argc, if block { "0..2" } else { "1..3" });
        }
        let n = len(vm, vm.recv(&a));
        let (beg, count) = if a.argc == 2 - o && vm.heap.range(vm.arg(&a, 1 - o)).is_some() {
            let (b, c) = range_beg_len(vm, vm.arg(&a, 1 - o), n, false)?.unwrap();
            (b as i64, c as i64)
        } else {
            let beg = if a.argc > 1 - o && vm.arg(&a, 1 - o) != Value::NIL { num2long(vm, &a, 1 - o)? } else { 0 };
            let cnt = if a.argc > 2 - o && vm.arg(&a, 2 - o) != Value::NIL { Some(num2long(vm, &a, 2 - o)?) } else { None };
            // `to_int` may run Ruby: the length is read after it.
            let n = len(vm, vm.recv(&a)) as i64;
            let beg = if beg < 0 { (beg + n).max(0) } else { beg };
            let count = cnt.unwrap_or(n - beg);
            (beg, count)
        };
        if block {
            if count <= 0 {
                return Ok(vm.recv(&a));
            }
            let end = match beg.checked_add(count) {
                Some(e) if e <= u32::MAX as i64 => e as usize,
                _ => return err(ClassId::ARGUMENT_ERROR, "argument too big"),
            };
            let s = vm.recv(&a);
            vm.with_array(s, |arr| {
                if end > arr.len() {
                    arr.resize(end, Value::NIL);
                }
            });
            for i in beg as usize..end {
                let v = vm.yield_block(&a, &[Value::fixnum(i as i64).unwrap()])?;
                // The block may have shrunk the Array.
                let s = vm.recv(&a);
                if i >= len(vm, s) {
                    break;
                }
                vm.with_array(s, |arr| arr[i] = v);
            }
            return Ok(vm.recv(&a));
        }
        if count <= 0 {
            return Ok(vm.recv(&a));
        }
        let end = match beg.checked_add(count) {
            Some(e) if e <= u32::MAX as i64 => e as usize,
            _ => return err(ClassId::ARGUMENT_ERROR, "argument too big"),
        };
        let (s, v) = (vm.recv(&a), vm.arg(&a, 0));
        vm.with_array(s, |arr| {
            if end > arr.len() {
                arr.resize(end, Value::NIL);
            }
            arr[beg as usize..end].fill(v);
        });
        Ok(s)
    });
    vm.def(class, "uniq!", 0, |vm, a| {
        vm.recv_mut(&a)?;
        // The keys seen, in a Hash (hash / eql?, as CRuby).
        let rs = vm.push_root(vm.recv(&a));
        let seen = vm.new_hash();
        let rh = vm.push_root(seen);
        let r = uniq_in_place(vm, &a, rs, rh);
        vm.ec.roots.truncate(rs);
        r
    });
    vm.def(class, "slice!", -1, |vm, a| {
        vm.recv_mut(&a)?;
        if !(1..=2).contains(&a.argc) {
            return wrong_args(a.argc, "1..2");
        }
        // Integer arguments are converted before the receiver is read (to_int is a call).
        let ints = match a.argc {
            2 => Some((int_at(vm, &a, 0)?, int_at(vm, &a, 1)?)),
            1 if !vm.heap.range(vm.arg(&a, 0)).is_some() => Some((int_at(vm, &a, 0)?, 0)),
            _ => None,
        };
        let s = vm.recv(&a);
        let n = len(vm, s);
        let (beg, count) = if let (2, Some((b, c))) = (a.argc, ints) {
            let b = if b < 0 { b + n as i64 } else { b };
            if b < 0 || b > n as i64 || c < 0 {
                return Ok(Value::NIL);
            }
            (b as usize, (c as u64).min((n - b as usize) as u64) as usize)
        } else if vm.heap.range(vm.arg(&a, 0)).is_some() {
            match range_beg_len(vm, vm.arg(&a, 0), n, true)? {
                Some(p) => p,
                None => return Ok(Value::NIL),
            }
        } else {
            let i = ints.map_or(0, |p| p.0);
            return Ok(index(i, n).map_or(Value::NIL, |i| vm.with_array(s, |arr| arr.remove(i))));
        };
        let part: Vec<Value> = vm.with_array(s, |arr| arr.drain(beg..beg + count).collect());
        Ok(vm.new_array(part))
    });
    vm.def(class, "rotate!", -1, |vm, a| {
        if a.argc > 1 {
            return wrong_args(a.argc, "0..1");
        }
        let k = if a.argc > 0 { num2long(vm, &a, 0)? } else { 1 };
        let s = vm.recv_mut(&a)?;
        rotate(vm.heap.array_mut(s).unwrap(), k);
        Ok(s)
    });
    vm.def_private(class, "__pack", -1, |vm, a| {
        if a.kw {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, "Array#pack with keyword arguments");
        }
        if a.argc != 1 {
            return wrong_args(a.argc, "1");
        }
        let f = vm.arg(&a, 0);
        let Some(fmt) = vm.string_bytes(f) else {
            return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into String", crate::builtins::operand_name(vm, f)));
        };
        if fmt == b"U*" {
            let mut out = String::new();
            for &x in vm.array(vm.recv(&a)).unwrap() {
                if !x.is_fixnum() {
                    return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", crate::builtins::operand_name(vm, x)));
                }
                match u32::try_from(x.as_fixnum()).ok().and_then(char::from_u32) {
                    Some(c) => out.push(c),
                    None => return err(ClassId::RANGE_ERROR, "pack(U): value out of range"),
                }
            }
            return Ok(vm.new_string(out.into_bytes()));
        }
        if fmt != b"C*" {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("Array#pack with {} (only \"C*\" and \"U*\" are implemented)", crate::vm_str::text(vm.str(f).unwrap())));
        }
        let mut out = Vec::with_capacity(len(vm, vm.recv(&a)));
        for &x in vm.array(vm.recv(&a)).unwrap() {
            if !x.is_fixnum() {
                return err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into Integer", crate::builtins::operand_name(vm, x)));
            }
            out.push(x.as_fixnum() as u8);
        }
        Ok(vm.new_str(out, Enc::BINARY))
    });
}

/// Array#uniq!: `rs` is the root of the Array, `rh` of the Hash of the keys seen.
fn uniq_in_place(vm: &mut Vm, a: &Args, rs: usize, rh: usize) -> Result {
    let kept = uniq_kept(vm, a, rs, rh)?;
    let s = vm.root(rs);
    if kept.len() == len(vm, s) {
        return Ok(Value::NIL);
    }
    vm.with_array(s, |arr| {
        let new = kept.iter().filter(|&&j| j < arr.len()).map(|&j| arr[j]).collect();
        arr.set(new);
    });
    Ok(s)
}

/// The indexes of the first of each key in the Array at root `rs` (read again after each yield).
fn uniq_kept(vm: &mut Vm, a: &Args, rs: usize, rh: usize) -> Result<Vec<usize>> {
    let mut kept = Vec::new();
    let mut i = 0;
    while let Some(&x) = vm.array(vm.root(rs)).unwrap().get(i) {
        let k = if a.blk != NO_BLOCK { vm.yield_block(a, &[x])? } else { x };
        let rk = vm.push_root(k);
        if vm.hash_get(vm.root(rh), vm.root(rk), a.top())?.is_none() {
            vm.hash_set(vm.root(rh), vm.root(rk), Value::TRUE, a.top())?;
            kept.push(i);
        }
        vm.pop_root();
        i += 1;
    }
    Ok(kept)
}

/// `arr[start, len] = v` and `arr[range] = v`: that part becomes the elements of `v` (an Array) or `v`.
fn aset_part(vm: &mut Vm, a: &Args) -> Result {
    let conv = if a.argc == 3 {
        let (st, c) = (num2long(vm, a, 0)?, num2long(vm, a, 1)?);
        Some((st, c))
    } else {
        // (what is wrong with the range is said before `to_ary` runs)
        range_beg_len(vm, vm.arg(a, 0), len(vm, vm.recv(a)), false)?;
        None
    };
    let v = vm.arg(a, a.argc - 1);
    let with = if v.is_object() && vm.array(v).is_none() { vm.check_array_type(v, a.top())? } else { None };
    // `to_int` and `to_ary` may run Ruby: the receiver and the value are read after them.
    let with = with.unwrap_or(vm.arg(a, a.argc - 1));
    let n = len(vm, vm.recv(a));
    let (beg, count) = if let Some((st, c)) = conv {
        if c < 0 {
            return err(ClassId::INDEX_ERROR, format!("negative length ({c})"));
        }
        let b = if st < 0 { st + n as i64 } else { st };
        if b < 0 {
            return index_too_small(st, -(n as i64));
        }
        (b as usize, c as usize)
    } else {
        range_beg_len(vm, vm.arg(a, 0), n, false)?.unwrap()
    };
    if beg as i64 >= MAX_ALLOC_ELEMS {
        return err(ClassId::INDEX_ERROR, format!("index {beg} too big"));
    }
    let s = vm.recv_mut(a)?;
    aset_part_at(vm, s, beg, count, with);
    Ok(vm.arg(a, a.argc - 1))
}

/// The `count` elements from `beg` of Array `s` become the elements of `v`, or `v` if it is no
/// Array (nil up to `beg` if that is past the end).  No collection.
fn aset_part_at(vm: &mut Vm, s: Value, beg: usize, count: usize, v: Value) {
    // (itself: its elements as they are before anything changes)
    let own = (v == s).then(|| vm.array(s).unwrap().to_vec());
    let mut n = len(vm, s);
    if beg > n {
        vm.with_array(s, |arr| arr.resize(beg, Value::NIL));
        n = beg;
    }
    let at = beg..beg.saturating_add(count).min(n);
    match own {
        Some(own) => vm.with_array(s, |arr| arr.splice(at, own)),
        None if vm.array(v).is_some() => vm.heap.array_splice(s, at, v),
        None => vm.with_array(s, |arr| arr.gap(at, 1)[0] = v),
    }
}

/// CRuby's rb_range_beg_len: (start, length) of Range `r` over `n` elements.  `clamp` (`slice!`):
/// `None` if it starts out of the array, the length cut at its end; else a RangeError if it starts
/// before the array.
fn range_beg_len(vm: &Vm, r: Value, n: usize, clamp: bool) -> Result<Option<(usize, usize)>> {
    let Some((b, e, excl)) = vm.heap.range(r) else { unreachable!("not a Range") };
    let n = n as i64;
    let beg0 = if b == Value::NIL { 0 } else { int(vm, b)? };
    let mut end = if e == Value::NIL { -1 } else { int(vm, e)? };
    let beg = if beg0 < 0 { beg0 + n } else { beg0 };
    if beg < 0 || (clamp && beg > n) {
        if !clamp {
            let show = |v: Value| if v == Value::NIL { String::new() } else { v.as_fixnum().to_string() };
            return err(ClassId::RANGE_ERROR, format!("{}{}{} out of range", show(b), if excl { "..." } else { ".." }, show(e)));
        }
        return Ok(None);
    }
    if end < 0 {
        end += n;
    }
    if !excl || e == Value::NIL {
        end = end.saturating_add(1);
    }
    if clamp {
        end = end.min(n);
    }
    Ok(Some((beg as usize, end.saturating_sub(beg).max(0) as usize)))
}

/// `arr[start, count]`: nil if `start` is past the end.
fn slice(vm: &mut Vm, s: Value, start: i64, count: i64) -> Value {
    let e = vm.array(s).unwrap();
    let n = e.len() as i64;
    let start = if start < 0 { start + n } else { start };
    if start < 0 || start > n || count < 0 {
        return Value::NIL;
    }
    let end = start + count.min(n - start);
    let part = e[start as usize..end as usize].to_vec();
    vm.new_array(part)
}

fn inspect_elements(vm: &mut Vm, a: Args) -> Result {
    let mut out = Pieces::default();
    out.text("[");
    let mut i = 0;
    while let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) {
        if i > 0 {
            out.text(", ");
        }
        let s = vm.send(x, intern("inspect"), &[], a.top())?;
        out.inspected(vm, s, a.top())?;
        i += 1;
    }
    out.text("]");
    Ok(out.finish(vm))
}

fn equal_elements(vm: &mut Vm, a: Args) -> Result {
    let mut i = 0;
    while i < len(vm, vm.recv(&a)).min(len(vm, vm.arg(&a, 0))) {
        let (x, y) = (vm.array(vm.recv(&a)).unwrap()[i], vm.array(vm.arg(&a, 0)).unwrap()[i]);
        if !equal(vm, x, y, a.top())? {
            return Ok(Value::FALSE);
        }
        i += 1;
    }
    Ok(Value::bool(len(vm, vm.recv(&a)) == len(vm, vm.arg(&a, 0))))
}

/// The first element pair whose `<=>` is not 0 (its result as is), over the shorter length; `o` is root `r`.
fn cmp_elements(vm: &mut Vm, a: &Args, r: usize) -> Result<Option<Value>> {
    let mut i = 0;
    while i < len(vm, vm.recv(a)).min(len(vm, vm.root(r))) {
        let (x, y) = (vm.array(vm.recv(a)).unwrap()[i], vm.array(vm.root(r)).unwrap()[i]);
        let c = vm.send(x, intern("<=>"), &[y], a.top())?;
        if c != Value::fixnum(0).unwrap() {
            return Ok(Some(c));
        }
        i += 1;
    }
    Ok(None)
}

/// A String made of pieces that takes the encoding of the first (US-ASCII without one), as
/// `Array#join` and the `inspect` of the containers do.
#[derive(Default)]
pub(crate) struct Pieces {
    /// The ASCII text before the first piece.
    head: Vec<u8>,
    out: Option<Builder>,
}

impl Pieces {
    /// ASCII text between the pieces.
    pub fn text(&mut self, s: &str) {
        match &mut self.out {
            Some(o) => o.ascii(s),
            None => self.head.extend_from_slice(s.as_bytes()),
        }
    }

    /// String `v`; a CompatibilityError if it does not go with the ones before.
    pub fn piece(&mut self, vm: &mut Vm, v: Value, top: usize) -> Result<()> {
        let e = vm.heap.tag(v).enc();
        let head = &mut self.head;
        let out = self.out.get_or_insert_with(|| {
            let mut o = Builder::new(if e.ascii_compat() || head.is_empty() { e } else { Enc::US_ASCII });
            o.b = std::mem::take(head);
            o
        });
        crate::strings::add(vm, out, v, top)
    }

    /// What an `inspect` gave (`rb_inspect`): escaped if it is in another encoding than `inspect`'s.
    pub fn inspected(&mut self, vm: &mut Vm, v: Value, top: usize) -> Result<()> {
        if vm.str(v).is_none() {
            self.text("?");
            return Ok(());
        }
        let res = vm.inspect_enc();
        if let Some(t) = crate::builtins::escaped(vm.str(v).unwrap(), res) {
            let v = vm.new_text(t);
            return self.piece(vm, v, top);
        }
        self.piece(vm, v, top)
    }

    pub fn finish(self, vm: &mut Vm) -> Value {
        match self.out {
            Some(o) => o.finish(vm),
            None => vm.new_ascii(self.head),
        }
    }
}

fn join(vm: &mut Vm, a: &Args, sep: &Own) -> Result {
    let mut out = Builder::new(Enc::US_ASCII);
    join_into(vm, vm.recv(a), sep, a.top(), &mut out, true)?;
    Ok(out.finish(vm))
}

/// Appends String `s`: the first element gives the encoding, if it is no Array.
fn join_piece(vm: &mut Vm, out: &mut Builder, s: Value, first: bool, top: usize) -> Result<()> {
    if first {
        *out = Builder::new(vm.heap.tag(s).enc());
    }
    crate::strings::add(vm, out, s, top)
}

/// The elements of `arr` joined with `sep` (a nested Array too), appended to `out`.
fn join_into(vm: &mut Vm, arr: Value, sep: &Own, top: usize, out: &mut Builder, first: bool) -> Result<()> {
    vm.check_native_stack()?;
    let r = vm.push_root(arr);
    let mut i = 0;
    let result = loop {
        let Some(&x) = vm.array(vm.root(r)).unwrap().get(i) else { break Ok(()) };
        if i > 0 && !sep.b.is_empty() {
            if let Err((p, q)) = out.push(sep.str()) {
                vm.pop_root();
                return vm.incompatible(p, q, top);
            }
        }
        if vm.array(x).is_some() {
            if x == vm.root(r) || rec_enter(vm, Rec::Join, x, Value::NIL) {
                break err(ClassId::ARGUMENT_ERROR, "recursive array join");
            }
            let nested = join_into(vm, x, sep, top, out, false);
            rec_leave(vm);
            if let Err(e) = nested {
                break Err(e);
            }
        } else if vm.str(x).is_some() {
            if let Err(e) = join_piece(vm, out, x, first && i == 0, top) {
                break Err(e);
            }
        } else if let Some(m) = vm.lookup(vm.class_of(x), intern("to_str")) {
            // to_str, then to_ary (joined as a nested Array), then to_s
            match vm.call(m, x, &[], NO_BLOCK, top) {
                Ok(s) if vm.str(s).is_some() => {
                    if let Err(e) = join_piece(vm, out, s, first && i == 0, top) {
                        break Err(e);
                    }
                }
                Ok(_) => break err(ClassId::TYPE_ERROR, "can't convert to String"),
                Err(e) => break Err(e),
            }
        } else if let Some(m) = vm.lookup(vm.class_of(x), intern("to_ary")) {
            // x is guarded after the call: kept in a root across it
            vm.push_root(x);
            let converted = vm.call(m, x, &[], NO_BLOCK, top);
            let x = vm.pop_root();
            match converted {
                Ok(ary) if vm.array(ary).is_some() => {
                    // CRuby guards the object, not the (new each time) Array its to_ary returns
                    if rec_enter(vm, Rec::Join, x, Value::NIL) {
                        break err(ClassId::ARGUMENT_ERROR, "recursive array join");
                    }
                    let nested = join_into(vm, ary, sep, top, out, false);
                    rec_leave(vm);
                    if let Err(e) = nested {
                        break Err(e);
                    }
                }
                Ok(_) => break err(ClassId::TYPE_ERROR, "can't convert to Array"),
                Err(e) => break Err(e),
            }
        } else {
            match crate::builtins::to_s(vm, x, top) {
                Ok(s) => {
                    if let Err(e) = join_piece(vm, out, s, first && i == 0, top) {
                        break Err(e);
                    }
                }
                Err(e) => break Err(e),
            }
        }
        i += 1;
    };
    vm.pop_root();
    result
}

/// The level of Array#flatten / flatten!: -1 (all) for none or nil.
fn flatten_depth(vm: &mut Vm, a: &Args) -> Result<i64> {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    if a.argc == 0 || vm.arg(a, 0) == Value::NIL { Ok(-1) } else {
        let n = int_at(vm, a, 0)?;
        // NUM2INT
        if i32::try_from(n).is_err() {
            return err(ClassId::RANGE_ERROR, format!("integer {n} too {} to convert to 'int'", if n > 0 { "big" } else { "small" }));
        }
        Ok(n)
    }
}

/// The receiver flattened to `depth` (CRuby's flatten), and for `bang` whether an element of the
/// receiver itself was an Array or converted to one.  A GC point when an element has `to_ary`.
fn flatten(vm: &mut Vm, a: &Args, depth: i64, bang: bool) -> Result<(Value, bool)> {
    let mut st = Plain { path: Vec::new(), out: Vec::new(), last: None, bail: false };
    flatten_plain(vm, vm.recv(a), depth, &mut st)?;
    if st.bail {
        return flatten_general(vm, a, depth);
    }
    let changed = bang && depth != 0 && vm.array(vm.recv(a)).unwrap().iter().any(|&x| vm.array(x).is_some());
    Ok((vm.new_array(st.out), changed))
}

/// The state of `flatten_plain`.  `path`: the Arrays being flattened; met again is an error
/// without a depth limit (CRuby's memo).  `last`: whether the class met last has `to_ary`.
/// `bail`: an element has `to_ary`.
struct Plain {
    path: Vec<Value>,
    out: Vec<Value>,
    last: Option<(ClassId, bool)>,
    bail: bool,
}

/// Whether `x` has `to_ary`, remembered for the class met last.
#[inline]
fn has_to_ary(vm: &Vm, x: Value, last: &mut Option<(ClassId, bool)>) -> bool {
    if !vm.to_ary_defined {
        return false;
    }
    let c = vm.class_of(x);
    match *last {
        Some((k, b)) if k == c => b,
        _ => {
            let b = vm.lookup(c, intern("to_ary")).is_some();
            *last = Some((c, b));
            b
        }
    }
}

/// Array#flatten when no element it looks at has `to_ary` (no call, no allocation); stops
/// with `st.bail` when one has.
fn flatten_plain(vm: &Vm, v: Value, depth: i64, st: &mut Plain) -> Result<()> {
    vm.check_native_stack()?;
    st.path.push(v);
    for &x in vm.array(v).unwrap() {
        if depth != 0 && vm.array(x).is_some() {
            if depth < 0 && st.path.contains(&x) {
                return err(ClassId::ARGUMENT_ERROR, "tried to flatten recursive array");
            }
            flatten_plain(vm, x, depth - 1, st)?;
            if st.bail {
                return Ok(());
            }
        } else if depth != 0 && has_to_ary(vm, x, &mut st.last) {
            st.bail = true;
            return Ok(());
        } else {
            st.out.push(x);
        }
    }
    st.path.pop();
    Ok(())
}

/// Array#flatten calling `to_ary` (CRuby's flatten), without recursion in Rust: the result and
/// the Arrays being walked are roots (from `base`), their positions in `pos`.
#[cold]
#[inline(never)]
fn flatten_general(vm: &mut Vm, a: &Args, depth: i64) -> Result<(Value, bool)> {
    let res = vm.new_array(Vec::new());
    let r = vm.push_root(res);
    let base = vm.push_root(vm.recv(a));
    let mut pos: Vec<usize> = vec![0];
    let mut changed = false;
    let mut last = None;
    let result = loop {
        let lvl = pos.len() - 1;
        let i = pos[lvl];
        let Some(&x) = vm.array(vm.root(base + lvl)).unwrap().get(i) else {
            if lvl == 0 {
                break Ok(());
            }
            vm.pop_root();
            pos.pop();
            continue;
        };
        pos[lvl] += 1;
        let t = if depth >= 0 && lvl as i64 >= depth {
            None
        } else if vm.array(x).is_some() {
            Some(x)
        } else if has_to_ary(vm, x, &mut last) {
            vm.push_root(x);
            let t = vm.check_array_type(x, a.top());
            let x = vm.pop_root();
            match t {
                Ok(Some(t)) => Some(t),
                Ok(None) => {
                    vm.with_array(vm.root(r), |v| v.push(x));
                    continue;
                }
                Err(e) => break Err(e),
            }
        } else {
            None
        };
        match t {
            None => vm.with_array(vm.root(r), |v| v.push(x)),
            Some(t) => {
                if depth < 0 && (0..=lvl).any(|k| vm.root(base + k) == t) {
                    break err(ClassId::ARGUMENT_ERROR, "tried to flatten recursive array");
                }
                changed |= lvl == 0;
                vm.push_root(t);
                pos.push(0);
            }
        }
    };
    for _ in 0..pos.len() {
        vm.pop_root();
    }
    let res = vm.pop_root();
    result.map(|()| (res, changed))
}

/// The index of the first element `==` to the argument.
fn find(vm: &mut Vm, a: &Args) -> Result<Option<usize>> {
    let mut i = 0;
    while let Some(&x) = vm.array(vm.recv(a)).unwrap().get(i) {
        if equal(vm, x, vm.arg(a, 0), a.top())? {
            return Ok(Some(i));
        }
        i += 1;
    }
    Ok(None)
}

/// `x == y`, calling `==` unless both are immediates or Strings.
pub fn equal(vm: &mut Vm, x: Value, y: Value, top: usize) -> Result<bool> {
    gc_point!(vm, x, y);
    if x == y {
        return Ok(true);
    }
    if let (Some(a), Some(b)) = (vm.str(x), vm.str(y)) {
        return Ok(enc::equal(a, b));
    }
    if let Some(r) = crate::float::num_eq(vm, x, y) {
        return Ok(r);
    }
    // (a number asks what is no number)
    if !x.is_object() && !(y.is_object() && (x.is_fixnum() || x.is_flonum())) {
        return Ok(false);
    }
    Ok(vm.send(x, intern("=="), &[y], top)?.truthy())
}

/// `eql?` without calling Ruby code: immediates and objects by identity, Strings and Arrays by contents.
pub fn eql(vm: &Vm, x: Value, y: Value) -> bool { eql_in(vm, x, y, &mut Vec::new()) }

/// `path`: the pairs of Arrays being compared; met again is equal (CRuby's recursive_eql).
fn eql_in(vm: &Vm, x: Value, y: Value, path: &mut Vec<(Value, Value)>) -> bool {
    if x == y {
        return true;
    }
    if let (Some(a), Some(b)) = (vm.str(x), vm.str(y)) {
        return enc::equal(a, b);
    }
    if let (Some(a), Some(b)) = (vm.heap.external::<RegexpData>(x), vm.heap.external::<RegexpData>(y)) {
        return a.source == b.source && a.enc == b.enc && a.flags == b.flags;
    }
    if let (Some(a), Some(b)) = (vm.array(x), vm.array(y)) {
        if a.len() != b.len() {
            return false;
        }
        if path.contains(&(x, y)) {
            return true;
        }
        path.push((x, y));
        let r = a.iter().zip(b).all(|(p, q)| eql_in(vm, *p, *q, path));
        path.pop();
        return r;
    }
    matches!((vm.float_of(x), vm.float_of(y)), (Some(a), Some(b)) if a == b)
}

/// `x <=> y`, calling it unless both are Integers or Strings with the builtin `<=>`; an ArgumentError if it is nil.
pub fn compare(vm: &mut Vm, x: Value, y: Value, top: usize) -> Result<Ordering> {
    gc_point!(vm, x, y);
    if x.both_fixnum(y) && vm.cmp_builtin(INT_CMP) {
        return Ok(x.fix_cmp(y));
    }
    if let (Some(a), Some(b)) = (vm.str(x), vm.str(y))
        && vm.cmp_builtin(STR_CMP)
    {
        return Ok(enc::compare(a, b));
    }
    let msg = crate::builtins::cmp_failed_msg(vm, x, y);
    let c = vm.send(x, intern("<=>"), &[y], top)?;
    if !c.is_fixnum() {
        return err(ClassId::ARGUMENT_ERROR, msg);
    }
    Ok(c.as_fixnum().cmp(&0))
}

/// `best <=> v`; the error names the pair as master prints it: `v` first when either is a heap object, else `best` first.
fn ary_cmp(vm: &mut Vm, best: Value, v: Value, top: usize) -> Result<Ordering> {
    // `<=>` may run Ruby and move the objects: read them again for the message.
    let (rb, rv) = (vm.push_root(best), vm.push_root(v));
    let c = compare_or_none(vm, best, v, top);
    let (best, v) = (vm.root(rb), vm.root(rv));
    vm.ec.roots.truncate(rb);
    if let Some(o) = c? {
        return Ok(o);
    }
    let (x, y) = if v.is_object() || best.is_object() { (v, best) } else { (best, v) };
    err(ClassId::ARGUMENT_ERROR, crate::builtins::cmp_failed_msg(vm, x, y))
}

/// Array#min / max: `best <=> v` (CRuby's ary_min_generic; Enumerable's is `v <=> best`, so the error names differ).
fn ary_best(vm: &mut Vm, a: &Args, min: bool) -> Result {
    if a.argc > 1 {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 0..1)", a.argc));
    }
    if a.argc > 0 && vm.arg(a, 0) != Value::NIL {
        let args = [vm.arg(a, 0), Value::fixnum(if min { 1 } else { -1 }).unwrap(), Value::FALSE];
        return vm.send_with_block(vm.recv(a), intern("__nbest"), &args, a.blk, a.top());
    }
    let Some(&first) = vm.array(vm.recv(a)).unwrap().first() else { return Ok(Value::NIL) };
    let slot = vm.push_root(first);
    let mut i = 1;
    let r = loop {
        let Some(&v) = vm.array(vm.recv(a)).unwrap().get(i) else { break Ok(vm.root(slot)) };
        i += 1;
        let best = vm.root(slot);
        // `v` is a root over the comparison (`<=>` or the block may collect).
        let rv = vm.push_root(v);
        let replace = if a.blk == NO_BLOCK {
            ary_cmp(vm, best, v, a.top()).map(|o| o == if min { Ordering::Greater } else { Ordering::Less })
        } else {
            let c = vm.yield_block(a, &[v, best]);
            let (v, best) = (vm.root(rv), vm.root(slot));
            c.and_then(|c| {
                if c.is_fixnum() {
                    return Ok(if min { c.as_fixnum() < 0 } else { c.as_fixnum() > 0 });
                }
                if c == Value::NIL {
                    return err(ClassId::ARGUMENT_ERROR, crate::builtins::cmp_failed_msg(vm, v, best));
                }
                let op = intern(if min { "<" } else { ">" });
                Ok(vm.send(c, op, &[Value::fixnum(0).unwrap()], a.top())?.truthy())
            })
        };
        let v = vm.pop_root();
        match replace {
            Err(e) => break Err(e),
            Ok(true) => vm.ec.roots[slot] = v,
            Ok(false) => {}
        }
    };
    vm.pop_root();
    r
}

/// `x <=> y` (or the block's value for the pair) as an Ordering; nil raises "comparison of X with Y failed" (CRuby's rb_cmpint).
fn pair_cmp(vm: &mut Vm, a: &Args, x: Value, y: Value) -> Result<Ordering> {
    // `<=>` or the block may collect: the pair is read again for the message.
    let (rx, ry) = (vm.push_root(x), vm.push_root(y));
    let r = pair_cmp_rooted(vm, a, rx, ry);
    vm.ec.roots.truncate(rx);
    r
}

fn pair_cmp_rooted(vm: &mut Vm, a: &Args, rx: usize, ry: usize) -> Result<Ordering> {
    let (x, y) = (vm.root(rx), vm.root(ry));
    if a.blk == NO_BLOCK {
        return match compare_or_none(vm, x, y, a.top())? {
            Some(o) => Ok(o),
            None => {
                let (x, y) = (vm.root(rx), vm.root(ry));
                err(ClassId::ARGUMENT_ERROR, crate::builtins::cmp_failed_msg(vm, x, y))
            }
        };
    }
    let c = vm.yield_block(a, &[x, y])?;
    let (x, y) = (vm.root(rx), vm.root(ry));
    pair_cmp_value(vm, a, x, y, c)
}

fn pair_cmp_value(vm: &mut Vm, a: &Args, x: Value, y: Value, c: Value) -> Result<Ordering> {
    if c.is_fixnum() {
        return Ok(c.as_fixnum().cmp(&0));
    }
    if c == Value::NIL {
        return err(ClassId::ARGUMENT_ERROR, crate::builtins::cmp_failed_msg(vm, x, y));
    }
    let zero = [Value::fixnum(0).unwrap()];
    vm.push_root(c);
    let gt = vm.send(c, intern(">"), &zero, a.top());
    let c = vm.pop_root();
    if gt?.truthy() {
        return Ok(Ordering::Greater);
    }
    Ok(if vm.send(c, intern("<"), &zero, a.top())?.truthy() { Ordering::Less } else { Ordering::Equal })
}

/// Enumerable#minmax: CRuby's pairwise scan (minmax_i), so the failing comparison names the same operands.
/// The elements are collected with `to_a` first (the scan itself never re-enters `each`).
pub(crate) fn enum_minmax(vm: &mut Vm, a: Args) -> Result {
    let xs = vm.send(vm.recv(&a), intern("to_a"), &[], a.top())?;
    let Some(n) = vm.array(xs).map(<[Value]>::len) else { return Ok(Value::NIL) };
    let ro = vm.push_root(xs);
    let r = (|| -> Result<(usize, usize)> {
        let at = |vm: &Vm, k: usize| vm.array(vm.root(ro)).unwrap()[k];
        let (mut mn, mut mx) = (usize::MAX, usize::MAX);
        let mut k = 0;
        while k < n {
            let (mut i, mut j) = if k + 1 < n { (k + 1, k) } else { (k, k) };
            if k + 1 < n {
                match pair_cmp(vm, &a, at(vm, j), at(vm, i))? {
                    Ordering::Equal => i = j,
                    Ordering::Less => std::mem::swap(&mut i, &mut j),
                    Ordering::Greater => {}
                }
            }
            if mn == usize::MAX {
                (mn, mx) = (i, j);
            } else {
                if pair_cmp(vm, &a, at(vm, i), at(vm, mn))? == Ordering::Less {
                    mn = i;
                }
                if pair_cmp(vm, &a, at(vm, j), at(vm, mx))? == Ordering::Greater {
                    mx = j;
                }
            }
            k += 2;
        }
        Ok((mn, mx))
    })();
    let r = r.map(|(mn, mx)| if n == 0 { (Value::NIL, Value::NIL) } else { (at_end(vm, ro, mn), at_end(vm, ro, mx)) });
    vm.pop_root();
    let (lo, hi) = r?;
    Ok(vm.new_array(vec![lo, hi]))
}

fn at_end(vm: &Vm, ro: usize, k: usize) -> Value { vm.array(vm.root(ro)).unwrap()[k] }

/// Array#sort / sort!: a merge sort of indices into a rooted copy, since a comparison may run
/// Ruby code (and collect).
fn sort(vm: &mut Vm, a: &Args, in_place: bool) -> Result {
    if in_place {
        vm.recv_mut(a)?;
    }
    let copy = elems(vm, a);
    let n = copy.len();
    let copy = vm.new_array(copy);
    let r = vm.push_root(copy);
    let mut order: Vec<usize> = (0..n).collect();
    let mut buf = vec![0; n];
    let result = merge_sort(vm, a, r, &mut order, &mut buf);
    let copy = vm.pop_root();
    result?;
    let sorted: Vec<Value> = order.iter().map(|&i| vm.array(copy).unwrap()[i]).collect();
    if in_place {
        let s = vm.recv(a);
        vm.with_array(s, |arr| arr.set(sorted));
        return Ok(s);
    }
    Ok(vm.new_array(sorted))
}

fn merge_sort(vm: &mut Vm, a: &Args, root: usize, v: &mut [usize], buf: &mut [usize]) -> Result<()> {
    let n = v.len();
    if n < 2 {
        return Ok(());
    }
    let mid = n / 2;
    merge_sort(vm, a, root, &mut v[..mid], &mut buf[..mid])?;
    merge_sort(vm, a, root, &mut v[mid..], &mut buf[mid..])?;
    let (mut i, mut j, mut k) = (0, mid, 0);
    while i < mid && j < n {
        let (x, y) = (vm.array(vm.root(root)).unwrap()[v[i]], vm.array(vm.root(root)).unwrap()[v[j]]);
        let c = if a.blk != NO_BLOCK {
            let r = vm.yield_block(a, &[x, y])?;
            let (x, y) = (vm.array(vm.root(root)).unwrap()[v[i]], vm.array(vm.root(root)).unwrap()[v[j]]);
            blk_ord(vm, r, x, y, a.top())?
        } else {
            compare(vm, x, y, a.top())?
        };
        if c == Ordering::Greater {
            buf[k] = v[j];
            j += 1;
        } else {
            buf[k] = v[i];
            i += 1;
        }
        k += 1;
    }
    buf[k..k + mid - i].copy_from_slice(&v[i..mid]);
    let k = k + mid - i;
    buf[k..k + n - j].copy_from_slice(&v[j..n]);
    v.copy_from_slice(&buf[..n]);
    Ok(())
}

/// Where the n-best loop reads its elements: the receiver Array, or an Integer range (lo, hi inclusive).
#[derive(Clone, Copy)]
enum Src {
    Array,
    Range(i64, i64),
}

fn src_get(vm: &Vm, a: &Args, s: Src, i: usize) -> Option<Value> {
    match s {
        Src::Array => vm.array(vm.recv(a)).and_then(|v| v.get(i).copied()),
        Src::Range(lo, hi) => {
            let x = lo.checked_add(i as i64)?;
            (x <= hi).then(|| Value::fixnum(x).unwrap())
        }
    }
}

/// A comparator block's result as an Ordering (nil and non-numbers raise).
fn blk_ord(vm: &mut Vm, r: Value, x: Value, y: Value, top: usize) -> Result<Ordering> {
    if r.is_fixnum() {
        return Ok(r.as_fixnum().cmp(&0));
    }
    if let Some(n) = vm.bignum_of(r) {
        return Ok(if n.neg { Ordering::Less } else { Ordering::Greater });
    }
    if let Some(f) = vm.float_of(r)
        && builtin_op(vm, ClassId::FLOAT, BinaryOp::Gt)
        && builtin_op(vm, ClassId::FLOAT, BinaryOp::Lt)
    {
        return Ok(f.partial_cmp(&0.0).unwrap_or(Ordering::Equal));
    }
    if r == Value::NIL {
        return err(ClassId::ARGUMENT_ERROR, crate::builtins::cmp_failed_msg(vm, x, y));
    }
    let zero = Value::fixnum(0).unwrap();
    vm.push_root(r);
    let greater = vm.send(r, intern(">"), &[zero], top);
    let r = vm.pop_root();
    if greater?.truthy() {
        return Ok(Ordering::Greater);
    }
    Ok(if vm.send(r, intern("<"), &[zero], top)?.truthy() { Ordering::Less } else { Ordering::Equal })
}

/// Compare two candidates (the keys when `by`): with the block as comparator, or by `<=>`.
fn nb_cmp(vm: &mut Vm, a: &Args, by: bool, x: Value, y: Value) -> Result<Ordering> {
    if !by && a.blk != NO_BLOCK {
        // The block may collect: the pair is read again for the message.
        let rx = vm.push_root(x);
        vm.push_root(y);
        let r = vm.yield_block(a, &[x, y]);
        let (y, x) = (vm.pop_root(), vm.pop_root());
        debug_assert_eq!(rx, vm.ec.roots.len());
        return blk_ord(vm, r?, x, y, a.top());
    }
    compare(vm, x, y, a.top())
}

/// The rooted buffer (root `r`) holds the candidates, `s` slots each (key, value when `by`).
fn nb_at(vm: &Vm, r: usize, i: usize) -> Value { vm.array(vm.root(r)).unwrap()[i] }

fn nb_msort(vm: &mut Vm, a: &Args, r: usize, by: bool, dir: i32, v: &mut [usize], buf: &mut [usize]) -> Result<()> {
    let n = v.len();
    if n < 2 {
        return Ok(());
    }
    let s = 1 + by as usize;
    let mid = n / 2;
    nb_msort(vm, a, r, by, dir, &mut v[..mid], &mut buf[..mid])?;
    nb_msort(vm, a, r, by, dir, &mut v[mid..], &mut buf[mid..])?;
    let (mut i, mut j, mut k) = (0, mid, 0);
    while i < mid && j < n {
        let (x, y) = (nb_at(vm, r, v[i] * s), nb_at(vm, r, v[j] * s));
        let mut c = nb_cmp(vm, a, by, x, y)?;
        if dir < 0 {
            c = c.reverse();
        }
        if c == Ordering::Greater {
            buf[k] = v[j];
            j += 1;
        } else {
            buf[k] = v[i];
            i += 1;
        }
        k += 1;
    }
    buf[k..k + mid - i].copy_from_slice(&v[i..mid]);
    let k = k + mid - i;
    buf[k..k + n - j].copy_from_slice(&v[j..n]);
    v.copy_from_slice(&buf[..n]);
    Ok(())
}

/// Sort the buffer's candidates (smallest first; largest first when `dir` < 0) and keep `n`.
fn nb_trim(vm: &mut Vm, a: &Args, r: usize, by: bool, dir: i32, n: usize) -> Result<()> {
    let s = 1 + by as usize;
    let cnt = vm.array(vm.root(r)).unwrap().len() / s;
    let mut order: Vec<usize> = (0..cnt).collect();
    let mut tmp = vec![0; cnt];
    nb_msort(vm, a, r, by, dir, &mut order, &mut tmp)?;
    let sorted: Vec<Value> = {
        let src = vm.array(vm.root(r)).unwrap();
        order.iter().take(n).flat_map(|&i| (0..s).map(move |k| (i, k))).map(|(i, k)| src[i * s + k]).collect()
    };
    let buf = vm.root(r);
    vm.with_array(buf, |b| b.set(sorted));
    Ok(())
}

/// CRuby's nmin_filter (enum.c): quickselect the buffer down to its n best.  The last pivot becomes
/// the `limit` (root `rl`) that rejects later candidates.  Same steps as CRuby's: the order among ties depends on them.
fn nb_filter(vm: &mut Vm, a: &Args, r: usize, rl: usize, by: bool, rev: bool, n: usize) -> Result<()> {
    let s = 1 + by as usize;
    let curlen = vm.array(vm.root(r)).unwrap().len() / s;
    if curlen <= n {
        return Ok(());
    }
    let n = n as i64;
    let swap = |vm: &mut Vm, i: i64, j: i64| {
        let b = vm.root(r);
        vm.with_array(b, |v| (0..s).for_each(|k| v.swap(i as usize * s + k, j as usize * s + k)));
    };
    let (mut left, mut right) = (0i64, curlen as i64 - 1);
    let store_index = loop {
        let pivot_index = right;
        swap(vm, left + (right - left) / 2, right);
        let mut num_pivots = 1;
        let mut store = left;
        let mut i = left;
        while i <= right - num_pivots {
            let (x, y) = (nb_at(vm, r, i as usize * s), nb_at(vm, r, pivot_index as usize * s));
            let mut c = nb_cmp(vm, a, by, x, y)?;
            if rev {
                c = c.reverse();
            }
            if c == Ordering::Equal {
                swap(vm, i, right - num_pivots);
                num_pivots += 1;
                continue;
            }
            if c == Ordering::Less {
                swap(vm, i, store);
                store += 1;
            }
            i += 1;
        }
        let mut j = store;
        let mut i = right;
        while right - num_pivots < i && i > j {
            swap(vm, j, i);
            j += 1;
            i -= 1;
        }
        if store <= n && n <= store + num_pivots {
            break store;
        }
        if n < store {
            right = store - 1;
        } else {
            left = store + num_pivots;
        }
    };
    let limit = nb_at(vm, r, store_index as usize * s);
    let lb = vm.root(rl);
    vm.with_array(lb, |b| {
        b.clear();
        b.push(limit);
    });
    let buf = vm.root(r);
    vm.with_array(buf, |b| b.truncate(n as usize * s));
    Ok(())
}

/// The n best of a source, as CRuby's rb_nmin_run: candidates collect in a rooted Array (root `r`),
/// and once 4n are there they are filtered down to n.
fn nb_loop(vm: &mut Vm, a: &Args, src: Src, n: usize, rev: bool, by: bool, r: usize, rl: usize) -> Result<()> {
    let s = 1 + by as usize;
    let bufmax = n.saturating_mul(4);
    let (mut curlen, mut has_limit) = (0, false);
    let mut i = 0;
    while let Some(x) = src_get(vm, a, src, i) {
        i += 1;
        let key = if by { vm.yield_block(a, &[x])? } else { x };
        // the block ran: read the element again; the key goes into the buffer before any further call
        let Some(x) = src_get(vm, a, src, i - 1) else { break };
        let buf = vm.root(r);
        vm.with_array(buf, |b| {
            if by {
                b.push(key);
            }
            b.push(x);
        });
        if has_limit {
            let len = vm.array(vm.root(r)).unwrap().len();
            let (cx, lim) = (nb_at(vm, r, len - s), vm.array(vm.root(rl)).unwrap()[0]);
            let mut c = nb_cmp(vm, a, by, cx, lim)?;
            if rev {
                c = c.reverse();
            }
            if c != Ordering::Less {
                let buf = vm.root(r);
                vm.with_array(buf, |b| b.truncate(len - s));
                continue;
            }
        }
        curlen += 1;
        if curlen == bufmax {
            nb_filter(vm, a, r, rl, by, rev, n)?;
            (curlen, has_limit) = (n, true);
        }
    }
    nb_filter(vm, a, r, rl, by, rev, n)?;
    nb_trim(vm, a, r, by, 1, n)
}

fn nbest(vm: &mut Vm, a: &Args, src: Src, n: i64, dir: i32, by: bool) -> Result {
    if n < 0 {
        return err(ClassId::ARGUMENT_ERROR, format!("negative size ({n})"));
    }
    if n == 0 {
        return Ok(vm.new_array(vec![]));
    }
    if i64::MAX / 4 / (1 + by as i64) < n {
        return err(ClassId::ARGUMENT_ERROR, "too big size");
    }
    let buf = vm.new_array(vec![]);
    let r = vm.push_root(buf);
    let lim = vm.new_array(vec![]);
    let rl = vm.push_root(lim);
    let res = nb_loop(vm, a, src, n as usize, dir < 0, by, r, rl);
    vm.pop_root();
    let buf = vm.pop_root();
    res?;
    let s = 1 + by as usize;
    let mut out: Vec<Value> = vm.array(buf).unwrap().iter().skip(s - 1).step_by(s).copied().collect();
    if dir < 0 {
        out.reverse();
    }
    Ok(vm.new_array(out))
}

/// The pieces of a Range of Strings (both ends Strings), or None for any other Range.
fn string_range(vm: &mut Vm, b: Value, e: Value, excl: bool, top: usize) -> Result<Option<crate::strings::Upto>> {
    let (x, y) = match (b.kind(), e.kind()) {
        (Kind::Symbol(x), Kind::Symbol(y)) => (crate::builtins::sym_own(x), crate::builtins::sym_own(y)),
        _ if vm.str(b).is_some() && vm.str(e).is_some() => (own(vm, b), own(vm, e)),
        _ => return Ok(None),
    };
    crate::strings::str_upto(vm, x.str(), y.str(), excl, top).map(Some)
}

/// A piece of a Symbol Range is a Symbol (the Range of its names, `to_sym`'d).
fn range_piece(vm: &mut Vm, symbols: bool, p: Vec<u8>, e: Enc) -> Value {
    if !symbols {
        return vm.new_str(p, e);
    }
    Value::symbol(match std::str::from_utf8(&p) {
        Ok(s) if s.is_ascii() || e == Enc::UTF8 => intern(s),
        _ => crate::insn::intern_raw(&p, e),
    })
}

/// One step of Kahan-Babuska summation, the same branches as `__sum_step` in late.rb.
fn kahan_add(f: &mut f64, c: &mut f64, x: f64) {
    if x.is_nan() {
        if !f.is_nan() {
            *f = x;
        }
    } else if x.is_infinite() {
        if !f.is_nan() {
            *f = if f.is_infinite() && *f != x { f64::NAN } else { x };
        }
    } else if !f.is_nan() && !f.is_infinite() {
        let t = *f + x;
        *c += if f.abs() >= x.abs() { (*f - t) + x } else { (x - t) + *f };
        *f = t;
    }
}

/// Enumerable#sum's native prefix (late.rb) for an Array whose (block) values are all Integers / Floats and init is a fixnum / Float.
/// The sum if it gets through, `nil` if init is neither, else `[state, consumed, first other value, c, float mode?]` for late.rb to carry on.
fn sum_head(vm: &mut Vm, a: Args) -> Result {
    let init = vm.arg(&a, 0);
    let (mut acc, mut f, mut c, mut float_mode) = (0i64, 0.0f64, 0.0f64, false);
    if init.is_fixnum() {
        acc = init.as_fixnum();
    } else if let Some(d) = vm.float_of(init) {
        (f, float_mode) = (d, true);
    } else {
        return Ok(Value::NIL);
    }
    let mut i = 0;
    while let Some(&x) = vm.array(vm.recv(&a)).unwrap().get(i) {
        let y = if a.blk == NO_BLOCK { x } else { vm.yield_block(&a, &[x])? };
        i += 1;
        if !float_mode {
            if y.is_fixnum() {
                if let Some(s) = acc.checked_add(y.as_fixnum()).filter(|s| Value::fixnum(*s).is_some()) {
                    acc = s;
                    continue;
                }
            } else if let Some(d) = vm.float_of(y) {
                (f, c, float_mode) = (acc as f64, 0.0, true);
                kahan_add(&mut f, &mut c, d);
                continue;
            }
        } else if let Some(d) = vm.num_of(y) {
            kahan_add(&mut f, &mut c, d);
            continue;
        }
        let ry = vm.push_root(y);
        let st = if float_mode { vm.new_float(f) } else { Value::fixnum(acc).unwrap() };
        let rs = vm.push_root(st);
        let cv = vm.new_float(c);
        let rc = vm.push_root(cv);
        let out = vm.new_array(vec![vm.root(rs), Value::fixnum(i as i64).unwrap(), vm.root(ry), vm.root(rc), Value::bool(float_mode)]);
        vm.pop_root();
        vm.pop_root();
        vm.pop_root();
        return Ok(out);
    }
    // An empty Array answers init itself (a Float init of -0.0 stays -0.0, as `f + c` would make it 0.0)
    Ok(if i == 0 { init } else if float_mode { vm.new_float(f + c) } else { Value::fixnum(acc).unwrap() })
}

/// Is `b` the start of a Range that goes from one element to the next by `succ`: no number, String or
/// Symbol, for which there are faster ways (a String without an end has none)?
fn by_succ(vm: &mut Vm, b: Value, e: Value, top: usize) -> Result<bool> {
    let other = b.is_object() && !vm.is_integer(b) && vm.float_of(b).is_none() && (vm.str(b).is_none() || e == Value::NIL);
    Ok(other && vm.responds_to(b, intern("succ"), top)?)
}

/// Calls `f` with each element of the Range at `at` in `roots`, by `succ` and `<=>`, until it gives false.
fn walk(vm: &mut Vm, at: usize, top: usize, mut f: impl FnMut(&mut Vm, Value) -> Result<bool>) -> Result<()> {
    let (b, _, excl) = range_parts(vm, vm.root(at));
    let x = vm.push_root(b);
    let r = loop {
        let e = range_parts(vm, vm.root(at)).1;
        // (as CRuby's r_less: no order is the end)
        let c = if e == Value::NIL { Some(Ordering::Less) } else {
            match compare_or_none(vm, vm.root(x), e, top) {
                Ok(c) => c,
                Err(e) => break Err(e),
            }
        };
        if !(c == Some(Ordering::Less) || c == Some(Ordering::Equal) && !excl) {
            break Ok(());
        }
        match f(vm, vm.root(x)) {
            Ok(true) if c == Some(Ordering::Less) => {}
            Ok(_) => break Ok(()),
            Err(e) => break Err(e),
        }
        match vm.send(vm.root(x), intern("succ"), &[], top) {
            Ok(n) => vm.ec.roots[x] = n,
            Err(e) => break Err(e),
        }
    };
    vm.ec.roots.truncate(x);
    r
}

/// The first `n` (all: None) elements of the receiver, a Range by `succ`, as an Array.
fn walked(vm: &mut Vm, a: &Args, n: Option<usize>) -> Result {
    let at = vm.push_root(vm.recv(a));
    let arr = vm.new_array(vec![]);
    let to = vm.push_root(arr);
    let mut left = n.unwrap_or(usize::MAX);
    let r = if left == 0 { Ok(()) } else {
        walk(vm, at, a.top(), |vm, x| {
            vm.heap.array_push(vm.root(to), x);
            left -= 1;
            Ok(left > 0)
        })
    };
    let arr = vm.root(to);
    vm.ec.roots.truncate(at);
    r.map(|()| arr)
}

/// The method of `a` sent to the Array `arr` of the elements.
fn on_array(vm: &mut Vm, a: &Args, name: &str, arr: Value) -> Result {
    let r = vm.push_root(arr);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(a, i)).collect();
    let res = vm.send_kw(vm.root(r), intern(name), &args, a.blk, a.kw, a.top());
    vm.pop_root();
    res
}

/// For a Range of Strings or of objects with `succ`: the same method sent to the Array of its elements (None for any other Range).
fn via_array(vm: &mut Vm, a: &Args, name: &str) -> Result<Option<Value>> {
    let (b, e, excl) = range_parts(vm, vm.recv(a));
    let Some(u) = string_range(vm, b, e, excl, a.top())? else {
        let first = name == "first";
        if first && a.argc == 0 || !first && e == Value::NIL || !by_succ(vm, b, e, a.top())? {
            return Ok(None);
        }
        let n = if first { usize::try_from(num2long(vm, a, 0)?).ok() } else { None };
        if first && n.is_none() {
            return err(ClassId::ARGUMENT_ERROR, "negative array size (or size too big)");
        }
        let arr = walked(vm, a, n)?;
        return on_array(vm, a, name, arr).map(Some);
    };
    // (`first(n)` makes no more than it gives)
    let (pieces, en) = if name == "first" && a.argc == 1 && vm.arg(a, 0).is_fixnum() && vm.arg(a, 0).as_fixnum() >= 0 {
        let en = u.enc;
        (u.take(vm.arg(a, 0).as_fixnum() as usize).collect(), en)
    } else {
        all_pieces(u)?
    };
    let arr = strings_array(vm, pieces, en, b);
    on_array(vm, a, name, arr).map(Some)
}

/// All the pieces of a Range, if they are not too many.
fn all_pieces(u: crate::strings::Upto) -> Result<(Vec<Vec<u8>>, Enc)> {
    const MAX: usize = 1 << 24;
    let e = u.enc;
    let v: Vec<Vec<u8>> = u.take(MAX).collect();
    if v.len() == MAX { err(ClassId::ARGUMENT_ERROR, "array size too big") } else { Ok((v, e)) }
}

/// An Array of new Strings (each allocated while the Array is rooted).
fn strings_array(vm: &mut Vm, pieces: Vec<Vec<u8>>, e: Enc, b: Value) -> Value {
    let symbols = matches!(b.kind(), Kind::Symbol(_));
    let out = vm.new_array(Vec::new());
    let r = vm.push_root(out);
    for p in pieces {
        let x = range_piece(vm, symbols, p, e);
        vm.with_array(vm.root(r), |o| o.push(x));
    }
    vm.pop_root()
}

/// Range#min / #max: endless and beginless ranges raise as CRuby's do; a block or n iterates the Integers.
fn range_minmax(vm: &mut Vm, a: &Args, is_max: bool) -> Result {
    let (b, e, excl) = range_parts(vm, vm.recv(a));
    let has_blk = a.blk != NO_BLOCK;
    let top = a.top();
    let generic = if is_max {
        if e == Value::NIL {
            return err(ClassId::RANGE_ERROR, "cannot get the maximum of endless range");
        }
        let g = has_blk || (excl && !(e.is_fixnum() || vm.float_of(e).is_some()));
        if g && has_blk && b == Value::NIL {
            return err(ClassId::RANGE_ERROR, "cannot get the maximum of beginless range with custom comparison method");
        }
        g
    } else {
        if b == Value::NIL {
            return err(ClassId::RANGE_ERROR, "cannot get the minimum of beginless range");
        }
        if has_blk && e == Value::NIL {
            return err(ClassId::RANGE_ERROR, "cannot get the minimum of endless range with custom comparison method");
        }
        if !has_blk && a.argc > 0 {
            let n = vm.arg(a, 0);
            let recv = vm.recv(a);
            return vm.send(recv, intern("first"), &[n], top);
        }
        has_blk
    };
    if !has_blk && a.argc > 0 && let Some(u) = string_range(vm, b, e, excl, top)? {
        let (pieces, en) = all_pieces(u)?;
        let n = num2long(vm, a, 0)?;
        if n < 0 {
            return err(ClassId::ARGUMENT_ERROR, "negative array size (or size too big)");
        }
        let mut v = pieces;
        if is_max { v.reverse(); }
        v.truncate(n as usize);
        return Ok(strings_array(vm, v, en, range_parts(vm, vm.recv(a)).0));
    }
    if (generic || a.argc > 0) && by_succ(vm, b, e, top)? {
        let arr = walked(vm, a, None)?;
        return on_array(vm, a, if is_max { "max" } else { "min" }, arr);
    }
    let (b, e, _) = range_parts(vm, vm.recv(a));
    if is_max && !has_blk && let Some((from, Some(last))) = crate::bignum::big_range(vm, b, e, excl) && vm.is_integer(e) {
        if a.argc == 0 {
            return Ok(if last.cmp(&from).is_lt() { Value::NIL } else { vm.new_integer(last) });
        }
        let n = num2long(vm, a, 0)?;
        if n < 0 {
            return err(ClassId::ARGUMENT_ERROR, "negative array size (or size too big)");
        }
        return crate::bignum::range_take_last(vm, from, last, n as u64);
    }
    if !generic && is_max && a.argc > 0 {
        // max(n) is the first n of #reverse_each (no block)
        let n = num2long(vm, a, 0)?;
        if n < 0 {
            return err(ClassId::ARGUMENT_ERROR, "negative array size (or size too big)");
        }
        let (b, e, excl) = range_parts(vm, vm.recv(a));
        if !((b.is_fixnum() || b == Value::NIL) && e.is_fixnum()) {
            return err(ClassId::TYPE_ERROR, format!("can't iterate from {}", class_label(vm, b)));
        }
        let hi = e.as_fixnum() - excl as i64;
        let cnt = if b == Value::NIL { n } else { (hi - b.as_fixnum() + 1).clamp(0, n) };
        if cnt >= MAX_ALLOC_ELEMS {
            return err(ClassId::ARGUMENT_ERROR, "array size too big");
        }
        if cnt > 0 && Value::fixnum(hi - cnt + 1).is_none() {
            use crate::bigint::BigInt;
            return crate::bignum::range_take_last(vm, BigInt::from_i64(hi - cnt + 1), BigInt::from_i64(hi), cnt as u64);
        }
        let v = (0..cnt).map(|k| Value::fixnum(hi - k).unwrap()).collect();
        return Ok(vm.new_array(v));
    }
    if !generic {
        if !is_max {
            let c = if e == Value::NIL { Ordering::Less } else { compare(vm, b, e, top)? };
            // `<=>` may have collected: the ends are read again.
            let b = range_parts(vm, vm.recv(a)).0;
            return Ok(if c == Ordering::Greater || (c == Ordering::Equal && excl) { Value::NIL } else { b });
        }
        let c = if b == Value::NIL { Ordering::Less } else { compare(vm, b, e, top)? };
        let (b, e, _) = range_parts(vm, vm.recv(a));
        if c == Ordering::Greater {
            return Ok(Value::NIL);
        }
        if !excl {
            return Ok(e);
        }
        if !e.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "cannot exclude non Integer end value");
        }
        if c == Ordering::Equal {
            return Ok(Value::NIL);
        }
        if b != Value::NIL && !b.is_fixnum() {
            return err(ClassId::TYPE_ERROR, "cannot exclude end value with non Integer begin value");
        }
        return Ok(Value::fixnum(e.as_fixnum() - 1).unwrap());
    }
    // A Bignum end: the walk (2**62 blocks) ends only by `break`, so the last Fixnum stands for it.
    let big_end = vm.bignum_of(e).filter(|_| b.is_fixnum()).map(|x| !x.neg);
    if !(b.is_fixnum() && (e.is_fixnum() || big_end.is_some())) {
        return err(ClassId::TYPE_ERROR, format!("can't iterate from {}", class_label(vm, b)));
    }
    let hi = match big_end {
        Some(true) => Value::FIXNUM_MAX,
        Some(false) => i64::MIN,
        None => e.as_fixnum() - excl as i64,
    };
    let lo = b.as_fixnum();
    if a.argc > 0 {
        let n = int(vm, vm.arg(a, 0))?;
        return nbest(vm, a, Src::Range(lo, hi), n, if is_max { -1 } else { 1 }, false);
    }
    if lo > hi {
        return Ok(Value::NIL);
    }
    let mut best = lo;
    for x in lo + 1..=hi {
        let (xv, bv) = (Value::fixnum(x).unwrap(), Value::fixnum(best).unwrap());
        let r = vm.yield_block(a, &[xv, bv])?;
        let o = blk_ord(vm, r, xv, bv, a.top())?;
        if o == if is_max { Ordering::Greater } else { Ordering::Less } {
            best = x;
        }
    }
    Ok(Value::fixnum(best).unwrap())
}

/// The Enumerator of `name` without a block, whose size is the receiver's.
fn sized_enumerator(vm: &mut Vm, a: &Args, name: &str) -> Result { crate::builtins::enumerator(vm, a, name, Value::symbol(intern("size"))) }

fn need_block(a: &Args, name: &str) -> Result<()> {
    if a.blk == NO_BLOCK {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("{name} without a block returns an Enumerator, which is not implemented"));
    }
    Ok(())
}

/// The class name of `v` (CRuby's rb_obj_classname: "NilClass" for nil), as "can't iterate from" shows it.
fn class_label(vm: &Vm, v: Value) -> String { vm.class_name(vm.real_class(vm.class_of(v))).to_string() }

/// (begin, end, exclusive) of the receiver, a Range.
fn range_parts(vm: &Vm, v: Value) -> (Value, Value, bool) {
    vm.heap.range(v).expect("not a Range")
}

/// `r == o` (endpoints by `==`) or `r.eql?(o)` (by `eql?`); both are Ranges.  The endpoints are re-read after each call.
pub(crate) fn range_same(vm: &mut Vm, r: Value, o: Value, top: usize, strict: bool) -> Result<Value> {
    let (rr, ro) = (vm.push_root(r), vm.push_root(o));
    let mut result = Ok(range_parts(vm, r).2 == range_parts(vm, o).2);
    for side in 0..2 {
        if !matches!(result, Ok(true)) {
            break;
        }
        let (p, q) = (range_parts(vm, vm.root(rr)), range_parts(vm, vm.root(ro)));
        let (x, y) = if side == 0 { (p.0, q.0) } else { (p.1, q.1) };
        result = if strict { vm.key_eql(x, y, top) } else { equal(vm, x, y, top) };
    }
    vm.ec.roots.truncate(rr);
    result.map(Value::bool)
}

/// range_init: `b <=> e` must not be nil (its sign is not asked).  The caller reads the ends again.
pub(crate) fn check_range_ends(vm: &mut Vm, b: Value, e: Value, top: usize) -> Result<()> {
    if vm.send(b, crate::insn::CMP, &[e], top)? == Value::NIL { err(ClassId::ARGUMENT_ERROR, "bad value for range") } else { Ok(()) }
}

fn range(vm: &mut Vm) {
    let class = ClassId::RANGE;
    let meta = vm.classes[class.0 as usize].meta.unwrap();
    vm.def(meta, "new", -1, |vm, a| {
        if !(2..=3).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 2..3)", a.argc));
        }
        let excl = a.argc == 3 && vm.arg(&a, 2).truthy();
        let (b, e) = (vm.arg(&a, 0), vm.arg(&a, 1));
        // range_init: `b <=> e` must not be nil (unless one is nil or both are fixnums).
        if !(b.both_fixnum(e) || b == Value::NIL || e == Value::NIL) {
            check_range_ends(vm, b, e, a.top())?;
        }
        let (b, e) = (vm.arg(&a, 0), vm.arg(&a, 1));
        // A subclass (`class PR < Range`) makes instances of itself.
        let class = if let Kind::Class(c) = vm.recv(&a).kind() { c } else { ClassId::RANGE };
        Ok(vm.new_range(class, b, e, excl))
    });
    let first: Builtin = |vm, a| {
        if range_parts(vm, vm.recv(&a)).0 == Value::NIL {
            return err(ClassId::RANGE_ERROR, "cannot get the first element of beginless range");
        }
        if a.argc > 1 {
            return wrong_args(a.argc, "1");
        }
        if let Some(r) = via_array(vm, &a, "first")? {
            return Ok(r);
        }
        if a.argc == 1 {
            let n = num2long(vm, &a, 0)?;
            if n < 0 {
                return err(ClassId::ARGUMENT_ERROR, "negative array size (or size too big)");
            }
            let (b, e, excl) = range_parts(vm, vm.recv(&a));
            if let Some((from, last)) = crate::bignum::big_range(vm, b, e, excl) {
                return crate::bignum::range_take(vm, from, last, Some(n as u64));
            }
            if let (true, Some(hi)) = (b.is_fixnum(), vm.range_hi(e, excl)) {
                // only the first n: a huge range must not be materialized
                let hi = hi.unwrap_or(i64::MAX);
                let cnt = hi.saturating_sub(b.as_fixnum()).saturating_add(1).clamp(0, n);
                if cnt >= MAX_ALLOC_ELEMS {
                    return err(ClassId::ARGUMENT_ERROR, "array size too big");
                }
                // past the fixnums: the Bignum path
                if cnt > 0 && Value::fixnum(b.as_fixnum() + (cnt - 1)).is_none() {
                    let from = crate::bigint::BigInt::from_i64(b.as_fixnum());
                    let last = crate::bigint::BigInt::from_i64(b.as_fixnum() + (cnt - 1));
                    return crate::bignum::range_take(vm, from, Some(last), Some(n as u64));
                }
                let v = (0..cnt).map(|k| Value::fixnum(b.as_fixnum() + k).unwrap()).collect();
                return Ok(vm.new_array(v));
            }
            let all = vm.range_to_vec(vm.recv(&a))?;
            return Ok(vm.new_array(all.into_iter().take(n as usize).collect()));
        }
        Ok(range_parts(vm, vm.recv(&a)).0)
    };
    vm.def(class, "first", -1, first);
    vm.def(class, "begin", 0, |vm, a| Ok(range_parts(vm, vm.recv(&a)).0));
    vm.def(class, "end", 0, |vm, a| Ok(range_parts(vm, vm.recv(&a)).1));
    vm.def(class, "last", -1, |vm, a| {
        if range_parts(vm, vm.recv(&a)).1 == Value::NIL {
            return err(ClassId::RANGE_ERROR, "cannot get the last element of endless range");
        }
        if a.argc > 1 {
            return wrong_args(a.argc, "1");
        }
        if a.argc == 1 {
            let (b, e, excl) = range_parts(vm, vm.recv(&a));
            // an Integer range: the empty one is [] before the size is checked (rb_int_range_last)
            let int_range = (b.is_fixnum() || b == Value::NIL) && e.is_fixnum();
            if int_range && b != Value::NIL && e.as_fixnum() - excl as i64 - b.as_fixnum() + 1 <= 0 {
                return Ok(vm.new_array(vec![]));
            }
            if let Some(r) = via_array(vm, &a, "last")? {
                return Ok(r);
            }
            let n = num2long(vm, &a, 0)?;
            if n < 0 {
                return err(ClassId::ARGUMENT_ERROR, "negative array size");
            }
            let (b, e, excl) = range_parts(vm, vm.recv(&a));
            // beginless: the n numbers up to the end (past the fixnums too)
            if b == Value::NIL && vm.is_integer(e) {
                let hi = vm.big_of(e).unwrap().sub(&crate::bigint::BigInt::from_i64(excl as i64));
                let lo = hi.sub(&crate::bigint::BigInt::from_i64(n)).add(&crate::bigint::BigInt::from_i64(1));
                return crate::bignum::range_take(vm, lo, Some(hi), None);
            }
            if int_range {
                let hi = e.as_fixnum() - excl as i64;
                let cnt = if b == Value::NIL { n } else { (hi - b.as_fixnum() + 1).clamp(0, n) };
                if cnt >= MAX_ALLOC_ELEMS {
                    return err(ClassId::ARGUMENT_ERROR, "array size too big");
                }
                let v = (0..cnt).map(|k| Value::fixnum(hi - cnt + 1 + k).unwrap()).collect();
                return Ok(vm.new_array(v));
            }
            if let Some((from, Some(last))) = crate::bignum::big_range(vm, b, e, excl) {
                let r = crate::bignum::range_take_last(vm, from, last, n as u64)?;
                vm.with_array(r, |o| o.reverse());
                return Ok(r);
            }
            let all = vm.range_to_vec(vm.recv(&a))?;
            return Ok(vm.new_array(all[all.len().saturating_sub(n as usize)..].to_vec()));
        }
        Ok(range_parts(vm, vm.recv(&a)).1)
    });
    vm.def(class, "min", -1, |vm, a| range_minmax(vm, &a, false));
    vm.def(class, "max", -1, |vm, a| range_minmax(vm, &a, true));
    vm.def(class, "exclude_end?", 0, |vm, a| Ok(Value::bool(range_parts(vm, vm.recv(&a)).2)));
    vm.def(class, "each", 0, |vm, a| {
        if a.blk == NO_BLOCK { return sized_enumerator(vm, &a, "each"); }
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        if let Some(pieces) = string_range(vm, b, e, excl, a.top())? {
            let en = pieces.enc;
            let symbols = matches!(b.kind(), Kind::Symbol(_));
            for p in pieces {
                let x = range_piece(vm, symbols, p, en);
                vm.yield_block(&a, &[x])?;
            }
            return Ok(vm.recv(&a));
        }
        if let Some((from, last)) = crate::bignum::big_range(vm, b, e, excl) {
            return crate::bignum::range_each(vm, &a, from, last);
        }
        let hi = vm.range_hi(e, excl).filter(|_| b.is_fixnum());
        let Some(hi) = hi else {
            if by_succ(vm, b, e, a.top())? {
                let at = vm.push_root(vm.recv(&a));
                let r = walk(vm, at, a.top(), |vm, x| vm.yield_block(&a, &[x]).map(|_| true));
                vm.ec.roots.truncate(at);
                return r.map(|()| vm.recv(&a));
            }
            let b = range_parts(vm, vm.recv(&a)).0;
            return err(ClassId::TYPE_ERROR, format!("can't iterate from {}", class_label(vm, b)));
        };
        let mut i = b.as_fixnum();
        if let Some(mut c) = vm.block_call(&a) {
            while hi.is_none_or(|h| i <= h) {
                let x = Value::fixnum(i).unwrap_or_else(|| vm.new_integer_i128(i as i128));
                vm.block_yield(&mut c, &a, x)?;
                i += 1;
            }
            return Ok(vm.recv(&a));
        }
        loop {
            if hi.is_some_and(|h| i > h) {
                break;
            }
            let x = Value::fixnum(i).unwrap_or_else(|| vm.new_integer_i128(i as i128));
            vm.yield_block(&a, &[x])?;
            i += 1;
        }
        Ok(vm.recv(&a))
    });
    vm.def(class, "reverse_each", 0, |vm, a| {
        if a.blk == NO_BLOCK { return sized_enumerator(vm, &a, "reverse_each"); }
        if let Some(r) = via_array(vm, &a, "reverse_each")? {
            return Ok(r);
        }
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        if e == Value::NIL {
            return err(ClassId::TYPE_ERROR, "can't iterate from NilClass");
        }
        if e.is_fixnum() && (b.is_fixnum() || b == Value::NIL) {
            // lazily: a beginless range goes down until the block breaks
            let mut i = e.as_fixnum() - excl as i64;
            while b == Value::NIL || i >= b.as_fixnum() {
                let Some(x) = Value::fixnum(i) else { return err(ClassId::NOT_IMPLEMENTED_ERROR, "Bignum is not implemented") };
                vm.yield_block(&a, &[x])?;
                i -= 1;
            }
            return Ok(vm.recv(&a));
        }
        let all = vm.range_to_vec(vm.recv(&a))?;
        for x in all.into_iter().rev() {
            vm.yield_block(&a, &[x])?;
        }
        Ok(vm.recv(&a))
    });
    vm.def(class, "step", 1, |vm, a| {
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        // Without a block: an ArithmeticSequence for numbers, else an Enumerator (enumx.rb decides).
        if a.blk == NO_BLOCK && (b != Value::NIL || e != Value::NIL) {
            return crate::builtins::aseq(vm, &a, "step");
        }
        if b == Value::NIL {
            return if a.blk != NO_BLOCK {
                err(ClassId::ARGUMENT_ERROR, "#step iteration for beginless ranges is meaningless")
            } else if e == Value::NIL {
                err(ClassId::ARGUMENT_ERROR, "#step for non-numeric beginless ranges is meaningless")
            } else {
                err(ClassId::TYPE_ERROR, "nil can't be coerced into Integer")
            };
        }
        let st = vm.arg(&a, 0);
        let fl = |v: Value| vm.float_of(v).is_some();
        if fl(b) || fl(e) || fl(st) {
            // Float stepping (ruby_float_step): the values are Floats
            let (Some(bf), Some(sf)) = (vm.num_of(b), vm.num_of(st)) else { return err(ClassId::TYPE_ERROR, "step: not a number (not implemented)") };
            let ef = if e == Value::NIL { if sf < 0.0 { f64::NEG_INFINITY } else { f64::INFINITY } } else {
                let Some(x) = vm.num_of(e) else { return err(ClassId::TYPE_ERROR, "step: not a number (not implemented)") };
                x
            };
            if sf == 0.0 {
                return err(ClassId::ARGUMENT_ERROR, "step can't be 0");
            }
            if a.blk == NO_BLOCK { return crate::builtins::aseq(vm, &a, "step"); }
            let n = crate::float::float_step_size(bf, ef, sf, excl);
            let mut k = 0.0;
            while k < n {
                let mut d = k * sf + bf;
                if if sf >= 0.0 { ef < d } else { d < ef } {
                    d = ef;
                }
                let x = vm.new_float(d);
                vm.yield_block(&a, &[x])?;
                k += 1.0;
            }
            return Ok(vm.recv(&a));
        }
        if !b.is_fixnum() && vm.bignum_of(b).is_none() && a.blk != NO_BLOCK {
            // Strings and any object with `+` / `<=>`: late.rb
            return vm.call_own(ClassId::RANGE, "__step_generic", a);
        }
        if !vm.is_integer(st) {
            return crate::builtins::coerce_failed(vm, &a, "Integer");
        }
        let step = int(vm, st)?;
        if step == 0 {
            return err(ClassId::ARGUMENT_ERROR, "step can't be 0");
        }
        if a.blk == NO_BLOCK { return crate::builtins::aseq(vm, &a, "step"); }
        if step < 0 {
            return Ok(vm.recv(&a));
        }
        // an endless range steps until the block breaks
        let (mut i, end) = (int(vm, b)?, if e == Value::NIL { None } else { Some(int(vm, e)?) });
        while end.is_none_or(|e| i < e || (!excl && i == e)) {
            let Some(x) = Value::fixnum(i) else { return err(ClassId::NOT_IMPLEMENTED_ERROR, "Bignum is not implemented") };
            vm.yield_block(&a, &[x])?;
            i = i.saturating_add(step);
        }
        Ok(vm.recv(&a))
    });
    let to_a: Builtin = |vm, a| {
        let b = range_parts(vm, vm.recv(&a)).0;
        if b == Value::NIL {
            return err(ClassId::TYPE_ERROR, "can't iterate from NilClass");
        }
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        if let Some(u) = string_range(vm, b, e, excl, a.top())? {
            let (pieces, en) = all_pieces(u)?;
            return Ok(strings_array(vm, pieces, en, b));
        }
        if let Some((from, last)) = crate::bignum::big_range(vm, b, e, excl) {
            return crate::bignum::range_take(vm, from, last, None);
        }
        if e != Value::NIL && by_succ(vm, b, e, a.top())? {
            return walked(vm, &a, None);
        }
        let all = vm.range_to_a(vm.recv(&a))?;
        Ok(vm.new_array(all))
    };
    vm.def(class, "to_a", 0, to_a);
    vm.def(class, "entries", 0, to_a);
    let size: Builtin = |vm, a| {
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        if let Some((from, last)) = crate::bignum::big_range(vm, b, e, excl) {
            return Ok(match last {
                Some(l) => vm.new_integer(crate::bignum::range_count(&from, &l)),
                None => vm.new_float(f64::INFINITY),
            });
        }
        if b.is_fixnum() {
            return match vm.range_hi(e, excl) {
                Some(None) => Ok(vm.new_float(f64::INFINITY)),
                Some(Some(h)) => Ok(vm.new_integer_i128((h as i128 - b.as_fixnum() as i128 + 1).max(0))),
                None => Ok(Value::NIL),
            };
        }
        if b == Value::NIL || vm.float_of(b).is_some() {
            return err(ClassId::TYPE_ERROR, format!("can't iterate from {}", class_label(vm, b)));
        }
        Ok(Value::NIL)
    };
    vm.def(class, "size", 0, size);
    vm.def(class, "minmax", 0, |vm, a| {
        if a.blk != NO_BLOCK && range_parts(vm, vm.recv(&a)).0 == Value::NIL {
            return err(ClassId::TYPE_ERROR, "can't iterate from NilClass");
        }
        // CRuby builds [min, max] in C argument order: max is computed first (it shows in which error comes first)
        let max_first = a.blk == NO_BLOCK;
        let x = range_minmax(vm, &a, max_first)?;
        vm.push_root(x);
        let y = range_minmax(vm, &a, !max_first);
        let x = vm.pop_root();
        let y = y?;
        Ok(vm.new_array(if max_first { vec![y, x] } else { vec![x, y] }))
    });
    // rb_equal's pointer test: the user's `equal?` is not asked.
    vm.def(ClassId::BASIC_OBJECT, "__same?", 1, |vm, a| Ok(Value::bool(vm.recv(&a) == vm.arg(&a, 0))));
    vm.def(class, "count", -1, |vm, a| {
        if let Some(r) = via_array(vm, &a, "count")? {
            return Ok(r);
        }
        if a.argc == 0 && a.blk == NO_BLOCK {
            let (b, e, excl) = range_parts(vm, vm.recv(&a));
            if b.is_fixnum() && e.is_fixnum() {
                return Ok(vm.new_integer_i128((e.as_fixnum() as i128 - b.as_fixnum() as i128 + 1 - excl as i128).max(0)));
            }
            if let Some((from, Some(last))) = crate::bignum::big_range(vm, b, e, excl) {
                return Ok(vm.new_integer(crate::bignum::range_count(&from, &last)));
            }
            if b == Value::NIL || e == Value::NIL {
                return Ok(vm.new_float(f64::INFINITY));
            }
        }
        // The Array first: the arguments are read after its allocation.
        let arr = vm.range_to_vec(vm.recv(&a))?;
        let arr = vm.new_array(arr);
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_with_block(arr, intern("count"), &args, a.blk, a.top())
    });
    fn cover(vm: &mut Vm, a: Args) -> Result {
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        let x = vm.arg(&a, 0);
        if b != Value::NIL && compare_or_none(vm, b, x, a.top())?.is_none_or(|c| c == Ordering::Greater) {
            return Ok(Value::FALSE);
        }
        if e == Value::NIL {
            return Ok(Value::TRUE);
        }
        // `b` and `e` are immediates or stay in the Range, which is rooted (the receiver).
        let (_, e, _) = range_parts(vm, vm.recv(&a));
        let x = vm.arg(&a, 0);
        Ok(Value::bool(match compare_or_none(vm, x, e, a.top())? {
            Some(Ordering::Less) => true,
            Some(Ordering::Equal) => !excl,
            _ => false,
        }))
    }
    // include? / member?: String ends are not a cover (CRuby's rb_str_include_range_p): one-char ends compare chars, else `upto`.
    let include: Builtin = |vm, a| {
        let (b, e, _) = range_parts(vm, vm.recv(&a));
        let (bs, es) = (vm.string_bytes(b).map(<[u8]>::len), vm.string_bytes(e).map(<[u8]>::len));
        if (bs.is_some() && e == Value::NIL) || (es.is_some() && b == Value::NIL) {
            return err(ClassId::TYPE_ERROR, "cannot determine inclusion in beginless/endless ranges");
        }
        let (Some(bl), Some(el)) = (bs, es) else { return cover(vm, a) };
        let Some(x) = crate::builtins::check_string_arg(vm, &a, 0)? else { return Ok(Value::FALSE) };
        let bytes = vm.string_bytes(x).unwrap();
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        let (begin, end) = (vm.string_bytes(b).unwrap(), vm.string_bytes(e).unwrap());
        if let ([b], [e], [x]) = (begin, end, bytes)
            && b.is_ascii() && e.is_ascii() && x.is_ascii()
        {
            return Ok(Value::bool(b <= x && (x < e || (!excl && x == e))));
        }
        if bytes.len() > bl.max(el) || bytes.is_empty() && bl == 1 && el == 1 {
            return Ok(Value::FALSE);
        }
        vm.push_root(x);
        let en = vm.send(b, intern("upto"), &[e, Value::bool(excl)], a.top());
        let x = vm.pop_root();
        vm.send(en?, intern("include?"), &[x], a.top())
    };
    vm.def(class, "include?", 1, include);
    vm.def(class, "member?", 1, include);
    // `cover?` of a Range argument (CRuby's r_cover_range_p); `===` is the element's.
    vm.def(class, "cover?", 1, |vm, a| {
        let x = vm.arg(&a, 0);
        if x.is_object() && vm.heap.range(x).is_some() {
            return cover_range(vm, &a);
        }
        cover(vm, a)
    });
    vm.def(class, "===", 1, cover);
    let inspect: Builtin = |vm, a| {
        let mut out = Pieces::default();
        for i in 0..2 {
            // Read the Range again each time: `inspect` of its begin may have moved its end.
            let (b, e, excl) = range_parts(vm, vm.recv(&a));
            if i == 1 {
                out.text(if excl { "..." } else { ".." });
            }
            let x = if i == 0 { b } else { e };
            // (as range_inspect: a nil end is not shown but in `nil..nil`)
            if x != Value::NIL || b == e {
                let s = vm.send(x, intern("inspect"), &[], a.top())?;
                out.inspected(vm, s, a.top())?;
            }
        }
        Ok(out.finish(vm))
    };
    vm.def(class, "inspect", 0, inspect);
    vm.def(class, "to_s", 0, |vm, a| {
        let to_s = intern("to_s");
        let plain = matches!(vm.lookup(ClassId::INTEGER, to_s), Some(Method::Builtin(_, _, ClassId::INTEGER, m)) if m == to_s);
        let end = |vm: &mut Vm, out: &mut Pieces, v: Value| -> Result<()> {
            if plain && v.is_fixnum() {
                out.text(&v.as_fixnum().to_string());
            } else {
                let s = crate::builtins::to_s(vm, v, a.top())?;
                out.piece(vm, s, a.top())?;
            }
            Ok(())
        };
        let (b, _, excl) = range_parts(vm, vm.recv(&a));
        let mut out = Pieces::default();
        end(vm, &mut out, b)?;
        out.text(if excl { "..." } else { ".." });
        let (_, e, _) = range_parts(vm, vm.recv(&a));
        end(vm, &mut out, e)?;
        Ok(out.finish(vm))
    });
    vm.def(class, "==", 1, |vm, a| {
        let o = vm.arg(&a, 0);
        if vm.heap.range(o).is_none() {
            return Ok(Value::FALSE);
        }
        range_same(vm, vm.recv(&a), o, a.top(), false)
    });
    vm.def(class, "eql?", 1, |vm, a| {
        let o = vm.arg(&a, 0);
        if vm.heap.range(o).is_none() {
            return Ok(Value::FALSE);
        }
        range_same(vm, vm.recv(&a), o, a.top(), true)
    });
    vm.def(class, "hash", 0, |vm, a| {
        // (not `key_hash`: that of a subclass's calls this)
        let h = vm.range_hash(vm.recv(&a), a.top())?;
        Ok(Value::fixnum((h >> 2) as i64).unwrap())
    });
    vm.def(class, "sum", -1, |vm, a| {
        if let Some(r) = via_array(vm, &a, "sum")? {
            return Ok(r);
        }
        let (b, e, excl) = range_parts(vm, vm.recv(&a));
        if b == Value::NIL {
            return err(ClassId::TYPE_ERROR, "can't iterate from NilClass");
        }
        // Integers without a block: the closed form (an Integer init is added, as CRuby's range_sum).
        let init = if a.argc == 1 { vm.big_of(vm.arg(&a, 0)) } else { Some(crate::bigint::BigInt::default()) };
        if a.argc <= 1 && a.blk == NO_BLOCK && let Some(init) = init {
            let ends = if b.is_fixnum() && e.is_fixnum() {
                Some((crate::bigint::BigInt::from_i64(b.as_fixnum()), Some(crate::bigint::BigInt::from_i64(e.as_fixnum() - excl as i64))))
            } else {
                crate::bignum::big_range(vm, b, e, excl)
            };
            if let Some((lo, Some(hi))) = ends {
                let n = crate::bignum::range_count(&lo, &hi);
                let s = if n.is_zero() { n } else { lo.add(&hi).mul(&n).divmod_floor(&crate::bigint::BigInt::from_i64(2)).0 };
                return Ok(vm.new_integer(s.add(&init)));
            }
        }
        // Enumerable#sum (late.rb) iterates with `each`, so a block's `break` ends it and a huge range is not built.
        let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        vm.send_with_block(vm.recv(&a), intern("__enum_sum"), &args, a.blk, a.top())
    });
}

use crate::vm::{INT_CMP, STR_CMP};

/// `a <=> b` as CRuby's r_less: a negative, zero or positive number; i64::MAX if not comparable.
fn r_less(vm: &mut Vm, x: Value, y: Value, top: usize) -> Result<i64> {
    Ok(compare_or_none(vm, x, y, top)?.map_or(i64::MAX, |c| c as i64))
}

/// `r.cover?(val)` for a Range `val` (CRuby's r_cover_range_p).  `<=>` may run Ruby and move
/// the objects: the Ranges (the receiver and the argument, rooted in `a`) and their ends are
/// read again at each use.
fn cover_range(vm: &mut Vm, a: &Args) -> Result {
    let ends = |vm: &Vm| (range_parts(vm, vm.recv(a)), range_parts(vm, vm.arg(a, 0)));
    let top = a.top();
    let nil = Value::NIL;
    let ((beg, end, excl), (vbeg, vend, vexcl)) = ends(vm);
    if (end != nil && vend == nil) || (beg != nil && vbeg == nil) {
        return Ok(Value::FALSE);
    }
    if vbeg != nil && vend != nil && r_less(vm, vbeg, vend, top)? > if vexcl { -1 } else { 0 } {
        return Ok(Value::FALSE);
    }
    if vbeg != nil {
        if beg != nil {
            let ((beg, ..), (vbeg, ..)) = ends(vm);
            if r_less(vm, beg, vbeg, top)? > 0 {
                return Ok(Value::FALSE);
            }
        }
        if end != nil {
            let ((_, end, excl), (vbeg, ..)) = ends(vm);
            let c = r_less(vm, vbeg, end, top)?;
            if if excl { c >= 0 } else { c > 0 } {
                return Ok(Value::FALSE);
            }
        }
    }
    let ((_, end, _), (_, vend, _)) = ends(vm);
    let cmp_end = r_less(vm, end, vend, top)?;
    if excl == vexcl {
        return Ok(Value::bool(cmp_end >= 0));
    }
    if excl {
        return Ok(Value::bool(cmp_end > 0));
    }
    if cmp_end >= 0 {
        return Ok(Value::TRUE);
    }
    let max = match vm.send(vm.arg(a, 0), intern("max"), &[], top) {
        Ok(m) => m,
        Err(e) if e.class == ClassId::TYPE_ERROR => return Ok(Value::FALSE),
        Err(e) => return Err(e),
    };
    if max == nil {
        return Ok(Value::FALSE);
    }
    let ((_, end, _), _) = ends(vm);
    Ok(Value::bool(r_less(vm, end, max, top)? >= 0))
}

/// `x <=> y` as an Ordering, `None` if it is not comparable.
pub(crate) fn compare_or_none(vm: &mut Vm, x: Value, y: Value, top: usize) -> Result<Option<Ordering>> {
    gc_point!(vm, x, y);
    // (while Integer's and String's `<=>` are the builtins')
    if x.both_fixnum(y) && vm.cmp_builtin(INT_CMP) {
        return Ok(Some(x.fix_cmp(y)));
    }
    if let (Some(p), Some(q)) = (vm.str(x), vm.str(y))
        && vm.cmp_builtin(STR_CMP)
    {
        return Ok(Some(enc::compare(p, q)));
    }
    let c = vm.send(x, intern("<=>"), &[y], top)?;
    Ok(c.is_fixnum().then(|| c.as_fixnum().cmp(&0)))
}

#[derive(Clone, Copy, PartialEq)]
enum SetOp {
    Diff,
    And,
    Or,
}

/// Whether `x.eql?(e)` for some element `e` of the Array in root `arr`; the Array is read again after each call.
fn includes_eql(vm: &mut Vm, arr: usize, x: usize, top: usize) -> Result<bool> {
    let mut i = 0;
    while let Some(&y) = vm.array(vm.root(arr)).unwrap().get(i) {
        if vm.key_eql(vm.root(x), y, top)? {
            return Ok(true);
        }
        i += 1;
    }
    Ok(false)
}

/// Array#-, & and |: by `eql?` (linear for small arrays, as CRuby) or by `hash` and `eql?` (a Hash).
fn set_op(vm: &mut Vm, a: &Args, op: SetOp) -> Result {
    const SMALL: usize = 16;
    let o = crate::builtins::implicit(vm, a, 0, "to_ary", "Array")?;
    let base = vm.ec.roots.len();
    let (rs, ro) = (vm.push_root(vm.recv(a)), vm.push_root(o));
    let out = vm.new_array(Vec::new());
    let rout = vm.push_root(out);
    let (n1, n2) = (len(vm, vm.root(rs)), len(vm, vm.root(ro)));
    let small = match op {
        SetOp::Diff => n2 <= SMALL,
        SetOp::And => n1 <= SMALL && n2 <= SMALL,
        SetOp::Or => n1 + n2 <= SMALL,
    };
    let rx = vm.push_root(Value::NIL);
    let (rh, rh2) = (vm.push_root(Value::NIL), vm.push_root(Value::NIL));
    if !small {
        let h = vm.new_hash();
        vm.ec.roots[rh] = h;
        let h2 = vm.new_hash();
        vm.ec.roots[rh2] = h2;
    }
    let r = set_op_run(vm, a.top(), op, small, [rs, ro, rout, rx, rh, rh2]);
    let res = vm.root(rout);
    vm.ec.roots.truncate(base);
    r.map(|()| res)
}

fn set_op_run(vm: &mut Vm, top: usize, op: SetOp, small: bool, [rs, ro, rout, rx, rh, rh2]: [usize; 6]) -> Result<()> {
    // The second Array's elements go in the first Hash (`-`, `&`); `|` fills it as it goes.
    if !small && op != SetOp::Or {
        let mut i = 0;
        while let Some(&y) = vm.array(vm.root(ro)).unwrap().get(i) {
            vm.ec.roots[rx] = y;
            vm.hash_set(vm.root(rh), y, Value::TRUE, top)?;
            i += 1;
        }
    }
    let sources: &[usize] = if op == SetOp::Or { &[rs, ro] } else { &[rs] };
    for &src in sources {
        let mut i = 0;
        while let Some(&x) = vm.array(vm.root(src)).unwrap().get(i) {
            i += 1;
            vm.ec.roots[rx] = x;
            let keep = if small {
                match op {
                    SetOp::Diff => !includes_eql(vm, ro, rx, top)?,
                    SetOp::And => includes_eql(vm, ro, rx, top)? && !includes_eql(vm, rout, rx, top)?,
                    SetOp::Or => !includes_eql(vm, rout, rx, top)?,
                }
            } else {
                let x = vm.root(rx);
                match op {
                    SetOp::Diff => vm.hash_get(vm.root(rh), x, top)?.is_none(),
                    SetOp::And => {
                        if vm.hash_get(vm.root(rh), x, top)?.is_some() && vm.hash_get(vm.root(rh2), vm.root(rx), top)?.is_none() {
                            vm.hash_set(vm.root(rh2), vm.root(rx), Value::TRUE, top)?;
                            true
                        } else {
                            false
                        }
                    }
                    SetOp::Or => {
                        if vm.hash_get(vm.root(rh), x, top)?.is_none() {
                            vm.hash_set(vm.root(rh), vm.root(rx), Value::TRUE, top)?;
                            true
                        } else {
                            false
                        }
                    }
                }
            };
            if keep {
                let x = vm.root(rx);
                vm.with_array(vm.root(rout), |v| v.push(x));
            }
        }
    }
    Ok(())
}
