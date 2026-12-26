//! C extensions: the Rust side of the layer that has CRuby's C API (docs/cext.md).  An extension
//! sees immediates as they are and heap objects as handles (heap/handles.rs); its methods are
//! builtins (`tramp`); `rb_*` are C functions (cext/gcext.c) over the table of api.rs.
//!
//! No function here is left by a longjmp: an error goes to `CextVm::pending`, and C jumps.

mod api;
#[allow(unsafe_code)] // the border to C (docs/unsafe.md 7)
mod ffi;

use crate::heap::{Collector, External, Kind as HeapKind, Pending};
use crate::insn::{FxMap, Sym, intern};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Builtin, Method, NO_BLOCK, Result, RubyError, Vm, err, native_sp};
use std::ffi::CString;

/// A VALUE as C has it.
pub(crate) type Word = u64;

/// What the functions of api.rs return for an error: no VALUE.
const RAISED: Word = 0x44;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct CMethod {
    f: usize,
    arity: i32,
}

/// The state of the layer in the `Vm`.
#[derive(Default)]
pub(crate) struct CextVm {
    /// The C functions of methods, by the number of their `tramp`.
    methods: Vec<CMethod>,
    numbers: FxMap<(usize, i32), u32>,
    /// The allocators (`rb_define_alloc_func`); 0: undefined.
    allocs: FxMap<ClassId, usize>,
    /// The variables of `rb_gc_register_address` (as often as they were registered).
    addresses: Vec<usize>,
    /// The core's own methods that the program put others in place of: what `rb_str_*` and
    /// the like do, whoever redefined `String#<<`.
    replaced: FxMap<(ClassId, Sym), Method>,
    /// The libraries loaded: (path, handle).
    libs: Vec<(String, usize)>,
    /// The error that C is on its way out with.
    pending: Option<Box<RubyError>>,
    /// The NUL-terminated names that `rb_id2name` gave: they live for ever.
    names: FxMap<Sym, CString>,
    /// The String of each Symbol that C asked for: like a Symbol, it lives for ever.
    symbols: FxMap<Sym, Value>,
    interned: Interned,
    /// The builtin of `rb_f_notimplement`.
    unimplemented: Option<Builtin>,
}

/// `rb_interned_str`: a String by its bytes and (the last byte of the key) encoding, as long as it lives.  The handles do not keep it:
/// one whose object was collected is no VALUE any more.
#[derive(Default)]
struct Interned {
    strings: FxMap<Box<[u8]>, Word>,
    /// How many there may be until the dead are looked for.
    limit: usize,
}

/// A call of an extension's function that runs.
struct CFrame {
    a: Args,
    /// The method's frame in `Ctx::frames` (its place + 1), for `rb_call_super`; 0: an allocator, `Init_x`.
    method: u32,
    /// `rb_keyword_given_p`.
    kw: bool,
    /// What `rb_iter_break` throws to, in the block of `rb_block_call`'s `catch` (0: none).
    break_tag: Word,
    /// Buffers C got that go with the frame: `RARRAY_CONST_PTR`'s, `ALLOCV`'s.
    #[allow(clippy::box_collection)] // (most calls have none: one word to write)
    buffers: Option<Box<Vec<Buffer>>>,
    /// Where the arguments are (C may write to them), and how many.
    argv: (usize, usize),
    /// `$!` at the call: what Ruby code called from here sees too, and is back when C returns.
    outer: Value,
    /// `rb_errinfo`: only what C itself handles, not what a `rescue` around the call does.
    errinfo: Value,
}

struct Buffer {
    /// The Array whose elements these are now; 0: `ALLOCV`'s.
    of: Word,
    /// The elements in use; the rest is room for when the Array grows.
    len: usize,
    words: Box<[Word]>,
}

/// The calls of extensions in an execution context.
#[derive(Default)]
pub(crate) struct CtxExt {
    frames: Vec<CFrame>,
    /// Where the native stack was at the outermost of them.
    base: usize,
}

