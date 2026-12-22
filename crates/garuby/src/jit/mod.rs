//! The JIT compiler (docs/jit.md).  Stage 0, the runway: the switches, the counting ops and the
//! report.  Nothing is compiled yet: `Vm::hot` is where the compiler is called from.
//!
//! In JIT mode `lower` puts `Op::Enter` first in every function and `Op::LoopHead` first in
//! every loop header (code.rs), and keeps its map (`Unit::maps`).  The interpreter counts in
//! the op; at the threshold the function (or the loop, for an OSR entry) is hot.

use crate::code::{Code, LowerMap, Op};
use crate::insn::{FuncId, Insn};
use crate::vm::Vm;

/// The calls of a function (and the turns of a loop) before it is compiled, unless
/// `--jit-threshold` says otherwise.  YJIT and ZJIT use 30 calls; to be tuned (docs/jit.md 4.5).
pub const DEFAULT_THRESHOLD: u32 = 30;
/// The code region's size in MiB, unless `--jit-code-size` says otherwise (docs/jit.md 4.7).
pub const DEFAULT_CODE_MIB: u32 = 64;

/// `--jit-dump=`: what to print of each function compiled.
pub const DUMP_HIR: u8 = 1;
pub const DUMP_LIR: u8 = 2;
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
    /// `--jit-dump=hir,lir,asm` (`DUMP_*`).
    pub dump: u8,
    /// `--jit-code-size=N`, in MiB.
    pub code_mib: u32,
}

impl Default for Options {
    fn default() -> Self { Options { on: false, threshold: DEFAULT_THRESHOLD, stats: 0, exit_stress: 0, dump: 0, code_mib: DEFAULT_CODE_MIB } }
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
                    "hir" => DUMP_HIR,
                    "lir" => DUMP_LIR,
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
}

impl<'p> Vm<'p> {
    /// The JIT's input for a function (docs/jit.md 2.1): its BASSAN and what `lower` decided.
    /// None unless its unit was compiled in JIT mode.
    pub fn jit_input(&self, f: FuncId) -> Option<(&'p bassan::Func<Insn>, &'p LowerMap)> {
        let u = self.unit_of(f)?;
        let k = (f.0 - u.first_func) as usize;
        Some((u.funcs.get(k)?, u.maps.get(k)?))
    }

    /// `Op::Enter` / `Op::LoopHead` (`code.ops[pc - 1]`): counts in the op; at the threshold
    /// the function, or the loop, is hot.  False: no frame was pushed or left (`slow_op`).
    pub(crate) fn count_op(&mut self, code: &Code, pc: usize) -> bool {
        let cell = &code.ops[pc - 1];
        match cell.get() {
            Op::Enter(n) => {
                let n = n.saturating_add(1);
                cell.set(Op::Enter(n));
                if n == self.jit.opts.threshold {
                    self.hot(None);
                }
            }
            Op::LoopHead(n) => {
                let n = n.saturating_add(1);
                cell.set(Op::LoopHead(n));
                if n == self.jit.opts.threshold {
                    self.hot(Some(pc as u32 - 1));
                }
            }
            op => unreachable!("{op:?} does not count"),
        }
        false
    }

    /// The function running reached the threshold: by its calls, or (`osr`: the pc of the
    /// `loop_head`) by the turns of a loop.  Where stage 2 compiles; now it only notes it.
    #[cold]
    #[inline(never)]
    fn hot(&mut self, osr: Option<u32>) {
        let f = self.cur_func();
        let Some((func, map)) = self.jit_input(f) else { unreachable!("a counting op in a function without a map") };
        debug_assert!(osr.is_none_or(|pc| map.loop_heads.iter().any(|&(_, p)| p == pc)), "{}: no loop head at {osr:?}", func.name);
        match osr {
            None => {
                self.jit.hot_funcs += 1;
                self.jit.hot_insts += map.inst_pc.len() as u64;
            }
            Some(_) => self.jit.hot_loops += 1,
        }
    }

    /// What `GARUBY_JIT_STATS` prints at the end (to stderr): the check that a run did use the
    /// JIT, as the collection count is for GC stress.
    pub fn jit_stats(&self) -> String {
        let o = &self.jit.opts;
        if !o.on {
            return "jit: off\n".to_string();
        }
        let mut s = format!("jit: on, threshold {}, {} MiB of code; compiled 0 functions, 0 bytes (stage 0: no compiler)\n", o.threshold, o.code_mib);
        // (count, is a loop, function, pc)
        let mut counted: Vec<(u32, bool, usize, usize)> = Vec::new();
        let (mut funcs, mut loops) = (0u64, 0u64);
        for (f, code) in self.codes.iter().enumerate() {
            for (pc, op) in code.ops.iter().enumerate() {
                match op.get() {
                    Op::Enter(n) => {
                        funcs += 1;
                        counted.push((n, false, f, pc));
                    }
                    Op::LoopHead(n) => {
                        loops += 1;
                        counted.push((n, true, f, pc));
                    }
                    _ => {}
                }
            }
        }
        let sum = |l: bool| counted.iter().filter(|c| c.1 == l).map(|c| c.0 as u64).sum::<u64>();
        let ran = |l: bool| counted.iter().filter(|c| c.1 == l && c.0 > 0).count();
        s += &format!("jit: functions: {funcs} counting, {} entered, {} reached the threshold ({} BASSAN instructions); {} entries\n", ran(false), self.jit.hot_funcs, self.jit.hot_insts, sum(false));
        s += &format!("jit: loops: {loops} counting, {} entered, {} reached the threshold; {} turns\n", ran(true), self.jit.hot_loops, sum(true));
        let (mut bytes, mut values, mut insts) = (0, 0, 0);
        for m in self.all_units().iter().flat_map(|u| &u.maps) {
            bytes += m.bytes();
            values += m.reg.len();
            insts += m.inst_pc.len();
        }
        s += &format!("jit: lowering maps: {bytes} bytes ({values} values, {insts} instructions)\n");
        if o.exit_stress != 0 {
            s += &format!("jit: exit stress: every {} guards; 0 guards run (stage 0: no guards)\n", o.exit_stress);
        }
        if o.dump != 0 {
            s += "jit: dump: nothing compiled (stage 0)\n";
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
