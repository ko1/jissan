//! `require`, `require_relative`, `load`: a file is read, parsed and compiled when it is
//! required, into a unit of its own (compile.rs), whose top level runs in a nested `run`
//! (docs/require.md).  `$LOADED_FEATURES` and `$LOAD_PATH` are Ruby Arrays (globals, so roots),
//! read again at every `require` as CRuby does.  The standard library is the oracle's pure-Ruby
//! one (its `rubylibdir`, last in `$LOAD_PATH`); a C extension is a
//! `.garuby.so` (docs/cext.md), and CRuby's `.so` is not looked at.

use crate::compile::{TOP_REQUIRED, compile_unit};
use crate::insn::intern;
use crate::prism;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Result, Vm, err};
use std::path::{Path, PathBuf};

/// The features of `$LOADED_FEATURES` that CRuby (master, `--disable-gems`) has at boot without
/// a directory: `require` of them is false.  (garuby has no RubyGems: what it loads at boot is not here.)
const BOOT_FEATURES: [&str; 11] = ["enumerator.so", "monitor.so", "thread.rb", "fiber.so", "rational.so", "complex.so", "pathname.so", "ruby2_keywords.rb", "set.rb", "io/wait.rb", "io/wait.so"];

/// The oracle's `rubylibdir` (build.rs), unless `GARUBY_RUBYLIBDIR` says otherwise (empty: none).
fn rubylibdir() -> Option<String> {
    let dir = std::env::var("GARUBY_RUBYLIBDIR").ok().or_else(|| option_env!("GARUBY_RUBYLIBDIR").map(str::to_string))?;
    (!dir.is_empty()).then_some(dir)
}

thread_local! {
    /// `-r LIB`: required before the main script.
    static REQUIRES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub fn define(vm: &mut Vm) {
    let features = vm.new_array(Vec::new());
    vm.set_global(intern("$LOADED_FEATURES"), features);
    vm.set_global(intern("$\""), features);
    for f in BOOT_FEATURES {
        let s = vm.new_string(f.as_bytes().to_vec());
        let features = vm.global(intern("$LOADED_FEATURES"));
        vm.with_array(features, |a| a.push(s));
    }
    let path = vm.new_array(Vec::new());
    vm.set_global(intern("$LOAD_PATH"), path);
    vm.set_global(intern("$:"), path);
    vm.set_global(intern("$-I"), path);
    if let Some(dir) = rubylibdir() {
        let s = vm.new_string(dir.into_bytes());
        let path = vm.global(intern("$LOAD_PATH"));
        vm.with_array(path, |a| a.push(s));
    }
    let kernel = ClassId::KERNEL;
    vm.def_private(kernel, "require", 1, |vm, a| {
        let name = path_arg(vm, &a)?;
        require(vm, &name, None, a.top())
    });
    vm.def_private(kernel, "require_relative", 1, |vm, a| {
        let name = path_arg(vm, &a)?;
        let base = caller_dir(vm);
        require(vm, &name, Some(base), a.top())
    });
    vm.def(ClassId::MODULE, "autoload", 2, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        autoload(vm, &a, c, false)
    });
    vm.def(ClassId::MODULE, "autoload_relative", 2, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        autoload(vm, &a, c, true)
    });
    vm.def(ClassId::MODULE, "autoload?", -1, |vm, a| {
        let Kind::Class(c) = vm.recv(&a).kind() else { unreachable!() };
        autoload_p(vm, &a, c)
    });
    vm.def_private(kernel, "autoload", 2, |vm, a| {
        let c = vm.real_class(vm.autoload_cbase());
        autoload(vm, &a, c, false)
    });
    vm.def_private(kernel, "autoload_relative", 2, |vm, a| {
        let c = vm.real_class(vm.autoload_cbase());
        autoload(vm, &a, c, true)
    });
    vm.def_private(kernel, "autoload?", -1, |vm, a| {
        let c = vm.autoload_cbase();
        autoload_p(vm, &a, c)
    });
    vm.def_private(kernel, "load", -1, |vm, a| {
        if !(1..=2).contains(&a.argc) {
            return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
        }
        if a.argc == 2 && vm.arg(&a, 1).truthy() {
            return err(ClassId::NOT_IMPLEMENTED_ERROR, "load with wrap is not implemented");
        }
        let name = path_arg(vm, &a)?;
        let path = find_load(vm, &name)?;
        load_file(vm, &path, a.top())?;
        Ok(Value::TRUE)
    });
    // Kernel.require and the others are public singleton methods too (module_function), as CRuby's.
    for n in ["require", "require_relative", "load"] {
        let m = vm.lookup(kernel, intern(n)).expect("a Kernel method");
        vm.module_function(kernel, intern(n), m, 0).expect("no hook at boot");
    }
    vm.def_private(kernel, "__dir__", 0, |vm, _| match vm.caller_file().map(|f| vm.files[f as usize].clone()) {
        Some(f) if f == "-e" => Ok(vm.new_string(b".".to_vec())),
        Some(f) if !f.starts_with('<') => {
            let dir = caller_dir(vm);
            Ok(vm.new_string(dir.into_os_string().into_encoded_bytes()))
        }
        _ => Ok(Value::NIL),
    });
}