impl CtxExt {
    /// Marks what C holds in this context; its native stack is suspended at `sp`, or running.
    pub(crate) fn trace(&mut self, c: &mut Collector, sp: Option<usize>) {
        if self.frames.is_empty() {
            return;
        }
        match sp {
            Some(sp) => ffi::mark_stack(c, sp, self.base),
            None => ffi::mark_running_stack(c, self.base),
        }
        for w in self.frames.iter().flat_map(|f| f.buffers.iter()).flat_map(|b| b.iter()).flat_map(|b| b.words.iter()) {
            c.mark_word(*w);
        }
        for f in &mut self.frames {
            ffi::mark_stack(c, f.argv.0, f.argv.0 + 8 * f.argv.1);
            c.forward(&mut f.outer);
            c.forward(&mut f.errinfo);
        }
    }
}

impl CextVm {
    /// The roots that belong to no context.
    pub(crate) fn trace(&mut self, c: &mut Collector) {
        c.mark_permanent();
        self.symbols.values_mut().for_each(|v| c.forward(v));
        for at in ffi::taken_back() {
            self.unregister(at);
        }
        self.addresses.iter().for_each(|&at| ffi::mark_address(c, at));
    }
    fn unregister(&mut self, at: usize) {
        if let Some(i) = self.addresses.iter().rposition(|&x| x == at) {
            self.addresses.swap_remove(i);
        }
    }

    /// Is `m` a method that an extension has not on this platform (`respond_to?` is false)?
    pub(crate) fn is_unimplemented(&self, m: Method) -> bool { matches!((m, self.unimplemented), (Method::Builtin(b, ..), Some(u)) if std::ptr::fn_addr_eq(b, u)) }

    /// Has an extension been loaded?
    pub(crate) fn used(&self) -> bool { !self.libs.is_empty() }
}

/// Runs `switch`, a switch of fibers, with C's innermost setjmp put aside.
pub(crate) fn around_switch(vm: &mut Vm, switch: impl FnOnce(&mut Vm)) {
    if !vm.cext.used() {
        return switch(vm);
    }
    let mut own = ffi::FiberState::default();
    ffi::swap(&mut own);
    switch(vm);
    ffi::swap(&mut own);
}

// --- a struct of an extension

/// The payload of a `Kind::Data`: `struct gcx_data` of gcext.c.
#[repr(C)]
pub struct CData {
    /// Its `rb_data_type_t` (0: made by `Data_Wrap_Struct`).
    ty: usize,
    data: usize,
    dmark: usize,
    /// 0: none, `usize::MAX`: `RUBY_DEFAULT_FREE`.
    dfree: usize,
    /// `FL_USER0` ...
    flags: u64,
}

impl External for CData {
    const KIND: HeapKind = HeapKind::Data;
    /// (the collector runs `dmark` itself: `trace_data`)
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
    fn bytes(&self) -> usize { 0 }
}

impl Pending for CData {
    fn trace(&mut self, _: &mut dyn FnMut(&mut Value)) {}
}

impl Drop for CData {
    fn drop(&mut self) { ffi::free(self) }
}

/// The collector has reached the object of `d`.
pub(crate) fn trace_data(c: &mut Collector, d: &CData) {
    let (dmark, data) = (d.dmark, d.data);
    if dmark != 0 && data != 0 {
        ffi::trace(c, dmark, data);
    }
}

// --- values

/// `v` as C sees it.  Not a GC point.
#[inline(always)]
fn word(vm: &mut Vm, v: Value) -> Word { if v.is_object() { vm.heap.handle(v) } else { v.raw() } }

/// The value of C's word.
#[inline(always)]
fn value(vm: &Vm, w: Word) -> Value {
    if w & 7 != 0 || w == 0 {
        return Value::from_raw(w);
    }
    match vm.heap.handles.get(w) {
        Some(v) => v,
        None => dead(w),
    }
}

#[cold]
#[inline(never)]
fn dead(w: Word) -> ! { panic!("garuby: a C extension used the dead VALUE {w:#x}: its object was collected (not marked, or no VALUE)") }

// --- calls of C

