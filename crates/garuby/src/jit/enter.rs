//! The two places where the JIT leaves what Rust checks (docs/unsafe.md J3, J4): the call of
//! machine code, and the entries machine code calls with the VM as a raw pointer.  Their
//! bodies are safe code (`jit/rt.rs`).

use crate::value::Value;
use crate::vm::{Frame, Vm};

/// Runs the body at `body` on the frame whose registers are at `regs` and whose record is at
/// `frame`.  The body is one this VM's backend installed.
pub(crate) fn call(vm: &mut Vm, body: usize, regs: usize, frame: usize) -> u64 {
    let trampoline = vm.jit.trampoline;
    debug_assert!(vm.jit.owns(body), "{body:#x} is no code of ours");
    // J3: `body` is from `Jit::entries`, the code our compiler made for this VM, and the
    // trampoline is its backend's.  The VM is not touched here until the body returns; the
    // body's helpers borrow it (J4).
    unsafe { jissan::mem::call(trampoline, body, vm as *mut Vm as usize, regs, frame) }
}

/// `Interp`: the interpreter's op before `pc` (`Vm::jit_op`) of the function `func`, in the
/// frame whose record is at `frame` (`r13`) and whose registers are at `regs` (`rbx`).  The
/// two addresses are only compared here: the record may be one that machine code wrote and
/// no helper has made yet (docs/jit.md 5.7), and an op of `run`'s loop needs none.
pub(crate) extern "sysv64" fn jit_op(vm: *mut Vm, pc: u64, frame: usize, regs: usize, func: u64) -> u64 {
    // J4: `vm` is the pinned register `call` set; the Rust frame that entered the body uses
    // nothing of the VM until the body returns, so this is the only reference in use.
    let vm = unsafe { &mut *vm };
    vm.jit_op_native(pc as usize, crate::insn::FuncId(func as u32), frame, regs)
}

/// The record at `frame` gets the pc, if it is made (else false: `Vm::jit_fill` first).
#[inline(always)]
pub(crate) fn record_pc(frame: usize, pc: u32) -> bool {
    // J4e: `frame` is the pinned register `r13`: the record of the frame that runs, in the
    // frame stack of the context running (the interpreter pushed it, or machine code wrote
    // it below the limit of `Ctx::jit_limit`).  The stack's length was just brought up to
    // it (`Vm::jit_len`), and no reference into the stack is in use here.
    unsafe { (*(frame as *mut Frame)).jit_pc(pc) }
}

/// `jit_op` for a body whose frame is the one on top of the frame stack (not `BodyInfo::native`).
pub(crate) extern "sysv64" fn jit_op_top(vm: *mut Vm, pc: u64) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    vm.jit_op_top(pc as usize)
}

/// A side exit (`Vm::jit_exit`): `saved` is what the stub's code pushed, `frame` the record
/// of the frame that leaves (`r13`).
pub(crate) extern "sysv64" fn jit_exit(vm: *mut Vm, id: u64, saved: *const u64, frame: *const Frame) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    let words = jissan::SAVED_WORDS + vm.jit.exits[id as usize].stack as usize;
    // J4d: the code that calls this pushed `SAVED_WORDS` words under its body's native frame
    // and passes their address (jissan's emitter); the record has the frame's size.  Nothing
    // else reads or writes them until this returns.
    let saved = unsafe { std::slice::from_raw_parts(saved, words) };
    vm.jit_exit(id as usize, saved, frame as usize)
}

/// The thunk's call (`Vm::jit_run`): the interpreter runs the frame whose record machine code
/// wrote at `frame`.
pub(crate) extern "sysv64" fn jit_run(vm: *mut Vm, frame: *const Frame) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    vm.jit_run(frame as usize)
}

/// The class of the receiver of a native call, for its guard.  It allocates nothing and
/// reads no frame.
pub(crate) extern "sysv64" fn jit_class(vm: *mut Vm, v: u64) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    vm.class_of(Value::from_raw(v)).0 as u64
}

/// Makes `frames` (a context's frame stack) `depth` records long: machine code pushes a
/// frame by writing its record and pops it by returning, without the length.  `depth` is from
/// machine code's `r13` (`Vm::jit_sync`).
pub(crate) fn set_frames(frames: &mut Vec<Frame>, depth: usize) {
    if depth <= frames.len() {
        frames.truncate(depth);
    } else {
        assert!(depth <= frames.capacity(), "a frame record past the frame stack");
        // J4f: the records up to `depth` are within the capacity (checked), and each was
        // written whole by the interpreter (a frame it pushed and popped since) or by machine
        // code (`lower::frame_record`, every field but `dst`, which is not read of such a
        // frame and is an integer whatever it holds).
        unsafe { frames.set_len(depth) }
    }
}

