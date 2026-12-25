//! The methods of the core files that are loaded at their first use, known before the load
//! (docs/lazy-core.md): a table (class, name) -> (file, visibility), made by build.rs from the
//! files' text.  A lookup that comes to such a class finds `Method::Lazy`; calling that loads the
//! file and calls the method it defined.

use super::{Args, Method, NO_CLASS, Result, Visibility, Vm};
use crate::insn::{Sym, intern};
use crate::value::{ClassId, Kind};
use std::cell::RefCell;

pub(crate) struct Def {
    pub name: &'static str,
    /// Of `CLASSES`.
    class: u8,
    /// A `File`.
    file: u8,
    pub vis: Visibility,
}

include!(concat!(env!("OUT_DIR"), "/lazydefs.rs"));

/// In the order of build_lazy.rs `FILES`.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub(crate) enum File {
    Ext,
    Late,
    Lazy,
    Enumx,
    Pack,
    Set,
    Regexp,
}
const FILES: [File; 7] = [File::Ext, File::Late, File::Lazy, File::Enumx, File::Pack, File::Set, File::Regexp];

/// The methods that are in another class than CRuby's (tools/core_shapes.rb): (the class, the name, what `owner` says).
const OWNERS: [(&str, &str, &str); 5] = [("Float", "div", "Numeric"), ("Float", "remainder", "Numeric"), ("Integer", "finite?", "Numeric"), ("Integer", "infinite?", "Numeric"), ("Set", "freeze", "Kernel")];

/// The owner that reflection shows for the method `mid` of the core class `c`, if it is not `c`.
pub(crate) fn shown_owner(vm: &Vm, c: ClassId, mid: Sym) -> Option<ClassId> {
    if vm.user_defined(c, mid) {
        return None;
    }
    let name = vm.class_name(c);
    let owner = OWNERS.iter().find(|o| o.0 == &*name && o.1 == mid.name())?.2;
    match vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern(owner))?.kind() {
        Kind::Class(k) => Some(k),
        _ => None,
    }
}

/// `LazyDefs::names` of a name not looked for yet, and of one no file defines.
const UNKNOWN: u16 = 0;
const NOWHERE: u16 = 1;

pub(crate) struct LazyDefs {
    /// `CLASSES` (`NO_CLASS`: made by the load itself).
    classes: [ClassId; CLASSES.len()],
    /// The classes (a bit each, by id) that a file not loaded yet defines methods of.
    has: [u64; 8],
    /// The files loaded (a bit each).
    loaded: u8,
    /// By Symbol: `UNKNOWN`, `NOWHERE`, or 2 + the first of `DEFS` of that name.
    names: RefCell<Vec<u16>>,
}

impl LazyDefs {
    pub(super) fn new() -> LazyDefs { LazyDefs { classes: [NO_CLASS; CLASSES.len()], has: [0; 8], loaded: 0, names: RefCell::new(Vec::new()) } }

    #[inline]
    fn has(&self, c: ClassId) -> bool { self.has.get((c.0 >> 6) as usize).is_some_and(|w| w >> (c.0 & 63) & 1 != 0) }

    /// Does any of the files define a method of this name?
    #[inline]
    pub(super) fn defines(&self, mid: Sym) -> bool {
        let known = self.names.borrow().get(mid.0 as usize).copied().unwrap_or(UNKNOWN);
        known != NOWHERE && self.first(mid).is_some()
    }

    fn is_loaded(&self, file: u8) -> bool { self.loaded >> file & 1 != 0 }

    /// The index of the first of `DEFS` named `mid`, if any.
    fn first(&self, mid: Sym) -> Option<usize> {
        let mut names = self.names.borrow_mut();
        let i = mid.0 as usize;
        if names.len() <= i {
            names.resize(i + 64, UNKNOWN);
        }
        if names[i] == UNKNOWN {
            let name = mid.name();
            let at = DEFS.partition_point(|d| d.name < name.as_str());
            names[i] = if DEFS.get(at).is_some_and(|d| d.name == name.as_str()) { at as u16 + 2 } else { NOWHERE };
        }
        (names[i] != NOWHERE).then(|| names[i] as usize - 2)
    }

    /// Recomputes `has`.
    fn update(&mut self) {
        self.has = [0; 8];
        for (&c, &files) in self.classes.iter().zip(&CLASS_FILES) {
            if c != NO_CLASS && files & !self.loaded != 0 {
                self.has[(c.0 >> 6) as usize] |= 1 << (c.0 & 63);
            }
        }
    }
}