/// The most methods extensions may define.
const METHODS: usize = 4096;

/// The builtin of C method `N`: a builtin is not told which method it is.
fn tramp<const N: usize>(vm: &mut Vm, a: Args) -> Result { call(vm, a, N) }

macro_rules! pick {
    ($i:expr, $k:tt, $s:expr, $n:expr) => {
        match $i / $s % 16 {
            0 => pick!(@ $i, $k, $n),
            1 => pick!(@ $i, $k, $n + $s),
            2 => pick!(@ $i, $k, $n + 2 * $s),
            3 => pick!(@ $i, $k, $n + 3 * $s),
            4 => pick!(@ $i, $k, $n + 4 * $s),
            5 => pick!(@ $i, $k, $n + 5 * $s),
            6 => pick!(@ $i, $k, $n + 6 * $s),
            7 => pick!(@ $i, $k, $n + 7 * $s),
            8 => pick!(@ $i, $k, $n + 8 * $s),
            9 => pick!(@ $i, $k, $n + 9 * $s),
            10 => pick!(@ $i, $k, $n + 10 * $s),
            11 => pick!(@ $i, $k, $n + 11 * $s),
            12 => pick!(@ $i, $k, $n + 12 * $s),
            13 => pick!(@ $i, $k, $n + 13 * $s),
            14 => pick!(@ $i, $k, $n + 14 * $s),
            _ => pick!(@ $i, $k, $n + 15 * $s),
        }
    };
    (@ $i:expr, one, $n:expr) => { std::hint::black_box(tramp::<{ $n }> as Builtin) };
    (@ $i:expr, sixteen, $n:expr) => { pick!($i, one, 1, $n) };
    (@ $i:expr, all, $n:expr) => { pick!($i, sixteen, 16, $n) };
}

/// `tramp::<n>`.  A `match` whose arms compute the address: a table of
/// addresses (what the compiler makes of a plain `match` too) is relocated at every start.
#[inline(never)]
fn tramp_at(n: usize) -> Builtin { pick!(n, all, 256, 0) }

#[inline(never)]
fn call(vm: &mut Vm, a: Args, n: usize) -> Result {
    let m = vm.cext.methods[n];
    let this = word(vm, vm.recv(&a));
    let method = vm.frame_depth();
    if m.arity == -2 {
        let args = (0..a.argc).map(|i| vm.arg(&a, i)).collect();
        let args = vm.new_array(args);
        vm.push_root(args);
        let w = word(vm, args);
        let r = run(vm, a, method, m, &mut [w], this);
        vm.pop_root();
        return r;
    }
    let mut few = [0; 8];
    if a.argc <= few.len() {
        for (i, w) in few[..a.argc].iter_mut().enumerate() {
            *w = word(vm, vm.arg(&a, i));
        }
        return run(vm, a, method, m, &mut few[..a.argc], this);
    }
    let mut many: Vec<Word> = (0..a.argc).map(|i| word(vm, vm.arg(&a, i))).collect();
    run(vm, a, method, m, &mut many, this)
}

/// Enters C.  The objects of `argv` and `this` are rooted by the caller.
#[inline(always)]
fn run(vm: &mut Vm, a: Args, method: u32, m: CMethod, argv: &mut [Word], this: Word) -> Result {
    vm.check_native_stack()?;
    if vm.ec.cext.frames.is_empty() {
        vm.ec.cext.base = native_sp();
    }
    let outer = vm.errinfo();
    // (what a C function below handles is `rb_errinfo` here too, if no `rescue` came between)
    let errinfo = if vm.ec.cext.frames.last().is_some_and(|f| f.errinfo == outer) { outer } else { Value::NIL };
    vm.ec.cext.frames.push(CFrame { a, method, kw: a.kw, break_tag: 0, buffers: None, argv: (argv.as_ptr().expose_provenance(), argv.len()), outer, errinfo });
    crate::signal_os::enter_c();
    let r = ffi::enter(vm, m.f, m.arity, argv, this);
    crate::signal_os::leave_c();
    let outer = vm.ec.cext.frames.pop().expect("the frame pushed").outer;
    vm.set_errinfo(outer);
    match r {
        Some(w) => Ok(value(vm, w)),
        None => Err(vm.cext.pending.take().expect("C raised nothing")),
    }
}

