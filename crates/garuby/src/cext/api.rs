//! What gcext.c calls: `Api` is a table of functions, in the order of `GCX_API` there.  Words are
//! VALUEs; an `id` is a Symbol's word.  A function that may raise returns `RAISED` and leaves the
//! error in `CextVm::pending`; C jumps with it.

use super::{Buffer, CData, RAISED, Word, class_arg, constant, core_method, define, ffi, value, word};
use crate::bigint::BigInt;
use crate::enc::{self, Enc, Tag};
use crate::heap::Kind as HeapKind;
use crate::insn::{Sym, intern};
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Method, NO_BLOCK, Result, Visibility, Vm, err};
use std::ffi::{CStr, CString};

type Bytes = *const u8;
type Words = *const Word;

macro_rules! api {
    ($(fn $name:ident($($arg:ident: $t:ty),*) $(-> $r:ty)? $body:block)*) => {
        $(extern "C" fn $name($($arg: $t),*) $(-> $r)? $body)*
        #[repr(C)]
        pub struct Api { $($name: extern "C" fn($($t),*) $(-> $r)?),* }
        pub(super) static API: Api = Api { $($name),* };
        /// The names in order, which gcext.c compares with its own.
        pub(super) const NAMES: &CStr = match CStr::from_bytes_with_nul(concat!($(stringify!($name), " "),*, "\0").as_bytes()) {
            Ok(s) => s,
            Err(_) => panic!("a NUL in a name"),
        };
    };
}

/// The innermost call of an extension: `a.top()` is the first free register.
fn args(vm: &Vm) -> Args { vm.ec.cext.frames.last().expect("a frame of an extension").a }

/// Runs `f`; its value, or `RAISED`.
#[inline(always)]
fn may_raise(f: impl FnOnce(&mut Vm<'static>, &Args) -> Result) -> Word {
    let vm = ffi::vm();
    let a = args(vm);
    crate::signal_os::leave_c();
    let r = match f(vm, &a) {
        Ok(v) => word(vm, v),
        Err(e) => {
            vm.cext.pending = Some(e);
            RAISED
        }
    };
    crate::signal_os::enter_c();
    r
}

fn sym(id: Word) -> Sym {
    match Value::from_raw(id).kind() {
        Kind::Symbol(s) => s,
        _ => panic!("garuby: a C extension used {id:#x} as an ID"),
    }
}

fn values(vm: &Vm, p: Words, n: i64) -> Vec<Value> { ffi::words(p, n).iter().map(|&w| value(vm, w)).collect() }

/// The arguments of a call.  Few of them are in the Rust frame: a fiber that is dropped in the
/// call does not free what is on its stack.
struct Values {
    few: [Value; 8],
    n: usize,
    many: Vec<Value>,
}

impl std::ops::Deref for Values {
    type Target = [Value];
    #[inline(always)]
    fn deref(&self) -> &[Value] { if self.n <= self.few.len() { &self.few[..self.n] } else { &self.many } }
}

#[inline(always)]
fn call_values(vm: &Vm, p: Words, n: i64) -> Values {
    let words = ffi::words(p, n);
    let mut v = Values { few: [Value::NIL; 8], n: words.len(), many: Vec::new() };
    if words.len() > v.few.len() {
        v.many = values(vm, p, n);
    } else {
        for (to, &w) in v.few.iter_mut().zip(words) {
            *to = value(vm, w);
        }
    }
    v
}

fn text(p: Bytes, n: i64) -> String { String::from_utf8_lossy(ffi::bytes(p, n)).into_owned() }

/// The encoding of CRuby's number `i` (gcext.c gives those it got from here).
fn encoding(i: i32) -> Enc { Enc::at(i as usize).unwrap_or(Enc::BINARY) }

/// What C wrote in String `v` is not looked at yet.
fn unknown_bytes(vm: &mut Vm, v: Value) {
    let t = vm.heap.tag(v);
    vm.heap.set_tag(v, Tag::new(t.enc(), enc::CR_UNKNOWN));
}

fn string(vm: &Vm, w: Word) -> Value {
    let v = value(vm, w);
    assert!(vm.string_bytes(v).is_some(), "garuby: a C extension used {w:#x}, which is no String, as one");
    v
}

#[inline(always)]
fn elements<'a>(vm: &'a Vm, w: Word) -> &'a [Value] {
    match vm.array(value(vm, w)) {
        Some(e) => e,
        None => not_an("Array", w),
    }
}

fn array(vm: &Vm, w: Word) -> Value {
    elements(vm, w);
    value(vm, w)
}

#[cold]
#[inline(never)]
fn not_an(what: &str, w: Word) -> ! { panic!("garuby: a C extension used {w:#x} as an {what}, which it is not") }

