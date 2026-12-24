mod build_lazy;

// Builds the vendored prism (C) into a static library.
fn main() {
    build_lazy::generate();
    let mut build = cc::Build::new();
    build.include("vendor/prism/include").std("c99").warnings(false);
    for e in std::fs::read_dir("vendor/prism/src").unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "c") {
            build.file(p);
        }
    }
    build.compile("prism");
    cext();
    rubylibdir();
    ruby_constants();
    println!("cargo:rerun-if-changed=vendor/prism/src");
    println!("cargo:rerun-if-changed=vendor/prism/include");
    println!("cargo:rerun-if-changed=build.rs");
}

/// The C API for C extensions (docs/cext.md), whole and with its `rb_*` visible to them.
fn cext() {
    cc::Build::new().file("cext/gcext.c").include("cext/include").std("gnu11").define("_GNU_SOURCE", None).flag("-Wall").flag("-Wextra").flag("-fno-strict-aliasing").cargo_metadata(false).compile("gcext");
    let dir = std::env::var("OUT_DIR").unwrap();
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=static:+whole-archive=gcext");
    for names in ["rb_*", "ruby_*"] {
        println!("cargo:rustc-link-arg-bins=-Wl,--export-dynamic-symbol={names}");
    }
    println!("cargo:rerun-if-changed=cext/gcext.c");
    println!("cargo:rerun-if-changed=cext/include");
}

/// The oracle: `GARUBY_REF_RUBY`, else CRuby master as the Makefile's `RUBY`.
fn oracle() -> String {
    println!("cargo:rerun-if-env-changed=GARUBY_REF_RUBY");
    let ruby = std::env::var("GARUBY_REF_RUBY").unwrap_or_else(|_| format!("{}/ruby/install/master/bin/ruby", std::env::var("HOME").unwrap_or_default()));
    // The nightly replaces it, and its rubylibdir can move (2026-12-06: 4.1.0+6 -> 4.1.0+8, every
    // `require` of the standard library failed until build.rs ran again).
    println!("cargo:rerun-if-changed={ruby}");
    ruby
}

/// `GARUBY_RUBY_<NAME>` for vm.rs: the oracle's `RUBY_VERSION`, `RUBY_PLATFORM`,
/// `RUBY_RELEASE_DATE` and `RUBY_PATCHLEVEL` (garuby claims the language version it is checked
/// against).  None if it does not run.
fn ruby_constants() {
    let script = "print [RUBY_VERSION, RUBY_PLATFORM, RUBY_RELEASE_DATE, RUBY_PATCHLEVEL].join(10.chr)";
    if let Ok(o) = std::process::Command::new(oracle()).args(["--disable-gems", "-e", script]).output()
        && o.status.success()
    {
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        for (name, v) in ["VERSION", "PLATFORM", "RELEASE_DATE", "PATCHLEVEL"].iter().zip(out.split('\n')) {
            println!("cargo:rustc-env=GARUBY_RUBY_{name}={v}");
        }
    }
}

/// `GARUBY_RUBYLIBDIR` for require.rs: the pure-Ruby standard library of the oracle, as its
/// `$LOAD_PATH` names it (through the `master` link, not the directory of one nightly build).
/// None if it does not run.
fn rubylibdir() {
    let ruby = oracle();
    let script = "require 'rbconfig'; d = File.realpath(RbConfig::CONFIG['rubylibdir']); print($LOAD_PATH.find { |x| File.realpath(x) == d rescue false } || d)";
    if let Ok(o) = std::process::Command::new(&ruby).args(["--disable-gems", "-e", script]).output()
        && o.status.success()
    {
        println!("cargo:rustc-env=GARUBY_RUBYLIBDIR={}", String::from_utf8_lossy(&o.stdout));
    }
}