/// The builtin for the C function `f`; one for each (function, arity), so that two names of a
/// method are equal.
fn builtin_of(vm: &mut Vm, f: usize, arity: i32) -> Result<Builtin> {
    let n = match vm.cext.numbers.get(&(f, arity)) {
        Some(&n) => n as usize,
        None => {
            let n = vm.cext.methods.len();
            if n == METHODS {
                return err(ClassId::NOT_IMPLEMENTED_ERROR, format!("too many methods of C extensions (garuby takes {METHODS})"));
            }
            vm.cext.methods.push(CMethod { f, arity });
            vm.cext.numbers.insert((f, arity), n as u32);
            n
        }
    };
    Ok(tramp_at(n))
}

// --- allocators

/// The allocator `c` inherits (`Some(0)`: it was undefined); None: no extension's.
pub(crate) fn alloc_func(vm: &Vm, c: ClassId) -> Option<usize> {
    if vm.cext.allocs.is_empty() {
        return None;
    }
    // (`X.dup` of such a class is made like X: `builtins::alloc_kind`)
    let mut k = Some(crate::builtins::alloc_base(vm, c));
    while let Some(x) = k {
        if let Some(&f) = vm.cext.allocs.get(&x) {
            return Some(f);
        }
        k = vm.classes[x.0 as usize].superclass;
    }
    None
}

/// An instance of `c` from its allocator (`alloc_func` gave one that is not 0).
#[cold]
#[inline(never)]
pub(crate) fn allocate(vm: &mut Vm, c: ClassId, top: usize) -> Result {
    let f = alloc_func(vm, c).expect("a class without an allocator");
    with_frame(vm, top, |vm, a| run(vm, a, 0, CMethod { f, arity: 0 }, &mut [], Value::class(c).raw()))
}

/// `rb_obj_alloc`: an instance of `c` without `initialize`, whatever its `allocate` is.
fn instance_of(vm: &mut Vm, c: ClassId, top: usize) -> Result {
    if vm.classes[c.0 as usize].is_module {
        return err(ClassId::TYPE_ERROR, "wrong argument type Module (expected Class)");
    }
    with_frame(vm, top, |vm, a| {
        vm.ec.regs[a.at] = Value::class(c);
        crate::builtins::class_allocate(vm, a)
    })
}

/// Calls `f` with the `Args` of a call without arguments at `top`.
fn with_frame(vm: &mut Vm, top: usize, f: impl FnOnce(&mut Vm, Args) -> Result) -> Result {
    vm.with_no_args(top, NO_BLOCK, f)
}

// --- loading

/// What the file of an extension built for garuby ends with.
pub(crate) const EXT: &str = ".garuby.so";

/// Loads the extension at `path` and runs its `Init_`.
pub(crate) fn load(vm: &mut Vm, path: &str, top: usize) -> Result {
    let failed = |m: String| err(ClassId::LOAD_ERROR, format!("{m} - {path}"));
    if !vm.cext.used() && !ffi::init(&api::API, api::NAMES) {
        return failed("the tables of gcext.c and api.rs differ".into());
    }
    let base = path.rsplit('/').next().unwrap_or(path);
    let init = format!("Init_{}", base.split('.').next().unwrap_or(base));
    let (Ok(cpath), Ok(cinit)) = (CString::new(path), CString::new(init)) else { return failed("a NUL in the name".into()) };
    let (lib, f) = match ffi::open(&cpath, &cinit) {
        Ok(l) => l,
        Err(m) => return failed(m),
    };
    let first = !vm.cext.used();
    if first {
        crate::require::load_source(vm, "<internal:cext>", include_bytes!("cext.rb"), top)?;
    }
    vm.cext.libs.push((path.to_string(), lib));
    // Arity -3: gcx_enter calls a function without arguments and value (first: `rb_cObject` ... too).
    let arity = if first { -4 } else { -3 };
    with_frame(vm, top, |vm, a| run(vm, a, 0, CMethod { f, arity }, &mut [], Value::NIL.raw()))
}