/// The path a `require` is given (a String; no `to_path` / `to_str` yet).
fn path_arg(vm: &Vm, a: &Args) -> Result<String> {
    let v = vm.arg(a, 0);
    match vm.string_bytes(v) {
        Some(b) => Ok(String::from_utf8_lossy(b).into_owned()),
        None => err(ClassId::TYPE_ERROR, format!("no implicit conversion of {} into String", crate::builtins::operand_name(vm, v))),
    }
}

/// `autoload(name, path)` in `c` (`relative`: `autoload_relative`).
fn autoload(vm: &mut Vm, a: &Args, c: ClassId, relative: bool) -> Result {
    let name = vm.name_arg_conv(a, 0)?;
    if vm.string_bytes(vm.arg(a, 1)).is_none() {
        for conv in ["to_path", "to_str"] {
            let v = vm.arg(a, 1);
            if vm.string_bytes(v).is_none() && vm.lookup(vm.class_of(v), intern(conv)).is_some() {
                let s = vm.send(v, intern(conv), &[], a.top())?;
                vm.set_arg(a, 1, s);
            }
        }
    }
    let mut path = vm.str_arg(a, 1)?;
    if relative {
        if vm.caller_file().is_none_or(|f| vm.files[f as usize] == "-e" || vm.files[f as usize].starts_with(['<', '('])) {
            return err(ClassId::LOAD_ERROR, "cannot infer basepath (autoload_relative called without file context)");
        }
        path = expand(&caller_dir(vm).join(path));
    }
    let n = name.name();
    if !crate::builtins::const_name_ok(&n) {
        return err(ClassId::NAME_ERROR, format!("autoload must be constant name: {n}"));
    }
    if path.is_empty() {
        return err(ClassId::ARGUMENT_ERROR, "empty feature name");
    }
    vm.set_autoload(c, name, &path, a.top())?;
    Ok(Value::NIL)
}

fn autoload_p(vm: &mut Vm, a: &Args, c: ClassId) -> Result {
    if !(1..=2).contains(&a.argc) {
        return err(ClassId::ARGUMENT_ERROR, format!("wrong number of arguments (given {}, expected 1..2)", a.argc));
    }
    let name = vm.name_arg_conv(a, 0)?;
    let inherit = a.argc == 1 || vm.arg(a, 1).truthy();
    let Some(path) = vm.autoload_path(c, name, inherit) else { return Ok(Value::NIL) };
    let s = vm.new_string(path.into_bytes());
    vm.freeze(s);
    Ok(s)
}

