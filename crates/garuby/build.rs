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
    println!("cargo:rerun-if-changed=vendor/prism/src");
    println!("cargo:rerun-if-changed=vendor/prism/include");
    println!("cargo:rerun-if-changed=build.rs");
}