/// Puts `m` in the class `c`, as `rb_define_method` does.
fn define(vm: &mut Vm, c: ClassId, mid: Sym, f: usize, arity: i32, vis: crate::vm::Visibility, top: usize) -> Result<()> {
    if !(-2..=15).contains(&arity) {
        return err(ClassId::ARGUMENT_ERROR, format!("arity out of range: {arity} for -2..15"));
    }
    let b = builtin_of(vm, f, arity)?;
    vm.check_class_frozen(c)?;
    let name = if matches!(vm.lookup(c, mid), Some(Method::Builtin(..))) { mid.hiding() } else { mid };
    vm.set_method(c, mid, Method::Builtin(b, arity.max(-1), c, name), vis);
    vm.method_added(c, mid, top)
}

/// The method `mid` of the core's class `c` as garuby defined it (its own, or what it inherits).
fn core_method(vm: &Vm, c: ClassId, mid: Sym) -> Option<Method> {
    let own = |c: ClassId| vm.cext.replaced.get(&(c, mid)).or_else(|| vm.methods.get(&(c, mid)).filter(|_| !vm.user_defined(c, mid))).copied().filter(|m| !matches!(m, Method::Undef | Method::ZSuper));
    own(c).or_else(|| vm.ancestors(c).into_iter().find_map(own))
}

/// `was`, a method of the core, is about to be replaced by the program's.
pub(crate) fn keep_core(vm: &mut Vm, c: ClassId, mid: Sym, was: Method) { vm.cext.replaced.entry((c, mid)).or_insert(was); }

/// A class or module `name` of `outer`, made or found, as `rb_define_class_under` does; `sup` None: a module.
fn define_class(vm: &mut Vm, outer: ClassId, name: Sym, sup: Option<ClassId>, top: usize) -> Result<ClassId> {
    let is_module = sup.is_none();
    if vm.own_constant(outer, name, top)?.is_none() {
        let c = vm.new_class(outer, name, sup, is_module);
        vm.const_added(outer, name, top)?;
        if let Some(s) = sup {
            vm.hook(Value::class(s), crate::vm::INHERITED, Value::class(c), top)?;
        }
        return Ok(c);
    }
    let v = vm.own_constant(outer, name, top)?.expect("a constant");
    let path = if outer == ClassId::OBJECT { name.name() } else { format!("{}::{}", vm.class_display(outer), name.name()) };
    let c = match v.kind() {
        Kind::Class(c) if vm.classes[c.0 as usize].is_module == is_module => c,
        k => {
            let what = if let Kind::Class(c) = k { if vm.classes[c.0 as usize].is_module { "Module".into() } else { "Class".into() } } else { crate::builtins::operand_name(vm, v) };
            return err(ClassId::TYPE_ERROR, format!("{path} is not a {} ({what})", if is_module { "module" } else { "class" }));
        }
    };
    match (sup, vm.classes[c.0 as usize].superclass) {
        // (CRuby's words, the two the wrong way round)
        (Some(s), Some(was)) if s != was => err(ClassId::TYPE_ERROR, format!("superclass mismatch for class {path} ({} is given but was {})", vm.class_display(was), vm.class_display(s))),
        _ => Ok(c),
    }
}

fn class_arg(vm: &Vm, w: Word) -> Result<ClassId> {
    match value(vm, w).kind() {
        Kind::Class(c) => Ok(c),
        _ => err(ClassId::TYPE_ERROR, "a class or module expected"),
    }
}

/// The class value of a constant path, or nil.
fn constant(vm: &mut Vm, path: &str, top: usize) -> Value {
    let mut at = Value::class(ClassId::OBJECT);
    for name in path.split("::") {
        match vm.send(at, intern("const_get"), &[Value::symbol(intern(name))], top) {
            Ok(v) if v.as_class().is_some() => at = v,
            _ => return Value::NIL,
        }
    }
    at
}
