//! The JIT compiler (docs/jit.md).  Stage 2, first light: a function that reaches the threshold
//! is compiled (BASSAN -> KASSAN `build` -> TOSSAN `lower` -> `jissan`) and its `Op::Enter`
//! names the machine code (`ENTER_JIT`).  Fixnum `opt_*` ops are machine code under guards; every other
//! instruction is a call of the interpreter's code for its op (`Vm::jit_op`).
//!
//! In JIT mode `lower` puts `Op::Enter` first in every function and `Op::LoopHead` first in
//! every loop header (code.rs), and keeps its map (`Unit::maps`).  The interpreter counts in
//! the op up to the threshold; then the function is compiled, or the loop alone (`osr`,
//! docs/jit.md 5.11: the frame that is running goes on in its machine code), and the op
//! names the machine code.

pub mod build;
#[allow(unsafe_code)] // the call of machine code and the entries it calls (docs/unsafe.md J3, J4)
pub(crate) mod enter;
mod frames;
pub mod inline;
pub mod kassan;
pub mod lower;
pub mod opt;
pub mod osr;

use crate::code::{Code, ENTER_CALLS, ENTER_JIT, LowerMap, Op};
use crate::insn::{FuncId, Insn};
use crate::vm::Vm;
use crate::vm::jit_clone::{Chain, FinishInfo};

/// What a body returns when an exception is on its way (`Vm::jit_err`); no `Value` has these
/// bits (docs/jit.md 3.4).
pub const EXC: u64 = 0x44;
/// What a body returns when the interpreter is to go on with the frame on top, at its pc (a
/// side exit; an op that changed the frames).  No `Value` either.  Anything else a body
/// returns is the value its frame returns.
pub const CONT: u64 = 0x54;
/// What a helper for one op returns when the op is not its case (`Vm::jit_getivar` and the
/// others): the interpreter's code does it.  No `Value`.
pub const MISS: u64 = CONT;
/// In the pc that machine code passes to `jit_op`: the op may be one `Vm::jit_step` does.
pub const STEP: usize = 1 << 31;
/// The functions that do an op for machine code without `slow_op`'s dispatch
/// (`Vm::jit_direct`, `Helpers::direct`): `send_op`, `opt_ltlt`, `opt_plain`, `opt_aset`,
/// `opt_size`, `get_constant`, `invoke_block_op`, `other_op`.
pub const DIRECT_SEND: u8 = 0;
pub const DIRECT_LTLT: u8 = 1;
pub const DIRECT_PLAIN: u8 = 2;
pub const DIRECT_ASET: u8 = 3;
pub const DIRECT_SIZE: u8 = 4;
pub const DIRECT_CONST: u8 = 5;
pub const DIRECT_YIELD: u8 = 6;
pub const DIRECT_OTHER: u8 = 7;
/// `other_op` after `Vm::jit_step_binary`: a binary `opt_*` op.
pub const DIRECT_BINARY: u8 = 8;
/// A send whose cache held a builtin called plainly when the body was made: `Vm::send_builtin`.
pub const DIRECT_BUILTIN: u8 = 9;
/// A larger function is left to the interpreter.
const MAX_INSTS: usize = 10_000;

/// The `arg` of the exit every body has for "`jit_op` did not return 0": no pc, no stores.
pub const EXIT_EXC: usize = 0;

/// A stub's record, by the number its code passes to `jit_exit`: all that an exit is besides
/// that number (docs/jit-survey.md C4).
#[derive(Clone, Copy, Debug)]
pub struct ExitInfo {
    /// The pc the frame goes on at; `NO_PC`: the `EXIT_EXC` exit.
    pub pc: u32,
    /// How often it was taken.
    pub count: u32,
    /// Its stores: `len` of `Jit::exit_moves` from `moves`, then `doubles` more whose places
    /// hold doubles: their words are made after the others are stored (`Vm::jit_exit_box`).
    pub moves: u32,
    pub len: u16,
    pub doubles: u16,
    /// The words of its body's native frame (above the saved registers).
    pub stack: u16,
    /// Its body (`Jit::entries`).
    pub entry: u32,
    /// In a clone: the frames it pushes (`Jit::chains`); else `NO_CHAIN`.
    pub chain: u32,
    /// The end of a loop's body (`Kassan::Leave`): taken as often as the loop ends, and not
    /// counted against the body.
    pub leave: bool,
    /// After an op, for an object's shape (`Kassan::GuardShape`): of no op in particular.
    pub shape: bool,
}

/// `ExitInfo::chain` of an exit that pushes no frame.
pub const NO_CHAIN: u32 = u32::MAX;

/// `Jit::profile`: what the send of a binary `opt_*` op saw (the op's own case in `run`, two
/// Fixnums, records nothing).  Two Fixnums: an overflow, a zero divisor, a redefined operator.
pub const SAW_FIXNUM: u8 = 1;
/// Two flonums (also from `Vm::opt_float`, which does the op without the send).
pub const SAW_FLONUM: u8 = 2;
/// Floats and Fixnums otherwise (also from `Vm::opt_float`).
pub const SAW_FLOAT: u8 = 4;
pub const SAW_OTHER: u8 = 8;
/// A Fixnum that a double holds exactly (|n| <= 2^53) and a flonum, from `Vm::opt_float`.
pub const SAW_FIX_FLO: u8 = 16;
/// A flonum and such a Fixnum.
pub const SAW_FLO_FIX: u8 = 32;

/// A store of an exit, in 8 bytes: the register, and where its value is (`Jit::place`).
#[derive(Clone, Copy, Debug)]
pub struct ExitMove {
    pub slot: u32,
    place: u32,
}

impl ExitMove {
    pub(crate) fn same_place(&self, o: &ExitMove) -> bool { self.place == o.place }
}

/// `ExitMove::place`: the kind in the top 3 bits.
const PLACE_REG: u32 = 0;
const PLACE_STACK: u32 = 1;
const PLACE_SLOT: u32 = 2;
/// The low 29 bits, sign-extended.
const PLACE_IMM: u32 = 3;
/// `Jit::exit_consts[n]`.
const PLACE_CONST: u32 = 4;
/// A double: in the saved float register `n`, in word `n` of the native frame.
const PLACE_XMM: u32 = 5;
const PLACE_FSTACK: u32 = 6;
const PLACE_SHIFT: u32 = 29;

/// What the cache misses of a send site saw (`Vm::jit_saw_class`): the classes of its
/// receivers, the first four of them, and how often the cache missed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Recv {
    pub classes: [u32; 4],
    pub n: u8,
    /// More than four classes.
    pub more: bool,
    pub misses: u32,
}

/// A compiled function.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// Its machine code.
    pub body: usize,
    /// A `return` op of its code and the register that reads: where the value of a frame that
    /// `run` must leave itself (entered from Rust, or with a block) goes.
    pub ret: (u32, u32),
    pub func: u32,
    /// One of its stubs taken this often: the body is given up (0: never, or it was).
    pub limit: u32,
    /// A loop's body: the pc of its `loop_head` op, which enters it (0: a function's).
    pub head: u32,
}

/// How often a function is compiled: a body is given up when one of its exits has been taken
/// `GARUBY_JIT_EXIT_LIMIT` times, twice that for the next body (docs/jit-survey.md C10); after the
/// last one the function is the interpreter's.
pub const MAX_BODIES: u8 = 3;
pub const DEFAULT_EXIT_LIMIT: u32 = 100;
/// The Float ops the interpreter records after a side exit that may have been for flonums
/// the profile had not seen (`Vm::jit_learn`): each costs about 5 times the op in `run`.
pub const LEARN_OPS: u32 = 1 << 16;

/// What is known of a body besides its `Entry` (which `enter_jit` reads).
#[derive(Clone, Copy, Debug)]
pub struct BodyInfo {
    /// The class of `self` it assumes.
    pub self_class: Option<u32>,
    /// Its patch points were made jumps: what it assumed of the method tables is gone.
    pub patched: bool,
    /// Its patch points: `len` of `Jit::patch_sites` from `sites`.
    sites: u32,
    len: u32,
    /// It calls natively, or was made when a cell for its function existed: its calls of
    /// `jit_op` tell its frame, so that it may run with the frame stack's length and `sp` not
    /// up to date.  Else it is entered from the interpreter only (which keeps them), and a
    /// native call of its function runs the thunk.
    pub native: bool,
    /// Machine code may call it: `native`, and its native frame is small (`MAX_NATIVE_WORDS`).
    pub(crate) direct: bool,
}

