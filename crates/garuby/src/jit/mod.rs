//! The JIT compiler (docs/jit.md).  Stage 2, first light: a function that reaches the threshold
//! is compiled (BASSAN -> KASSAN `build` -> TOSSAN `lower` -> `jissan`) and its `Op::Enter`
//! names the machine code (`ENTER_JIT`).  Fixnum `opt_*` ops are machine code under guards; every other
//! instruction is a call of the interpreter's code for its op (`Vm::jit_op`).
//!
//! In JIT mode `lower` puts `Op::Enter` first in every function and `Op::LoopHead` first in
//! every loop header (code.rs), and keeps its map (`Unit::maps`).  The interpreter counts in
//! the op up to the threshold; then the op is replaced (a loop's by a jump over it: loops are
//! entered in stage 4).

pub mod build;
#[allow(unsafe_code)] // the call of machine code and the entries it calls (docs/unsafe.md J3, J4)
pub(crate) mod enter;
pub mod kassan;
pub mod lower;

use crate::code::{Code, ENTER_JIT, LowerMap, Op};
use crate::insn::{FuncId, Insn};
use crate::vm::Vm;

/// What a body returns when an exception is on its way (`Vm::jit_err`); no `Value` has these
/// bits (docs/jit.md 3.4).
pub const EXC: u64 = 0x44;
/// What a body returns when the interpreter is to go on with the frame on top, at its pc (a
/// side exit; an op that changed the frames).  No `Value` either.  Anything else a body
/// returns is the value its frame returns.
pub const CONT: u64 = 0x54;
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
    /// Its stores: `len` of `Jit::exit_moves` from `moves`.
    pub moves: u32,
    pub len: u16,
    /// The words of its body's native frame (above the saved registers).
    pub stack: u16,
    /// Its body (`Jit::entries`).
    pub entry: u32,
}

/// `Jit::profile`: what the send of a binary `opt_*` op saw (the op's own case in `run`, two
/// Fixnums, records nothing).  Two Fixnums: an overflow, a zero divisor, a redefined operator.
pub const SAW_FIXNUM: u8 = 1;
/// Two flonums (also from `Vm::opt_float`, which does the op without the send).
pub const SAW_FLONUM: u8 = 2;
/// Floats and Fixnums otherwise (also from `Vm::opt_float`).
pub const SAW_FLOAT: u8 = 4;
pub const SAW_OTHER: u8 = 8;

/// A store of an exit, in 8 bytes: the register, and where its value is (`Jit::place`).
#[derive(Clone, Copy, Debug)]
pub struct ExitMove {
    pub slot: u32,
    place: u32,
}

/// `ExitMove::place`: the kind in the top 3 bits.
const PLACE_REG: u32 = 0;
const PLACE_STACK: u32 = 1;
const PLACE_SLOT: u32 = 2;
/// The low 29 bits, sign-extended.
const PLACE_IMM: u32 = 3;
/// `Jit::exit_consts[n]`.
const PLACE_CONST: u32 = 4;
const PLACE_SHIFT: u32 = 29;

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
}

/// How often a function is compiled: a body is given up when one of its exits has been taken
/// `GARUBY_JIT_EXIT_LIMIT` times, twice that for the next body (docs/jit-survey.md C10); after the
/// last one the function is the interpreter's.
pub const MAX_BODIES: u8 = 3;
pub const DEFAULT_EXIT_LIMIT: u32 = 100;
/// The Float ops the interpreter records after a side exit that may have been for flonums
/// the profile had not seen (`Vm::jit_learn`): each costs about 5 times the op in `run`.
pub const LEARN_OPS: u32 = 1 << 16;

/// The addresses machine code calls, and where it reads the VM.
pub struct Helpers {
    pub op: usize,
    pub exit: usize,
    pub stress: usize,
    /// The offset of `Vm::redefined[0]` (16-bit entries), Integer's bit and Float's.
    pub redefined: (usize, i64, i64),
}

fn helpers() -> Helpers {
    let addr = |f: *const ()| f as usize;
    Helpers { op: addr(enter::jit_op as *const ()), exit: addr(enter::jit_exit as *const ()), stress: addr(enter::jit_stress as *const ()), redefined: Vm::jit_redefined() }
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
    /// `GARUBY_JIT_EXIT_LIMIT=N` (0: a body is never given up).
    pub exit_limit: u32,
    /// `--jit-dump=kassan,tossan,asm` (`DUMP_*`), to stderr.
    pub dump: u8,
    /// `--jit-code-size=N`, in MiB.
    pub code_mib: u32,
}