api! {
    // --- calls
    // `blk`: 0 none, 1 the block of the method running, else a Proc.  `how`: 1 the last argument
    // is keywords, 2 public methods only.
    fn send(recv: Word, id: Word, argc: i64, argv: Words, blk: Word, how: i32) -> Word {
        may_raise(|vm, a| {
            let (recv, args) = (value(vm, recv), call_values(vm, argv, argc));
            let (kw, public) = (how & 1 != 0, how & 2 != 0);
            match blk {
                0 => vm.send_as(recv, sym(id), &args, NO_BLOCK, kw, public, a.top()),
                1 => vm.send_as(recv, sym(id), &args, a.blk, kw, public, a.top()),
                p => vm.send_with_proc(recv, sym(id), &args, value(vm, p), kw, public, a.top()),
            }
        })
    }
    // The method `id` that the core's class `c` has in garuby, whatever `recv`'s class or the
    // program put in its place: what `rb_str_append` and the like are.  `blk`: 0 none, else a Proc.
    fn core(c: Word, recv: Word, id: Word, argc: i64, argv: Words, blk: Word, kw: i32) -> Word {
        may_raise(|vm, a| {
            let c = class_arg(vm, c)?;
            // (a file of the core that is read at its first use: first)
            vm.settle_own(c, sym(id), a.top())?;
            if core_method(vm, c, sym(id)).is_none() {
                for k in vm.ancestors(c) {
                    vm.settle_own(k, sym(id), a.top())?;
                }
            }
            let kind = match c {
                ClassId::STRING => Some(HeapKind::String),
                ClassId::ARRAY => Some(HeapKind::Array),
                ClassId::HASH => Some(HeapKind::Hash),
                _ => None,
            };
            let v = value(vm, recv);
            if let Some(k) = kind && !(v.is_object() && vm.heap.kind(v) == k) {
                not_an(vm.class_name(c), recv);
            }
            let args = call_values(vm, argv, argc);
            match core_method(vm, c, sym(id)) {
                Some(m) if blk == 0 => vm.call_kw(m, v, &args, NO_BLOCK, kw != 0, a.top()),
                Some(m) => vm.call_with_proc(m, v, &args, value(vm, blk), kw != 0, a.top()),
                None if blk == 0 => vm.send_as(v, sym(id), &args, NO_BLOCK, kw != 0, false, a.top()),
                None => vm.send_with_proc(v, sym(id), &args, value(vm, blk), kw != 0, false, a.top()),
            }
        })
    }
    // `rb_check_funcall`: undef if `recv` has no such method.
    fn check_funcall(recv: Word, id: Word, argc: i64, argv: Words) -> Word {
        may_raise(|vm, a| Ok(crate::builtins::check_funcall_id(vm, |vm| value(vm, recv), sym(id), |vm| values(vm, argv, argc), a.top())?.unwrap_or(Value::UNDEF)))
    }
    // `private`: private methods count too.
    fn responds(recv: Word, id: Word, private: i32) -> Word {
        may_raise(|vm, a| {
            let (v, mid) = (value(vm, recv), sym(id));
            let c = vm.class_of(v);
            let ask = intern("respond_to?");
            if vm.lookup(c, ask).is_some() {
                return Ok(Value::bool(vm.send(v, ask, &[Value::symbol(mid), Value::bool(private != 0)][..1 + (private != 0) as usize], a.top())?.truthy()));
            }
            // (a BasicObject)
            Ok(Value::bool(vm.lookup_entry(c, mid).is_some_and(|e| private != 0 || e.1 == Visibility::Public)))
        })
    }
    // `blk`: the block passed on to the block (nil: none).
    fn yield_values(argc: i64, argv: Words, blk: Word, kw: i32) -> Word {
        may_raise(|vm, a| {
            if a.blk == NO_BLOCK {
                return err(ClassId::LOCAL_JUMP_ERROR, "no block given");
            }
            let args = call_values(vm, argv, argc);
            vm.yield_block_with(a, &args, kw != 0, value(vm, blk))
        })
    }
    fn call_super(argc: i64, argv: Words, kw: i32) -> Word {
        may_raise(|vm, a| {
            let method = vm.method_at(vm.ec.cext.frames.last().unwrap().method);
            let args = call_values(vm, argv, argc);
            vm.super_of(vm.recv(a), method, &args, a.blk, kw != 0, a.top())
        })
    }
    fn block_proc() -> Word { may_raise(|vm, a| Ok(vm.block_to_proc(a.blk))) }
    // 0: is a block given, 1: are keywords, 2: self, 3: the name of the method.
    fn frame(what: i32) -> Word {
        let vm = ffi::vm();
        let Some(f) = vm.ec.cext.frames.last() else { return 0 };
        match what {
            0 => (f.a.blk != NO_BLOCK) as Word,
            1 => f.kw as Word,
            2 => {
                let r = vm.recv(&f.a);
                word(vm, r)
            }
            _ => vm.method_at(f.method).map_or(0, |m| Value::symbol(m.1).raw()),
        }
    }
    fn set_keywords(kw: i32) { ffi::vm().ec.cext.frames.last_mut().unwrap().kw = kw != 0 }
    // The function running is a block whose self is `this`; `method`: in the frame of a method
    // (`define_method`), which `rb_call_super` goes on from.
    fn block_frame(this: Word, method: i32) {
        let vm = ffi::vm();
        let v = value(vm, this);
        let f = vm.ec.cext.frames.last_mut().unwrap();
        vm.ec.regs[f.a.at] = v;
        if method != 0 {
            f.method -= 1;
        }
    }

    // --- names
    fn intern_name(p: Bytes, n: i64) -> Word { Value::symbol(intern(&text(p, n))).raw() }
    // 0: there is no Symbol of that name.
    fn find_name(p: Bytes, n: i64) -> Word { crate::insn::find_sym(&text(p, n)).map_or(0, |s| Value::symbol(s).raw()) }
    fn id_name(id: Word) -> Bytes {
        let s = sym(id);
        let c = ffi::vm().cext.names.entry(s).or_insert_with(|| CString::new(s.name().replace('\0', "")).unwrap());
        c.as_ptr().cast()
    }

    // `rb_sym2str`: always the same String.
    fn symbol_string(id: Word) -> Word {
        may_raise(|vm, _| {
            let s = sym(id);
            if let Some(&v) = vm.cext.symbols.get(&s) {
                return Ok(v);
            }
            let own = crate::builtins::sym_own(s);
            let v = vm.new_string_tagged(ClassId::STRING, &own.b, own.tag);
            vm.freeze(v);
            let v = intern_string(vm, v);
            vm.cext.symbols.insert(s, v);
            Ok(v)
        })
    }
    // The String of the bytes of `w` (frozen) that `rb_interned_str` gives as long as it lives: `w`, if none does.
    fn interned(w: Word) -> Word {
        let vm = ffi::vm();
        let v = string(vm, w);
        let v = intern_string(vm, v);
        word(vm, v)
    }

    // --- types and classes (the numbers of `enum ruby_value_type`)
    fn type_of(w: Word) -> i32 {
        if let Some(c) = ffi::tracer() {
            return c.peek(w).map_or(0, |(k, _)| heap_type(k));
        }
        let vm = ffi::vm();
        let v = value(vm, w);
        match v.kind() {
            Kind::Nil => 0x11,
            Kind::True => 0x12,
            Kind::False => 0x13,
            Kind::Symbol(_) => 0x14,
            Kind::Fixnum => 0x15,
            Kind::Undef => 0x16,
            Kind::Flonum => 0x04,
            Kind::Class(c) => if vm.classes[c.0 as usize].is_module { 0x03 } else { 0x02 },
            Kind::Object => match heap_type(vm.heap.kind(v)) {
                0 => plain_type(vm, v),
                t => t,
            },
        }
    }
    fn class_of(w: Word, real: i32) -> Word {
        let vm = ffi::vm();
        let v = value(vm, w);
        let c = vm.class_of(v);
        let c = if real == 0 { c } else if let Kind::Class(k) = v.kind() { if vm.classes[k.0 as usize].is_module { ClassId::MODULE } else { ClassId::CLASS } } else { vm.real_class(c) };
        Value::class(c).raw()
    }
    fn is_a(w: Word, c: Word) -> Word {
        may_raise(|vm, _| {
            let c = class_arg(vm, c)?;
            Ok(Value::bool(vm.subclass_of(vm.class_of(value(vm, w)), c)))
        })
    }
    // A class or module by its path; nil if garuby has none.
    fn constant_or_nil(p: Bytes, n: i64) -> Word { may_raise(|vm, a| Ok(constant(vm, &text(p, n), a.top()))) }

    // --- Strings
    // `p` NULL: `n` zero bytes.  `e`: the number of the encoding.
    fn str_new(p: Bytes, n: i64, e: i32) -> Word {
        may_raise(|vm, _| {
            let tag = Tag::new(encoding(e), enc::CR_UNKNOWN);
            Ok(if p.is_null() { vm.new_string_tagged(ClassId::STRING, &vec![0; n as usize], tag) } else { vm.new_string_tagged(ClassId::STRING, ffi::bytes(p, n), tag) })
        })
    }
    // The bytes, with room for `need` and a NUL after the String's; they do not move.
    fn str_ptr(w: Word, need: i64) -> usize {
        let vm = ffi::vm();
        let v = string(vm, w);
        if need > 0 {
            unknown_bytes(vm, v);
        }
        vm.heap.string_pinned(v, need as usize)
    }
    // -1: no String.
    fn str_len(w: Word) -> i64 {
        let vm = ffi::vm();
        vm.string_bytes(value(vm, w)).map_or(-1, |b| b.len() as i64)
    }
    fn str_set_len(w: Word, n: i64) {
        let vm = ffi::vm();
        let v = string(vm, w);
        vm.heap.string_pinned(v, 0);
        vm.heap.string_set_len(v, n as usize);
        unknown_bytes(vm, v);
    }
    // C is about to write in it, or has.
    fn str_modified(w: Word) {
        let vm = ffi::vm();
        let v = string(vm, w);
        unknown_bytes(vm, v)
    }
    fn str_terminate(w: Word) {
        let vm = ffi::vm();
        let v = string(vm, w);
        vm.heap.string_terminate(v)
    }
    // A copy with the class, the bytes, and nothing else; no `initialize_copy`.
    fn str_dup(w: Word) -> Word {
        may_raise(|vm, _| {
            let v = string(vm, w);
            let (c, n) = (vm.real_class(vm.heap.class(v)), vm.string_bytes(v).unwrap().len());
            Ok(vm.new_string_part(c, v, 0, n, true))
        })
    }
    fn str_capacity(w: Word) -> i64 {
        let vm = ffi::vm();
        vm.heap.string_capacity(string(vm, w)) as i64
    }
    fn str_cat(w: Word, p: Bytes, n: i64) -> Word {
        may_raise(|vm, _| {
            let v = string(vm, w);
            vm.check_frozen(v)?;
            let v = string(vm, w);
            let (own, b) = (vm.string_bytes(v).unwrap().as_ptr_range(), ffi::bytes(p, n));
            // A part of the String itself: the growth moves it.
            if own.contains(&p) { vm.heap.string_extend(v, &b.to_vec()) } else { vm.heap.string_extend(v, b) }
            Ok(v)
        })
    }

    // --- encodings (by CRuby's numbers)
    fn str_enc(w: Word) -> i32 {
        let vm = ffi::vm();
        vm.heap.tag(string(vm, w)).enc().index() as i32
    }
    fn str_set_enc(w: Word, e: i32) {
        let vm = ffi::vm();
        let (v, e) = (string(vm, w), encoding(e));
        let t = vm.heap.tag(v);
        if t.enc() != e {
            vm.heap.set_tag(v, Tag::new(e, if t.ascii() && e.ascii_compat() { enc::CR_ASCII } else { enc::CR_UNKNOWN }));
        }
    }
    // 0: not known, 1: ASCII only, 2: valid, 3: broken; `look`: looks if it is not known.
    fn str_coderange(w: Word, look: i32) -> i32 {
        let vm = ffi::vm();
        let v = string(vm, w);
        match if look != 0 { vm.heap.coderange(v) } else { vm.heap.tag(v).cr() } {
            enc::CR_ASCII => 1,
            enc::CR_VALID => 2,
            enc::CR_BROKEN => 3,
            _ => 0,
        }
    }
    // -1: none of that name.
    fn enc_find(p: Bytes, n: i64) -> i32 { Enc::find(ffi::bytes(p, n)).map_or(-1, |e| e.index() as i32) }
    // The name's Symbol (0: there is no such number).
    fn enc_name(i: i32) -> Word { if i < 0 { 0 } else { Enc::at(i as usize).map_or(0, |e| Value::symbol(intern(e.name())).raw()) } }
    // 0: the fewest bytes of a character, 1: the most, 2: are the first 128 ASCII's.
    fn enc_is(i: i32, what: i32) -> i32 {
        use enc::Kind::*;
        let e = encoding(i);
        match what {
            0 => e.min_len() as i32,
            1 => match e.kind() {
                Single | Ascii | Dummy => 1,
                Sjis | Big5 | Gbk | Cp949 | Euc2 => 2,
                EucJp => 3,
                Utf8 | Utf16(_) | Utf32(_) | EucTw | Gb18030 | Mule => 4,
                Cesu8 => 6,
            },
            _ => e.ascii_compat() as i32,
        }
    }
    // `rb_enc_precise_mbclen` of the bytes (at least 1): -1 none, below that more are needed.
    fn enc_len(i: i32, p: Bytes, n: i64) -> i32 {
        let (e, s) = (encoding(i), ffi::bytes(p, n));
        match e.precise_len(s) {
            Some(n) => n as i32,
            None => if e.bad_len(s).1 { -2 } else { -1 },
        }
    }
    // The codepoint of the character at the start of the bytes.
    fn enc_code(i: i32, p: Bytes, n: i64) -> u32 { encoding(i).char_at(ffi::bytes(p, n)).map_or(0, |c| c.0 as u32) }
    // The bytes of a codepoint; Onigmo's error numbers: no character, too large.
    fn enc_code_len(i: i32, c: u32) -> i32 {
        let mut out = Vec::new();
        if encoding(i).encode(c, &mut out).is_ok() { out.len() as i32 } else if c > 0x10ffff { -401 } else { -400 }
    }

    // --- Arrays
    fn ary_new(n: i64, p: Words) -> Word {
        may_raise(|vm, _| {
            let elems = values(vm, p, n);
            Ok(vm.new_array(elems))
        })
    }
    fn ary_len(w: Word) -> i64 {
        if ffi::during_gc() {
            // A `dmark` that goes over the elements of an Array: the Array marks its own.
            return 0;
        }
        let vm = ffi::vm();
        elements(vm, w).len() as i64
    }
    fn ary_entry(w: Word, i: i64) -> Word {
        if ffi::during_gc() {
            return Value::NIL.raw();
        }
        let vm = ffi::vm();
        let e = elements(vm, w);
        let i = if i < 0 { i + e.len() as i64 } else { i };
        // (a negative index is past any end)
        let v = e.get(i as usize).copied().unwrap_or(Value::NIL);
        word(vm, v)
    }
    // The elements in an Array, of whatever class `w` is.
    fn ary_dup(w: Word) -> Word {
        may_raise(|vm, _| {
            let elems = elements(vm, w).to_vec();
            Ok(vm.new_array(elems))
        })
    }
    fn ary_push(w: Word, x: Word) -> Word {
        may_raise(|vm, _| {
            vm.check_frozen(array(vm, w))?;
            let (v, x) = (array(vm, w), value(vm, x));
            vm.heap.array_push(v, x);
            Ok(v)
        })
    }
    // 0: not in range (the caller sends `[]=`).
    fn ary_store(w: Word, i: i64, x: Word) -> i32 {
        let vm = ffi::vm();
        let (v, x) = (array(vm, w), value(vm, x));
        if vm.is_frozen(v) {
            return 0;
        }
        match usize::try_from(i).ok().and_then(|i| vm.heap.array_mut(v).unwrap().get_mut(i)) {
            Some(e) => *e = x,
            None => return 0,
        }
        1
    }
    // The VALUEs of the elements now, until the method returns.  The same place for the same Array
    // while it fits: a loop may ask at every turn.
    fn ary_ptr(w: Word) -> Words {
        if ffi::during_gc() {
            return std::ptr::NonNull::dangling().as_ptr();
        }
        let vm = ffi::vm();
        let elems = elements(vm, w).to_vec();
        let n = elems.len();
        let mut buffers = vm.ec.cext.frames.last_mut().unwrap().buffers.take().unwrap_or_default();
        let at = match buffers.iter().rposition(|b| b.of == w && n <= b.words.len()) {
            Some(i) => i,
            None => {
                // (an earlier one stays where it is for who has it, and is this Array's no more)
                let grown = buffers.iter_mut().filter(|b| b.of == w).map(|b| b.of = 0).count() > 0;
                buffers.push(Buffer { of: w, len: 0, words: vec![0; if grown { 2 * n } else { n }].into_boxed_slice() });
                buffers.len() - 1
            }
        };
        let b = &mut buffers[at];
        for (x, v) in b.words.iter_mut().zip(&elems) {
            *x = word(vm, *v);
        }
        b.words[n..b.len.max(n)].fill(0);
        b.len = n;
        let p = b.words.as_ptr();
        vm.ec.cext.frames.last_mut().unwrap().buffers = Some(buffers);
        p
    }

    // --- Hashes
    fn hash_new() -> Word { may_raise(|vm, _| Ok(vm.new_hash())) }
    fn hash_len(w: Word) -> i64 {
        let vm = ffi::vm();
        vm.hash(value(vm, w)).expect("garuby: a C extension used what is no Hash as one").len() as i64
    }
    // Entry `i` in order: its key (`what` 0) or value (1); undef for a deleted one, RAISED past the end.
    fn hash_entry(w: Word, i: i64, what: i32) -> Word {
        let vm = ffi::vm();
        let h = vm.hash(value(vm, w)).expect("garuby: a C extension used what is no Hash as one");
        match h.entry_at(i as usize) {
            None => RAISED,
            Some(None) => Value::UNDEF.raw(),
            Some(Some((k, v))) => word(vm, if what == 0 { k } else { v }),
        }
    }
    // An iteration starts (1) or ends (-1): a new key is refused meanwhile.
    fn hash_iterating(w: Word, by: i32) {
        let vm = ffi::vm();
        let v = value(vm, w);
        vm.hash_mut(v).add_iteration(by);
    }

    // --- numbers
    fn float_new(d: f64) -> Word { may_raise(|vm, _| Ok(vm.new_float(d))) }
    fn float_value(w: Word) -> f64 {
        let vm = ffi::vm();
        let v = value(vm, w);
        match v.kind() {
            Kind::Flonum => v.as_flonum(),
            Kind::Fixnum => v.as_fixnum() as f64,
            _ => vm.heap.float(v).or_else(|| vm.bignum_of(v).map(BigInt::to_f64)).unwrap_or(0.0),
        }
    }
    fn int_new(n: i64) -> Word { may_raise(|vm, _| Ok(vm.new_integer_i128(n as i128))) }
    fn uint_new(n: u64) -> Word { may_raise(|vm, _| Ok(vm.new_integer_i128(n as i128))) }
    // An Integer in a long (1), in an unsigned long only (2), in neither (0).
    fn int_fits(w: Word) -> i32 {
        let vm = ffi::vm();
        let v = value(vm, w);
        let Some(b) = vm.bignum_of(v) else { return 1 };
        if b.to_i64().is_some() { 1 } else if !b.neg && b.bits() <= 64 { 2 } else { 0 }
    }
    fn int_value(w: Word) -> i64 {
        let vm = ffi::vm();
        let v = value(vm, w);
        match vm.bignum_of(v) {
            None => v.as_fixnum(),
            Some(b) => {
                let low = b.mag.iter().take(2).rev().fold(0u64, |n, &d| n << 32 | d as u64) as i64;
                if b.neg { low.wrapping_neg() } else { low }
            }
        }
    }

    // --- instance variables, constants of the VM
    // undef: not set.
    fn ivar_get(w: Word, id: Word) -> Word {
        let vm = ffi::vm();
        let (v, id) = (value(vm, w), sym(id));
        if !vm.has_ivar(v, id) {
            return Value::UNDEF.raw();
        }
        let x = vm.get_ivar(v, id);
        word(vm, x)
    }
    fn ivar_set(w: Word, id: Word, x: Word) -> Word {
        may_raise(|vm, _| {
            let v = value(vm, w);
            let name = sym(id);
            // (a name without `@` is the extension's own: a frozen object takes it, as CRuby's caches do not)
            vm.check_frozen(v)?;
            let (v, x) = (value(vm, w), value(vm, x));
            vm.set_ivar_unchecked(v, name, x)?;
            Ok(x)
        })
    }
    fn gvar_get(id: Word) -> Word { may_raise(|vm, a| vm.gvar_get(sym(id), a.top())) }
    fn gvar_set(id: Word, x: Word) -> Word {
        may_raise(|vm, a| {
            let x = value(vm, x);
            vm.gvar_set(sym(id), x, a.top())?;
            Ok(Value::NIL)
        })
    }
    fn backref() -> Word {
        let vm = ffi::vm();
        let m = vm.last_match();
        word(vm, m)
    }
    fn set_backref(w: Word) {
        let vm = ffi::vm();
        let m = value(vm, w);
        vm.set_last_match(m)
    }
    fn freeze(w: Word) {
        let vm = ffi::vm();
        let v = value(vm, w);
        vm.freeze(v)
    }
    fn frozen(w: Word) -> i32 {
        let vm = ffi::vm();
        vm.is_frozen(value(vm, w)) as i32
    }

    // --- definitions
    // `sup` 0: a module.
    fn define_module(outer: Word, id: Word, sup: Word) -> Word {
        may_raise(|vm, a| {
            let outer = class_arg(vm, outer)?;
            let sup = if sup == 0 { None } else { Some(class_arg(vm, sup)?) };
            Ok(Value::class(super::define_class(vm, outer, sym(id), sup, a.top())?))
        })
    }
    // Mixes `m` in without its hooks.  `how`: 0 include, 1 prepend.
    fn mix(c: Word, m: Word, how: i32) -> Word {
        may_raise(|vm, _| {
            let (c, m) = (class_arg(vm, c)?, class_arg(vm, m)?);
            vm.check_class_frozen(c)?;
            vm.mix_in(c, m, how != 0)?;
            Ok(Value::NIL)
        })
    }
    // `vis`: 0 public, 1 private, 2 protected; + 4: `f` is `rb_f_notimplement`.
    fn def_method(c: Word, id: Word, f: usize, arity: i32, vis: i32) -> Word {
        may_raise(|vm, a| {
            let c = class_arg(vm, c)?;
            let mid = sym(id);
            if vis & 4 != 0 {
                vm.cext.unimplemented = Some(super::builtin_of(vm, f, arity)?);
            }
            let vis = vis & 3;
            let own = ["initialize", "initialize_copy", "initialize_clone", "initialize_dup", "respond_to_missing?"].contains(&mid.name().as_str());
            let vis = if vis == 1 || own { Visibility::Private } else if vis == 2 { Visibility::Protected } else { Visibility::Public };
            define(vm, c, mid, f, arity, vis, a.top())?;
            Ok(Value::NIL)
        })
    }
    fn undef_method(c: Word, id: Word) -> Word {
        may_raise(|vm, _| {
            let c = class_arg(vm, c)?;
            vm.set_method(c, sym(id), Method::Undef, Visibility::Public);
            Ok(Value::NIL)
        })
    }
    // `f` 0: undefined.
    fn def_alloc(c: Word, f: usize) -> Word {
        may_raise(|vm, _| {
            let c = class_arg(vm, c)?;
            vm.cext.allocs.insert(c, f);
            vm.reset_alloc();
            vm.methods_changed(None);
            Ok(Value::NIL)
        })
    }
    fn allocate(c: Word) -> Word {
        may_raise(|vm, a| {
            let c = class_arg(vm, c)?;
            super::instance_of(vm, c, a.top())
        })
    }
    // A T_DATA is about to be made of `c`: 1 if it had the default allocator, which it loses.
    fn data_class(c: Word) -> i32 {
        let vm = ffi::vm();
        match value(vm, c).as_class() {
            // (no warning for a class whose instances are not made by `allocate` anyway)
            Some(k) if k != ClassId::OBJECT && super::alloc_func(vm, k).is_none() && crate::builtins::class_alloc_kind(vm, k).is_some() => {
                vm.cext.allocs.insert(k, 0);
                vm.reset_alloc();
                vm.methods_changed(None);
                1
            }
            _ => 0,
        }
    }
    fn data_new(c: Word, ty: usize, data: usize, dmark: usize, dfree: usize) -> Word {
        may_raise(|vm, _| {
            let c = if c == 0 { ClassId::OBJECT } else { class_arg(vm, c)? };
            Ok(vm.new_external(c, CData { ty, data, dmark, dfree, flags: 0 }))
        })
    }
    // The `struct gcx_data` of a T_DATA, which does not move; NULL if it is none.
    fn data(w: Word) -> *const CData {
        if let Some(c) = ffi::tracer() {
            return c.peek_data(w).map_or(std::ptr::null(), |p| p.cast_const().cast());
        }
        let vm = ffi::vm();
        let v = value(vm, w);
        vm.heap.external_mut::<CData>(v).map_or(std::ptr::null(), |d| std::ptr::from_mut(d).cast_const())
    }

    // --- GC
    // (outside of a `dmark` nothing, as CRuby's)
    fn gc_mark(w: Word) {
        if let Some(c) = ffi::tracer() {
            c.mark_word(w);
        }
    }
    fn during_gc() -> i32 { ffi::during_gc() as i32 }
    fn gc_address(at: usize, add: i32) {
        if ffi::during_gc() {
            // (from a `dfree`)
            return ffi::take_back(at);
        }
        let c = &mut ffi::vm().cext;
        if add != 0 { c.addresses.push(at) } else { c.unregister(at) }
    }
    fn gc_keep(w: Word) { ffi::vm().heap.handles.keep_for_ever(w) }
    // Zeroed bytes that go with the frame at the latest, and whose words are looked at as a stack's.
    fn buffer_new(n: i64) -> Words {
        let words = vec![0; (n.max(1) as usize).div_ceil(8)].into_boxed_slice();
        let p = words.as_ptr();
        ffi::vm().ec.cext.frames.last_mut().unwrap().buffers.get_or_insert_default().push(Buffer { of: 0, len: 0, words });
        p
    }
    fn buffer_free(p: Words) {
        for buffers in ffi::vm().ec.cext.frames.iter_mut().rev().filter_map(|f| f.buffers.as_mut()) {
            if let Some(i) = buffers.iter().rposition(|b| b.words.as_ptr() == p) {
                buffers.swap_remove(i);
                return;
            }
        }
    }

    // --- errors
    // The pending error as an exception object (a `break`, `throw`, ... too): it is taken.
    fn take_error() -> Word {
        let vm = ffi::vm();
        let e = vm.cext.pending.take().expect("no error is pending");
        let v = vm.error_value(e);
        word(vm, v)
    }
    // What `take_error` gave is pending again, as it was.
    fn again(w: Word) -> Word {
        let vm = ffi::vm();
        let e = vm.error_from(value(vm, w));
        vm.cext.pending = Some(e);
        RAISED
    }
    // CRuby's tag of it: 1 `return`, 2 `break`, 7 `throw`, 6 an exception.
    fn error_tag(w: Word) -> i32 {
        use crate::heap::JumpKind;
        let vm = ffi::vm();
        vm.error_from(value(vm, w)).jump.map_or(6, |j| match j.kind {
            JumpKind::Return => 1,
            JumpKind::Break => 2,
            JumpKind::Throw => 7,
            JumpKind::Kill => 8,
        })
    }
    // Runs the handlers of the signals that came (`Vm::taken`: where an exception was stopped, too).
    fn check_ints() -> Word { may_raise(|vm, a| vm.check_ints_blocking(a.top()).map(|()| Value::NIL)) }
    // "file:line: " of the Ruby code running, or nil.
    fn place() -> Word { may_raise(|vm, _| Ok(match vm.user_place(0) { Some(p) => vm.new_string(p.into_bytes()), None => Value::NIL })) }
    // What C handles; `$!` for the Ruby code called from here is that only if no `rescue`
    // around the call has one (as CRuby finds it), and no `break` or `throw`.
    fn errinfo() -> Word {
        let vm = ffi::vm();
        let v = vm.ec.cext.frames.last().unwrap().errinfo;
        word(vm, v)
    }
    fn set_errinfo(w: Word) {
        let vm = ffi::vm();
        let v = value(vm, w);
        let f = vm.ec.cext.frames.last_mut().unwrap();
        f.errinfo = v;
        let seen = if f.outer != Value::NIL { f.outer } else if v != Value::NIL && vm.error_from(v).jump.is_some() { Value::NIL } else { v };
        vm.set_errinfo(seen)
    }

    // The tag of the `rb_block_call` whose block the frame runs: sets it, or (0) gives it, 0 if none.
    fn break_tag(w: Word) -> Word {
        let f = ffi::vm().ec.cext.frames.last_mut().unwrap();
        if w != 0 {
            f.break_tag = w;
        }
        f.break_tag
    }
    fn stack_is_low() -> i32 { ffi::vm().check_native_stack().is_err() as i32 }

    // --- loading
    fn require(p: Bytes, n: i64) -> Word { may_raise(|vm, a| crate::require::require(vm, &text(p, n), None, a.top())) }
    // The address of `symbol` in the extension that was loaded as `feature`, or 0.
    fn resolve(feature: Bytes, n: i64, symbol: *const u8, len: i64) -> usize {
        let vm = ffi::vm();
        let f = text(feature, n);
        let f = f.strip_suffix(super::EXT).or_else(|| f.strip_suffix(".so")).unwrap_or(&f);
        let end = format!("/{f}{}", super::EXT);
        let Ok(name) = CString::new(text(symbol, len)) else { return 0 };
        vm.cext.libs.iter().find(|l| l.0.ends_with(&end)).map_or(0, |l| ffi::symbol(l.1, &name))
    }

    // Of an IO: `io::for_c`; -2: `w` is none.
    fn io(w: Word, what: i32) -> i64 {
        let vm = ffi::vm();
        crate::io::for_c(vm, value(vm, w), what).unwrap_or(-2)
    }
    // What C wrote in its copy of an IO: `io::from_c`.
    fn io_set(w: Word, what: i32, n: i64) {
        let vm = ffi::vm();
        let v = value(vm, w);
        crate::io::from_c(vm, v, what, n);
    }
    fn io_set_path(w: Word, path: Word) {
        let vm = ffi::vm();
        let p = vm.string_bytes(value(vm, path)).map(<[u8]>::to_vec);
        let v = value(vm, w);
        crate::io::set_path_from_c(vm, v, p);
    }
    // 0: the path (or nil), 1: what is read ahead.
    fn io_string(w: Word, what: i32) -> Word {
        let vm = ffi::vm();
        let v = value(vm, w);
        let s = crate::io::string_for_c(vm, v, what);
        word(vm, s)
    }
    // Waits for `n` pairs (descriptor, events), for at most `usec` (-1: for ever): an Array of what is there, or nil.
    fn poll(p: Words, n: i64, usec: i64) -> Word {
        let fds = ffi::words(p, 2 * n).chunks(2).map(|p| crate::signal_os::PollFd::new(Value::from_raw(p[0]).as_fixnum() as i32, Value::from_raw(p[1]).as_fixnum() as i16)).collect();
        may_raise(|vm, a| crate::io::poll_for_c(vm, fds, usec, a.top()))
    }

    // `n` bytes more from malloc for extensions.  Not a GC point.
    fn malloced(n: i64) {
        if !ffi::during_gc() {
            ffi::vm().heap.charge(n as usize);
        }
    }
}