/// A function's body that was retired for what it assumed (a method redefined, `self` of
/// another class) is made again this often with native calls; then without.
pub const MAX_REDONE: u8 = 8;
/// And this often for sends that could be native calls only after it was compiled.
pub const MAX_RELINKED: u8 = 4;
/// The frames of a native call site that `Vm::jit_fill` makes before the callee's frames are
/// taken to need their record, and the caller's body is made again to write it.
pub const FILLS: u8 = 64;
/// A function whose bodies were left this often, for good, for the shape of an object has no
/// instance variable op that leaves (`Kassan::Ivar`).
pub const MAX_SHAPES_LEFT: u8 = 2;
/// The cells: the (function, class of `self`) pairs that machine code calls natively.  A
/// send past them is the interpreter's.
pub const CELLS: usize = 1024;
/// A body with a larger native frame is not called natively: `MAX_FRAMES` frames of machine
/// code are on the native stack between two checks of it (`Vm::run`'s), and a fiber's has
/// 1 MiB to spare (fiber.rs `NATIVE_MARGIN`): 10,000 frames of 64 bytes are 640 KiB.
const MAX_NATIVE_WORDS: u32 = 7;

/// `Jit::cells`: at a fixed place in the VM, so that a call is `call [r12 + n]`.
pub struct Cells([usize; CELLS]);

impl Default for Cells {
    fn default() -> Self { Cells([0; CELLS]) }
}

/// The constants that machine code reads without the interpreter: at most so many.
pub const CONSTS: usize = 512;
/// A constant found changed this often is the interpreter's from then on.
pub const MAX_CONST_CHANGES: u8 = 3;

/// `Jit::const_vals`: at a fixed place in the VM, as `Cells`.  Roots of the collector.
pub struct ConstVals(pub(crate) [crate::value::Value; CONSTS]);

impl Default for ConstVals {
    fn default() -> Self { ConstVals([crate::value::Value::NIL; CONSTS]) }
}

/// A constant that a body depends on: `name` as the scope `cref` finds it.
#[derive(Clone, Copy, Debug)]
pub struct ConstKey {
    pub name: u32,
    pub cref: u32,
    /// How often it was found changed.
    pub changes: u8,
}

/// Where machine code finds what a native call reads and writes: the fields of a frame
/// record, and (from the VM) the frame serial, the limit of native calls and the cells.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub frame_size: i32,
    pub f_func: i32,
    pub f_base: i32,
    pub f_pc: i32,
    pub f_blk: i32,
    pub f_own: i32,
    pub f_cref: i32,
    pub f_flags: i32,
    pub f_owner: i32,
    pub f_mid: i32,
    pub f_home: i32,
    /// The flags of a frame that machine code pushes.
    pub native_flags: u32,
    pub no_block: u32,
    pub vm_frame_serial: i32,
    pub vm_limit: i32,
    /// `interrupt::Words::flag` of the `Vm`.
    pub vm_int_flag: i32,
    pub vm_cells: i32,
    pub vm_clone_runs: i32,
    /// A block on `Ctx::blocks` (`BlockRef`): its size, its function, whether it is a lambda,
    /// its `self` and its environment; and where the VM has the address of the first.
    pub b_size: i32,
    pub b_func: i32,
    pub b_lambda: i32,
    pub b_self: i32,
    pub b_env: i32,
    pub vm_blocks: i32,
    /// `Jit::const_vals`.
    pub vm_consts: i32,
}

/// A native call site, for the callee's frame record (`Vm::jit_fill`): the callee and its
/// method entry, and where the caller is at the call (its frame's size: the callee's
/// registers start there; the pc of its record while the callee runs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Desc {
    pub func: u32,
    pub owner: u32,
    pub mid: u32,
    pub cref: u32,
    pub frame: u32,
    pub pc: u32,
    /// A `yield` site: the callee is the block of the caller's frame (`func`: its function,
    /// which the site's guard compared), and the rest of its record is from the block.
    pub block: bool,
}

/// The class of a cell for a body that is called with `self` of any class (a block's, called
/// by `yield`): no class has this number.
pub const ANY_CLASS: u32 = u32::MAX;

/// The addresses machine code calls, and where it reads the VM.
pub struct Helpers {
    pub op: usize,
    /// `op` is `jit_op` (not `jit_op_top`).
    pub native: bool,
    pub exit: usize,
    pub stress: usize,
    /// `GARUBY_JIT_STATS`: called before each call of `op` (0: none).
    pub count: usize,
    pub class_of: usize,
    /// The helpers for single ops (`enter::jit_getlocal` and the others).
    pub getlocal: usize,
    pub setlocal: usize,
    /// `enter::jit_getlocal0`, `enter::jit_setlocal0`: a variable of the environment itself.
    pub getlocal0: usize,
    pub setlocal0: usize,
    pub aref: usize,
    pub aset: usize,
    pub size: usize,
    pub ltlt: usize,
    pub eqq: usize,
    /// `GARUBY_JIT_CHECK`: called before each access whose shape test was left out (0: none).
    pub check_shape: usize,
    /// By `kassan::Leaf`.
    pub leaf: [usize; 2],
    /// `Vm::jit_size`'s operand for `size` and for `length`.
    pub bops: (u32, u32),
    pub getivar: usize,
    pub setivar: usize,
    pub attr_get: usize,
    pub attr_set: usize,
    /// `enter::jit_const`.
    pub constant: usize,
    /// `enter::jit_cref`.
    pub cref: usize,
    /// `enter::jit_to_array`, `enter::jit_array_element`.
    pub to_array: usize,
    /// `enter::jit_new_float`.
    pub new_float: usize,
    pub array_element: usize,
    /// `enter::jit_yield`.
    pub yield_block: usize,
    /// `enter::jit_finish_clone`.
    pub finish: usize,
    /// `enter::jit_iter_new`, `enter::jit_iter_push`.
    pub iter_new: usize,
    pub iter_push: usize,
    pub send_sym: usize,
    /// By `DIRECT_*`.
    pub direct: [usize; 10],
    /// The offset of `Vm::redefined[0]` (16-bit entries), Integer's bit and Float's.
    pub redefined: (usize, i64, i64),
    pub layout: Layout,
    pub heap: HeapInfo,
    pub poll: PollBy,
    /// `GARUBY_INT_STRESS`: called after each `Poll` (0: none).
    pub int_stress: usize,
}

/// How a loop in machine code sees an interrupt (docs/interrupts.md 3; `GARUBY_JIT_POLL`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PollBy {
    /// (for measuring only: not at all)
    None,
    /// A word in memory is compared.
    Flag,
    /// (for measuring only) A load.
    Load,
    /// (for measuring only) A patch point.
    Nop,
    /// (for measuring only) The jumps to the loop's header.
    Jump,
}

/// For heap reads in line (`Vm::jit_heap`): whether they are made (`GARUBY_JIT_HEAP=0`: not),
/// Array's bit in `Vm::redefined`, the entry of `[]=` there, and the two marks of a cached
/// slot that is not a plain object's in-line one.
#[derive(Clone, Copy)]
pub struct HeapInfo {
    pub on: bool,
    pub array_flag: i64,
    pub aset: u32,
    pub no_slot: u32,
    pub slow_slot: u32,
    /// Where the heap's `top` and `limit` are from the VM (an allocation in line).
    pub top: i32,
    pub limit: i32,
}

/// `native`: the body calls natively or may be called so.
fn helpers(native: bool, stats: bool, heap: bool, check: bool, poll: PollBy, int_stress: bool) -> Helpers {
    let addr = |f: *const ()| f as usize;
    Helpers {
        native,
        op: if native { addr(enter::jit_op as *const ()) } else { addr(enter::jit_op_top as *const ()) },
        exit: addr(enter::jit_exit as *const ()),
        stress: addr(enter::jit_stress as *const ()),
        count: if stats { addr(enter::jit_count as *const ()) } else { 0 },
        class_of: addr(enter::jit_class as *const ()),
        getlocal: addr(enter::jit_getlocal as *const ()),
        setlocal: addr(enter::jit_setlocal as *const ()),
        getlocal0: addr(enter::jit_getlocal0 as *const ()),
        setlocal0: addr(enter::jit_setlocal0 as *const ()),
        aref: addr(enter::jit_aref as *const ()),
        aset: addr(enter::jit_aset as *const ()),
        size: addr(enter::jit_size as *const ()),
        ltlt: addr(enter::jit_ltlt as *const ()),
        eqq: addr(enter::jit_eqq as *const ()),
        check_shape: if check { addr(enter::jit_check_shape as *const ()) } else { 0 },
        leaf: [addr(enter::jit_rotate as *const ()), addr(enter::jit_aset_part as *const ())],
        bops: Vm::jit_size_bops(),
        getivar: addr(enter::jit_getivar_at as *const ()),
        setivar: addr(enter::jit_setivar_at as *const ()),
        attr_get: addr(enter::jit_attr_get as *const ()),
        attr_set: addr(enter::jit_attr_set as *const ()),
        constant: addr(enter::jit_const as *const ()),
        cref: addr(enter::jit_cref as *const ()),
        to_array: addr(enter::jit_to_array as *const ()),
        new_float: if native { addr(enter::jit_new_float as *const ()) } else { addr(enter::jit_new_float_top as *const ()) },
        array_element: addr(enter::jit_array_element as *const ()),
        yield_block: addr(enter::jit_yield as *const ()),
        finish: addr(enter::jit_finish_clone as *const ()),
        iter_new: addr(enter::jit_iter_new as *const ()),
        iter_push: addr(enter::jit_iter_push as *const ()),
        send_sym: addr(enter::jit_send_sym as *const ()),
        direct: [
            addr(enter::jit_do_send as *const ()),
            addr(enter::jit_do_ltlt as *const ()),
            addr(enter::jit_do_plain as *const ()),
            addr(enter::jit_do_aset as *const ()),
            addr(enter::jit_do_size as *const ()),
            addr(enter::jit_do_const as *const ()),
            addr(enter::jit_do_yield as *const ()),
            addr(enter::jit_do_other as *const ()),
            addr(enter::jit_do_binary as *const ()),
            addr(enter::jit_do_builtin as *const ()),
        ],
        redefined: Vm::jit_redefined(),
        heap: Vm::jit_heap(heap),
        layout: Vm::jit_layout(),
        poll,
        int_stress: if int_stress { addr(enter::jit_int_stress as *const ()) } else { 0 },
    }
}

