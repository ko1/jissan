//! The two places where the JIT leaves what Rust checks (docs/unsafe.md J3, J4): the call of
//! machine code, and the entries machine code calls with the VM as a raw pointer.  Their
//! bodies are safe code (`jit/rt.rs`).

use crate::vm::Vm;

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

/// `Interp`: the interpreter's op before `pc` (`Vm::jit_op`).
pub(crate) extern "sysv64" fn jit_op(vm: *mut Vm, pc: u64) -> u64 {
    // J4: `vm` is the pinned register `call` set; the Rust frame that entered the body uses
    // nothing of the VM until the body returns, so this is the only reference in use.
    let vm = unsafe { &mut *vm };
    vm.jit_op(pc as usize)
}

/// A side exit (`Vm::jit_exit`): `saved` is what the stub's code pushed.
pub(crate) extern "sysv64" fn jit_exit(vm: *mut Vm, id: u64, saved: *const u64) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    let words = jissan::SAVED_WORDS + vm.jit.exits[id as usize].stack as usize;
    // J4d: the code that calls this pushed `SAVED_WORDS` words under its body's native frame
    // and passes their address (jissan's emitter); the record has the frame's size.  Nothing
    // else reads or writes them until this returns.
    let saved = unsafe { std::slice::from_raw_parts(saved, words) };
    vm.jit_exit(id as usize, saved)
}

/// Exit stress (`Vm::jit_stress`).
pub(crate) extern "sysv64" fn jit_stress(vm: *mut Vm) -> u64 {
    // J4: as `jit_op`.
    let vm = unsafe { &mut *vm };
    vm.jit_stress()
}