/// The entries for single ops (docs/jit.md 5.9): each borrows the VM as `jit_op` does and calls
/// the safe function of the same name (`jit/rt.rs`) on values that machine code passes in
/// registers.  The `jit_do_*` do an op whole (`Vm::jit_direct`); the others keep no value.
macro_rules! op_entries {
    ($($name:ident($($arg:ident: $conv:expr),*);)*) => {
        $(pub(crate) extern "sysv64" fn $name(vm: *mut Vm, $($arg: u64),*) -> u64 {
            // J4j: as `jit_op` (J4): `vm` is the pinned register `call` set, and the only
            // reference to the VM in use while machine code runs.
            let vm = unsafe { &mut *vm };
            vm.$name($($conv($arg)),*)
        })*
    };
}

op_entries! {
    jit_getlocal(e: Value::from_raw, p: low);
    jit_setlocal(e: Value::from_raw, p: low, x: Value::from_raw);
    jit_getlocal0(e: Value::from_raw, i: low);
    jit_setlocal0(e: Value::from_raw, i: low, x: Value::from_raw);
    jit_aref(x: Value::from_raw, i: Value::from_raw);
    jit_aset(r: Value::from_raw, i: Value::from_raw, y: Value::from_raw);
    jit_size(x: Value::from_raw, bop: low);
    jit_ltlt(r: Value::from_raw, x: Value::from_raw);
    jit_eqq(r: Value::from_raw, x: Value::from_raw, site: low);
    jit_check_shape(r: Value::from_raw, shape: low, class: low);
    jit_rotate(r: Value::from_raw, n: Value::from_raw, site: low);
    jit_aset_part(r: Value::from_raw, at: Value::from_raw, n: Value::from_raw, with: Value::from_raw, site: low);
    jit_getivar_at(s: Value::from_raw, shape: low, index: low, at: id);
    jit_setivar_at(s: Value::from_raw, x: Value::from_raw, shape: low, index: low, at: id);
    jit_attr_get(r: Value::from_raw, site: low);
    jit_attr_set(r: Value::from_raw, x: Value::from_raw, site: low);
    jit_const(frame: id, ic: low);
    jit_cref(frame: id);
    jit_to_array(x: Value::from_raw);
    jit_array_element(x: Value::from_raw, i: low);
    jit_new_float(bits: id, frame: id);
    jit_new_float_top(bits: id, frame: id);
    jit_yield(frame: id, regs: id, at: id, argc: id);
    jit_finish_clone(n: slot, frame: slot);
    jit_iter_new(recv: Value::from_raw, frame: slot);
    jit_iter_push(arr: Value::from_raw, v: Value::from_raw);
    jit_send_sym(frame: id, regs: id, at: id, x: Value::from_raw, sn: id);
    jit_do_send(pc: id, frame: id, regs: id, func: id);
    jit_do_ltlt(pc: id, frame: id, regs: id, func: id);
    jit_do_plain(pc: id, frame: id, regs: id, func: id);
    jit_do_aset(pc: id, frame: id, regs: id, func: id);
    jit_do_size(pc: id, frame: id, regs: id, func: id);
    jit_do_const(pc: id, frame: id, regs: id, func: id);
    jit_do_yield(pc: id, frame: id, regs: id, func: id);
    jit_do_other(pc: id, frame: id, regs: id, func: id);
    jit_do_binary(pc: id, frame: id, regs: id, func: id);
    jit_do_builtin(pc: id, frame: id, regs: id, func: id);
}

/// An immediate operand of machine code.
fn low(x: u64) -> u32 { x as u32 }
fn id(x: u64) -> u64 { x }
fn slot(x: u64) -> usize { x as usize }

/// `GARUBY_JIT_STATS`: the call of `jit_op` numbered `n` is made.
pub(crate) extern "sysv64" fn jit_count(vm: *mut Vm, n: u64) -> u64 {
    // J4i: as `jit_op`.
    let vm = unsafe { &mut *vm };
    vm.jit.counted[n as usize].2 += 1;
    0
}

/// Interrupt stress (`Vm::int_stress_tick`), at a loop's turn.
pub(crate) extern "sysv64" fn jit_int_stress(vm: *mut Vm) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    vm.int_stress_tick();
    0
}

/// Exit stress (`Vm::jit_stress`).
pub(crate) extern "sysv64" fn jit_stress(vm: *mut Vm) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    vm.jit_stress()
}