impl<'p> Vm<'p> {
    /// The classes of the table, after the prelude made them.
    pub(super) fn lazy_defs_start(&mut self) {
        for (i, &(name, meta)) in CLASSES.iter().enumerate() {
            let Some(Kind::Class(c)) = self.classes[ClassId::OBJECT.0 as usize].constants.get(&intern(name)).map(|v| v.kind()) else { continue };
            self.lazy.classes[i] = if meta { self.classes[c.0 as usize].meta.expect("a core class's singleton class") } else { c };
        }
        self.lazy.update();
    }

    /// The entry of `mid` in the method table of `k`, or that of a file not loaded yet.
    #[inline]
    pub(crate) fn entry_at(&self, k: ClassId, mid: Sym) -> Option<Method> {
        match self.methods.get(&(k, mid)) {
            Some(&m) => Some(m),
            None if self.lazy.has(k) => self.lazy_at(k, mid),
            None => None,
        }
    }

    /// The visibility of `m`, the entry of `mid` in `k`.
    #[inline]
    pub(crate) fn entry_visibility(&self, k: ClassId, mid: Sym, m: Method) -> Visibility {
        if let Method::Lazy(i) = m { DEFS[i as usize].vis } else { self.visibility.get(&(k, mid)).copied().unwrap_or(Visibility::Public) }
    }

    #[inline(never)]
    fn lazy_at(&self, k: ClassId, mid: Sym) -> Option<Method> {
        let first = self.lazy.first(mid)?;
        let here = |d: &Def| self.lazy.classes[d.class as usize] == k && !self.lazy.is_loaded(d.file);
        DEFS[first..].iter().take_while(|d| d.name == DEFS[first].name).position(here).map(|i| Method::Lazy((first + i) as u16))
    }

    /// The methods of `k` that a file not loaded yet defines (those the program defined itself are not).
    pub(crate) fn lazy_methods(&self, k: ClassId) -> Vec<(Sym, Visibility)> {
        if !self.lazy.has(k) {
            return Vec::new();
        }
        let here = DEFS.iter().filter(|d| self.lazy.classes[d.class as usize] == k && !self.lazy.is_loaded(d.file));
        here.map(|d| (intern(d.name), d.vis)).filter(|&(n, _)| !self.methods.contains_key(&(k, n))).collect()
    }

    pub(crate) fn core_loaded(&self, f: File) -> bool { self.lazy.is_loaded(f as u8) }

    /// Loads a file of the core, if it is not (a GC point; the registers from `top` are free).
    #[cold]
    #[inline(never)]
    pub(crate) fn load_core(&mut self, f: File, top: usize) -> Result<()> {
        if self.core_loaded(f) {
            return Ok(());
        }
        self.lazy.loaded |= 1 << f as u8;
        self.lazy.update();
        // (what a cache has of the table's is stale)
        self.serial += 1;
        let (path, src): (&str, &[u8]) = match f {
            File::Ext => {
                crate::builtins::ext_natives(self);
                ("<internal:ext>", include_bytes!("ext.rb"))
            }
            File::Late => ("<internal:late>", include_bytes!("late.rb")),
            File::Lazy => ("<internal:lazy>", include_bytes!("lazy.rb")),
            File::Enumx => {
                crate::structs::enumx_natives(self);
                ("<internal:enumx>", include_bytes!("enumx.rb"))
            }
            File::Pack => {
                crate::structs::pack_natives(self);
                ("<internal:pack>", include_bytes!("pack.rb"))
            }
            File::Set => ("<internal:set>", include_bytes!("set.rb")),
            File::Regexp => ("<internal:regexp>", include_bytes!("regexp.rb")),
        };
        crate::require::load_source(self, path, src, top).map(|_| ())
    }

    /// Loads every file that defines a method of `k`: before its method table is copied.
    pub(crate) fn load_core_of(&mut self, k: ClassId, top: usize) -> Result<()> {
        for f in FILES {
            if self.lazy.classes.iter().zip(&CLASS_FILES).any(|(&c, files)| c == k && files >> f as u8 & 1 != 0) {
                self.load_core(f, top)?;
            }
        }
        Ok(())
    }

    /// Before an entry is copied or kept (`alias`, `instance_method`, ...): what `mid` finds from
    /// `c` (`lookup_from`) is no `Method::Lazy` after this (a GC point).
    pub(crate) fn settle(&mut self, c: ClassId, mid: Sym, top: usize) -> Result<()> {
        if !self.lazy.defines(mid) {
            return Ok(());
        }
        while let Some((Method::Lazy(i), ..)) = self.lookup_from(c, mid) {
            self.load_core(FILES[DEFS[i as usize].file as usize], top)?;
        }
        Ok(())
    }