/// The directory of the file of the Ruby code that called the builtin (CRuby: its real path);
/// with `-e`, the current directory.
fn caller_dir(vm: &Vm) -> PathBuf {
    let file = vm.caller_file().map(|f| vm.files[f as usize].clone()).unwrap_or_default();
    if file == "-e" || file.starts_with('<') {
        return std::env::current_dir().unwrap_or_default();
    }
    let real = std::fs::canonicalize(&file).unwrap_or_else(|_| PathBuf::from(&file));
    real.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// The Strings of the global Array `name` (other elements are left out).
fn string_list(vm: &Vm, name: &str) -> Vec<String> {
    let v = vm.global(intern(name));
    vm.array(v).map(|a| a.iter().filter_map(|&e| vm.string_bytes(e).map(|b| String::from_utf8_lossy(b).into_owned())).collect()).unwrap_or_default()
}

fn loaded(features: &[String], f: &str) -> bool { features.iter().any(|x| x == f) }

/// What `require name` finds: a file to load, or that it is loaded (or being loaded).
enum Found {
    Loaded,
    /// The file of this path, which is being loaded.
    Loading(String),
    File(String),
    /// A library garuby carries (`EMBEDDED`): its source and the feature to record.
    Embedded(&'static [u8], String),
}

/// Libraries `require` loads from garuby, not from `$LOAD_PATH` (the oracle's need C extensions
/// or more than garuby has; monitor.rb and rbconfig.rb say why).
const EMBEDDED: [(&str, &[u8]); 5] = [("io/nonblock", include_bytes!("nonblock.rb")), ("strscan", include_bytes!("strscan.rb")), ("monitor", include_bytes!("monitor.rb")), ("rbconfig", include_bytes!("rbconfig.rb")), ("stringio", include_bytes!("stringio.rb"))];

fn arch_name() -> &'static str { if cfg!(target_arch = "aarch64") { "aarch64-linux" } else { "x86_64-linux" } }

/// The feature an embedded library is recorded as: where the oracle's file is.
fn embedded_feature(name: &str) -> String {
    match (rubylibdir(), name) {
        (Some(d), "rbconfig") => format!("{d}/{}/rbconfig.rb", arch_name()),
        (Some(d), _) => format!("{d}/{name}.rb"),
        (None, _) => format!("{name}.rb"),
    }
}

/// As CRuby's `require`, for what garuby can load (`.rb` only): `name` with `.rb` added unless it
/// has it, under `base` (`require_relative`), as a path (absolute, `./`, `../`), or in each
/// directory of `$LOAD_PATH`.  A loaded feature of the name without a directory (`set.rb`, and
/// `x.so` for `x` that has no `.rb`) counts as loaded.
fn find(vm: &Vm, name: &str, base: Option<PathBuf>) -> Result<Found> {
    let features = string_list(vm, "$LOADED_FEATURES");
    let ext = Path::new(name).extension().and_then(|e| e.to_str());
    let not_found = || err(ClassId::LOAD_ERROR, format!("cannot load such file -- {}", match &base {
        Some(b) => b.join(name).to_string_lossy().into_owned(),
        None => name.to_string(),
    }));
    if base.is_none() {
        let stem = name.strip_suffix(".rb").unwrap_or(name);
        // (io/nonblock: garuby's own only where the extension was not built)
        if stem == "io/nonblock" && let Some(f) = find_ext(vm, stem, &base, &features) {
            return Ok(f);
        }
        if let Some(&(_, src)) = EMBEDDED.iter().find(|e| e.0 == stem) {
            let feature = embedded_feature(stem);
            return Ok(if loaded(&features, &feature) { Found::Loaded } else { Found::Embedded(src, feature) });
        }
    }
    let file = match ext {
        Some("rb") => name.to_string(),
        Some(e @ ("so" | "o" | "dll" | "bundle" | "dylib")) => {
            if base.is_none() && loaded(&features, name) {
                return Ok(Found::Loaded);
            }
            // (`x.garuby.so` too, as the name of the file itself)
            let stem = name.strip_suffix(crate::cext::EXT).unwrap_or(&name[..name.len() - e.len() - 1]);
            return find_ext(vm, stem, &base, &features).map_or_else(not_found, Ok);
        }
        _ => format!("{name}.rb"),
    };
    if base.is_none() && loaded(&features, &file) {
        return Ok(Found::Loaded);
    }
    if let Some(f) = find_file(vm, &file, &base, &features, false) {
        return Ok(f);
    }
    if base.is_none() && ext.is_none() && loaded(&features, &format!("{name}.so")) {
        return Ok(Found::Loaded);
    }
    if ext != Some("rb") && let Some(f) = find_ext(vm, name, &base, &features) {
        return Ok(f);
    }
    not_found()
}

/// rb_feature_provided, for `autoload`.
pub(crate) enum Provided {
    No,
    Loaded,
    Loading(String),
}

pub(crate) fn provided(vm: &Vm, feature: &str) -> Provided {
    match find(vm, feature, None) {
        Ok(Found::Loaded) => Provided::Loaded,
        Ok(Found::Loading(path)) => Provided::Loading(path),
        Ok(Found::File(_) | Found::Embedded(..)) | Err(_) => Provided::No,
    }
}

/// `file` under `base`, as a path, or in the directories of `$LOAD_PATH` (`ext`: then of `GARUBY_EXTDIR`).
fn find_file(vm: &Vm, file: &str, base: &Option<PathBuf>, features: &[String], ext: bool) -> Option<Found> {
    let candidates: Vec<PathBuf> = match base {
        Some(b) => vec![b.join(file)],
        None if Path::new(file).is_absolute() || file.starts_with("./") || file.starts_with("../") => vec![PathBuf::from(file)],
        None => {
            let own = if ext { std::env::var_os("GARUBY_EXTDIR").filter(|d| !d.is_empty()) } else { None };
            string_list(vm, "$LOAD_PATH").into_iter().map(PathBuf::from).chain(own.map(PathBuf::from)).map(|d| d.join(file)).collect()
        }
    };
    let c = candidates.into_iter().find(|c| c.is_file())?;
    let real = std::fs::canonicalize(&c).unwrap_or(c).to_string_lossy().into_owned();
    Some(if loaded(features, &real) {
        Found::Loaded
    } else if vm.loading.iter().any(|l| l.0 == real) {
        Found::Loading(real)
    } else {
        Found::File(real)
    })
}

/// The C extension `name` (without its suffix) built for garuby (docs/cext.md 6).
fn find_ext(vm: &Vm, name: &str, base: &Option<PathBuf>, features: &[String]) -> Option<Found> { find_file(vm, &format!("{name}{}", crate::cext::EXT), base, features, true) }

/// The file `load name` reads, as CRuby names it (its `__FILE__`): a path given as absolute, or
/// starting with `./` or `../`, made absolute; else the first directory of `$LOAD_PATH` that has
/// it (absolute), else the current directory's (as given).  No `.rb` is added.
fn find_load(vm: &Vm, name: &str) -> Result<String> {
    let p = Path::new(name);
    let found = if p.is_absolute() || name.starts_with("./") || name.starts_with("../") {
        p.is_file().then(|| expand(p))
    } else {
        let mut dirs = string_list(vm, "$LOAD_PATH").into_iter().map(|d| Path::new(&d).join(name));
        dirs.find(|c| c.is_file()).map(|c| expand(&c)).or_else(|| p.is_file().then(|| name.to_string()))
    };
    match found {
        Some(f) => Ok(f),
        None => err(ClassId::LOAD_ERROR, format!("cannot load such file -- {name}")),
    }
}

impl Vm<'_> {
    /// `-r lib` (several, in order): `require`, as the script's first lines would.
    pub fn set_requires(&mut self, libs: &[String]) { REQUIRES.with(|r| *r.borrow_mut() = libs.to_vec()); }

    pub(crate) fn run_requires(&mut self) -> Result {
        for lib in REQUIRES.with(|r| std::mem::take(&mut *r.borrow_mut())) {
            let s = self.new_string(lib.into_bytes());
            self.send(self.main, intern("require"), &[s], 0)?;
        }
        Ok(Value::NIL)
    }

    /// `-I dir`: the directories go first in `$LOAD_PATH`, in order.  As CRuby, a relative one
    /// is made absolute (`..` taken out), unless it starts with `./`.
    pub fn set_includes(&mut self, dirs: &[String]) {
        for (i, d) in dirs.iter().enumerate() {
            let d = if d.starts_with("./") { d.clone() } else { expand(Path::new(d)) };
            let s = self.new_string(d.into_bytes());
            let path = self.global(intern("$LOAD_PATH"));
            if self.array(path).is_some() {
                self.with_array(path, |a| a.insert(i, s));
            }
        }
    }
}

/// `p` absolute, without `.` and `..` (lexically, as File.expand_path).
fn expand(p: &Path) -> String {
    let mut out = PathBuf::new();
    for c in std::env::current_dir().unwrap_or_default().join(p).components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out.to_string_lossy().into_owned()
}

/// `require` / `require_relative` (`base`): true if it loaded the file, false if it was loaded
/// (or is being loaded: a circular require).  The feature is added after the file ran without
/// an exception.  `top` is the first free register.
pub(crate) fn require(vm: &mut Vm, name: &str, base: Option<PathBuf>, top: usize) -> Result {
    if base.is_none() && matches!(name, "pathname" | "pathname.rb") {
        load_pathname(vm, top)?;
    }
    let path = match find(vm, name, base.clone())? {
        // Another Thread loads it: this one waits for that, and looks again (it may have failed).
        Found::Loading(p) if vm.loading.iter().any(|l| l.0 == p && vm.fibers.thread_of(l.1) != vm.threads.current()) => {
            vm.wait_for_load(top)?;
            return require(vm, name, base, top);
        }
        Found::Loaded | Found::Loading(_) => return Ok(Value::FALSE),
        Found::File(p) => p,
        Found::Embedded(src, feature) => {
            if feature.ends_with("rbconfig.rb") {
                def_rbconfig_paths(vm);
            }
            vm.embedded.push(vm.files.len() as u32);
            load_source(vm, &feature, src, top)?;
            push_feature(vm, feature);
            return Ok(Value::TRUE);
        }
    };
    let loader = (path.clone(), vm.fibers.current());
    vm.loading.push(loader.clone());
    let r = if path.ends_with(crate::cext::EXT) { crate::cext::load(vm, &path, top) } else { load_file(vm, &path, top) };
    if let Some(i) = vm.loading.iter().rposition(|l| *l == loader) {
        vm.loading.remove(i);
    }
    if r.is_ok() {
        push_feature(vm, path);
    }
    vm.load_ended();
    r?;
    Ok(Value::TRUE)
}

/// Pathname is a part of CRuby's core (pathname.c and pathname_builtin.rb, with pathname.so a boot feature);
/// the oracle's lib/pathname.rb that `require "pathname"` finds only adds find, rmtree and mktmpdir.
/// The two halves are loaded before it, the first time (pathname.rb says why they are here).
pub(crate) fn load_pathname(vm: &mut Vm, top: usize) -> Result<()> {
    static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if LOADED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    load_source(vm, "<internal:pathname>", include_bytes!("pathname.rb"), top)?;
    load_source(vm, "<internal:pathname_builtin>", include_bytes!("pathname_builtin.rb"), top).map(|_| ())
}

fn push_feature(vm: &mut Vm, path: String) {
    let s = vm.new_string(path.into_bytes());
    let features = vm.global(intern("$LOADED_FEATURES"));
    if vm.array(features).is_some() {
        vm.with_array(features, |a| a.push(s));
    }
}

/// `__rbconfig_paths` for rbconfig.rb: [bindir, name, rubylibdir, its parent, arch, version] of
/// garuby itself and the oracle (defined at the first require, so a start costs nothing).
fn def_rbconfig_paths(vm: &mut Vm) {
    vm.def_private(ClassId::KERNEL, "__rbconfig_paths", 0, |vm, _| {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("garuby"));
        let bindir = exe.parent().map_or_else(|| ".".to_string(), |p| p.to_string_lossy().into_owned());
        let name = exe.file_name().map_or_else(|| "garuby".to_string(), |p| p.to_string_lossy().into_owned());
        let lib = rubylibdir().unwrap_or_default();
        let libprefix = Path::new(&lib).parent().map_or_else(String::new, |p| p.to_string_lossy().into_owned());
        // The directory's name is `ruby_version` (`4.1.0+6` for a development build).
        let ver = Path::new(&lib).file_name().and_then(|f| f.to_str()).filter(|v| v.split('.').count() == 3).unwrap_or("4.1.0").to_string();
        let parts = [bindir, name, lib, libprefix, arch_name().to_string(), ver];
        let ary = vm.new_array(Vec::new());
        let root = vm.push_root(ary);
        for s in parts {
            let v = vm.new_string(s.into_bytes());
            let ary = vm.root(root);
            vm.with_array(ary, |a| a.push(v));
        }
        let ary = vm.root(root);
        vm.pop_root();
        Ok(ary)
    });
}

