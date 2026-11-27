// Builds the vendored prism (C) into a static library.
fn main() {
    let mut build = cc::Build::new();
    build.include("vendor/prism/include").std("c99").warnings(false);
    for e in std::fs::read_dir("vendor/prism/src").unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "c") {
            build.file(p);
        }
    }
    build.compile("prism");
    rubylibdir();
    println!("cargo:rerun-if-changed=vendor/prism/src");
    println!("cargo:rerun-if-changed=vendor/prism/include");
    println!("cargo:rerun-if-changed=build.rs");
}

/// `GARUBY_RUBYLIBDIR` for require.rs: the pure-Ruby standard library of the oracle
/// (`GARUBY_REF_RUBY`, else CRuby master as the Makefile's `RUBY`), as its `$LOAD_PATH` names it
/// (through the `master` link, not the directory of one nightly build).  None if it does not run.
fn rubylibdir() {
    println!("cargo:rerun-if-env-changed=GARUBY_REF_RUBY");
    let ruby = std::env::var("GARUBY_REF_RUBY").unwrap_or_else(|_| format!("{}/ruby/install/master/bin/ruby", std::env::var("HOME").unwrap_or_default()));
    let script = "require 'rbconfig'; d = File.realpath(RbConfig::CONFIG['rubylibdir']); print($LOAD_PATH.find { |x| File.realpath(x) == d rescue false } || d)";
    if let Ok(o) = std::process::Command::new(&ruby).args(["--disable-gems", "-e", script]).output()
        && o.status.success()
    {
        println!("cargo:rustc-env=GARUBY_RUBYLIBDIR={}", String::from_utf8_lossy(&o.stdout));
    }
}