/// The calls of a function (and the turns of a loop) before it is compiled, unless
/// `--jit-threshold` says otherwise.  YJIT and ZJIT use 30 calls; to be tuned (docs/jit.md 4.5).
pub const DEFAULT_THRESHOLD: u32 = 30;
/// The code region's size in MiB, unless `--jit-code-size` says otherwise (docs/jit.md 4.7).
pub const DEFAULT_CODE_MIB: u32 = 64;

/// `--jit-dump=`: what to print of each function compiled.
pub const DUMP_KASSAN: u8 = 1;
pub const DUMP_TOSSAN: u8 = 2;
pub const DUMP_ASM: u8 = 4;

/// The switches (docs/jit.md 4.7).
#[derive(Clone, Debug)]
pub struct Options {
    /// `--jit` / `GARUBY_JIT=1`.
    pub on: bool,
    /// `--jit-threshold=N` / `GARUBY_JIT_THRESHOLD=N` (1: at the first call, for tests).
    pub threshold: u32,
    /// `GARUBY_JIT_STATS=1` (2: every function and loop counted, not the first ten).
    pub stats: u32,
    /// `GARUBY_JIT_EXIT_STRESS=N`: every N-th guard takes its side exit (0: off).
    pub exit_stress: u32,
    /// `GARUBY_JIT_POLL`.
    pub poll: PollBy,
    /// `GARUBY_JIT_EXIT_LIMIT=N` (0: a body is never given up).
    pub exit_limit: u32,
    /// `--jit-dump=kassan,tossan,asm` (`DUMP_*`), to stderr.
    pub dump: u8,
    /// `--jit-code-size=N`, in MiB.
    pub code_mib: u32,
    /// `GARUBY_JIT_PERF_MAP=1`: `/tmp/perf-<pid>.map` names the machine code, for `perf`.
    pub perf_map: bool,
    /// `GARUBY_JIT_OPT=0`: no pass over the KASSAN (docs/jit-opt.md).
    pub opt: bool,
    /// `GARUBY_JIT_HEAP=0`: no heap read or write in line (docs/jit.md 5.14).
    pub heap: bool,
    /// `GARUBY_JIT_CHECK=1`: `jit_check_frames` for every body, and `jit_check_shape` before every
    /// access whose shape test was left out (a debug build always does).
    pub check: bool,
    /// `GARUBY_JIT_INLINE=0`: no callee inlined (docs/jit-inline.md); nor is one without the passes.
    pub inline: bool,
}

impl Default for Options {
    fn default() -> Self { Options { on: false, threshold: DEFAULT_THRESHOLD, stats: 0, exit_stress: 0, exit_limit: DEFAULT_EXIT_LIMIT, dump: 0, code_mib: DEFAULT_CODE_MIB, perf_map: false, opt: true, heap: true, check: false, inline: true, poll: PollBy::Flag } }
}

impl Options {
    /// From the environment.  Err: the variable and its value that is no number.
    pub fn from_env() -> Result<Self, String> {
        let num = |name: &str, min: u32| -> Result<Option<u32>, String> {
            match std::env::var(name) {
                Ok(v) if v.is_empty() => Ok(None),
                Ok(v) => match v.parse() {
                    Ok(n) if n >= min => Ok(Some(n)),
                    _ => Err(format!("{name}={v}: not a number of at least {min}")),
                },
                Err(_) => Ok(None),
            }
        };
        let mut o = Options { on: std::env::var("GARUBY_JIT").is_ok_and(|v| v == "1"), ..Options::default() };
        if let Some(n) = num("GARUBY_JIT_THRESHOLD", 1)? {
            o.threshold = n;
        }
        o.stats = num("GARUBY_JIT_STATS", 0)?.unwrap_or(0);
        o.exit_stress = num("GARUBY_JIT_EXIT_STRESS", 0)?.unwrap_or(0);
        if let Some(n) = num("GARUBY_JIT_EXIT_LIMIT", 0)? {
            o.exit_limit = n;
        }
        o.perf_map = std::env::var("GARUBY_JIT_PERF_MAP").is_ok_and(|v| v == "1");
        o.opt = !std::env::var("GARUBY_JIT_OPT").is_ok_and(|v| v == "0");
        o.heap = !std::env::var("GARUBY_JIT_HEAP").is_ok_and(|v| v == "0");
        o.check = std::env::var("GARUBY_JIT_CHECK").is_ok_and(|v| v == "1");
        o.poll = match std::env::var("GARUBY_JIT_POLL").as_deref() {
            Err(_) | Ok("" | "flag") => PollBy::Flag,
            Ok("none") => PollBy::None,
            Ok("load") => PollBy::Load,
            Ok("nop") => PollBy::Nop,
            Ok("jump") => PollBy::Jump,
            Ok(v) => return Err(format!("GARUBY_JIT_POLL={v}: none, flag, load, nop or jump")),
        };
        o.inline = !std::env::var("GARUBY_JIT_INLINE").is_ok_and(|v| v == "0");
        Ok(o)
    }

    /// Takes a command line option of the JIT: None if `arg` is not one, Err if its value is wrong.
    pub fn arg(&mut self, arg: &str) -> Option<Result<(), String>> {
        let bad = || Some(Err(format!("{arg}: invalid value")));
        if arg == "--jit" {
            self.on = true;
        } else if let Some(n) = arg.strip_prefix("--jit-threshold=") {
            match n.parse() {
                Ok(n) if n >= 1 => self.threshold = n,
                _ => return bad(),
            }
        } else if let Some(n) = arg.strip_prefix("--jit-code-size=") {
            match n.parse() {
                Ok(n) if n >= 1 => self.code_mib = n,
                _ => return bad(),
            }
        } else if let Some(list) = arg.strip_prefix("--jit-dump=") {
            for what in list.split(',') {
                self.dump |= match what {
                    "kassan" => DUMP_KASSAN,
                    "tossan" => DUMP_TOSSAN,
                    "asm" => DUMP_ASM,
                    _ => return bad(),
                };
            }
        } else {
            return None;
        }
        Some(Ok(()))
    }
}

/// An entry of `Jit::sym_sends`: `send(:name, ...)` of `argc - 1` arguments to an object of
/// `class` calls the function `func` by the cell `cell` (`NO_CELL`: no method that machine
/// code may call), while `Vm::serial` is `serial` (docs/jit.md 5.16).  No value of the heap.
#[derive(Clone, Copy)]
pub(crate) struct SymSend {
    pub(crate) serial: u64,
    pub(crate) class: crate::value::ClassId,
    pub(crate) name: crate::insn::Sym,
    pub(crate) argc: u32,
    pub(crate) func: crate::insn::FuncId,
    pub(crate) owner: crate::value::ClassId,
    pub(crate) mid: crate::insn::Sym,
    pub(crate) cref: u32,
    pub(crate) cell: u32,
    /// The function's frame (registers).
    pub(crate) frame: u32,
}

pub(crate) const NO_CELL: u32 = u32::MAX;
/// The entries of `Jit::sym_sends` (Optcarrot's CPU sends about 60 Symbols to one class).
pub(crate) const SYM_SENDS: usize = 256;

/// `Jit::sym_sends`: made when the first entry is.
#[derive(Default)]
pub(crate) struct SymSends(pub(crate) Vec<SymSend>);

