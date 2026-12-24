//! Constants in machine code (docs/jit-opt.md 11): a `get_constant` is the value that was found
//! when the body is made, under a patch point; the VM tells of every change that may make a
//! lookup find another (`Vm::consts_changed`), and the bodies that read what changed are
//! thrown away.  A number is an immediate, anything else is read from `Jit::const_vals`.
//!
//! A submodule of `vm`, as `jit/rt.rs`.

use super::jit_rt::Retired;
use super::*;
use crate::jit::{CONSTS, ConstKey, MAX_CONST_CHANGES};

impl Vm<'_> {
    /// The frames of the function `func` are of the lexical scope `cref`, as far as machine
    /// code makes them.  False: of several.  Then its bodies that read constants are thrown
    /// away: a frame whose record machine code wrote was taken to be of the one.
    pub(super) fn jit_one_scope(&mut self, func: u32, cref: Cref) -> bool {
        match *self.jit.scopes.entry(func).or_insert(Some(cref)) {
            Some(c) if c == cref => return true,
            None => return false,
            Some(_) => {}
        }
        self.jit.scopes.insert(func, None);
        let mut hit: Vec<u32> = self.jit.const_deps.iter().map(|d| d.0).filter(|&e| self.jit.entries[e as usize].func == func).collect();
        hit.dedup();
        hit.into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::Late));
        false
    }

    /// The constants of `code` that a body made for the scope `cref` has in line: by the pc of
    /// the op, its key and the bits of a number.  Not one that a lookup would not find now (it
    /// is made at the first read, `const_missing` gives it, it is not defined yet).
    pub(super) fn jit_const_sites(&mut self, func: u32, cref: Cref, code: &Code) -> std::collections::HashMap<u32, (u32, Option<u64>)> {
        let mut out = std::collections::HashMap::new();
        // (a deprecated one warns at each read)
        if self.any_deprecated_consts || self.jit.no_consts.contains(&func) || !self.jit.opts.opt {
            return out;
        }
        // The singleton class of an object is let go with it: nothing here may hold what it holds.
        let mut r = cref;
        while r != 0 {
            let (c, outer) = self.crefs[r as usize];
            if self.classes[c.0 as usize].is_singleton {
                return out;
            }
            r = outer;
        }
        for (pc, op) in code.ops.iter().enumerate() {
            let Op::GetConstant(_, name, _) = op.get() else { continue };
            let Some(v) = self.lookup_const_now(cref, name) else { continue };
            let keys = &mut self.jit.const_keys;
            let key = keys.iter().position(|k| k.name == name.0 && k.cref == cref).unwrap_or(keys.len());
            if key == CONSTS {
                continue;
            }
            if key == keys.len() {
                keys.push(ConstKey { name: name.0, cref, changes: 0 });
            }
            if keys[key].changes >= MAX_CONST_CHANGES {
                continue;
            }
            self.jit.const_vals.0[key] = v;
            out.insert(pc as u32, (key as u32, (v.is_fixnum() || v.is_flonum()).then(|| v.raw())));
        }
        out
    }

    /// `lookup_const` without its exception; None at an entry of `autoload` (its load is the interpreter's).
    fn lookup_const_now(&self, cref: Cref, name: Sym) -> Option<Value> {
        let mut r = cref;
        while r != 0 {
            let (c, outer) = self.crefs[r as usize];
            if self.has_const_entry(c, name) {
                return self.classes[c.0 as usize].constants.get(&name).copied();
            }
            r = outer;
        }
        let o = self.const_entry_from(self.crefs[cref as usize].0, name, false)?;
        self.classes[o.0 as usize].constants.get(&name).copied()
    }

    /// The constant `name` (None: any) may be found with another value than before, or not at
    /// all: called after whatever changes a table of constants or what is searched.  `gone`:
    /// it is to be the interpreter's whatever its value (it is deprecated now).
    #[inline]
    pub(crate) fn consts_changed(&mut self, name: Option<Sym>, gone: bool) {
        if !self.jit.const_keys.is_empty() {
            self.jit_consts_changed(name, gone);
        }
    }

    #[cold]
    #[inline(never)]
    fn jit_consts_changed(&mut self, name: Option<Sym>, gone: bool) {
        for key in 0..self.jit.const_keys.len() {
            let k = self.jit.const_keys[key];
            if name.is_some_and(|n| n.0 != k.name) || !gone && self.lookup_const_now(k.cref, Sym(k.name)) == Some(self.jit.const_vals.0[key]) {
                continue;
            }
            let mut hit: Vec<u32> = self.jit.const_deps.iter().filter(|d| d.1 == key as u32).map(|d| d.0).collect();
            hit.dedup();
            if !hit.is_empty() {
                self.jit.const_keys[key].changes += 1;
            }
            hit.into_iter().for_each(|e| self.jit_invalidate(e as usize, Retired::Late));
            self.jit.const_vals.0[key] = Value::NIL;
        }
    }

    /// The lexical scope of the frame whose record is at `frame`, which is made if machine
    /// code wrote it.
    pub(crate) fn jit_cref(&mut self, frame: u64) -> u64 {
        let depth = self.jit_sync(frame as usize);
        self.ec.frames[depth - 1].cref as u64
    }

    /// A checking build: no body that may still run depends on a constant that changed without
    /// a word (a `consts_changed` is missing).
    #[cfg(any(debug_assertions, feature = "gc_check"))]
    pub(super) fn jit_check_consts(&mut self) {
        let now = CONST_SERIAL.load(std::sync::atomic::Ordering::Relaxed);
        if self.jit.const_deps.is_empty() || self.jit.const_seen == now {
            return;
        }
        self.jit.const_seen = now;
        for &(e, key) in &self.jit.const_deps {
            let k = self.jit.const_keys[key as usize];
            let v = self.lookup_const_now(k.cref, Sym(k.name));
            assert!(v == Some(self.jit.const_vals.0[key as usize]), "body {e} depends on the constant {}, which changed", Sym(k.name).name());
        }
    }
}