/// The String of the bytes of `v`, which is frozen, that lives; else `v`, from now on.
fn intern_string(vm: &mut Vm, v: Value) -> Value {
    let mut key = vm.string_bytes(v).expect("a String").to_vec();
    key.push(vm.heap.tag(v).enc().index() as u8);
    if let Some(s) = vm.cext.interned.strings.get(&key[..]).and_then(|&w| vm.heap.handles.get(w)) {
        return s;
    }
    let w = word(vm, v);
    let (handles, i) = (&vm.heap.handles, &mut vm.cext.interned);
    if i.strings.len() >= i.limit {
        i.strings.retain(|_, w| handles.get(*w).is_some());
        i.limit = (2 * i.strings.len()).max(1024);
    }
    i.strings.insert(key.into(), w);
    v
}

/// The type of an object of this kind; 0: its class says.
fn heap_type(k: HeapKind) -> i32 {
    match k {
        HeapKind::Float => 0x04,
        HeapKind::String => 0x05,
        HeapKind::Regexp => 0x06,
        HeapKind::Array => 0x07,
        HeapKind::Hash => 0x08,
        HeapKind::Range => 0x09,
        HeapKind::Bignum => 0x0a,
        HeapKind::MatchData => 0x0d,
        HeapKind::Io => 0x0b,
        HeapKind::Data | HeapKind::Proc | HeapKind::Method | HeapKind::Binding | HeapKind::Fiber => 0x0c,
        _ => 0,
    }
}

/// The type of an object that is a T_OBJECT, T_STRUCT, T_FILE, ... by its class.
fn plain_type(vm: &Vm, v: Value) -> i32 {
    let c = vm.class_of(v);
    let is = |name: &str| match vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern(name)).map(|k| k.kind()) {
        Some(Kind::Class(k)) => vm.subclass_of(c, k),
        _ => false,
    };
    let types = [("Struct", 0x09), ("Data", 0x09), ("IO", 0x0b), ("Rational", 0x0f), ("Complex", 0x0e), ("Time", 0x0c), ("Encoding", 0x0c), ("Thread", 0x0c)];
    types.iter().find(|t| is(t.0)).map_or(0x01, |t| t.1)
}