/// The JIT's state in the VM.
#[derive(Default)]
pub struct Jit {
    pub opts: Options,
    /// The functions and the loops that reached the threshold.
    pub hot_funcs: u32,
    pub hot_loops: u32,
    /// The BASSAN instructions of the functions that reached it (what a compiler would have read).
    pub hot_insts: u64,
    /// The compiled functions, by the number in their `Op::Enter`.
    pub(crate) entries: Vec<Entry>,
    /// The backend's way into a body (`jissan::mem::call`).
    pub(crate) trampoline: usize,
    /// Made at the first compilation.
    backend: Option<jissan::Jit>,
    /// By send site (`SAW_*`), as far as a send ran: the type mask of the `opt_*` ops, and
    /// the bit that their send ran at all (not 0).  JIT mode only.
    pub(crate) profile: Vec<u8>,
    /// By the number in the stub.
    pub(crate) exits: Vec<ExitInfo>,
    pub(crate) exit_moves: Vec<ExitMove>,
    /// The constants of exits that do not fit in a move.
    exit_consts: Vec<u64>,
    /// `jit_exit`'s values between reading and writing them.
    pub(crate) exit_buf: Vec<u64>,
    /// The doubles that exits made words of: flonums, Float objects.
    pub(crate) exit_boxed: (u64, u64),
    /// `GARUBY_JIT_STATS`: Float objects that machine code made (`Vm::jit_new_float`).
    pub(crate) floats_made: u64,
    /// By function: the bodies made of it.
    pub(crate) bodies: Vec<u8>,
    /// By function: its next body has no guards before loops (`build`).
    pub(crate) no_hoist: Vec<bool>,
    /// The Float ops left of the interpreter's learning (0: it is not).
    pub(crate) learn: u32,
    /// The body whose exit made it learn, and the function of the op it left at (a clone's, or
    /// its own): given up when that function's profile grows.
    pub(crate) learn_for: Option<(u32, u32)>,
    /// (body, site, bits): what a body put in the profile that nothing had seen (its guess
    /// of a site that had not recorded).  Taken back when the body is given up for a type
    /// the profile had not seen: a guess after a wrong one is no better.
    pub(crate) assumed: Vec<(u32, u32, u8)>,
    /// The bodies given up, and the functions that will have no other.
    pub(crate) given_up: (u32, u32),
    /// Exit stress: the guards run.
    pub(crate) guards: u64,
    compiled: u32,
    code_bytes: usize,
    /// Why a function was not compiled (it is interpreted for ever).
    failed: Vec<String>,
    /// The counting ops that were replaced: (count, is a loop, function, pc).
    retired: Vec<(u32, bool, u32, u32)>,
    /// By body, as `entries`.
    pub(crate) info: Vec<BodyInfo>,
    /// By function: the body its `Enter` names.
    pub(crate) live: Vec<Option<u32>>,
    /// By function: the bodies retired for what they assumed (`MAX_REDONE`).
    pub(crate) redone: Vec<u8>,
    /// By function: a body was entered with `self` of another class than it assumed (the next
    /// assumes none).
    pub(crate) poly: Vec<bool>,
    /// What the bodies not patched assume of the method tables (native calls, `attr_*`
    /// methods in line): (body, the receiver's class, the name sent: `Callee::name`, which is
    /// not the method's own for an alias).
    pub(crate) deps: Vec<(u32, u32, u32)>,
    /// (body, operator, the class's bit in `Vm::redefined`): a body whose typed ops are behind
    /// patch points.
    pub(crate) redef_deps: Vec<(u32, u8, u16)>,
    /// (body, class): the body makes objects of the class in line, of the size the class's
    /// hint gave (`kassan::Alloc`); `Vm::jit_slots_grew` retires it when the hint grows.
    pub(crate) alloc_deps: Vec<(u32, u32)>,
    /// (body, key): the constants of the bodies not patched; the keys, and by key the value.
    pub(crate) const_deps: Vec<(u32, u32)>,
    pub(crate) const_keys: Vec<ConstKey>,
    pub(crate) const_vals: ConstVals,
    /// `CONST_SERIAL` when the values were compared last.
    #[cfg(any(debug_assertions, feature = "gc_check"))]
    pub(crate) const_seen: u64,
    /// By function: the lexical scope of its frames as far as the compiler met it; None: there
    /// are several.  The record of a method's frame that machine code pushed does not say its
    /// scope, so the constants of a method are in line only while there is one.
    pub(crate) scopes: std::collections::HashMap<u32, Option<u32>>,
    /// By function: how often a body was given up for the shape of an object (`MAX_SHAPES_LEFT`).
    pub(crate) shapes_left: std::collections::HashMap<u32, u8>,
    /// For the statistics: the shape tests left out, the guards after ops for that
    /// (`opt::shapes`), the exits for a shape in the function compiled itself, the bodies made
    /// again for slots that a collection put in line.
    pub(crate) shape_tests: (u32, u32),
    pub(crate) shape_exits: u64,
    pub(crate) remade_in_line: u32,
    /// The function being compiled has a `self` with its slots out of line; the bodies made so.
    pub(crate) out_of_line: bool,
    pub(crate) made_out_of_line: Vec<u32>,
    /// The functions whose constants are the interpreter's: a body left for its scope.
    pub(crate) no_consts: std::collections::HashSet<u32>,
    patch_sites: Vec<jissan::PatchSite>,
    /// The descriptors of the native call sites; machine code stores an index.
    pub(crate) descs: Vec<Desc>,
    desc_of: std::collections::HashMap<Desc, u32>,
    /// By descriptor: the frames made from it by `Vm::jit_fill`, up to `FILLS`.
    pub(crate) fills: Vec<u8>,
    /// By function: its frames need their record (`Callee::full`).
    pub(crate) full: Vec<bool>,
    /// The machine code to call for a function entered with `self` of a class (`cell_keys`):
    /// its body, or `thunk`.  Read by machine code at each native call.
    cells: Cells,
    cell_keys: Vec<(u32, u32)>,
    cell_of: std::collections::HashMap<(u32, u32), u32>,
    /// Machine code that has the interpreter run the frame its caller pushed (`Vm::jit_run`).
    thunk: usize,
    /// By function: the bodies retired for sends that could be native calls only after
    /// they were made (`Vm::jit_late`).
    pub(crate) relinked: Vec<u8>,
    /// By function: a block of it was yielded to by machine code, so its next body is made
    /// to be called natively (`BodyInfo::native`).
    pub(crate) yielded: Vec<bool>,
    /// By send site: a body was compiled when its cache held a method to call natively.
    pub(crate) site_seen: Vec<bool>,
    /// The bodies patched.
    invalidated: u32,
    /// By send site, as far as one's cache missed.
    pub(crate) recv: Vec<Recv>,
    /// `GARUBY_JIT_STATS`: the calls of `jit_op` in machine code, (function, pc, how often).
    pub(crate) counted: Vec<(u32, u32, u64)>,
    /// How often the interpreter entered a body (`enter_jit`), and how often machine code had
    /// a frame run by a `run` of its own: one an op pushed, one that left its body, the thunk's
    /// (each may be a body's again: `run_jit`); how often `run_jit` called a body.
    pub(crate) ran: [u64; 6],
    /// `Vm::jit_send_sym`: by a hash of the receiver's class and the Symbol; the frames it pushed.
    pub(crate) sym_sends: SymSends,
    pub(crate) sym_sent: u64,
    /// `Vm::jit_yield`: the blocks it gave machine code to call, and those it left to the
    /// interpreter.
    pub(crate) yielded_by_helper: (u64, u64),
    perf_map: Option<std::fs::File>,
    /// The loops' bodies that their `loop_head` op enters: (function, pc of the op, body).
    pub(crate) loops: Vec<(u32, u32, u32)>,
    /// By (function, pc of the `loop_head` op): the bodies made of the loop, as `bodies`.
    pub(crate) loop_bodies: std::collections::HashMap<(u32, u32), u8>,
    /// The loops' bodies made.
    loops_made: u32,
    /// The frames that exits in clones push, each list once.
    pub(crate) chains: Vec<Chain>,
    chain_of: std::collections::HashMap<Chain, u32>,
    pub(crate) finishes: Vec<FinishInfo>,
    /// By counter (`clone_counter`: a function's): the entries of its clones, which machine
    /// code counts, and how many of them the interpreter finished.
    pub(crate) clone_runs: CloneRuns,
    pub(crate) clone_finished: Vec<u64>,
    pub(crate) clone_counter: std::collections::HashMap<u32, u32>,
    /// The functions that are not inlined any more; how often a body was given up for what
    /// left in a clone of one.
    pub(crate) no_clone: std::collections::HashSet<u32>,
    pub(crate) clone_left: std::collections::HashMap<u32, u32>,
    /// The send sites a body was made with a clone for.
    pub(crate) inlined_sites: std::collections::HashSet<u32>,
    /// For the statistics: the sends inlined (in the function compiled itself, in clones), why
    /// others were not and of which function, the exits before an inlined send and inside clones, the `Finish`es.
    pub(crate) inlined: (u32, u32),
    pub(crate) not_inlined: std::collections::BTreeMap<(&'static str, u32), u32>,
    pub(crate) send_exits: u64,
    /// The bodies made without clones because of their native frame.
    big_frames: u32,
    pub(crate) clone_exits: u64,
    /// Builtin iterators finished by `Vm::jit_iterate`.
    pub(crate) iterated: u64,
}

/// `Jit::clone_runs`: at a fixed place in the VM, as `Cells`.
pub struct CloneRuns(pub(crate) [u64; inline::COUNTERS]);

impl Default for CloneRuns {
    fn default() -> Self { CloneRuns([0; inline::COUNTERS]) }
}

/// A loop that is not compiled (any more): its `loop_head` op at `head` is a jump over
/// itself, and no turn comes by it.
pub(crate) fn loop_off(code: &Code, head: u32) {
    let next = head + 1;
    code.ops[head as usize].set(Op::Jump(next));
    let to = |t: u32| if t == head { next } else { t };
    for c in code.ops.iter() {
        match c.get() {
            Op::Jump(t) if t == head => c.set(Op::Jump(next)),
            Op::Branch(r, t, e) if t == head || e == head => c.set(Op::Branch(r, to(t), to(e))),
            Op::BranchNil(r, t, e) if t == head || e == head => c.set(Op::BranchNil(r, to(t), to(e))),
            _ => {}
        }
    }
}

impl Jit {
    pub fn new(on: bool) -> Jit { Jit { opts: Options { on, ..Default::default() }, ..Default::default() } }

