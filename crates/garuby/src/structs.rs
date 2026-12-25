//! `Struct.new(:a, :b, keyword_init: ...)`: a new class (no name until a constant gets it) with
//! accessors on the instance variables `@a`, `@b`.  The rest of Struct is in prelude.rb.
//! The members and the `keyword_init` are the class's `@__members` and `@__kw` (a subclass reads
//! its superclass's).  Struct.new with a block and the `Struct.new("Name")` form are not here.
//! The instance side is struct.rb, run at the first `Struct.new`.
//! `Data` is the same: data.rb (all in Ruby) is run at the first `Data.define`.

use crate::builtins::class_new;
use crate::insn::intern;
use crate::vm::lazydefs::File;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, Result, Visibility, Vm, err};

pub fn define(vm: &mut Vm) {
    let st = vm.new_class(ClassId::OBJECT, intern("Struct"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[st.0 as usize].meta.unwrap();
    vm.def(meta, "new", -1, struct_new);
    vm.def(meta, "__build", 2, struct_build);
    vm.def(meta, "members", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        let m = class_ivar(vm, c, "@__members");
        if m == Value::NIL {
            return err(ClassId::NO_METHOD_ERROR, "undefined method 'members' for class Struct");
        }
        let elems = vm.array(m).map(<[Value]>::to_vec).unwrap_or_default();
        Ok(vm.new_array(elems))
    });
    vm.def(meta, "keyword_init?", 0, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        Ok(class_ivar(vm, c, "@__kw"))
    });
}

/// The ivar `name` of `c` or the nearest superclass that has it (nil if none).
fn class_ivar(vm: &Vm, mut c: ClassId, name: &str) -> Value {
    let name = intern(name);
    loop {
        if let Some(&(_, v)) = vm.classes[c.0 as usize].ivars.iter().find(|(n, _)| *n == name) {
            return v;
        }
        match vm.classes[c.0 as usize].superclass {
            Some(s) => c = s,
            None => return Value::NIL,
        }
    }
}

fn struct_new(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(recv) = vm.recv(&a).kind() else { unreachable!() };
    // struct.rb (the instance side and `__create`) is compiled at the first `Struct.new`, not at every start.
    let st = struct_class(vm);
    if vm.classes[st.0 as usize].constants.get(&intern("__Loaded")).is_none() {
        vm.classes[st.0 as usize].constants.insert(intern("__Loaded"), Value::TRUE);
        vm.def_private(st, "__vals", 2, struct_values);
        crate::require::load_source(vm, "<internal:struct>", include_bytes!("struct.rb"), a.top())?;
    }
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(Value::class(recv), intern("__create"), &args, a.blk, a.kw, a.top())
}

/// `__vals(struct, i)`: the value of member `i`, or (nil) an Array of all, not through the accessors (hidden, for struct.rb).
fn struct_values(vm: &mut Vm, a: Args) -> Result {
    let (s, i) = (vm.arg(&a, 0), vm.arg(&a, 1));
    let members = vm.array(class_ivar(vm, vm.real_class(vm.class_of(s)), "@__members")).unwrap_or_default();
    let value = |m: &Value| if let Kind::Symbol(m) = m.kind() { vm.get_ivar(s, intern(&format!("@{}", m.name()))) } else { Value::NIL };
    if i.is_fixnum() {
        return Ok(members.get(i.as_fixnum() as usize).map_or(Value::NIL, value));
    }
    let values = members.iter().map(value).collect();
    Ok(vm.new_array(values))
}

fn struct_class(vm: &Vm) -> ClassId {
    vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Struct")).and_then(|v| if let Kind::Class(c) = v.kind() { Some(c) } else { None }).unwrap()
}