impl Default for Options {
    fn default() -> Self { Options { on: false, threshold: DEFAULT_THRESHOLD, stats: 0, exit_stress: 0, exit_limit: DEFAULT_EXIT_LIMIT, dump: 0, code_mib: DEFAULT_CODE_MIB } }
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
    /// By function: the bodies made of it.
    pub(crate) bodies: Vec<u8>,
    /// By function: its next body has no guards before loops (`build`).
    pub(crate) no_hoist: Vec<bool>,
    /// The Float ops left of the interpreter's learning (0: it is not).
    pub(crate) learn: u32,
    /// The body whose exit made it learn: given up when its function's profile grows.
    pub(crate) learn_for: Option<u32>,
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
        }
    }

    /// The value at a place: `saved` is what the stub's code saved (`jissan::StubData`),
    /// `slot` reads a register of the frame.
    pub(crate) fn read_place(&self, m: ExitMove, saved: &[u64], slot: impl Fn(u32) -> u64) -> u64 {
        let n = m.place & ((1 << PLACE_SHIFT) - 1);
        match m.place >> PLACE_SHIFT {
            PLACE_REG => saved[n as usize],
            PLACE_STACK => saved[jissan::SAVED_WORDS + n as usize],
            PLACE_SLOT => slot(n),
            PLACE_IMM => ((n as i32) << 3 >> 3) as i64 as u64,
            _ => self.exit_consts[n as usize],
        }
    }

    /// Is `body` code the backend installed?
    pub(crate) fn owns(&self, body: usize) -> bool { self.backend.as_ref().is_some_and(|b| b.mem().contains(body)) }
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
    /// function is compiled and entered at once (the frame is as at its start), a loop stops
    /// counting.  As `slow_op`: true, `run` continues with the frame on top.
    pub(crate) fn count_op(&mut self, code: &Code, pc: usize) -> crate::vm::Result<bool> {
        let cell = &code.ops[pc - 1];
        let (n, is_loop) = match cell.get() {
            Op::Enter(n) => (n.saturating_add(1), false),
            Op::LoopHead(n) => (n.saturating_add(1), true),
            op => unreachable!("{op:?} does not count"),
        };
        if n < self.jit.opts.threshold {
            cell.set(if is_loop { Op::LoopHead(n) } else { Op::Enter(n) });
            return Ok(false);
        }
        let f = self.cur_func();
        self.jit.retired.push((n, is_loop, f.0, pc as u32 - 1));
        // Not compiled (a loop: until stage 4): a jump over the op, which `run` does itself.
        cell.set(Op::Jump(pc as u32));
        if is_loop {
            self.jit.hot_loops += 1;
            // and no turn comes by it any more
            let (head, next) = (pc as u32 - 1, pc as u32);
            let to = |t: u32| if t == head { next } else { t };
            for c in code.ops.iter() {
                match c.get() {
                    Op::Jump(t) if t == head => c.set(Op::Jump(next)),
                    Op::Branch(r, t, e) if t == head || e == head => c.set(Op::Branch(r, to(t), to(e))),
                    Op::BranchNil(r, t, e) if t == head || e == head => c.set(Op::BranchNil(r, to(t), to(e))),
                    _ => {}
                }
            }
            return Ok(false);
        }
        self.jit.hot_funcs += 1;
        let fi = f.0 as usize;
        if self.jit.bodies.len() <= fi {
            self.jit.bodies.resize(fi + 1, 0);
            self.jit.no_hoist.resize(fi + 1, false);
        }
        let made = self.jit.bodies[fi];
        match self.compile(f, made) {
            Ok(body) => {
                // No `return` op: the function never returns, the pc is not used.
                let ret = code.ops.iter().enumerate().find_map(|(pc, op)| match op.get() {
                    Op::Return(r) => Some((pc as u32, r)),
                    _ => None,
                });
                // exit stress takes every exit: no body would stay
                let limit = if self.jit.opts.exit_stress != 0 { 0 } else { self.jit.opts.exit_limit.checked_shl(made as u32).unwrap_or(u32::MAX) };
                self.jit.bodies[fi] = made + 1;
                self.jit.entries.push(Entry { body, ret: ret.unwrap_or((0, 0)), func: f.0, limit });
                let n = self.jit.entries.len() - 1;
                cell.set(Op::Enter(ENTER_JIT + n as u32));
                self.enter_jit(n)
            }
            Err(why) => {
                self.jit.failed.push(format!("{} (func{}): {why}", code.name, f.0));
                Ok(false)
            }
        }
    }

    /// The machine code of `f`: its entry.  Err: why there is none.  `made`: its bodies so
    /// far; after one was given up no op whose send ever ran is typed for Fixnums, and its
    /// last one has no flonum op that leaves.
    #[cold]
    #[inline(never)]
    fn compile(&mut self, f: FuncId, made: u8) -> Result<usize, String> {
        let Some((func, map)) = self.jit_input(f) else { return Err("no map".to_string()) };
        let code = self.codes[f.0 as usize];
        self.jit.hot_insts += map.inst_pc.len() as u64;
        // The backend's allocator and emitter are quadratic in a function's size (todo).
        if map.inst_pc.len() > MAX_INSTS {
            return Err(format!("more than {MAX_INSTS} instructions"));
        }
        let dump = self.jit.opts.dump;
        let no_hoist = self.jit.no_hoist.get(f.0 as usize).copied().unwrap_or(false);
        let (k, assumed) = build::build(func, map, code, &self.jit.profile, made > 0, no_hoist, made + 1 >= MAX_BODIES)?;
        if dump & DUMP_KASSAN != 0 {
            eprint!("; kassan of func{}\n{k}", f.0);
        }
        kassan::verify(&k).map_err(|e| format!("invalid KASSAN: {}", e.join("; ")))?;
        let l = lower::lower(&k, map, &helpers(), self.jit.opts.exit_stress != 0)?;
        if dump & DUMP_TOSSAN != 0 {
            eprint!("; tossan of func{}\n{}", f.0, l.f);
        }
        if self.jit.backend.is_none() {
            let b = jissan::Jit::new((self.jit.opts.code_mib as usize) << 20).map_err(|e| e.to_string())?;
            self.jit.trampoline = b.mem().trampoline();
            self.jit.backend = Some(b);
        }
        let opts = jissan::Options { stub_base: self.jit.exits.len() as u64, ..Default::default() };
        let c = self.jit.backend.as_mut().unwrap().compile(&l.f, &opts).map_err(|e| e.to_string())?;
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
            for &(slot, p) in &st.moves {
                let place = self.jit.place(p)?;
                self.jit.exit_moves.push(ExitMove { slot, place });
            }
            let pc = match l.f.exits[st.exit.0 as usize].arg as usize {
                EXIT_EXC => crate::code::NO_PC,
                n => l.exits[n - 1],
            };
            let len = u16::try_from(st.moves.len()).map_err(|_| "too many stores in an exit")?;
            // the body's number: `count_op` pushes it next
            self.jit.exits.push(ExitInfo { pc, count: 0, moves, len, stack, entry: self.jit.entries.len() as u32 });
        }
        // What the body assumes is what the profile saw: an exit for it teaches nothing.
        for s in assumed {
            if self.jit.profile.len() <= s as usize {
                self.jit.profile.resize(s as usize + 1, 0);
            }
            self.jit.profile[s as usize] |= SAW_FLONUM;
        }
        self.jit.compiled += 1;
        self.jit.code_bytes += c.bytes.len();
        Ok(c.entry)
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
                    Op::LoopHead(n) => counted.push((n, true, f, pc)),
                    _ => {}
                }
            }
        }
        let (loops, funcs) = (counted.iter().filter(|c| c.1).count(), counted.iter().filter(|c| !c.1).count());
        let sum = |l: bool| counted.iter().filter(|c| c.1 == l).map(|c| c.0 as u64).sum::<u64>();
        let ran = |l: bool| counted.iter().filter(|c| c.1 == l && c.0 > 0).count();
        s += &format!("jit: functions: {funcs} counted, {} entered, {} reached the threshold ({} BASSAN instructions); {} entries counted\n", ran(false), self.jit.hot_funcs, self.jit.hot_insts, sum(false));
        s += &format!("jit: loops: {loops} counted, {} entered, {} reached the threshold; {} turns counted\n", ran(true), self.jit.hot_loops, sum(true));
        s += &format!("jit: profile: the sends of {} opt ops ran\n", j.profile.iter().filter(|p| **p != 0).count());
        let records = j.exits.iter().filter(|e| e.pc != crate::code::NO_PC).count();
        s += &format!("jit: exits: {records} records, {} stores; {} side exits taken\n", j.exit_moves.len(), j.exits.iter().map(|e| e.count as u64).sum::<u64>());
        let (mut bytes, mut values, mut insts) = (0, 0, 0);
        for m in self.all_units().iter().flat_map(|u| &u.maps) {
            bytes += m.bytes();
            values += m.reg.len();
            insts += m.inst_pc.len();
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