    fn place(&mut self, p: jissan::Place) -> Result<u32, String> {
        let pack = |kind: u32, n: u32| if n >> PLACE_SHIFT == 0 { Ok(kind << PLACE_SHIFT | n) } else { Err(format!("an exit's place {p:?} is out of range")) };
        match p {
            jissan::Place::Reg(n) => pack(PLACE_REG, n as u32),
            jissan::Place::Stack(n) => pack(PLACE_STACK, n),
            jissan::Place::Slot(n) => pack(PLACE_SLOT, n),
            jissan::Place::Imm(i) if (i << 35) >> 35 == i => Ok(PLACE_IMM << PLACE_SHIFT | i as u32 & ((1 << PLACE_SHIFT) - 1)),
            jissan::Place::Imm(i) => {
                let n = self.exit_consts.iter().position(|c| *c == i as u64).unwrap_or_else(|| {
                    self.exit_consts.push(i as u64);
                    self.exit_consts.len() - 1
                });
                pack(PLACE_CONST, n as u32)
            }
            jissan::Place::Pin(_) => Err("an exit stores a pinned register".to_string()),
            jissan::Place::Xmm(n) => pack(PLACE_XMM, n as u32),
            jissan::Place::StackF64(n) => pack(PLACE_FSTACK, n),
        }
    }

    fn is_double(p: jissan::Place) -> bool { matches!(p, jissan::Place::Xmm(_) | jissan::Place::StackF64(_)) }

    /// The value at a place: `saved` is what the stub's code saved (`jissan::StubData`),
    /// `slot` reads a register of the frame.
    pub(crate) fn read_place(&self, m: ExitMove, saved: &[u64], slot: impl Fn(u32) -> u64) -> u64 {
        let n = m.place & ((1 << PLACE_SHIFT) - 1);
        match m.place >> PLACE_SHIFT {
            PLACE_REG => saved[n as usize],
            PLACE_STACK | PLACE_FSTACK => saved[jissan::SAVED_WORDS + n as usize],
            PLACE_XMM => saved[jissan::XMM_WORD + n as usize],
            PLACE_SLOT => slot(n),
            PLACE_IMM => ((n as i32) << 3 >> 3) as i64 as u64,
            _ => self.exit_consts[n as usize],
        }
    }

    /// Is `body` code the backend installed?
    pub(crate) fn owns(&self, body: usize) -> bool { self.backend.as_ref().is_some_and(|b| b.mem().contains(body)) }

    /// Does machine code assume anything of the method tables?  (Then the VM tells:
    /// `Vm::jit_methods_changed`.)  By the list itself: whatever puts an assumption there,
    /// a native call, an `attr_*` method in line or another, is told of a change.
    #[inline]
    pub(crate) fn has_deps(&self) -> bool { !self.deps.is_empty() }

    /// Is any function entered by machine code?
    #[inline]
    pub(crate) fn has_bodies(&self) -> bool { !self.entries.is_empty() }

    pub(crate) fn cells_offset() -> usize { std::mem::offset_of!(Jit, cells) }
    pub(crate) fn const_vals_offset() -> usize { std::mem::offset_of!(Jit, const_vals) }
    pub(crate) fn clone_runs_offset() -> usize { std::mem::offset_of!(Jit, clone_runs) }

    /// The number of the frames that the snapshot `s` pushes.
    fn chain(&mut self, s: &kassan::Snap) -> u32 {
        if s.frames.is_empty() {
            return NO_CHAIN;
        }
        let frames = s.frames.iter().enumerate().map(|(n, f)| {
            // (a double is made a Float after the other registers are stored: nil until then)
            let stored = s.entries.iter().filter(|e| e.frame as usize == n + 1 && !matches!(e.place, kassan::Place::Double(_))).fold(0u16, |m, e| m | 1 << e.slot);
            (*f, !stored)
        });
        let c = Chain(frames.collect());
        *self.chain_of.entry(c.clone()).or_insert_with(|| {
            self.chains.push(c);
            self.chains.len() as u32 - 1
        })
    }

    /// The number of the descriptor (the same site compiled again has the same).
    pub(crate) fn desc(&mut self, d: Desc) -> u32 {
        *self.desc_of.entry(d).or_insert_with(|| {
            self.descs.push(d);
            self.fills.push(0);
            self.descs.len() as u32 - 1
        })
    }

    /// The tables by function reach function `fi`.
    pub(crate) fn room(&mut self, fi: usize) {
        if self.bodies.len() <= fi {
            self.bodies.resize(fi + 1, 0);
            self.no_hoist.resize(fi + 1, false);
            self.live.resize(fi + 1, None);
            self.redone.resize(fi + 1, 0);
            self.poly.resize(fi + 1, false);
            self.relinked.resize(fi + 1, 0);
            self.full.resize(fi + 1, false);
        }
    }

    pub(crate) fn see_site(&mut self, site: u32) {
        if self.site_seen.len() <= site as usize {
            self.site_seen.resize(site as usize + 1, false);
        }
        self.site_seen[site as usize] = true;
    }

    /// The cell of `func` entered with `self` of `class`; None: no cell is left.
    pub(crate) fn cell(&mut self, func: u32, class: u32) -> Option<u32> {
        if let Some(&c) = self.cell_of.get(&(func, class)) {
            return Some(c);
        }
        let c = self.cell_keys.len();
        if c >= CELLS || !self.thunk() {
            return None;
        }
        self.cell_keys.push((func, class));
        self.cell_of.insert((func, class), c as u32);
        self.cells.0[c] = self.target(func, class);
        Some(c as u32)
    }

    /// Compiles the thunk, when the first cell is asked for (a program without native calls
    /// has none).  False: it cannot be.
    fn thunk(&mut self) -> bool {
        use jissan::tossan::{Func, Op, Pin, Term};
        if self.thunk != 0 {
            return true;
        }
        let Some(b) = self.backend.as_mut() else { return false };
        let mut t = Func::new("thunk", 0);
        let blk = t.block();
        let r = t.ins(blk, Op::CallRt { helper: enter::jit_run as *const () as usize, args: vec![Pin::Vm.into(), Pin::Frame.into()] });
        t.term(blk, Term::Ret(r.into()));
        let Ok(c) = b.compile(&t, &jissan::Options::default()) else { return false };
        self.thunk = c.entry;
        self.map_line(c.entry, c.bytes.len(), "garuby:(interpreter thunk)");
        true
    }

    /// What a native call of `func` with `self` of `class` calls now: the function's body, if
    /// it takes such a `self` and can be called natively; else the thunk.
    fn target(&self, func: u32, class: u32) -> usize {
        match self.live.get(func as usize).copied().flatten() {
            Some(e) if self.info[e as usize].direct && self.info[e as usize].self_class.is_none_or(|c| c == class) => self.entries[e as usize].body,
            _ => self.thunk,
        }
    }

    /// What the cell `c` holds.
    #[inline]
    pub(crate) fn cell_now(&self, c: u32) -> usize { self.cells.0[c as usize] }

    /// After `func` got a body or lost it.
    pub(crate) fn refresh_cells(&mut self, func: u32) {
        for c in 0..self.cell_keys.len() {
            let (f, class) = self.cell_keys[c];
            if f == func {
                self.cells.0[c] = self.target(f, class);
            }
        }
    }

    /// Makes the patch points of the body `entry` jumps to their exits.
    pub(crate) fn patch(&mut self, entry: usize) {
        let i = self.info[entry];
        let b = self.backend.as_mut().expect("a body without a backend");
        for s in &self.patch_sites[i.sites as usize..(i.sites + i.len) as usize] {
            b.patch(s).expect("a patch point of installed code");
        }
        self.invalidated += 1;
    }

    /// `GARUBY_JIT_PERF_MAP`: a line of `/tmp/perf-<pid>.map`.
    fn map_line(&mut self, at: usize, len: usize, name: &str) {
        use std::io::Write;
        if !self.opts.perf_map {
            return;
        }
        if self.perf_map.is_none() {
            self.perf_map = std::fs::File::create(format!("/tmp/perf-{}.map", std::process::id())).ok();
        }
        if let Some(f) = &mut self.perf_map {
            let _ = writeln!(f, "{at:x} {len:x} {name}");
        }
    }
}

impl<'p> Vm<'p> {
    /// The JIT's input for a function (docs/jit.md 2.1): its BASSAN and what `lower` decided.
    /// None unless its unit was compiled in JIT mode.
    pub fn jit_input(&self, f: FuncId) -> Option<(&'p bassan::Func<Insn>, &'p LowerMap)> {
        let u = self.unit_of(f)?;
        let k = (f.0 - u.first_func) as usize;
        Some((u.funcs.get(k)?, u.maps.get(k)?))
    }