/// Reads, parses and compiles the file `path` and runs its top level.  Code garuby cannot compile
/// yet ends the process, as in the script (docs/require.md 8.1, 4).
#[cold]
#[inline(never)]
pub(crate) fn load_file(vm: &mut Vm, path: &str, top: usize) -> Result {
    let src = match std::fs::read(path) {
        Ok(s) => s,
        Err(_) => return err(ClassId::LOAD_ERROR, format!("cannot load such file -- {path}")),
    };
    load_source(vm, path, &src, top)
}

/// Parses, compiles and runs `src` as the file `path` (also the Ruby half of a builtin class, structs.rs).
#[cold]
#[inline(never)]
pub(crate) fn load_source(vm: &mut Vm, path: &str, src: &[u8], top: usize) -> Result {
    let src = src.to_vec();
    let opts = prism::ParseOpts { filepath: path.as_bytes(), line: 1, scopes: vec![], main_script: false, frozen_string_literal: 0, encoding: b"" };
    let Some(pr) = prism::parse_within(&src, &opts, vm.native_floor(), !vm.compile.eager) else { return err(ClassId::SYSTEM_STACK_ERROR, "stack level too deep") };
    if !pr.errors.is_empty() {
        // `path:line: syntax errors found` and the lines, as CRuby's message.
        let (_, msg, _) = prism::format_errors_within(&src, &opts, 1, vm.native_floor());
        return err(ClassId::SYNTAX_ERROR, String::from_utf8_lossy(&msg).into_owned());
    }
    let file = vm.files.len() as u32;
    vm.compile.native_floor = vm.native_floor();
    let unit = match compile_unit(&mut vm.compile, pr, file, path, TOP_REQUIRED) {
        Ok(u) => u,
        Err(e) if e.too_deep => return err(ClassId::SYSTEM_STACK_ERROR, e.msg),
        Err(e) if e.syntax => return err(ClassId::SYNTAX_ERROR, format!("{path}:{}: syntax error found\n{}", e.line, e.msg)),
        Err(e) => {
            eprintln!("{path}:{}: {}", e.line, e.msg);
            vm.flush_all();
            std::process::exit(1);
        }
    };
    // The code lives as long as the process, as the script's (docs/require.md 1.6).
    let unit = Box::leak(Box::new(unit));
    vm.add_unit(unit);
    vm.unit_warnings(unit, top)?;
    // An `<internal:...>` source (a core extension loaded lazily) does not replace the program's methods (`set_method`).
    let internal = path.starts_with("<internal:");
    vm.internal_load += internal as u32;
    // A signal waits until it is loaded: its handler would see half of it, and define methods as if it
    // were a part of it.
    let held = crate::interrupt::held();
    crate::interrupt::hold(held || internal);
    let r = vm.run_toplevel(unit.main, top);
    crate::interrupt::hold(held);
    vm.internal_load -= internal as u32;
    r
}