    /// `settle` of the entry in the table of `k` itself.
    pub(crate) fn settle_own(&mut self, k: ClassId, mid: Sym, top: usize) -> Result<()> {
        // (also under the program's own: when that is removed, the core's is gone too)
        while let Some(Method::Lazy(i)) = self.lazy.has(k).then(|| self.lazy_at(k, mid)).flatten() {
            self.load_core(FILES[DEFS[i as usize].file as usize], top)?;
        }
        Ok(())
    }

    /// `invoke` of `Method::Lazy`: the receiver and the arguments are roots in their registers.
    #[cold]
    #[inline(never)]
    pub(super) fn invoke_lazy(&mut self, i: u16, a: Args) -> Result {
        let d = &DEFS[i as usize];
        let outer = std::mem::replace(&mut self.ec.sp, a.top());
        let r = self.load_core(FILES[d.file as usize], a.top());
        self.ec.sp = outer;
        r?;
        let k = self.lazy.classes[d.class as usize];
        let m = self.methods.get(&(k, intern(d.name))).copied().unwrap_or_else(|| panic!("the table has `{}`, its file does not", d.name));
        self.invoke(m, a)
    }

    /// A call from a builtin of the method `name` of `c` itself, with the builtin's own arguments.
    pub(crate) fn call_own(&mut self, c: ClassId, name: &str, a: Args) -> Result {
        let m = self.entry_at(c, intern(name)).expect("a method of the core");
        self.invoke(m, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile, prism};

    /// Loads every file, one after the other: where the table and the classes differ.
    fn check(vm: &mut Vm) -> Vec<String> {
        let mut out = Vec::new();
        let label = |c: usize, n: &str| format!("{}{}{n}", CLASSES[c].0, if CLASSES[c].1 { "." } else { "#" });
        for f in FILES {
            let (before, classes) = (vm.methods.clone(), vm.classes.len());
            let known: Vec<(ClassId, Sym, &Def)> = DEFS.iter().filter(|d| d.file == f as u8).map(|d| (vm.lazy.classes[d.class as usize], intern(d.name), d)).collect();
            if vm.core_loaded(f) {
                out.push(format!("{f:?} is loaded already"));
            }
            for &(c, n, d) in &known {
                if c != NO_CLASS && before.contains_key(&(c, n)) {
                    out.push(format!("{f:?}: {} is there before the load", label(d.class as usize, d.name)));
                }
            }
            if let Err(e) = vm.load_core(f, 0) {
                out.push(format!("{f:?}: {}", e.msg));
            }
            for &(c, n, d) in known.iter().filter(|e| e.0 != NO_CLASS) {
                let vis = vm.visibility.get(&(c, n)).copied().unwrap_or(Visibility::Public);
                match vm.methods.get(&(c, n)) {
                    None => out.push(format!("{f:?}: {} is in the table only", label(d.class as usize, d.name))),
                    Some(_) if vis != d.vis => out.push(format!("{f:?}: {} is {vis:?}, {:?} in the table", label(d.class as usize, d.name), d.vis)),
                    Some(_) => {}
                }
            }
            let mut new: Vec<(ClassId, Sym)> = vm.methods.iter().filter(|(k, _)| !before.contains_key(k)).map(|(&k, _)| k).collect();
            new.sort_by_key(|k| (k.0.0, k.1.0));
            for (c, n) in new {
                // (a class the load made, and the natives that only the file itself calls)
                if (c.0 as usize) < classes && !n.name().starts_with("__") && !known.iter().any(|e| (e.0, e.1) == (c, n)) {
                    out.push(format!("{f:?}: {} is not in the table", vm.method_label(c, n)));
                }
            }
        }
        out
    }

    #[test]
    fn the_table_is_what_the_files_define() {
        let unit = |st: &mut compile::CompileState, src: &[u8], file, path: &str| -> &'static compile::Unit {
            let pr = prism::parse(src, &prism::ParseOpts { filepath: path.as_bytes(), line: 1, scopes: vec![], main_script: false, frozen_string_literal: 0, encoding: b"" });
            let u = compile::compile_unit(st, &pr, file, path, "<main>").unwrap_or_else(|e| panic!("{path}:{}: {}", e.line, e.msg));
            Box::leak(Box::new(u))
        };
        let run = move || {
            let mut st = compile::CompileState::new(true);
            let units = [unit(&mut st, include_bytes!("prelude.rb"), compile::PRELUDE, "<internal:prelude>"), unit(&mut st, b"nil", compile::SCRIPT, "t.rb")];
            let mut vm = Vm::new(st, Box::new(std::io::sink()), crate::heap::Config::from_env().unwrap());
            units.into_iter().for_each(|u| vm.add_unit(u));
            vm.set_native_limit(24 << 20);
            assert!(vm.run_main("t.rb").is_ok());
            check(&mut vm)
        };
        let differences = std::thread::Builder::new().stack_size(32 << 20).spawn(run).unwrap().join().unwrap();
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
}