    /// `Op::Enter` / `Op::LoopHead` (`code.ops[pc - 1]`): counts in the op.  At the threshold a
    /// function is compiled and entered at once (the frame is as at its start), and so is a
    /// loop (the frame is as its header expects it).  A `loop_head` that names a body enters
    /// it.  As `slow_op`: true, `run` continues with the frame on top.
    pub(crate) fn count_op(&mut self, code: &Code, pc: usize) -> crate::vm::Result<bool> {
        // The interpreter goes on to the next check first (docs/interrupts.md).
        if crate::interrupt::came() {
            return Ok(false);
        }
        let cell = &code.ops[pc - 1];
        let (n, is_loop) = match cell.get() {
            Op::Enter(n) => (n.saturating_add(1), false),
            Op::LoopHead(n) if n >= ENTER_JIT => return self.enter_jit((n - ENTER_JIT) as usize),
            Op::LoopHead(n) => (n.saturating_add(1), true),
            op => unreachable!("{op:?} does not count"),
        };
        if n < self.jit.opts.threshold {
            cell.set(if is_loop { Op::LoopHead(n) } else { Op::Enter(n) });
            return Ok(false);
        }
        let f = self.cur_func();
        let head = pc as u32 - 1;
        self.jit.retired.push((n, is_loop, f.0, head));
        let fi = f.0 as usize;
        self.jit.room(fi);
        let made = if is_loop {
            self.jit.hot_loops += 1;
            self.jit.loop_bodies.get(&(f.0, head)).copied().unwrap_or(0)
        } else {
            self.jit.hot_funcs += 1;
            self.jit.bodies[fi]
        };
        if is_loop && made >= MAX_BODIES {
            loop_off(code, head);
            return Ok(false);
        }
        // Not compiled: a jump over the op, which `run` does itself.
        cell.set(Op::Jump(pc as u32));
        match self.compile(f, made, is_loop.then_some(head)) {
            Ok((body, info, calls)) => {
                // No `return` op: the function never returns, the pc is not used.
                let ret = code.ops.iter().enumerate().find_map(|(pc, op)| match op.get() {
                    Op::Return(r) => Some((pc as u32, r)),
                    _ => None,
                });
                // exit stress takes every exit: no body would stay
                let limit = if self.jit.opts.exit_stress != 0 { 0 } else { self.jit.opts.exit_limit.checked_shl(made as u32).unwrap_or(u32::MAX) };
                self.jit.entries.push(Entry { body, ret: ret.unwrap_or((0, 0)), func: f.0, limit, head: if is_loop { head } else { 0 } });
                self.jit.info.push(info);
                let n = self.jit.entries.len() - 1;
                // `enter_jit_calls` for a body that calls natively or assumes `self`'s class
                let at = n as u32 | if calls || info.self_class.is_some() { ENTER_CALLS } else { 0 };
                if is_loop {
                    self.jit.loop_bodies.insert((f.0, head), made + 1);
                    self.jit.loops.push((f.0, head, n as u32));
                    self.jit.loops_made += 1;
                    cell.set(Op::LoopHead(ENTER_JIT + at));
                } else {
                    self.jit.bodies[fi] = made + 1;
                    self.jit.live[fi] = Some(n as u32);
                    self.jit.refresh_cells(f.0);
                    cell.set(Op::Enter(ENTER_JIT + at));
                }
                self.enter_jit(at as usize)
            }
            Err(why) => {
                if is_loop {
                    loop_off(code, head);
                    self.jit.failed.push(format!("{} (func{}), the loop at {head}: {why}", code.name, f.0));
                } else {
                    self.jit.failed.push(format!("{} (func{}): {why}", code.name, f.0));
                }
                Ok(false)
            }
        }
    }

