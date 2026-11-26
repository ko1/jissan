//! Runs tests/rb/*.rb and compares stdout with the .expected file next to it, which is CRuby's
//! output (`ruby x.rb > x.expected`).

use std::process::Command;

fn garuby(args: &[&str]) -> (String, String, bool) {
    let o = Command::new(env!("CARGO_BIN_EXE_garuby")).args(args).output().unwrap();
    (String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap(), o.status.success())
}

#[test]
fn ruby_programs() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "rb") {
            let expected = std::fs::read_to_string(path.with_extension("expected")).unwrap();
            let (out, err, ok) = garuby(&[path.to_str().unwrap()]);
            assert!(ok, "{}: {err}", path.display());
            assert_eq!(out, expected, "{}", path.display());
            n += 1;
        }
    }
    assert!(n >= 5, "only {n} programs found");
}

#[test]
fn errors() {
    for (src, msg) in [
        ("foo", "undefined local variable or method 'foo' for main:Object (NameError)"),
        ("foo()", "undefined method 'foo' for main:Object (NoMethodError)"),
        ("raise", "unhandled exception (RuntimeError)"),
        ("begin; raise ArgumentError; ensure; p 1; end", "ArgumentError (ArgumentError)"),
        ("def f(a) a end; f", "wrong number of arguments (given 0, expected 1) (ArgumentError)"),
        ("p 1 / 0", "divided by 0 (ZeroDivisionError)"),
        ("def f(n) f(n) end; f(1)", "stack level too deep (SystemStackError)"),
        ("p [1]", "-e:1: not supported yet: ArrayNode"),
        ("1 +", "(SyntaxError)"),
    ] {
        let (_, err, ok) = garuby(&["-e", src]);
        assert!(!ok && err.contains(msg), "{src}: {err}");
    }
}