/// `Struct.__build(members, keyword_init)`: the new class; the members are checked in struct.rb.
fn struct_build(vm: &mut Vm, a: Args) -> Result {
    let Kind::Class(recv) = vm.recv(&a).kind() else { unreachable!() };
    let members: Vec<_> = vm.array(vm.arg(&a, 0)).map(<[Value]>::to_vec).unwrap_or_default().iter().filter_map(|v| if let Kind::Symbol(s) = v.kind() { Some(s) } else { None }).collect();
    let c = vm.new_anon_class(recv);
    // No collection between the allocation and the store: the Array is reachable from the class.
    let list = vm.new_array(members.iter().map(|&m| Value::symbol(m)).collect());
    vm.set_ivar(Value::class(c), intern("@__members"), list)?;
    // Read again: the allocation of the Array may have moved it.
    vm.set_ivar(Value::class(c), intern("@__kw"), vm.arg(&a, 1))?;
    let meta = vm.classes[c.0 as usize].meta.unwrap();
    for name in [intern("new"), intern("[]")] {
        vm.set_method(meta, name, Method::Builtin(class_new, -1, meta, name), Visibility::Public);
    }
    for m in members {
        let ivar = intern(&format!("@{}", m.name()));
        vm.set_method(c, m, Method::AttrReader(ivar), Visibility::Public);
        vm.set_method(c, intern(&format!("{}=", m.name())), Method::AttrWriter(ivar), Visibility::Public);
    }
    Ok(Value::class(c))
}