    /// The machine code of `f`: its entry.  Err: why there is none.  `made`: its bodies so
    /// far; after one was given up no op whose send ever ran is typed for Fixnums, and its
    /// last one has no flonum op that leaves.
    /// With the entry: what else is known of the body, and whether it calls natively.
    /// `head`: the body of the loop whose `loop_head` op is there, for the frame on top
    /// (`osr`); `made`: that loop's bodies.
    #[cold]
    #[inline(never)]
    fn compile(&mut self, f: FuncId, made: u8, head: Option<u32>) -> Result<(usize, BodyInfo, bool), String> {
        let Some((func, map)) = self.jit_input(f) else { return Err("no map".to_string()) };
        let code = self.codes[f.0 as usize];
        let osr = match head {
            Some(head) => Some(osr::osr(func, map, code, head)?),
            None => None,
        };
        let (func, map, insts) = match &osr {
            Some(o) => (&o.f, &o.map, o.insts),
            None => (func, map, map.inst_pc.len()),
        };
        self.jit.hot_insts += insts as u64;
        // The backend's allocator and emitter are quadratic in a function's size (todo).
        if insts > MAX_INSTS {
            return Err(format!("more than {MAX_INSTS} instructions"));
        }
        // What the loop is entered with, in the frame on top: its ops are typed for that.
        let mut seeds = Vec::new();
        if osr.is_some() {
            for &p in &func.blocks[0].params {
                let r = map.reg[p.index()];
                if r != crate::code::NO_REG {
                    let bits = self.jit_reg_bits(r);
                    seeds.push((p, [kassan::Num::Fix, kassan::Num::Flo].into_iter().find(|n| n.is(bits))));
                }
            }
        }
        // The backend first: the first cell of a native call gets the thunk from it.
        if self.jit.backend.is_none() {
            let b = jissan::Jit::new((self.jit.opts.code_mib as usize) << 20).map_err(|e| e.to_string())?;
            self.jit.trampoline = b.mem().trampoline();
            self.jit.backend = Some(b);
        }
        let dump = self.jit.opts.dump;
        let no_hoist = self.jit.no_hoist.get(f.0 as usize).copied().unwrap_or(false);
        if self.jit.opts.heap {
            self.jit_ivar_caches(code);
        }
        self.jit.out_of_line = false;
        let sites = self.jit_sites(f, code).unwrap_or_default();
        let out_of_line = std::mem::take(&mut self.jit.out_of_line) && code.ops.iter().any(|o| matches!(o.get().unfused(), Op::GetInstanceVariable(..) | Op::SetInstanceVariable(..)));
        let (mut k, assumed) = build::build(func, map, code, &self.jit.profile, &sites, made > 0, no_hoist, made + 1 >= MAX_BODIES, osr.as_ref().map(|o| (o, &seeds[..])))?;
        if dump & DUMP_KASSAN != 0 {
            eprint!("; kassan of func{}{}\n{k}", f.0, head.map_or(String::new(), |h| format!(", the loop at {h}")));
        }
        if self.jit.opts.opt && self.jit.opts.inline {
            self.jit_inline(&mut k, f.0);
            self.jit.inlined.1 += k.clones.iter().filter(|c| c.0 > 0).count() as u32;
            if dump & DUMP_KASSAN != 0 && !k.clones.is_empty() {
                eprint!("; inlined into func{}\n{k}", f.0);
            }
        }
        // Verified once, after the passes; before them too in a debug build or without passes.
        if cfg!(debug_assertions) || !self.jit.opts.opt {
            kassan::verify(&k).map_err(|e| format!("invalid KASSAN: {}", e.join("; ")))?;
        }
        // A plain `yield` calls the block's body natively (`Vm::jit_yield`): as a native call.
        // (and a `send` of a Symbol the method's: `Vm::jit_send_sym`)
        let yields = !k.sym_sends.is_empty() || code.ops.iter().any(|o| matches!(o.get(), Op::InvokeBlock(.., false)));
        let native = !k.calls.is_empty() || yields || self.jit.cell_keys.iter().any(|c| c.0 == f.0) || self.jit.yielded.get(f.0 as usize).is_some_and(|y| *y);
        // The operators its typed ops need not redefined: patch points, unless one is now.
        let mut redef: Vec<(u8, u16)> = Vec::new();
        for b in &k.f.blocks {
            for i in &b.insts {
                if let kassan::Kassan::GuardNotRedefined { op, class, .. } = *i {
                    let d = (op as u8, Vm::jit_redef_bit(class));
                    if !redef.contains(&d) {
                        redef.push(d);
                    }
                }
            }
        }
        let patch_redef = redef.iter().all(|&(op, bit)| !self.jit_is_redefined(op, bit));
        // The passes, after what the body depends on was read from it (`redef`, `k.calls`).
        if self.jit.opts.opt {
            let stats = opt::run(&mut k, patch_redef);
            self.jit.shape_tests.0 += stats.shapes;
            self.jit.shape_tests.1 += stats.shapes_again;
            if dump & DUMP_KASSAN != 0 {
                eprint!("; opt of func{} ({stats})\n{k}", f.0);
            }
            kassan::verify(&k).map_err(|e| format!("invalid KASSAN after opt: {}", e.join("; ")))?;
        }
        if cfg!(debug_assertions) || self.jit.opts.check {
            let errs = self.jit_check_frames(&k, map, f.0);
            assert!(errs.is_empty(), "a body of func{} ({}), loop {head:?}: {}", f.0, code.name, errs.join("; "));
        }
        let count_base = self.jit.counted.len() as u32;
        let l = lower::lower(&k, map, code, &helpers(native, self.jit.opts.stats != 0, self.jit.opts.heap, cfg!(debug_assertions) || self.jit.opts.check, self.jit.opts.poll, self.int_stress != 0), f.0, self.jit.opts.exit_stress != 0, patch_redef, (count_base, self.jit.finishes.len() as u32), &sites.heap)?;
        self.jit.counted.extend(l.counted.iter().map(|&pc| (f.0, pc, 0)));
        if dump & DUMP_TOSSAN != 0 {
            eprint!("; tossan of func{}\n{}", f.0, l.f);
        }
        let opts = jissan::Options { stub_base: self.jit.exits.len() as u64, ..Default::default() };
        let c = self.jit.backend.as_mut().unwrap().compile(&l.f, &opts).map_err(|e| e.to_string())?;
        // Machine code can call no body with a larger native frame: clones are not worth that.
        // (what was installed stays unused)
        if !k.clones.is_empty() && native && head.is_none() && c.stack_slots > MAX_NATIVE_WORDS {
            self.jit.big_frames += 1;
            let inline = std::mem::replace(&mut self.jit.opts.inline, false);
            let r = self.compile(f, made, head);
            self.jit.opts.inline = inline;
            return r;
        }
        if dump & DUMP_ASM != 0 {
            let blocks: Vec<String> = c.blocks.iter().map(|(b, at)| format!("b{} {at:#x}", b.0)).collect();
            eprintln!("; asm of func{} ({}): {} bytes at {:#x}; {}", f.0, code.name, c.bytes.len(), c.entry, blocks.join(", "));
            for (i, row) in c.bytes.chunks(16).enumerate() {
                let hex: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
                eprintln!("{:6x}: {}", 16 * i, hex.join(" "));
            }
        }
        // The records of its stubs; on an error they stay, and no code names them.
        let stack = u16::try_from(c.stack_slots).map_err(|_| "a native frame too large for an exit's record")?;
        for st in &c.stubs {
            let moves = self.jit.exit_moves.len() as u32;
            // (the doubles last: `ExitInfo::doubles`)
            let doubles = st.moves.iter().filter(|m| Jit::is_double(m.1)).count();
            for &(slot, p) in st.moves.iter().filter(|m| !Jit::is_double(m.1)).chain(st.moves.iter().filter(|m| Jit::is_double(m.1))) {
                let place = self.jit.place(p)?;
                self.jit.exit_moves.push(ExitMove { slot, place });
            }
            let (pc, chain) = match l.f.exits[st.exit.0 as usize].arg as usize {
                EXIT_EXC => (crate::code::NO_PC, NO_CHAIN),
                n => {
                    let s = &k.snaps[l.exits[n - 1] as usize];
                    (s.pc, self.jit.chain(s))
                }
            };
            let len = u16::try_from(st.moves.len() - doubles).map_err(|_| "too many stores in an exit")?;
            let doubles = u16::try_from(doubles).map_err(|_| "too many stores in an exit")?;
            // the body's number: `count_op` pushes it next
            let leave = match l.f.exits[st.exit.0 as usize].arg as usize {
                EXIT_EXC => false,
                n => l.leaves[n - 1],
            };
            let shape = matches!(l.f.exits[st.exit.0 as usize].arg as usize, n if n != EXIT_EXC && l.shapes[n - 1]);
            self.jit.exits.push(ExitInfo { pc, count: 0, moves, len, doubles, stack, entry: self.jit.entries.len() as u32, chain, leave, shape });
        }
        // Its `Finish`es, by the numbers the code passes.
        for &(snap, counter) in &l.finishes {
            let s = &k.snaps[snap as usize];
            let chain = self.jit.chain(s);
            self.jit.finishes.push(FinishInfo { chain, pc: s.pc, entry: self.jit.entries.len() as u32, counter, count: 0 });
        }
        // What the body assumes is what the profile saw: an exit for it teaches nothing.
        for (s, saw) in assumed {
            if self.jit.profile.len() <= s as usize {
                self.jit.profile.resize(s as usize + 1, 0);
            }
            let new = saw & !self.jit.profile[s as usize];
            self.jit.profile[s as usize] |= saw;
            if new != 0 {
                self.jit.assumed.push((self.jit.entries.len() as u32, s, new));
            }
        }
        self.jit.compiled += 1;
        self.jit.code_bytes += c.bytes.len();
        if out_of_line {
            self.jit.made_out_of_line.push(self.jit.entries.len() as u32);
        }
        // What it assumes: its native calls (told of by `jit_methods_changed`), and the patch
        // points that end them.
        let entry = self.jit.entries.len() as u32;
        self.jit.deps.extend(k.calls.iter().map(|c| (entry, c.class, c.name)));
        self.jit.deps.extend(k.deps.iter().filter(|d| d.0 != kassan::CONST_DEP).map(|&(class, name)| (entry, class, name)));
        self.jit.const_deps.extend(k.deps.iter().filter(|d| d.0 == kassan::CONST_DEP).map(|&(_, key)| (entry, key)));
        self.jit.deps.extend(k.attr_sites.iter().map(|a| (entry, a.class, a.name)));
        // (`Class#new` in line: the class's `initialize`, and its size)
        self.jit.deps.extend(k.calls.iter().filter_map(|c| c.alloc).map(|a| (entry, a.class, crate::insn::INITIALIZE.0)));
        self.jit.alloc_deps.extend(k.calls.iter().filter_map(|c| c.alloc).map(|a| (entry, a.class)));
        if patch_redef {
            self.jit.redef_deps.extend(redef.iter().map(|&(op, bit)| (entry, op, bit)));
        }
        // (a loop's body is entered by its `loop_head` op only)
        let info = BodyInfo { self_class: k.self_class, patched: false, sites: self.jit.patch_sites.len() as u32, len: c.patch_points.len() as u32, native, direct: native && head.is_none() && c.stack_slots <= MAX_NATIVE_WORDS };
        self.jit.patch_sites.extend(c.patch_points.iter().copied());
        if self.jit.opts.perf_map {
            let block = if code.block_level > 0 { "block in " } else { "" };
            let (what, line) = match head {
                Some(h) => ("loop in ", code.lines[h as usize]),
                None => ("", code.lines.first().copied().unwrap_or(0)),
            };
            self.jit.map_line(c.entry, c.bytes.len(), &format!("garuby:{what}{block}{} ({}:{line})", code.name, self.files[code.file as usize]));
        }
        Ok((c.entry, info, !k.calls.is_empty() || yields))
    }

