//! The heap's settings from the environment, and what garuby prints about the heap, with the
//! names and meanings of the old heap.rs and main.rs (docs/gc.md "Checking"):
//!
//! * `GARUBY_GC_STRESS=N`: a collection after every N allocations (0: off).
//! * `GARUBY_GC_STRESS_CALLS=0|1`: a collection before every call from Rust code into a method or
//!   a block (a checking build only: debug, or the feature `gc_check`).
//! * `GARUBY_GC_THRESHOLD_MIN=BYTES`: no collection is due below it (more than 0).
//! * `GARUBY_GC_BACKING=semispaces|fresh-ranges|alloc` and `GARUBY_GC_RESERVE=BYTES` (address
//!   space; new with this heap): `Config::default()`'s otherwise.
//! * `GARUBY_GC_POISON=0|1`: fill the space a collection left with `POISON` (new with this heap;
//!   for a release build without `fresh-ranges`).
//! * `GARUBY_GC_QUIET`: no stress banner.  `GARUBY_GC_STATS=1`: the line of `stats_line` at the end.
//!
//! Unlike the old heap.rs, a value that does not parse is an error, not the default.
//! main.rs calls `Config::from_env` and `init_checks` at start-up (docs/heap2.md 6.3).

use super::mem::{Backing, install_fault_handler};
use super::object::{Config, Heap};
use std::ffi::OsString;

pub const STRESS: &str = "GARUBY_GC_STRESS";
pub const STRESS_CALLS: &str = "GARUBY_GC_STRESS_CALLS";
pub const THRESHOLD_MIN: &str = "GARUBY_GC_THRESHOLD_MIN";
pub const BACKING: &str = "GARUBY_GC_BACKING";
pub const RESERVE: &str = "GARUBY_GC_RESERVE";
pub const POISON: &str = "GARUBY_GC_POISON";
pub const QUIET: &str = "GARUBY_GC_QUIET";
pub const STATS: &str = "GARUBY_GC_STATS";

impl Config {
    /// From the process's environment; `Err` names the variable and the value.
    pub fn from_env() -> Result<Config, String> { Config::from_vars(|k| std::env::var_os(k)) }

    /// From `get` (the environment, or a test's table).
    pub fn from_vars(get: impl Fn(&str) -> Option<OsString>) -> Result<Config, String> {
        let read = |name: &str| -> Result<Option<String>, String> {
            match get(name) {
                None => Ok(None),
                Some(v) => v.into_string().map(Some).map_err(|v| format!("garuby: {name}={v:?}: not UTF-8")),
            }
        };
        let num = |name: &str, min: u64| -> Result<Option<u64>, String> {
            let Some(s) = read(name)? else { return Ok(None) };
            match s.parse::<u64>() {
                Ok(n) if n >= min => Ok(Some(n)),
                _ => Err(format!("garuby: {name}={s:?}: not an integer of at least {min}")),
            }
        };
        let backing = match read(BACKING)?.as_deref() {
            None => None,
            Some("semispaces") => Some(Backing::Semispaces),
            Some("fresh-ranges") => Some(Backing::FreshRanges),
            Some("alloc") => Some(Backing::Alloc),
            Some(s) => return Err(format!("garuby: {BACKING}={s:?}: not semispaces, fresh-ranges or alloc")),
        };
        let mut c = backing.map_or_else(Config::default, Config::new);
        if let Some(n) = num(RESERVE, 1)? {
            c.reserve = usize::try_from(n).map_err(|_| format!("garuby: {RESERVE}={n}: too large"))?;
        }
        if let Some(n) = num(THRESHOLD_MIN, 1)? {
            c.threshold_min = usize::try_from(n).map_err(|_| format!("garuby: {THRESHOLD_MIN}={n}: too large"))?;
        }
        if let Some(n) = num(STRESS, 0)? {
            c.stress = n;
        }
        match num(STRESS_CALLS, 0)? {
            None | Some(0) => {}
            Some(1) if super::object::CHECK => c.stress_calls = true,
            Some(1) => return Err(format!("garuby: {STRESS_CALLS}=1: needs a checking build (debug, or the feature gc_check)")),
            Some(n) => return Err(format!("garuby: {STRESS_CALLS}={n}: not 0 or 1")),
        }
        match num(POISON, 0)? {
            None => {}
            Some(n @ 0..=1) => c.poison = n == 1,
            Some(n) => return Err(format!("garuby: {POISON}={n}: not 0 or 1")),
        }
        Ok(c)
    }
}

/// the old heap.rs's banner under stress (the caller prints it to stderr unless `GARUBY_GC_QUIET` is set).
pub fn stress_banner(c: &Config) -> Option<String> {
    (c.stress > 0).then(|| format!("garuby: GC stress (a collection after every {} allocations)", c.stress))
}

/// main.rs's `GARUBY_GC_STATS=1` line; the classes are `Vm`'s (`class_count`, `class_slots`).
/// tests/run.rs reads numbers out of it.
pub fn stats_line(h: &Heap, classes: usize, class_slots: usize) -> String {
    let s = h.stats();
    format!("gc: {} collections, {} bytes allocated, {} bytes live after the last one, {} objects at the end, {classes} classes and modules ({class_slots} slots)", s.collections, s.total_bytes, s.live_bytes, h.len())
}

/// The checks `c` asks for that are process-wide: with `FreshRanges`, the fault handler that
/// names a stale reference.  Once is enough; again does nothing.  Whether it is installed.
pub fn init_checks(c: &Config) -> bool {
    if c.backing != Backing::FreshRanges || cfg!(miri) {
        return false;
    }
    install_fault_handler();
    true
}