/// `Data`: only the class and the stubs that load data.rb (which replaces them) exist at start.
pub fn define_data(vm: &mut Vm) {
    let d = vm.new_class(ClassId::OBJECT, intern("Data"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[d.0 as usize].meta.unwrap();
    vm.def(meta, "define", -1, |vm, a| data_stub(vm, a, "define"));
    vm.def(meta, "new", -1, |vm, a| data_stub(vm, a, "new"));
    vm.def(meta, "members", 0, |vm, a| data_stub(vm, a, "members"));
}

/// `Set`: like Data, only the class and the stubs that load set.rb (which removes or replaces them) exist at start.
/// `Enumerable#to_set` is a stub too (the prelude reopens the module).
pub fn define_set(vm: &mut Vm) {
    let s = vm.new_class(ClassId::OBJECT, intern("Set"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[s.0 as usize].meta.unwrap();
    vm.def(meta, "new", -1, set_stub);
    let e = vm.new_class(ClassId::OBJECT, intern("Enumerable"), None, true);
    vm.def(e, "minmax", 0, crate::array::enum_minmax);
}

/// `Enumerator::Yielder`: like Set, only the class and a `new` stub that loads yielder.rb (which removes the stub) exist at start.
pub fn define_yielder(vm: &mut Vm) {
    let e = vm.new_class(ClassId::OBJECT, intern("Enumerator"), Some(ClassId::OBJECT), false);
    let y = vm.new_class(e, intern("Yielder"), Some(ClassId::OBJECT), false);
    let meta = vm.classes[y.0 as usize].meta.unwrap();
    vm.def(meta, "new", -1, yielder_stub);
    vm.def(e, "__gen_init", -1, yielder_stub);
    // `each(*args)` adds arguments to the call (enumx.rb); without them it is prelude.rb's `__each0`.
    vm.def(e, "each", -1, |vm, a| {
        let recv = vm.recv(&a);
        if a.argc > 0 {
            let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
            return vm.send_kw(recv, intern("__each_args"), &args, a.blk, a.kw, a.top());
        }
        vm.send_kw(recv, intern("__each0"), &[], a.blk, false, a.top())
    });
    // `Enumerator::Lazy` named before the first `lazy`: load lazy.rb (which has no stub to remove: the const exists afterwards).
    let esc = vm.singleton_class(Value::class(e)).expect("Enumerator has a singleton class");
    vm.def_private(esc, "const_missing", 1, |vm, a| {
        let name = vm.name_arg(&a, 0)?;
        if matches!(name.name().as_str(), "Chain" | "ArithmeticSequence") {
            vm.load_core(File::Enumx, a.top())?;
            let recv = vm.recv(&a);
            return vm.send_kw(recv, intern("const_get"), &[Value::symbol(name)], a.blk, a.kw, a.top());
        }
        if name.name() != "Lazy" {
            let m = format!("uninitialized constant Enumerator::{}", name.name());
            return crate::vm::err_named(ClassId::NAME_ERROR, m, name, vm.recv(&a));
        }
        vm.load_core(File::Lazy, a.top())?;
        let recv = vm.recv(&a);
        vm.send_kw(recv, intern("const_get"), &[Value::symbol(name)], a.blk, a.kw, a.top())
    });
}

/// What enumx.rb (Enumerator::Chain, ArithmeticSequence, next_values, Numeric#step) calls.
pub(crate) fn enumx_natives(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "__fstep_size", 4, |vm, a| {
        let (Some(b), Some(e), Some(u)) = (vm.num_of(vm.arg(&a, 0)), vm.num_of(vm.arg(&a, 1)), vm.num_of(vm.arg(&a, 2))) else {
            return err(ClassId::TYPE_ERROR, "step: not a number");
        };
        let n = crate::float::float_step_size(b, e, u, vm.arg(&a, 3).truthy());
        Ok(if n.is_infinite() {
            vm.new_float(n)
        } else {
            // NaN (a NaN step) and negatives are an empty sequence
            let big = crate::bigint::BigInt::from_f64(if n.is_nan() || n < 0.0 { 0.0 } else { n });
            vm.new_integer(big)
        })
    });
}

fn yielder_stub(vm: &mut Vm, a: Args) -> Result {
    crate::require::load_source(vm, "<internal:yielder>", include_bytes!("yielder.rb"), a.top())?;
    // Read after the load (a GC point), as lazy_stub
    let recv = vm.recv(&a);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    // The stub was called as `new` on Yielder or as `__gen_init` on an Enumerator.
    let name = if matches!(recv.kind(), Kind::Class(_)) { "new" } else { "__gen_init" };
    vm.send_kw(recv, intern(name), &args, a.blk, a.kw, a.top())
}

/// What late.rb and pack.rb call.
pub fn define_late(vm: &mut Vm) {
    crate::pack::define(vm);
}

/// What pack.rb (String#unpack, unpack1) calls.
pub(crate) fn pack_natives(vm: &mut Vm) {
        vm.def_private(ClassId::STRING, "__bytes_float", 0, |vm, a| {
            let b = vm.string_bytes(vm.recv(&a)).unwrap();
            let x = if b.len() == 4 { f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 } else { f64::from_le_bytes(b.try_into().unwrap()) };
            Ok(vm.new_float(x))
        });
}

/// `Set.new` until set.rb is loaded, which removes it (Class#new is the real one).
fn set_stub(vm: &mut Vm, a: Args) -> Result {
    vm.load_core(File::Set, a.top())?;
    // Read after the load (a GC point): the receiver and block stay rooted in the args.
    let recv = vm.recv(&a);
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(recv, crate::insn::NEW, &args, a.blk, a.kw, a.top())
}

fn data_stub(vm: &mut Vm, a: Args, name: &str) -> Result {
    let Kind::Class(recv) = vm.recv(&a).kind() else { unreachable!() };
    let data = vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern("Data")).and_then(|v| if let Kind::Class(c) = v.kind() { Some(c) } else { None }).unwrap();
    // The stubs are replaced by data.rb; reaching one again would loop.
    if vm.classes[data.0 as usize].constants.get(&intern("__Loaded")).is_some() {
        return err(ClassId::NOT_IMPLEMENTED_ERROR, "Data is not loaded");
    }
    vm.classes[data.0 as usize].constants.insert(intern("__Loaded"), Value::TRUE);
    crate::require::load_source(vm, "<internal:data>", include_bytes!("data.rb"), a.top())?;
    let args: Vec<Value> = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
    vm.send_kw(Value::class(recv), intern(&format!("__{name}")), &args, a.blk, a.kw, a.top())
}