    /// What `GARUBY_JIT_STATS` prints at the end (to stderr): the check that a run did use the
    /// JIT, as the collection count is for GC stress.
    pub fn jit_stats(&self) -> String {
        let o = &self.jit.opts;
        if !o.on {
            return "jit: off\n".to_string();
        }
        let j = &self.jit;
        let mut s = format!("jit: on, threshold {}, {} MiB of code; compiled {} functions, {} bytes; {} not compiled\n", o.threshold, o.code_mib, j.compiled, j.code_bytes, j.failed.len());
        // (count, is a loop, function, pc)
        let mut counted: Vec<(u32, bool, usize, usize)> = j.retired.iter().map(|&(n, l, f, pc)| (n, l, f as usize, pc as usize)).collect();
        for (f, code) in self.codes.iter().enumerate() {
            for (pc, op) in code.ops.iter().enumerate() {
                match op.get() {
                    Op::Enter(n) if n < ENTER_JIT => counted.push((n, false, f, pc)),
                    Op::LoopHead(n) if n < ENTER_JIT => counted.push((n, true, f, pc)),
                    _ => {}
                }
            }
        }
        let (loops, funcs) = (counted.iter().filter(|c| c.1).count(), counted.iter().filter(|c| !c.1).count());
        let sum = |l: bool| counted.iter().filter(|c| c.1 == l).map(|c| c.0 as u64).sum::<u64>();
        let ran = |l: bool| counted.iter().filter(|c| c.1 == l && c.0 > 0).count();
        s += &format!("jit: functions: {funcs} counted, {} entered, {} reached the threshold ({} BASSAN instructions); {} entries counted\n", ran(false), self.jit.hot_funcs, self.jit.hot_insts, sum(false));
        s += &format!("jit: loops: {loops} counted, {} entered, {} reached the threshold; {} turns counted\n", ran(true), self.jit.hot_loops, sum(true));
        s += &format!("jit: loops' bodies: {} made, {} entered by their loop_head now\n", j.loops_made, j.loops.len());
        s += &format!("jit: profile: the sends of {} opt ops ran\n", j.profile.iter().filter(|p| **p != 0).count());
        let records = j.exits.iter().filter(|e| e.pc != crate::code::NO_PC).count();
        s += &format!("jit: exits: {records} records, {} stores; {} side exits taken\n", j.exit_moves.len(), j.exits.iter().map(|e| e.count as u64).sum::<u64>());
        s += &format!("jit: exits: {} records with doubles; doubles boxed at exits: {} as flonums, {} as Float objects\n", j.exits.iter().filter(|e| e.doubles != 0).count(), j.exit_boxed.0, j.exit_boxed.1);
        s += &format!("jit: shapes: {} tests left out, {} made after ops for that; {} exits for another shape, {} functions left for it; {} bodies retired for slots put in line\n", j.shape_tests.0, j.shape_tests.1, j.shape_exits, j.shapes_left.len(), j.remade_in_line);
        let (served, exits) = self.int_counts();
        s += &format!("jit: interrupts: {served} dealt with; {exits} side exits for one\n");
        s += &format!("jit: Float objects made in machine code: {}\n", j.floats_made);
        let (mut bytes, mut values, mut insts) = (0, 0, 0);
        for m in self.all_units().iter().flat_map(|u| &u.maps) {
            bytes += m.bytes();
            values += m.reg.len();
            insts += m.inst_pc.len();
        }
        s += &format!("jit: native calls: {} sites in bodies not patched, {} cells; {} bodies patched\n", j.deps.len(), j.cell_keys.len(), j.invalidated);
        let made: usize = j.fills.iter().map(|&n| n as usize).sum();
        s += &format!("jit: frame records: {} call sites; about {} made by helpers; {} functions whose callers write them\n", j.descs.iter().filter(|d| !d.block).count(), made, j.full.iter().filter(|f| **f).count());
        s += &format!("jit: yields: {} sites call the cell of the block they expect; the helper gave {} other blocks to call and left {} to the interpreter\n", j.descs.iter().filter(|d| d.block).count(), j.yielded_by_helper.0, j.yielded_by_helper.1);
        s += &format!("jit: sends of a Symbol: the helper gave {} methods to call, by {} entries of its cache\n", j.sym_sent, j.sym_sends.0.iter().filter(|e| e.serial != 0).count());
        s += &format!("jit: bodies entered by the interpreter's loop {} times, called for a frame Rust code pushed {} times ({} of them a block in a builtin's loop); frames machine code had run by `run`: {} an op pushed, {} that left their body, {} called through the thunk\n", j.ran[0], j.ran[4] + j.ran[5], j.ran[5], j.ran[1], j.ran[2], j.ran[3]);
        // The calls of `jit_op`, by the op's name, and the sites that made most.
        let mut by_op: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        for &(f, pc, n) in &j.counted {
            let name = format!("{:?}", self.codes[f as usize].ops[pc as usize].get().unfused());
            *by_op.entry(name.split(['(', ' ', '{']).next().unwrap_or("").to_string()).or_default() += n;
        }
        let mut by_op: Vec<(u64, String)> = by_op.into_iter().filter(|o| o.1 > 0).map(|(k, n)| (n, k)).collect();
        by_op.sort_by(|a, b| b.cmp(a));
        s += &format!("jit: ops done by the interpreter's code: {} calls; {}\n", by_op.iter().map(|o| o.0).sum::<u64>(), by_op.iter().map(|(n, k)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
        if o.stats >= 2 {
            let mut sites = j.counted.clone();
            sites.sort_by_key(|s| std::cmp::Reverse(s.2));
            for &(f, pc, n) in sites.iter().take(40).filter(|s| s.2 > 0) {
                let code = &self.codes[f as usize];
                s += &format!("jit: {n:>12} {:?} in {} ({}:{})\n", code.ops[pc as usize].get(), code.name, self.files[code.file as usize], code.lines[pc as usize]);
            }
        }
        // The receivers of the send sites: how many sites saw 1, 2, 3 or 4, more classes.
        let seen: Vec<(usize, &Recv)> = j.recv.iter().enumerate().filter(|r| r.1.n > 0).collect();
        let with = |f: &dyn Fn(&Recv) -> bool| seen.iter().filter(|r| f(r.1)).count();
        let misses = |f: &dyn Fn(&Recv) -> bool| seen.iter().filter(|r| f(r.1)).map(|r| r.1.misses as u64).sum::<u64>();
        s += &format!(
            "jit: send sites by the classes of their receivers: {} with 1, {} with 2, {} with 3 or 4, {} with more; cache misses: {} at the sites with 1 class, {} at the others\n",
            with(&|r| r.n == 1),
            with(&|r| r.n == 2),
            with(&|r| r.n > 2 && !r.more),
            with(&|r| r.more),
            misses(&|r| r.n == 1),
            misses(&|r| r.n > 1)
        );
        if o.stats >= 2 {
            let mut poly: Vec<&(usize, &Recv)> = seen.iter().filter(|r| r.1.n > 1).collect();
            poly.sort_by_key(|r| std::cmp::Reverse(r.1.misses));
            for (site, r) in poly.iter().take(20) {
                let classes: Vec<&str> = r.classes[..r.n as usize].iter().map(|c| self.class_name(crate::value::ClassId(*c))).collect();
                s += &format!("jit: {:>12} misses at a send of {}: {}{}\n", r.misses, self.jit_site_name(*site), classes.join(", "), if r.more { ", ..." } else { "" });
            }
        }
        s += &format!("jit: inlined: {} sends, and {} in their callees; {} exits before one, {} inside; {} callees finished by the interpreter; {} functions not inlined any more; {} bodies made again without for their native frame; {} iterators finished by the runtime\n", j.inlined.0, j.inlined.1, j.send_exits, j.clone_exits, j.finishes.iter().map(|f| f.count as u64).sum::<u64>(), j.no_clone.len(), j.big_frames, j.iterated);
        s += &format!("jit: sends not inlined: {}\n", {
            let mut by_why: std::collections::BTreeMap<&str, u32> = Default::default();
            j.not_inlined.iter().for_each(|((why, _), n)| *by_why.entry(why).or_default() += n);
            if by_why.is_empty() { "none".to_string() } else { by_why.iter().map(|(why, n)| format!("{n} for {why}")).collect::<Vec<_>>().join(", ") }
        });
        if o.stats >= 2 {
            let mut left: Vec<_> = j.exits.iter().filter(|e| e.count > 0 && e.pc != crate::code::NO_PC).collect();
            left.sort_by_key(|e| std::cmp::Reverse(e.count));
            for e in left.into_iter().take(20) {
                let body = j.entries[e.entry as usize].func;
                let func = j.chains.get(e.chain as usize).and_then(|c| c.0.last()).map_or(body, |c| c.0.func);
                let (code, body) = (&self.codes[func as usize], &self.codes[body as usize]);
                s += &format!("jit: {:>12} exits at {:?} in {} ({}:{}), of body {} of {}\n", e.count, code.ops[e.pc as usize].get(), code.name, self.files[code.file as usize], code.lines[e.pc as usize], e.entry, body.name);
            }
            let mut at: Vec<_> = j.finishes.iter().filter(|f| f.count > 0).collect();
            at.sort_by_key(|f| std::cmp::Reverse(f.count));
            for f in at.into_iter().take(20) {
                let (code, body) = (&self.codes[j.chains[f.chain as usize].0.last().map_or(0, |c| c.0.func) as usize], &self.codes[j.entries[f.entry as usize].func as usize]);
                s += &format!("jit: {:>12} finished at {:?} in {} ({}:{}), inlined into {}\n", f.count, code.ops[f.pc as usize].get(), code.name, self.files[code.file as usize], code.lines[f.pc as usize], body.name);
            }
            for ((why, func), n) in &j.not_inlined {
                s += &format!("jit: not inlined: {} (func{func}), {n} sends: {why}\n", self.codes[*func as usize].name);
            }
        }
        s += &format!("jit: given up: {} bodies (an exit taken {} times, twice that for the next body); {} functions left to the interpreter\n", j.given_up.0, o.exit_limit, j.given_up.1);
        s += &format!("jit: lowering maps: {bytes} bytes ({values} values, {insts} instructions)\n");
        if o.exit_stress != 0 {
            s += &format!("jit: exit stress: every {} guards; {} guards run\n", o.exit_stress, j.guards);
        }
        if o.stats >= 2 {
            for why in &j.failed {
                s += &format!("jit: not compiled: {why}\n");
            }
        }
        counted.retain(|c| c.0 > 0);
        counted.sort_by_key(|&(n, l, f, pc)| (std::cmp::Reverse(n), f, pc, l));
        let shown = if o.stats >= 2 { counted.len() } else { counted.len().min(10) };
        for &(n, l, f, pc) in &counted[..shown] {
            let code = &self.codes[f];
            // A block's code has the name of the function around it.
            let block = if code.block_level > 0 { "block in " } else { "" };
            s += &format!("jit: {n:>12} {} {block}{} ({}:{})\n", if l { "loop " } else { "enter" }, code.name, self.files[code.file as usize], code.lines[pc]);
        }
        if shown < counted.len() {
            s += &format!("jit: ... {} more (GARUBY_JIT_STATS=2 shows all)\n", counted.len() - shown);
        }
        s
    }
}
