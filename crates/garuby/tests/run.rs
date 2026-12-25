//! Runs tests/rb/*.rb and compares stdout with the .expected file next to it, which is CRuby's
//! output (`ruby x.rb > x.expected`).

use std::io::Read;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A hung garuby must fail the test, not stop `cargo test`.
const TIMEOUT: Duration = Duration::from_secs(if cfg!(debug_assertions) { 300 } else { 60 }); // a debug build under GC stress takes ~100 s for string_more.rb

/// `Command::output` with a timeout: the child is killed (by its PID) and the test fails.
fn output(cmd: &mut Command) -> Output {
    // time_new.rb prints ENV["TZ"] and expects it unset.
    let mut child = cmd.env_remove("TZ").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    // Drained on threads, or a child that fills a pipe would look hung.
    let drain = |mut r: Box<dyn Read + Send>| std::thread::spawn(move || { let mut v = Vec::new(); r.read_to_end(&mut v).ok(); v });
    let (out, err) = (drain(Box::new(child.stdout.take().unwrap())), drain(Box::new(child.stderr.take().unwrap())));
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if start.elapsed() > TIMEOUT {
            let pid = child.id();
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{cmd:?} (pid {pid}) did not finish in {TIMEOUT:?}; killed");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Output { status, stdout: out.join().unwrap(), stderr: err.join().unwrap() }
}

fn garuby(args: &[&str]) -> (String, String, bool) { garuby_env(args, &[]) }

fn garuby_env(args: &[&str], env: &[(&str, &str)]) -> (String, String, bool) {
    let o = output(Command::new(env!("CARGO_BIN_EXE_garuby")).args(args).envs(env.iter().copied()));
    (String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap(), o.status.success())
}

#[test]
fn ruby_programs() { run_programs(&[]) }

/// tests/once: programs whose point is that they end in time (Hashes that change for long, docs/hash.md): not under
/// GC stress.
#[test]
fn ruby_programs_run_once() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/once");
    let mut n = 0;
    for f in std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "rb")) {
        let want = std::fs::read_to_string(f.with_extension("expected")).unwrap();
        for env in [&[][..], JIT] {
            let (out, err, ok) = garuby_env(&[f.to_str().unwrap()], env);
            assert!(ok && out == want, "{f:?} {env:?}\n{out}{err}");
        }
        n += 1;
    }
    assert!(n > 0, "no programs in {dir:?}");
}

/// The same with a collection at every safepoint: a heap value that a builtin or the
/// interpreter keeps outside of the roots across a collection is found here (heap/).
#[test]
fn ruby_programs_under_gc_stress() { run_programs(&[("GARUBY_GC_STRESS", "1")]) }

/// The same with a small threshold (64 KiB instead of 4 MiB), so that collections are due the
/// usual way, by bytes allocated.
#[test]
fn ruby_programs_with_a_small_heap() { run_programs(&[("GARUBY_GC_THRESHOLD_MIN", "65536")]) }

/// The programs written for the rooting rule (`gc_root_*`), with a collection also where a GC
/// point is one only on some paths (`GARUBY_GC_STRESS_CALLS`, docs/gc.md "Validation"), with
/// and without machine code.  A checking build only: another refuses the variable.
#[test]
fn gc_root_programs_under_stress_calls() {
    if cfg!(any(debug_assertions, feature = "gc_check")) {
        let env = [("GARUBY_GC_STRESS", "1"), ("GARUBY_GC_STRESS_CALLS", "1")];
        run_programs_named(&env, "gc_root_");
        run_programs_named(&[env[0], env[1], JIT[0], JIT[1]], "gc_root_");
    }
}

/// The same without the `opt_*` instructions (their sends instead): the output must not change.
#[test]
fn ruby_programs_without_opt() { run_programs(&[("GARUBY_NO_OPT", "1")]) }

/// The same in JIT mode with the threshold 1 (docs/jit.md 4.7): everything is hot at its first
/// call, so every function runs as machine code from its first call on (a debug build checks
/// `lower`'s map too).
#[test]
fn ruby_programs_with_jit() { run_programs(JIT) }

/// JIT mode under GC stress: a value that JIT code keeps in a machine register across a
/// collection is found here.
#[test]
fn ruby_programs_with_jit_under_gc_stress() { run_programs(&[JIT[0], JIT[1], ("GARUBY_GC_STRESS", "1")]) }

/// JIT mode with every third guard run taking its side exit (the count is the VM's, so the
/// exits fall on different guards of a function), then with every guard taking it.
#[test]
fn ruby_programs_with_jit_exit_stress() {
    run_programs(&[JIT[0], JIT[1], ("GARUBY_JIT_EXIT_STRESS", "3")]);
    run_programs(&[JIT[0], JIT[1], ("GARUBY_JIT_EXIT_STRESS", "1")]);
}

/// JIT mode without the `opt_*` instructions.
#[test]
fn ruby_programs_with_jit_without_opt() { run_programs(&[JIT[0], JIT[1], ("GARUBY_NO_OPT", "1")]) }

const JIT: &[(&str, &str)] = &[("GARUBY_JIT", "1"), ("GARUBY_JIT_THRESHOLD", "1")];

/// The JIT's own programs (tests/rb/jit_*.rb) with thresholds above 1: a body is then made
/// when the inline caches and the instance variable ops of its function are filled, which is
/// what the helpers for `attr_*` sends and instance variables read (docs/jit.md 5.9).  Also
/// under GC stress and exit stress.
#[test]
fn jit_programs_with_filled_caches() {
    for threshold in ["3", "30"] {
        let jit = [("GARUBY_JIT", "1"), ("GARUBY_JIT_THRESHOLD", threshold)];
        run_programs_named(&jit, "jit_");
        run_programs_named(&[jit[0], jit[1], ("GARUBY_GC_STRESS", "1")], "jit_");
        run_programs_named(&[jit[0], jit[1], ("GARUBY_JIT_EXIT_STRESS", "3")], "jit_");
        run_programs_named(&[jit[0], jit[1], ("GARUBY_NO_OPT", "1")], "jit_");
    }
}

/// The JIT's own programs with a collection every few kilobytes: machine code that makes
/// objects in line (docs/jit.md 5.15) does so only while no collection is due, which GC
/// stress never lets it; here it runs, and collections come between its objects.  With the
/// space a collection leaves overwritten, a word that is read without being written is found;
/// without, a slot that was not written holds an old reference, which the collector follows.
#[test]
fn jit_programs_with_frequent_collections() {
    for (threshold, poison) in [("1", "1"), ("1", "0"), ("30", "1"), ("30", "0")] {
        run_programs_named(&[("GARUBY_JIT", "1"), ("GARUBY_JIT_THRESHOLD", threshold), ("GARUBY_GC_THRESHOLD_MIN", "4096"), ("GARUBY_GC_POISON", poison)], "jit_");
    }
}

/// Machine code does the ops of `run`'s loop and `attr_*` sends by helpers of their own, and
/// a block that a builtin calls runs in its body without a `run` (docs/jit.md 5.9):
/// The passes over KASSAN (docs/jit-opt.md) run on a function when it is compiled:
/// `--jit-dump=kassan` prints it before and after, with what they removed; what is left is
/// valid (it compiles); `GARUBY_JIT_OPT=0` runs none.
#[test]
fn jit_opt_passes() {
    let src = "def f(n)\n  i = 0\n  s = 0\n  while i < n\n    s = s + i\n    p(s) if i == 2\n    i = i + 1\n  end\n  s + (1 + 2)\nend\np f(4)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=1", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "3\n9\n", "{out}{err}");
    assert!(err.contains(" bytes; 0 not compiled\n"), "{err}");
    // f: the guards of i and s (loop parameters stepped by +), a covered redefinition guard, 1 + 2
    let at = err.find("func f\n").expect("f is compiled");
    let after = &err[at..];
    let line = after.lines().find(|l| l.starts_with("; opt of func")).unwrap_or_else(|| panic!("no dump after the passes: {err}"));
    let nums: Vec<u32> = line.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).skip(1).map(|w| w.parse().unwrap()).collect();
    assert!(nums.len() == 7 && nums[4] == 0 && nums[0] >= 2 && nums[1] >= 1 && nums[2] == 1 && nums[3] >= 1, "{line}");
    let (before, opt) = after.split_once("; opt of func").unwrap();
    let opt = opt.split("; kassan of").next().unwrap();
    assert!(before.contains("guard_fixnum v6 ") && before.contains("guard_fixnum v7 ") && !opt.contains("guard_fixnum v6 ") && !opt.contains("guard_fixnum v7 ") && opt.contains("= const 0x7\n"), "{before}{opt}");
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=1", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_STATS", "1"), ("GARUBY_JIT_OPT", "0")]);
    assert!(ok && out == "3\n9\n" && !err.contains("; opt of") && err.contains("guard_fixnum") && err.contains(" bytes; 0 not compiled\n"), "{out}{err}");
}

/// A double whose word an allocation in line reads (docs/jit.md 5.15): the lowering makes the
/// word, or it refuses the function, which the output does not show.
#[test]
fn jit_allocations_of_doubles_are_compiled() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_alloc_float.rb");
    let (_, err, ok) = garuby_env(&[path], &[JIT, &[("GARUBY_JIT_STATS", "1")]].concat());
    assert!(ok && err.contains(" bytes; 0 not compiled\n"), "{err}");
}

/// Float results that machine code keeps as doubles are made Floats by the side exits that
/// are taken with them alive (docs/jit-opt.md 8): tests/rb/jit_float_exit.rb takes such
/// exits, for flonums and for Float objects, also under exit stress and GC stress, and the
/// mandelbrot loop keeps doubles; without the passes there is none.
#[test]
fn jit_doubles_at_exits() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_float_exit.rb");
    let expected = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_float_exit.expected")).unwrap();
    // (records with doubles, flonums made, objects made)
    let boxed = |env: &[(&str, &str)]| -> (u32, u32, u32) {
        let env = [JIT, &[("GARUBY_JIT_STATS", "1")], env].concat();
        let (out, err, ok) = garuby_env(&[path], &env);
        assert!(ok && out == expected, "{env:?}: {err}");
        let line = err.lines().find(|l| l.contains("doubles boxed at exits")).unwrap_or_else(|| panic!("{err}"));
        let n: Vec<u32> = line.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).map(|w| w.parse().unwrap()).collect();
        assert!(n.len() == 3, "{line}");
        (n[0], n[1], n[2])
    };
    for env in [&[][..], &[("GARUBY_GC_STRESS", "1")], &[("GARUBY_JIT_EXIT_STRESS", "3")], &[("GARUBY_JIT_EXIT_STRESS", "3"), ("GARUBY_GC_STRESS", "1")]] {
        let (records, flonums, objects) = boxed(env);
        assert!(records > 20 && flonums > 10 && objects > 4, "{env:?}: {records} records, {flonums} flonums, {objects} objects");
    }
    assert_eq!(boxed(&[("GARUBY_JIT_OPT", "0")]), (0, 0, 0));
    let src = "def f(x, y, n)\n  i = 0\n  zr = 0.0\n  zi = 0.0\n  while i < n\n    tr = zr * zr - zi * zi + x\n    zi = 2.0 * zr * zi + y\n    zr = tr\n    break if zr * zr + zi * zi > 4.0\n    i = i + 1\n  end\n  i\nend\np f(0.25, 0.5, 50)\np f(0.25, 0.5, 50)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=1", "--jit-dump=kassan", "-e", src], &[]);
    assert!(ok && out == "50\n50\n", "{out}{err}");
    // zr and zi round the loop, tr, zi and zr of the turn; zr * zr, zi * zi, their difference,
    // 2.0 * zr and its product, the squares of the test and their sum
    assert!(err.lines().any(|l| l.starts_with("; opt of func") && l.contains("doubles 12,")), "{err}");
    assert!(err.contains("<- double #"), "{err}");
}

/// Floats that go round loops as doubles, and get their words where the interpreter reads
/// them (docs/jit-opt.md 9): tests/rb/jit_float_flow.rb reads them after their loops, in
/// Arrays, ivars, arguments, `binding`, blocks and exceptions' messages, and asks whether
/// they are one object.  Float objects are made in machine code (also under GC stress) and
/// at exits taken with the loops' doubles alive.
#[test]
fn jit_float_flow() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_float_flow.rb");
    let expected = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_float_flow.expected")).unwrap();
    // (flonums made at exits, objects made at exits, objects made in machine code)
    let made = |env: &[(&str, &str)]| -> (u32, u32, u32) {
        let env = [&[("GARUBY_JIT", "1"), ("GARUBY_JIT_STATS", "1")], env].concat();
        let (out, err, ok) = garuby_env(&[path], &env);
        assert!(ok && out == expected, "{env:?}: {err}");
        let nums = |what: &str| -> Vec<u32> {
            let line = err.lines().find(|l| l.contains(what)).unwrap_or_else(|| panic!("{err}"));
            line.split(|c: char| !c.is_ascii_digit()).filter(|w| !w.is_empty()).map(|w| w.parse().unwrap()).collect()
        };
        (nums("doubles boxed at exits")[1], nums("doubles boxed at exits")[2], nums("Float objects made in machine code")[0])
    };
    for gc in [&[][..], &[("GARUBY_GC_STRESS", "1")]] {
        for threshold in ["1", "3"] {
            let env = [&[("GARUBY_JIT_THRESHOLD", threshold)], gc].concat();
            let (flonums, objects, code) = made(&env);
            assert!(flonums > 5 && objects > 2 && code > 15, "{env:?}: {flonums} flonums, {objects} objects, {code} in machine code");
        }
        for stress in ["6", "7", "8"] {
            let env = [&[("GARUBY_JIT_THRESHOLD", "1"), ("GARUBY_JIT_EXIT_STRESS", stress)], gc].concat();
            let (flonums, objects, _) = made(&env);
            assert!(flonums > 500 && objects > 8, "{env:?}: {flonums} flonums, {objects} objects");
        }
    }
    made(&[("GARUBY_JIT_THRESHOLD", "1"), ("GARUBY_JIT_OPT", "0")]);
    made(&[("GARUBY_JIT_THRESHOLD", "1"), ("GARUBY_JIT_EXIT_STRESS", "3")]);
    // the loop's Floats are its parameters, as doubles: no word in a turn
    let src = "def f(x, y, n)\n  s = 0.0\n  t = x\n  i = 0\n  while i < n\n    s = s + t * y\n    t = t - s\n    i += 1\n  end\n  [s, t]\nend\np f(1.5, 2.5, 4)\np f(1.5, 2.5, 4)\np f(1.0e30, 1.0e30, 3)\np f(1.0e30, 1.0e30, 3)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=1", "--jit-dump=kassan,tossan", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "[3.28125, -0.84375]\n[3.28125, -0.84375]\n[1.0000000000000003e+120, -1.0000000000000003e+120]\n[1.0000000000000003e+120, -1.0000000000000003e+120]\n", "{out}{err}");
    assert!(err.lines().any(|l| l.starts_with("; opt of func") && l.contains("doubles 5,")), "{err}");
    // (the body ends after its loop, by an exit: the Floats of `[s, t]` are made there)
    assert!(err.contains("doubles boxed at exits: 4 as flonums, 4 as Float objects\n"), "{err}");
    // An `attr_writer` in line takes the word of a loop's double: one object, made for it.
    let src = "class H; attr_accessor :v; end\ndef store(o, x, y, n)\n  s = x\n  i = 0\n  while i < n\n    s = s * y\n    i += 1\n  end\n  o.v = s\n  i\nend\no = H.new\no.v = 0.0\n100.times { store(o, 1.5, 2.0, 5) }\nstore(o, 1.0e40, 1.0e40, 1)\np o.v";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=30", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "1.0e+80\n" && err.contains(" = attr a0 ") && err.contains("; 0 not compiled") && err.contains("Float objects made in machine code: 1\n"), "{out}{err}");
}

/// A Fixnum and a flonum in one op (docs/jit-opt.md 9): tests/rb/jit_float_mixed.rb, at
/// the edges of what a double holds (2^53, 2^62), with the other classes at the same sites
/// and the operators redefined; the typed form is `int_to_float`.
#[test]
fn jit_float_mixed() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_float_mixed.rb");
    let expected = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_float_mixed.expected")).unwrap();
    for env in [&[("GARUBY_JIT_THRESHOLD", "1")][..], &[("GARUBY_JIT_THRESHOLD", "3")], &[("GARUBY_JIT_THRESHOLD", "30")], &[("GARUBY_JIT_THRESHOLD", "30"), ("GARUBY_GC_STRESS", "1")], &[("GARUBY_JIT_THRESHOLD", "30"), ("GARUBY_JIT_EXIT_STRESS", "3")], &[("GARUBY_JIT_THRESHOLD", "3"), ("GARUBY_JIT_EXIT_STRESS", "7")], &[("GARUBY_JIT_THRESHOLD", "30"), ("GARUBY_JIT_OPT", "0")]] {
        let env = [&[("GARUBY_JIT", "1")], env].concat();
        let (out, err, ok) = garuby_env(&[path], &env);
        assert!(ok && out == expected, "{env:?}: {err}");
    }
    let src = "def f(x, n)\n  s = 0.0\n  i = 0\n  while i < n\n    s = s + x * i + 1\n    i += 1\n  end\n  s\nend\n40.times { f(1.5, 3) }\np f(1.5, 4), f(1.5, 2.0), f(2, 3), f(1.0e300, 3)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=30", "--jit-dump=kassan", "-e", src], &[]);
    assert!(ok && out == "13.0\n3.5\n9.0\n3.0e+300\n", "{out}{err}");
    let opt = err.split("; opt of func").nth(1).and_then(|o| o.split("; kassan of").next()).unwrap_or_else(|| panic!("{err}"));
    // x * i: the counter's double; + 1: the constant's
    assert!(opt.contains(" = int_to_float v") && opt.contains("guard_fixnum") && opt.contains("float_mul") && !opt.contains("interp #"), "{opt}");
}

/// Builtins done as instructions (docs/jit-opt.md 10): `Math.sqrt`, `Float#abs` / `-@` /
/// `to_i` / `to_f`, `Integer#to_f`, `==` / `!=` of a Fixnum and a Float.  The edges of each
/// (what the builtin raises for, what has no flonum or no Fixnum), the other classes at the
/// same sites, the methods and `Math` redefined while the bodies run; CRuby's output.
#[test]
fn jit_known_sends() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_known_sends.rb");
    let expected = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_known_sends.expected")).unwrap();
    // (the opt ops are sends too: the same without them)
    for env in [&[][..], &[("GARUBY_NO_OPT", "1")]] {
        let (out, err, ok) = garuby_env(&[path], env);
        assert!(ok && out == expected, "{env:?}: {err}");
    }
    let t = |n: &'static str| ("GARUBY_JIT_THRESHOLD", n);
    let (gc, poison) = (("GARUBY_GC_STRESS", "1"), ("GARUBY_GC_POISON", "1"));
    let stress = |n: &'static str| ("GARUBY_JIT_EXIT_STRESS", n);
    for env in [&[t("1")][..], &[t("2")], &[t("3")], &[t("30")], &[t("1"), ("GARUBY_NO_OPT", "1")], &[t("1"), ("GARUBY_JIT_OPT", "0")], &[t("30"), ("GARUBY_JIT_OPT", "0")], &[t("1"), gc, poison], &[t("30"), gc, poison], &[t("1"), stress("2")], &[t("1"), stress("3")], &[t("1"), stress("11")], &[t("30"), stress("3")], &[t("3"), stress("3"), gc]] {
        let env = [&[("GARUBY_JIT", "1")], env].concat();
        let (out, err, ok) = garuby_env(&[path], &env);
        assert!(ok && out == expected, "{env:?}: {err}");
    }
    let src = "def f(x, n)\n  s = 0.0\n  i = 0\n  while i < n\n    s += Math.sqrt(x * i).abs + (-x).to_i.to_f\n    i += 1\n  end\n  s\nend\n40.times { f(1.5, 3) }\np f(1.5, 100), f(2, 3)\ndef Math.sqrt(x) = 1.0\np f(1.5, 100)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=30", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "710.1233520801461\n-2.585786437626905\n0.0\n", "{out}{err}");
    let kassan = err.split("; kassan of func").nth(1).and_then(|o| o.split("; opt of").next()).unwrap_or_else(|| panic!("{err}"));
    for i in ["guard_method d0 @", "guard_is v", " = float_sqrt v", " = float_abs v", " = float_neg v", " = float_to_int v", " = int_to_float v", " = float_same v", ": class 2, :to_f"] {
        assert!(kassan.contains(i), "no {i}: {kassan}");
    }
    // the sends are none of the interpreter's ops; `def Math.sqrt` patched the bodies
    let ops = err.lines().find(|l| l.starts_with("jit: ops done by the interpreter's code:")).unwrap_or_else(|| panic!("{err}"));
    assert!(!ops.contains("Send"), "{ops}");
    let calls = err.lines().find(|l| l.starts_with("jit: native calls:")).unwrap_or_else(|| panic!("{err}"));
    let patched: u32 = calls.split("cells; ").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{calls}"));
    assert!(patched >= 1, "{calls}");
    // A body with no native call, whose only assumption is the builtin: the VM tells it too.
    let src = "i = 0\ns = 0.0\nwhile i < 100\n  s += Math.sqrt(4.0)\n  (def Math.sqrt(x) = 1.0) if i == 60\n  i += 1\nend\np s";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[]);
    assert!(ok && out == "161.0\n" && err.contains(" = float_sqrt v"), "{out}{err}");
    // A site that keeps leaving (a Float that is no flonum) is the send in the next body.
    let src = "def f(x) = x.abs\ni = 0\nwhile i < 2000\n  f(-1.0e300)\n  i += 1\nend\np f(-1.0e300), f(-2.5)";
    let (out, err, ok) = garuby_env(&["--jit", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "1.0e+300\n2.5\n", "{out}{err}");
    let exits = err.lines().find(|l| l.starts_with("jit: exits:") && l.contains("side exits taken")).unwrap_or_else(|| panic!("{err}"));
    let taken: u32 = exits.split("stores; ").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{exits}"));
    // (without the record the second body leaves 200 times more)
    assert!((100..150).contains(&taken), "{exits}");
}

/// A body's guess of a site that had recorded nothing (two flonums done in `run`) is taken
/// back when the body is given up for a type the profile had not seen: `q * r` below was
/// guessed "a Fixnum and a Float" from `d * d` guessed Fixnums, and after the interpreter
/// saw two flonums there it is the flonum op, not the one that may be the interpreter's.
#[test]
fn jit_guess_taken_back() {
    let src = "class P\n  attr_accessor :x\n  def initialize(x) = @x = x\nend\ndef f(a, b, n)\n  i = 0\n  s = 0.0\n  while i < n\n    d = a.x - b.x\n    q = d * d\n    r = Math.sqrt(q)\n    s += q * r\n    i += 1\n  end\n  s\nend\np f(P.new(3.5), P.new(1.5), 2000)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[]);
    assert!(ok && out == "16000.0\n", "{out}{err}");
    let bodies: Vec<&str> = err.split("; opt of func").skip(1).filter(|b| b.contains("\nfunc f\n")).collect();
    let last = bodies.last().unwrap_or_else(|| panic!("{err}")).split("; kassan of").next().unwrap();
    assert!(bodies.len() >= 2 && bodies[0].contains("fixnum_mul") && last.contains("float_sqrt") && last.matches("float_mul").count() == 2 && !last.lines().any(|l| l.contains("float_") && l.contains(" or interp #")), "{err}");
}

/// `GARUBY_JIT_STATS` counts what is left to the interpreter's code.
#[test]
fn jit_op_helpers() {
    let src = "class C; attr_accessor :v; def initialize; @a = 1; @v = 2; end; def a = @a; def set(x) = (@a = x); end\n\
               def f(o, ary) = o.a + o.v + ary[0] + ary.size + (o.v = 3) + (ary << 1).size + \"ab\".length\n\
               def g(n) = (s = 0; n.times { |i| s += i }; s)\n\
               o = C.new; r = 0; 1000.times { r += f(o, [1]); o.set(1); r += g(3) }; p r";
    let (expected, _, ok) = garuby(&["-e", src]);
    assert!(ok && expected == "15999\n", "{expected}");
    let (out, err, ok) = garuby_env(&["--jit", "-e", src], &[("GARUBY_JIT_STATS", "1"), ("GARUBY_JIT_INLINE", "0")]);
    assert!(ok && out == expected, "{out}{err}");
    let ops = err.lines().find(|l| l.starts_with("jit: ops done by the interpreter's code:")).unwrap_or_else(|| panic!("{err}"));
    for op in ["GetInstanceVariable", "SetInstanceVariable", "OptAref", "OptSize", "OptLtlt", "GetLocal", "SetLocal", "OuterEnv"] {
        assert!(!ops.contains(op), "{op} is left to the interpreter's code: {ops}");
    }
    // The sends left are `times` with its block (g, about 970 times): not the 2 `attr_*` sends of f.
    let sends: u32 = ops.split("Send ").nth(1).and_then(|s| s.split(',').next()).and_then(|n| n.trim().parse().ok()).unwrap_or_else(|| panic!("{ops}"));
    assert!((900..1500).contains(&sends), "{ops}");
    // The block of `times` is called without the interpreter's loop: about 3 times 970.
    let ran = err.lines().find(|l| l.starts_with("jit: bodies entered")).unwrap_or_else(|| panic!("{err}"));
    let called: u32 = ran.split("frame Rust code pushed ").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("{ran}"));
    assert!(called >= 2700, "{ran}");
    assert!(ran.contains("bodies entered by the interpreter's loop") && err.contains("jit: send sites by the classes of their receivers:"), "{err}");
}

/// `GARUBY_JIT_STATS` shows that a run counted: each call of a function and each turn of a loop
/// (the header is passed once more, when the condition fails) up to the threshold, and what
/// reached it and was compiled.  Without `--jit` nothing counts, and the code has no counting op.
#[test]
fn jit_counters() {
    let src = "def f = 1\n5.times { f }\ni = 0\nwhile i < 7\n  i += 1\nend\nx = true\nwhile x\n  x = false\nend\np i";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=100", "-e", src], &[("GARUBY_JIT_STATS", "2")]);
    assert!(ok && out == "7\n", "{out}{err}");
    assert!(err.starts_with("jit: on, threshold 100, 64 MiB of code; compiled 0 functions, 0 bytes; 0 not compiled\n"), "{err}");
    let line = |what: &str| err.lines().find(|l| l.ends_with(what)).unwrap_or_else(|| panic!("no line for {what}: {err}")).split_whitespace().nth(1).unwrap().to_string();
    assert_eq!(line("enter f (-e:1)"), "5", "{err}");
    assert_eq!(line("enter <main> (-e:1)"), "1", "{err}");
    assert_eq!(line("enter block in <main> (-e:2)"), "5", "{err}");
    assert_eq!(line("loop  <main> (-e:4)"), "8", "{err}");
    // An empty header (`while x`): its `loop_head` is passed on every turn too.
    assert_eq!(line("loop  <main> (-e:8)"), "2", "{err}");
    // At the threshold a function is compiled and counts no more, and so is a loop (its body
    // is entered at once: docs/jit.md 5.11); the loop of 2 turns is not.
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=5", "-e", src], &[("GARUBY_JIT_STATS", "2"), ("GARUBY_JIT_INLINE", "0")]);
    assert!(ok && out == "7\n", "{out}{err}");
    assert!(err.starts_with("jit: on, threshold 5, 64 MiB of code; compiled 3 functions, ") && err.contains(" bytes; 0 not compiled\n"), "{err}");
    assert!(err.contains("jit: loops' bodies: 1 made, 1 entered by their loop_head now\n"), "{err}");
    let line = |what: &str| err.lines().find(|l| l.ends_with(what)).unwrap_or_else(|| panic!("no line for {what}: {err}")).split_whitespace().nth(1).unwrap().to_string();
    assert_eq!(line("enter f (-e:1)"), "5", "{err}");
    assert_eq!(line("loop  <main> (-e:4)"), "5", "{err}");
    assert_eq!(line("loop  <main> (-e:8)"), "2", "{err}");
    let hot = |l: &str| -> u32 { err.lines().find(|x| x.starts_with(l)).and_then(|x| x.split(" entered, ").nth(1)).and_then(|x| x.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no {l}: {err}")) };
    assert!(hot("jit: functions: ") == 2 && hot("jit: loops: ") == 1, "{err}");
    // The environment's switches are the same.
    let (_, err2, ok) = garuby_env(&["-e", src], &[("GARUBY_JIT", "1"), ("GARUBY_JIT_THRESHOLD", "5"), ("GARUBY_JIT_STATS", "2"), ("GARUBY_JIT_INLINE", "0")]);
    assert!(ok && err2 == err, "{err2}\n{err}");
    let (out, err, ok) = garuby_env(&["-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "7\n" && err == "jit: off\n", "{out}{err}");
    let (off, _, _) = garuby(&["--dump-code", "-e", src]);
    let (on, _, _) = garuby(&["--jit", "--dump-code", "-e", src]);
    assert!(!off.contains("enter") && !off.contains("loop_head"), "{off}");
    assert!(on.contains("    0: enter\n") && on.matches("loop_head").count() == 2, "{on}");
    for bad in ["--jit-threshold=0", "--jit-threshold=x", "--jit-dump=hir", "--jit-code-size=", "--jitter"] {
        let (_, err, ok) = garuby(&[bad, "-e", "p 1"]);
        assert!(!ok && err.starts_with("garuby: "), "{bad}: {err}");
    }
    let (_, err, ok) = garuby_env(&["-e", "p 1"], &[("GARUBY_JIT_THRESHOLD", "0")]);
    assert!(!ok && err.starts_with("garuby: GARUBY_JIT_THRESHOLD=0"), "{err}");
}

/// The profile (docs/jit.md 5.3, 5.4): an `opt_*` op whose send ran on what is no Fixnum
/// before its function was compiled is not typed (no guard: the interpreter's op), one that
/// never left `run` is: for Fixnums, and if it leaves on two flonums (which `run` does without
/// recording them) the interpreter records for a while and the next body is typed for flonums.
/// Without `--jit` nothing is recorded.
#[test]
fn jit_profile() {
    let src = "def f(a, b) = a + b\ndef g(a, b) = a + b\ndef m(a, b) = a + b\n12.times { f(1.5, 2.5); g(1, 2); m(1.5, 2) }\np f(1.5, 2.5), g(1, 2), g(1.5, 2)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=5", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_STATS", "1"), ("GARUBY_JIT_INLINE", "0")]);
    assert!(ok && out == "4.0\n3\n3.5\n", "{out}{err}");
    let kassan = |name: &str| err.split("; kassan of ").filter(|k| k.contains(&format!("\nfunc {name}\n"))).map(|k| k.to_string()).collect::<Vec<_>>();
    let (f, g, m) = (kassan("f"), kassan("g"), kassan("m"));
    assert!(f.len() == 2 && f[0].contains("guard_fixnum") && f[0].contains("fixnum_add"), "{f:?}");
    assert!(f[1].contains("guard_not_redefined Float Plus") && f[1].contains("guard_flonum") && f[1].contains("float_add") && !f[1].contains(" = interp #"), "{f:?}");
    assert!(g.len() == 1 && g[0].contains("guard_fixnum") && g[0].contains("fixnum_add") && !g[0].contains(" = interp #"), "{g:?}");
    // a flonum and a Fixnum, seen by `Vm::opt_float`: the flonum op on the Fixnum's double
    assert!(m.len() == 1 && m[0].contains("guard_not_redefined Float Plus") && m[0].contains("guard_flonum v1") && m[0].contains("guard_fixnum v2") && m[0].contains(" = int_to_float v2") && m[0].contains("float_add") && !m[0].contains(" = interp #"), "{m:?}");
    // f's `+` (when the interpreter learned), m's, and g's last one
    assert!(err.contains("jit: profile: the sends of 3 opt ops ran\n"), "{err}");
    // f left once (and its body was given up), g at the end
    assert!(err.contains("; 2 side exits taken\n") && err.contains("jit: given up: 1 bodies"), "{err}");
    let (_, err, ok) = garuby_env(&["-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && err == "jit: off\n", "{err}");
}

/// A body whose exit is taken too often is given up (docs/jit.md 5.4): `f`'s `+` is typed at
/// the first call and leaves on a Float; the second body knows from the profile and has no
/// guard.  `h`'s guard of `x` (before its loop, for an op that never runs) fails with nothing for the
/// profile to see: its second body has its guards at their ops, and never leaves.
#[test]
fn jit_gives_up() {
    let src = "def f(a, b) = a + b\ndef h(x, n)\n  i = 0\n  while i < n\n    i = i + 1\n    i = i + x if i > 100\n  end\n  i\nend\nr = 0\n40.times { |i| r = f(1.5, i) }\n30.times { h(nil, 3) }\np r, h(nil, 3), h(1, 200)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=1", "-e", src], &[("GARUBY_JIT_STATS", "1"), ("GARUBY_JIT_EXIT_LIMIT", "2")]);
    assert!(ok && out == "40.5\n3\n200\n", "{out}{err}");
    assert!(err.contains("jit: given up: 2 bodies (an exit taken 2 times, twice that for the next body); 0 functions left to the interpreter\n"), "{err}");
    assert!(err.contains("; 4 side exits taken\n"), "{err}");
    // without a limit every call of both leaves
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=1", "-e", src], &[("GARUBY_JIT_STATS", "1"), ("GARUBY_JIT_EXIT_LIMIT", "0")]);
    assert!(ok && out == "40.5\n3\n200\n", "{out}{err}");
    assert!(err.contains("jit: given up: 0 bodies") && err.contains("; 71 side exits taken\n"), "{err}");
    // The end of a loop's body (docs/jit.md 5.11) is no guard that failed: the inner loop's
    // body is left 24 times (until the outer loop has a body with the inner one in it), and
    // is not given up.
    let src = "k = 0\nr = 0\nwhile k < 40\n  i = 0\n  while i < 5\n    i += 1\n  end\n  r += i\n  k += 1\nend\np r";
    let (out, err, ok) = garuby_env(&["--jit", "-e", src], &[("GARUBY_JIT_STATS", "1"), ("GARUBY_JIT_EXIT_LIMIT", "2")]);
    assert!(ok && out == "200\n", "{out}{err}");
    assert!(err.contains("jit: given up: 0 bodies") && err.contains("; 0 side exits taken\n") && err.contains("jit: loops' bodies: 2 made, 2 entered by their loop_head now\n"), "{err}");
    assert!(err.contains("jit: bodies entered by the interpreter's loop 26 times"), "{err}");
}

/// Sends between compiled methods are native calls (docs/jit.md 5.6): `fib`'s two sends to
/// itself; the body is patched when `fib` is defined again, and the new method's body calls
/// natively in turn.  A send with a block is not one.
#[test]
fn jit_native_calls() {
    let src = "def fib(n) = n < 2 ? n : fib(n - 1) + fib(n - 2)\np fib(20)\ndef fib(n) = n < 2 ? n : fib(n - 1) + fib(n - 2) + 1\np fib(10)";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "6765\n143\n", "{out}{err}");
    assert!(err.contains("jit: native calls: 2 sites in bodies not patched, 2 cells; 1 bodies patched\n"), "{err}");
    // (each body is printed before and after the passes)
    assert_eq!(err.matches(" or interp #").count(), 8, "{err}");
    let src = "def same(x) = x\np same(1)";
    let (out, err, ok) = garuby_env(&["--jit", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "1\n", "{out}{err}");
    assert!(err.contains("jit: native calls: 0 sites in bodies not patched, 0 cells; 0 bodies patched\n"), "{err}");
}

/// Small methods inlined (docs/jit-inline.md): the clone and its callee's in the dump, no call
/// left; tests/rb/jit_inline.rb does leave inside clones, has callees finished by the
/// interpreter, and gives up what leaves too often; the switch.
#[test]
fn jit_inline() {
    let src = "class V\n  def initialize = @a = 3\n  def get = @a\n  def twice(x) = x * 2 + get\nend\ndef f(v, n)\n  s = i = 0\n  while i < n\n    s += v.twice(i) + 1\n    i += 1\n  end\n  s\nend\np f(V.new, 100)";
    let calls = |err: &str, name: &str| err.rsplit("; opt of ").find(|k| k.contains(&format!("\nfunc {name}\n"))).unwrap_or_else(|| panic!("no {name}: {err}")).to_string();
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[]);
    assert!(ok && out == "10300\n", "{out}{err}");
    let k = calls(&err, "f");
    assert!(!k.contains(" = call c") && k.contains("guard_class v") && k.contains("guard_room 2") && k.contains("heap GetIvar"), "{k}");
    assert!(k.contains("inlined: func") && k.contains("inlined:   func") && k.contains(" f1: func") && k.contains(" f2: func"), "{k}");
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_INLINE", "0")]);
    assert!(ok && out == "10300\n" && calls(&err, "f").contains(" = call c") && !err.contains("inlined:"), "{out}{err}");
    // What the program that compares the outputs went through.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_inline.rb");
    let count = |err: &str, what: &str| -> u32 {
        let line = err.lines().find(|l| l.starts_with("jit: inlined: ")).unwrap_or_else(|| panic!("{err}"));
        let before = line.split(what).next().unwrap().trim_end().rsplit([' ']).next().unwrap();
        before.parse().unwrap_or_else(|_| panic!("{what}: {line}"))
    };
    let (_, err, ok) = garuby_env(&["--jit", path], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && count(&err, "sends, and") >= 30 && count(&err, "in their callees") >= 10, "{err}");
    assert!(count(&err, "exits before one") >= 5 && count(&err, "inside;") >= 30 && count(&err, "callees finished") >= 5, "{err}");
    let boxed = err.lines().find(|l| l.contains("doubles boxed at exits")).unwrap_or_else(|| panic!("{err}"));
    assert!(boxed.ends_with(" as Float objects") && !boxed.contains(", 0 as Float objects"), "{boxed}");
    // A clone that is always finished by the interpreter, and one that always leaves: calls.
    let src = "def w(x) = x\ndef g(x, y)\n  return w(*[x]) if y\n  x\nend\ndef h(x, y) = g(x, y)\nh(1, true)\n40.times { h(1, nil) }\n3000.times { h(1, true) }\np h(2, 1)";
    let (out, err, ok) = garuby_env(&["--jit", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "2\n" && (100..=300).contains(&count(&err, "callees finished")) && count(&err, "functions not inlined") == 1, "{err}");
    let src = "def g(x) = x + 1\ndef h(x) = g(x)\n40.times { h(1) }\n3000.times { h(1r) }\np h(1r)";
    let (out, err, ok) = garuby_env(&["--jit", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "(2/1)\n" && (100..=200).contains(&count(&err, "inside;")) && err.contains("; 0 functions left to the interpreter"), "{err}");
}

/// The number before `what` in the line of `GARUBY_JIT_STATS` on inlining.
fn inlining(err: &str, what: &str) -> u32 {
    let line = err.lines().find(|l| l.starts_with("jit: inlined: ")).unwrap_or_else(|| panic!("{err}"));
    let before = line.split(what).next().unwrap().trim_end().rsplit(' ').next().unwrap();
    before.parse().unwrap_or_else(|_| panic!("{what}: {line}"))
}

/// The last KASSAN of `name` that the passes made.
fn last_kassan(err: &str, name: &str) -> String { err.rsplit("; opt of ").find(|k| k.contains(&format!("\nfunc {name}\n"))).unwrap_or_else(|| panic!("no {name}: {err}")).split("\n; ").next().unwrap().to_string() }

/// A method that yields is inlined with the literal block it is given (docs/jit-inline.md 8):
/// no `yield` and no call is left in the caller, whose snapshots have both frames, the
/// method's with the block it was given; tests/rb/jit_inline_block.rb leaves such clones and
/// has them finished; the switch.
#[test]
fn jit_inline_block() {
    let src = "def up(n)\n  i = 0\n  while i < n\n    yield i\n    i += 1\n  end\nend\ndef f(n, k)\n  t = 0\n  up(n) { |i| t += i * k }\n  t\nend\ni = 0\nr = 0\nwhile i < 100\n  r = f(100, 2)\n  i += 1\nend\np r";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[]);
    assert!(ok && out == "9900\n", "{out}{err}");
    let k = last_kassan(&err, "f");
    assert!(k.contains("guard_room 2") && k.contains("heap GetLocal") && k.contains("heap SetLocal") && k.contains("inlined: func") && k.contains("inlined:   func"), "{k}");
    // (what is left to the interpreter: the environment and the two reads of `f` itself)
    assert!(!k.contains(" = call c") && k.contains(" given func") && k.contains(" f2: block func"), "{k}");
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_INLINE", "0")]);
    assert!(ok && out == "9900\n" && !err.contains("inlined:") && !err.contains("invalid"), "{out}{err}");
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_inline_block.rb");
    let (_, err, ok) = garuby_env(&["--jit", path], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && inlining(&err, "sends, and") >= 20 && inlining(&err, "in their callees") >= 20, "{err}");
    assert!(inlining(&err, "inside;") >= 5 && inlining(&err, "callees finished") >= 20, "{err}");
}

/// `Integer#times`, `Array#each` and `Array#map` given a literal block are loops
/// (docs/jit-inline.md 9): no call and no exit in the loop but the block's own;
/// tests/rb/jit_inline_iter.rb leaves the block and has the runtime finish the iterators.  A
/// block that leaves at every call is the builtin's again.
#[test]
fn jit_inline_iter() {
    let src = "def f(a, k)\n  t = 0\n  a.each { |x| t += x * k }\n  m = a.map { |x| x + k }\n  9.times { |i| t += i }\n  t + m[1]\nend\ni = 0\nr = 0\nwhile i < 100\n  r = f([1, 2, 3], 2)\n  i += 1\nend\np r";
    let (out, err, ok) = garuby_env(&["--jit", "--jit-dump=kassan", "-e", src], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && out == "52\n" && inlining(&err, "sends, and") >= 3, "{out}{err}");
    let k = last_kassan(&err, "f");
    for op in ["iter_more", "iter_elem", "iter_new", "iter_push", "iter_next", "f1: Each given func", "f1: Map given func", "f1: Times given func"] {
        assert!(k.contains(op), "{op}: {k}");
    }
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/jit_inline_iter.rb");
    let (_, err, ok) = garuby_env(&["--jit", path], &[("GARUBY_JIT_STATS", "1")]);
    assert!(ok && inlining(&err, "sends, and") >= 30 && inlining(&err, "exits before one") >= 5, "{err}");
    assert!(inlining(&err, "inside;") >= 50 && inlining(&err, "callees finished") >= 10 && inlining(&err, "iterators finished") >= 60, "{err}");
    let boxed = err.lines().find(|l| l.contains("doubles boxed at exits")).unwrap_or_else(|| panic!("{err}"));
    assert!(boxed.ends_with(" as Float objects") && !boxed.contains(", 0 as Float objects"), "{boxed}");
    for (block, turns) in [("x + 1", "1r"), ("x == 1 ? 1 : w(*[x])", "2")] {
        let src = format!("def w(x) = x\ndef h(a) = a.map {{ |x| {block} }}\n40.times {{ h([1]) }}\n3000.times {{ h([1, {turns}]) }}\np h([1, {turns}]).size");
        let (out, err, ok) = garuby_env(&["--jit", "-e", &src], &[("GARUBY_JIT_STATS", "1")]);
        assert!(ok && out == "2\n" && (100..=300).contains(&inlining(&err, "iterators finished")) && err.contains("; 0 functions left to the interpreter"), "{err}");
    }
}

/// Shape tests left out (docs/jit-opt.md 12): that the tests in tests/rb do that and leave, and
/// that a function with more facts than the pass has bits is compiled.
#[test]
fn jit_shapes() {
    let num = |err: &str, what: &str| -> u64 {
        let line = err.lines().find(|l| l.starts_with("jit: shapes: ")).unwrap_or_else(|| panic!("{err}"));
        let before = line.split(what).next().unwrap().trim_end();
        before.rsplit(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap_or_else(|_| panic!("{what}: {line}"))
    };
    for (name, tests, after, exits) in [("jit_shape", 500, 100, 100), ("jit_shape_ops_0", 200, 50, 50), ("jit_shape_ops_1", 200, 50, 50), ("jit_shape_ops_2", 200, 50, 50), ("jit_shape_ops_3", 200, 50, 50), ("jit_shape_finish", 40, 10, 100)] {
        let path = format!("{}/tests/rb/{name}.rb", env!("CARGO_MANIFEST_DIR"));
        let (_, err, ok) = garuby_env(&["--jit", "--jit-threshold=3", &path], &[("GARUBY_JIT_STATS", "2")]);
        assert!(ok && num(&err, "tests left out") > tests && num(&err, "made after ops") > after && num(&err, "exits for another shape") > exits && !err.contains("invalid"), "{err}");
    }
    let body: String = (0..75).map(|i| format!("x{i} = as[{i}]; r += one(x{i}); ")).collect();
    let src = format!("class A; attr_accessor :v, :w; def initialize = (@v = 1; @w = 2); end\nclass B\ndef initialize = (@a = 1; @b = 2)\ndef one(o) = (o.v + o.w)\ndef big(as); r = @a; $g = r.to_s; {body}; r += @a; r += @a; r += @a; r; end\nend\nb = B.new; as = Array.new(75) {{ A.new }}\n50.times {{ b.big(as) }}\np b.big(as)");
    let (out, err, ok) = garuby_env(&["--jit", "--jit-threshold=3", "-e", &src], &[("GARUBY_JIT_STATS", "2")]);
    assert!(ok && out == "229\n" && err.contains("; 0 not compiled") && num(&err, "tests left out") > 60, "{out}{err}");
}

/// A plain `yield` calls the block's body natively (docs/jit.md 5.10): `each2`'s two sites
/// call the cell of the block `f` gives (the block of the frame `each2`'s body was made in);
/// `g`'s block comes to the same sites later and is called through the helper, and what the
/// helper does not take (a lambda, a block that spreads its argument, no block) is the
/// interpreter's `yield`.
#[test]
fn jit_native_yield() {
    let src = "def each2 = yield(1) + yield(2)\ndef f(x) = each2 { |y| x + y }\ndef g(x) = each2 { |y| x * y }\nr = 0\ni = 0\nwhile i < 100\n  r = f(1)\n  i += 1\nend\n\
               while i < 200\n  r += g(2)\n  i += 1\nend\nl = lambda { |y| y }\nr += each2(&l) + each2 { |a, b| a }\np r, (each2 rescue 0)";
    let (expected, _, ok) = garuby(&["-e", src]);
    assert!(ok && expected == "611\n0\n", "{expected}");
    let (out, err, ok) = garuby_env(&["--jit", "-e", src], &[("GARUBY_JIT_STATS", "1"), ("GARUBY_JIT_INLINE", "0")]);
    assert!(ok && out == expected, "{out}{err}");
    let line = err.lines().find(|l| l.starts_with("jit: yields: ")).unwrap_or_else(|| panic!("{err}"));
    let n: Vec<u64> = line.split(' ').filter_map(|w| w.parse().ok()).collect();
    // 2 sites; g's 100 calls reach the helper 200 times (a few before its block has a body
    // that may be called natively); the lambda and the spreading block: 4 yields.  (No block:
    // the site sees that itself.)
    assert!(n.len() == 3 && n[0] == 2 && (100..=200).contains(&n[1]) && n[1] + n[2] == 204, "{line}");
    // The cells: of `f`'s block (the yields), and of `f`, `g` and `each2`, which the bodies of
    // `<main>`'s two loops call (docs/jit.md 5.11).
    assert!(err.contains(" 4 cells;"), "{err}");
    // Left to the interpreter's code: the yields before the bodies were made (30 calls of
    // `each2`), those the helper did not take, and nothing of the 140 calls after.
    let ops = err.lines().find(|l| l.starts_with("jit: ops done by the interpreter's code:")).unwrap_or_else(|| panic!("{err}"));
    let yields: u32 = ops.split("InvokeBlock ").nth(1).and_then(|s| s.split(',').next()).and_then(|n| n.trim().parse().ok()).unwrap_or_else(|| panic!("{ops}"));
    assert!(yields < 150, "{ops}");
}

/// The registers of a context are allocated once and do not move (docs/jit.md 3.2): running
/// out of them is a SystemStackError, as running out of frames is.  What can reach the limit
/// is one call's arguments: a splat of 3,000,000 fits in the main context (16,777,216) and not
/// in a fiber's (2,097,152).  Deep recursion ends by its frames, as before.
#[test]
fn fixed_register_stack() {
    let src = "def f(*a) = a.size\ndef g(n) = g(n + 1)\ndef t\n  yield\nrescue SystemStackError => e\n  e.message\nend\nbig = Array.new(3_000_000, 0)\np t { f(*big) }, t { f(*Array.new(20_000_000, 0)) }, t { g(0) }\np Fiber.new { [t { f(*big) }, t { f(*big[0, 1_000_000]) }, t { g(0) }] }.resume\np t { f(*big) }, [1, 2].map { |x| x + 1 }";
    for env in [&[][..], JIT] {
        let (out, err, ok) = garuby_env(&["-e", src], env);
        assert!(ok, "{err}");
        assert_eq!(out, "3000000\n\"stack level too deep\"\n\"stack level too deep\"\n[\"stack level too deep\", 1000000, \"stack level too deep\"]\n3000000\n[2, 3]\n", "{err}");
    }
}

/// A suspended fiber that nothing refers to is collected (docs/gc.md "Fibers"): 2,000 abandoned
/// `Enumerator#next` keep about 40 objects live (16,000 when each kept its fiber).
#[test]
fn abandoned_fibers_are_collected() {
    let env = [("GARUBY_GC_STRESS", "1"), ("GARUBY_GC_QUIET", "1"), ("GARUBY_GC_STATS", "1")];
    let (out, err, ok) = garuby_env(&["-e", "2000.times { e = [1, 2, 3].each; e.next }; p 1"], &env);
    assert!(ok && out == "1\n", "{out}{err}");
    let live: usize = err.split(" bytes live after the last one, ").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no gc stats: {err}"));
    assert!(live < 500, "{live} objects at the end: {err}");
}

/// The singleton classes of dead objects are released, so the class table stays bounded
/// (docs/gc.md "Singleton classes"): under stress, and with the usual collections (made due by
/// the classes themselves too).
#[test]
fn dead_singleton_classes_are_released() {
    let prog = "m = Module.new; 20_000.times { |i| [i].extend(m); o = Object.new; def o.x = 1; o.define_singleton_method(:y) { i } }; p 1";
    for env in [&[("GARUBY_GC_STRESS", "1"), ("GARUBY_GC_QUIET", "1"), ("GARUBY_GC_STATS", "1")][..], &[("GARUBY_GC_THRESHOLD_MIN", "65536"), ("GARUBY_GC_STATS", "1")]] {
        let (out, err, ok) = garuby_env(&["-e", prog], env);
        assert!(ok && out == "1\n", "{out}{err}");
        let slots: usize = err.split(" classes and modules (").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no gc stats: {err}"));
        assert!(slots < 2000, "{slots} class slots for 60,000 singleton classes made: {err}");
    }
}

fn run_programs(env: &[(&str, &str)]) { assert!(run_programs_named(env, "") >= 14, "too few programs found") }

/// The programs of tests/rb whose name starts with `prefix`; how many.
fn run_programs_named(env: &[(&str, &str)], prefix: &str) -> usize {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "rb") && path.file_name().is_some_and(|f| f.to_str().is_some_and(|f| f.starts_with(prefix))) {
            let expected = std::fs::read_to_string(path.with_extension("expected")).unwrap();
            let (out, err, ok) = garuby_env(&[path.to_str().unwrap()], env);
            assert!(ok, "{}: {err}", path.display());
            assert_eq!(out, expected, "{}", path.display());
            n += 1;
        }
    }
    assert!(n >= 4, "only {n} programs found");
    n
}

/// tests/error/*.rb end with an exception nothing rescues: stderr must be CRuby's
/// (`cd tests/error && ruby --disable-error_highlight x.rb 2> x.expected`), the directory
/// tests/error left out (the absolute paths of required files: `sed "s|$(realpath .)/||g"`).
/// With and without the `opt_*` instructions, and the same in JIT mode.
#[test]
fn uncaught_exceptions() {
    for jit in ["0", "1"] {
        for no_opt in ["0", "1"] {
            uncaught_exceptions_with(no_opt, jit);
        }
    }
}

fn uncaught_exceptions_with(no_opt: &str, jit: &str) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/error");
    let real = format!("{}/", std::fs::canonicalize(dir).unwrap().display());
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().is_some_and(|x| x == "rb") {
            let expected = std::fs::read_to_string(path.with_extension("expected")).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            let o = output(Command::new(env!("CARGO_BIN_EXE_garuby")).arg(name).current_dir(dir).env("GARUBY_NO_OPT", no_opt).env("GARUBY_JIT", jit).env("GARUBY_JIT_THRESHOLD", "1"));
            assert!(!o.status.success(), "{name} succeeded");
            assert_eq!(String::from_utf8(o.stderr).unwrap().replace(&real, ""), expected, "{name} (GARUBY_NO_OPT={no_opt}, GARUBY_JIT={jit})");
            n += 1;
        }
    }
    assert!(n >= 5, "only {n} programs found");
}

#[test]
fn errors() {
    for (src, msg) in [
        ("foo", "undefined local variable or method 'foo' for main (NameError)"),
        ("foo()", "undefined method 'foo' for main (NoMethodError)"),
        ("raise", "-e:1:in '<main>': unhandled exception"),
        ("begin; raise ArgumentError; ensure; p 1; end", "ArgumentError (ArgumentError)"),
        ("def f(a) a end; f", "wrong number of arguments (given 0, expected 1) (ArgumentError)"),
        ("p 1 / 0", "divided by 0 (ZeroDivisionError)"),
        ("def f(n) f(n) end; f(1)", "stack level too deep (SystemStackError)"),
        ("def f = 1; undef f; f", "undefined local variable or method 'f' for main (NameError)"),
        ("END { next }", "-e:1: not supported yet: break / next / redo directly in END { }"),
        ("1 +", "(SyntaxError)"),
        // garuby's own hidden method (no CRuby to compare): a TypeError, not a panic.
        ("send(:__alias_global, 1, 2)", "__alias_global takes two Symbols (TypeError)"),
        // A local in a register, through a Binding the caller was not compiled for (docs/eval.md 2.4).
        ("def m; a = 1; send(:binding).local_variable_get(:a); end; m", "Binding cannot see local variable 'a': it is kept in a register"),
        // `Proc#binding` of a local the block does not use (docs/eval.md 7 question 2 (b)).
        ("def mk; a = 1; q = 2; proc { a }; end; mk.binding.local_variable_get(:q)", "Binding cannot see local variable 'q': it is kept in a register"),
        // `TOPLEVEL_BINDING` from code of a script that does not name it (docs/eval.md 7 question 3 (a)).
        ("a = 1; send(:eval, 'TOPLEVEL_BINDING').local_variable_get(:a)", "Binding cannot see local variable 'a': it is kept in a register"),
    ] {
        let (_, err, ok) = garuby(&["-e", src]);
        assert!(!ok && err.contains(msg), "{src}: {err}");
    }
}

/// A required file that garuby cannot compile yet ends the process as the script would, after
/// what was printed (docs/require.md 8.1, 4).
#[test]
fn unsupported_in_a_required_file() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/rb/require");
    let o = output(Command::new(env!("CARGO_BIN_EXE_garuby")).args(["-e", "p 1; require_relative 'unsupported'; p 2"]).current_dir(dir));
    let (out, err) = (String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap());
    assert!(!o.status.success() && out == "1\n" && err.ends_with("/tests/rb/require/unsupported.rb:2: not supported yet: break / next / redo directly in END { }\n"), "{out}{err}");
}

/// `-I dir` (and `-Idir`) put dir first in `$LOAD_PATH`, in order; relative ones made absolute
/// (unless `./`).  The expected values are CRuby's.
#[test]
fn include_dirs() {
    let src = "p $:[0].start_with?('/'), $:[0].end_with?('/tests/rb/require'), $:[1], require('ret')";
    let o = output(Command::new(env!("CARGO_BIN_EXE_garuby")).args(["-I", "x/../tests/rb/require", "-I./y", "-e", src]).current_dir(env!("CARGO_MANIFEST_DIR")));
    assert_eq!(String::from_utf8(o.stdout).unwrap(), ":before_return\ntrue\ntrue\n\"./y\"\ntrue\n", "{}", String::from_utf8_lossy(&o.stderr));
}

/// `-r lib` (and `-rlib`) require before the script, in order, once each; a missing one ends the
/// process with the LoadError.  The expected values are CRuby's.
#[test]
fn require_option() {
    let run = |args: &[&str]| output(Command::new(env!("CARGO_BIN_EXE_garuby")).args(args).current_dir(env!("CARGO_MANIFEST_DIR")));
    let o = run(&["-I", "tests/rb/require", "-rret", "-r", "ret", "-e", "p $LOADED_FEATURES.count { |f| f.end_with?('/ret.rb') }"]);
    assert_eq!(String::from_utf8(o.stdout).unwrap(), ":before_return\n1\n", "{}", String::from_utf8_lossy(&o.stderr));
    let o = run(&["-rnonexistent_zz", "-e", "p 1"]);
    let (out, err) = (String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap());
    assert!(!o.status.success() && out.is_empty() && err == "-e:in 'Kernel#require': cannot load such file -- nonexistent_zz (LoadError)\n", "{out}{err}");
}

/// What follows the script's path (or the -e source) is ARGV, options included; the options
/// before it are garuby's.  The expected values are CRuby's.
#[test]
fn argv() {
    let rb = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/argv.rb");
    for (args, expected) in [
        (vec![rb], "[]\n"),
        (vec![rb, "a", "b c"], "[\"a\", \"b c\"]\n"),
        (vec![rb, "--benchmark", "-f", "5", "x.nes"], "[\"--benchmark\", \"-f\", \"5\", \"x.nes\"]\n"),
        (vec![rb, "--dump", "-e", "--"], "[\"--dump\", \"-e\", \"--\"]\n"),
        (vec!["--", rb, "a"], "[\"a\"]\n"),
        (vec![rb, "", "é"], "[\"\", \"é\"]\n"),
    ] {
        let (out, err, ok) = garuby(&args);
        assert!(ok, "{args:?}: {err}");
        assert_eq!(out, expected, "{args:?}");
    }
    for (args, expected) in [
        (vec!["-e", "p ARGV", "a", "-b"], "[\"a\", \"-b\"]\n"),
        (vec!["-e", "p ARGV", "--", "-b"], "[\"-b\"]\n"),
        (vec!["-e", "p ARGV", "--", "--", "x"], "[\"--\", \"x\"]\n"),
        (vec!["-e", "p ARGV.class, ARGV[0].class, ARGV.size", "1"], "Array\nString\n1\n"),
    ] {
        let (out, err, ok) = garuby(&args);
        assert!(ok, "{args:?}: {err}");
        assert_eq!(out, expected, "{args:?}");
    }
}

/// An interrupt at every N-th check, in the interpreter and in machine code (`GARUBY_INT_STRESS`,
/// docs/interrupts.md): the loops leave their bodies, the native calls go the slow way, a
/// collection may come at any check, and no output changes.
#[test]
fn ruby_programs_under_interrupt_stress() {
    // (no signal ever comes: every place asks all the same, and goes its slow way)
    run_programs(&[("GARUBY_INT_STRESS", "1000000007")]);
    run_programs(&[JIT[0], JIT[1], ("GARUBY_INT_STRESS", "1000000007")]);
    run_programs(&[("GARUBY_INT_STRESS", "1")]);
    run_programs(&[JIT[0], JIT[1], ("GARUBY_INT_STRESS", "1"), ("GARUBY_JIT_CHECK", "1")]);
    run_programs(&[JIT[0], ("GARUBY_JIT_THRESHOLD", "3"), ("GARUBY_INT_STRESS", "3"), ("GARUBY_JIT_CHECK", "1")]);
    run_programs(&[JIT[0], ("GARUBY_INT_STRESS", "13"), ("GARUBY_JIT_CHECK", "1")]);
    // (23: at the default threshold the only one of these that shows the fault int_block_self.rb is for)
    for n in ["2", "3", "5", "7", "11", "23"] {
        for jit in [&[][..], &[JIT[0]], JIT] {
            run_programs_named(&[jit, &[("GARUBY_INT_STRESS", n)]].concat(), "int_");
        }
    }
}

/// Signals from outside, while the program is in a loop, an iterator, a recursion without a loop,
/// and `sleep`: each must see one in time (`output` kills what hangs), and end as CRuby does.
#[test]
fn signals_from_outside() {
    use std::io::BufRead;
    use std::os::unix::process::ExitStatusExt;
    let cases = [
        ("i = 0; x = 0.5; (x = x * 0.5 + 1.0; i += 1) while true", ""),
        ("10_000_000_000_000.times { |k| k + 1 }", ""),
        ("a = [1, 2]; loop { a.map { |x| x + 1 } }", ""),
        ("def fib(n) = n < 2 ? n : fib(n - 1) + fib(n - 2)\nfib(90)", ""),
        ("sleep", ""),
        ("begin; while true; end; rescue Interrupt; puts 'rescued'; end; raise Interrupt", "rescued\n"),
        ("begin; begin; until false; end; ensure; puts 'ensure'; end; ensure; puts 'outer'; end", "ensure\nouter\n"),
    ];
    for env in [&[][..], &[("GARUBY_NO_OPT", "1")], &[("GARUBY_JIT", "1")], JIT] {
        for (src, want) in cases {
            let src = format!("trap(:USR1) {{ }}; $stdout.puts 'ready'; $stdout.flush\n{src}");
            let mut child = Command::new("env").args(["--default-signal=INT", env!("CARGO_BIN_EXE_garuby"), "-e", &src]).envs(env.iter().copied()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
            let mut line = String::new();
            out.read_line(&mut line).unwrap();
            assert_eq!(line, "ready\n");
            let pid = child.id().to_string();
            for s in ["-USR1", "-USR1", "-INT"] {
                std::thread::sleep(Duration::from_millis(60));
                Command::new("kill").args([s, &pid]).status().unwrap();
            }
            let start = Instant::now();
            let status = loop {
                if let Some(s) = child.try_wait().unwrap() {
                    break s;
                }
                if start.elapsed() > Duration::from_secs(20) {
                    child.kill().unwrap();
                    child.wait().unwrap();
                    panic!("{env:?} {src}: SIGINT was not seen in 20 s");
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            let (mut rest, mut err) = (String::new(), String::new());
            out.read_to_string(&mut rest).unwrap();
            child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
            assert_eq!((rest.as_str(), status.signal()), (want, Some(2)), "{env:?} {src}: {err}");
            assert!(err.contains("Interrupt"), "{env:?} {src}: {err}");
        }
    }
}

/// Matches that CRuby has wrong (docs/regexp.md 5; add84 to add86 of the trials directory named there), so not in tests/rb.
#[test]
fn regexps_not_as_cruby() {
    let prog = r#"
        m = /((?:a|b|c|d|e|f|g|h|i|j|k)?|-){2}a/.match("a")
        p m.byteoffset(1), m[1]
        p(/(?:(x??)c?){3,40}?-/.match("abbbbbc-")&.byteoffset(0))
        p(/\A[ab]*(?=(?:a?(?:d|)|b)*c)abababc/.match("abababc")&.byteoffset(0))
        p(/(?:(x??)c?){3,40}?-/.match("ab" * 200 + "c-")&.byteoffset(0))
        p(/\A[abc]*(?!(?:a*b?(?<=ba|ab)|c|b)*\z)/.match?("bba" * 7 + "c"))
        p(/a?(?:(b??)(b??)b*){3,12}\z/.match("b")&.byteoffset(0))
    "#;
    for env in [&[][..], &[("GARUBY_RE_MEMO", "1")], &[("GARUBY_RE_MEMO", "0")]] {
        let (out, err, ok) = garuby_env(&["-e", prog], env);
        assert!(ok && out == "[0, 0]\n\"\"\n[7, 8]\n[0, 7]\n[401, 402]\nfalse\n[0, 1]\n", "{env:?}: {out}{err}");
    }
}

/// How the process ends: (program, stdout, exit code or none, signal or none), as CRuby.
#[test]
fn ends_by_signals() {
    use std::os::unix::process::ExitStatusExt;
    for (src, out, code, signal) in [
        ("Process.kill(:INT, $$); puts :no", "", None, Some(2)),
        ("at_exit { puts :a }; trap(:EXIT) { puts :t }; Process.kill(:TERM, $$)", "t\na\n", None, Some(15)),
        ("raise SignalException, 'HUP'", "", None, Some(1)),
        ("trap(:INT) { exit 7 }; at_exit { puts :a }; Process.kill(:INT, $$)", "a\n", Some(7), None),
        ("trap(:EXIT) { puts :t; exit 5 }; exit 2", "t\n", Some(5), None),
        ("trap(:EXIT) { |n| p n }", "0\n", Some(0), None),
        ("trap(:USR1, 'EXIT'); Process.kill(:USR1, $$); puts :no", "", Some(0), None),
        ("trap(:TERM, 'SYSTEM_DEFAULT'); at_exit { puts :no }; Process.kill(:TERM, $$); sleep", "", None, Some(15)),
        ("trap(:INT, 'IGNORE'); Process.kill(:INT, $$); puts :on", "on\n", Some(0), None),
        ("at_exit { exit 3 }; raise SignalException, 'TERM'", "", None, Some(15)),
        ("trap(:EXIT) { raise 'x' }; Process.kill(:TERM, $$)", "", None, Some(15)),
        ("at_exit { raise SignalException, 'TERM' }; exit 2", "", None, Some(15)),
        ("at_exit { puts 1 }; at_exit { raise 'y' }; at_exit { raise 'z' }; exit 4", "1\n", Some(1), None),
        ("at_exit { exit 3 }; raise 'x'", "", Some(3), None),
        ("at_exit { exit 3 }; at_exit { raise 'y' }", "", Some(3), None),
        ("at_exit { raise 'y' }; at_exit { exit 3 }", "", Some(1), None),
        ("at_exit { p $! }; at_exit { raise 'y' }; raise 'x'", "#<RuntimeError: y>\n", Some(1), None),
        ("trap('PIPE', 'DEFAULT'); Process.kill(:PIPE, $$); puts :on", "on\n", Some(0), None),
        ("trap('PIPE', 'SYSTEM_DEFAULT'); Process.kill(:PIPE, $$); puts :no", "", None, Some(13)),
        ("Process.kill(:SEGV, $$); puts :no", "", None, Some(11)),
        ("raise SignalException, 'WINCH'", "", Some(1), None),
        ("Process.kill(:FPE, $$); puts :no", "", None, Some(8)),
        ("Process.kill(:SYS, $$); puts :on", "on\n", Some(0), None),
        ("trap('EXIT') { puts :t; Process.kill(:TERM, $$); puts :after }; puts :m", "m\nt\nafter\n", Some(0), None),
        ("class Array; def each(*) = raise('x'); end; class Hash; def key(*) = raise('y'); end; Process.kill(:TERM, $$)", "", None, Some(15)),
    ] {
        for env in [&[][..], JIT] {
            let o = output(Command::new("env").args(["--default-signal", env!("CARGO_BIN_EXE_garuby"), "-e", src]).envs(env.iter().copied()));
            assert_eq!((String::from_utf8(o.stdout).unwrap().as_str(), o.status.code(), o.status.signal()), (out, code, signal), "{src}");
        }
    }
}

/// Programs that would run for years and have no loop: each calls itself another way, many of them through
/// a builtin or an op (the review of int-1 found 14 that no signal reached).  SIGINT ends each in time.
#[test]
fn signals_end_recursions() {
    use std::os::unix::process::ExitStatusExt;
    let ways = [
        (r#"raise_only"#, r##"def q(n); if n>0; begin; q(n-1); rescue; end; begin; q(n-1); rescue; end; end; raise "x"; end; q(60)"##),
        (r#"throw_only"#, r##"def q(n); if n>0; catch(:a){q(n-1)}; catch(:a){q(n-1)}; end; throw :a; end; q(60)"##),
        (r#"raise_nocmp"#, r##"def q(l); if l; begin; q(l[0]); rescue; end; begin; q(l[0]); rescue; end; end; raise "x"; end; l=nil; 60.times{l=[l]}; q(l)"##),
        (r#"raise_nocmp_ensure"#, r##"def q(l); if l; begin; q(l[0]); rescue; end; begin; q(l[0]); rescue; end; end; raise "x"; ensure; l; end; l=nil; 60.times{l=[l]}; q(l)"##),
        (r#"throw_zero"#, r##"def zf(n) = n.zero? ? throw(:q) : (catch(:q) { zf(n - 1) }; zf(n - 1))
zf(200)"##),
        (r#"stop_iter"#, r##"def zf(n)
  raise StopIteration if n.zero?
  loop { zf(n - 1) }
  zf(n - 1)
end
zf(200)"##),
        (r#"retry_exc"#, r##"def zf(n)
  raise 'x' if n.zero?
  begin
    zf(n - 1)
  rescue
  end
  zf(n - 1)
end
zf(200)"##),
        (r#"send_zero"#, r##"def zf(n) = n.zero? ? 0 : (send(:zf, n - 1); send(:zf, n - 1))
zf(200)"##),
        (r#"send_self"#, r##"class M; def self.zf(n)
  return if n.zero?
  M.send(:zf, n - 1)
  M.send(:zf, n - 1)
end; end
M.zf(200)"##),
        (r#"__send___if"#, r##"def zf(n)
  return if n.zero?
  __send__(:zf, n - 1)
  __send__(:zf, n - 1)
end
zf(200)"##),
        (r#"send_sym_var"#, r##"def zf(n, m)
  return if n.zero?
  send(m, n - 1, m)
  send(m, n - 1, m)
end
zf(200, :zf)"##),
        (r#"send_splat"#, r##"def zf(*a)
  return if a[0].zero?
  send(*[:zf, a[0] - 1])
  send(*[:zf, a[0] - 1])
end
zf(200)"##),
        (r#"send_send"#, r##"def zf(n)
  return if n.zero?
  send(:send, :zf, n - 1)
  send(:send, :zf, n - 1)
end
zf(200)"##),
        (r#"send_str"#, r##"def zf(n)
  return if n.zero?
  send('zf', n - 1)
  send('zf', n - 1)
end
zf(200)"##),
        (r#"send_block"#, r##"def zf(n, &b)
  return if n.zero?
  send(:zf, n - 1, &b)
  send(:zf, n - 1) { }
end
zf(200) { }"##),
        (r#"send_kw"#, r##"def zf(n:)
  return if n.zero?
  send(:zf, n: n - 1)
  send(:zf, n: n - 1)
end
zf(n: 200)"##),
        (r#"mm_if"#, r##"class M; def method_missing(m, n)
  return if n.zero?
  foo(n - 1)
  foo(n - 1)
end; end
M.new.foo(200)"##),
        (r#"dm_if"#, r##"class M; define_method(:g) { |n|
  next if n.zero?
  g(n - 1)
  g(n - 1)
}; end
M.new.g(200)"##),
        (r#"visit_tree"#, r##"T = Struct.new(:l, :r)
def mk(d) = (t = nil; d.times { t = T.new(t, t) }; t)
def vis(t)
  return unless t
  send(:vis, t.l)
  send(:vis, t.r)
end
TREE = mk(200)
vis(TREE)"##),
        (r#"send"#, r##"def r(n); n<2 ? n : send(:r,n-1)+send(:r,n-2); end; r(60)"##),
        (r#"send1"#, r##"def r(n); if n then send(:r,n.nil? ? nil : n); end; end; def q(n)= n==0 ? 0 : (send(:q,n-1);send(:q,n-1)); q(60)"##),
        (r#"__send__"#, r##"def q(n)= n==0 ? 0 : (__send__(:q,n-1);__send__(:q,n-1)); q(60)"##),
        (r#"public_send"#, r##"def self.q(n)= n==0 ? 0 : (public_send(:q,n-1);public_send(:q,n-1)); q(60)"##),
        (r#"Method#call"#, r##"def q(n)= n==0 ? 0 : (M.call(n-1);M.call(n-1)); M=method(:q); q(60)"##),
        (r#"Class#new"#, r##"class K; def initialize(n); if n>0; K.new(n-1); K.new(n-1); end; end; end; K.new(60)"##),
        (r#"size"#, r##"class L; def initialize(l)=@l=l; def size; if @l; @l.size; @l.size; end; 1; end; end; l=nil; 60.times{l=L.new(l)}; l.size"##),
        (r#"aset"#, r##"class L; def initialize(l)=@l=l; def []=(a,b); if @l; @l[1]=2; @l[1]=2; end; 1; end; end; l=nil; 60.times{l=L.new(l)}; l[1]=2"##),
        (r#"not"#, r##"class L; def initialize(l)=@l=l; def !; if @l; !@l; !@l; end; true; end; end; l=nil; 60.times{l=L.new(l)}; !l"##),
        (r#"to_s"#, r##"class L; def initialize(l)=@l=l; def to_s; if @l; "#{@l}"; "#{@l}"; end; "a"; end; end; l=nil; 60.times{l=L.new(l)}; "#{l}""##),
        (r#"eqq"#, r##"class L; def initialize(l)=@l=l; def ===(x); if @l; case 1; when @l; end; case 1; when @l; end; end; true; end; end; l=nil; 60.times{l=L.new(l)}; case 1; when l; end"##),
        (r#"aref"#, r##"class L; def initialize(l)=@l=l; def [](x); if @l; @l[1]; @l[1]; end; true; end; end; l=nil; 60.times{l=L.new(l)}; l[1]"##),
        (r#"ltlt"#, r##"class L; def initialize(l)=@l=l; def <<(x); if @l; @l<<1; @l<<1; end; true; end; end; l=nil; 60.times{l=L.new(l)}; l<<1"##),
        (r#"minus@"#, r##"class L; def initialize(l)=@l=l; def -@; if @l; -@l; -@l; end; true; end; end; l=nil; 60.times{l=L.new(l)}; -l"##),
        (r#"hash"#, r##"class L; def initialize(l)=@l=l; def hash; if @l; {@l=>1}; {@l=>1}; end; 1; end; end; l=nil; 60.times{l=L.new(l)}; {l=>1}"##),
        (r#"to_proc"#, r##"class L; def initialize(l)=@l=l; def to_ary; if @l; a,b=@l; a,b=@l; end; [1]; end; end; l=nil; 60.times{l=L.new(l)}; a,b=l"##),
        (r#"yield"#, r##"def w; yield; end; def q(n)= n==0 ? 0 : (w{q(n-1)};w{q(n-1)}); q(60)"##),
        (r#"splat"#, r##"def q(*a)= a[0]==0 ? 0 : (q(*[a[0]-1]);q(*[a[0]-1])); q(60)"##),
        (r#"kw"#, r##"def q(n:)= n==0 ? 0 : (q(n: n-1);q(n: n-1)); q(n: 60)"##),
        (r#"instance_exec"#, r##"def q(n)= n==0 ? 0 : (instance_exec(n-1,&P);instance_exec(n-1,&P)); P=proc{|n| q(n)}; q(60)"##),
        (r#"sym_proc"#, r##"class Integer; def q() = self==0 ? 0 : ([self-1].each(&:q);[self-1].each(&:q)); end; 60.q"##),
        (r#"compare"#, r##"class L; include Comparable; def initialize(l)=@l=l; attr_reader :l; def <=>(x); if @l; [@l,@l].min; [@l,@l].min; end; 0; end; end; l=nil; 60.times{l=L.new(l)}; [l,l].min"##),
    ];
    for env in [&[][..], &[("GARUBY_NO_OPT", "1")], &[("GARUBY_JIT", "1")], JIT] {
        for (name, src) in ways {
            let mut child = Command::new("env").args(["--default-signal=INT", env!("CARGO_BIN_EXE_garuby"), "-e", src]).envs(env.iter().copied()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
            std::thread::sleep(Duration::from_millis(400));
            assert!(child.try_wait().unwrap().is_none(), "{env:?} {name}: it ended by itself");
            Command::new("kill").args(["-INT", &child.id().to_string()]).status().unwrap();
            let start = Instant::now();
            let status = loop {
                if let Some(s) = child.try_wait().unwrap() {
                    break s;
                }
                if start.elapsed() > Duration::from_secs(20) {
                    child.kill().unwrap();
                    child.wait().unwrap();
                    panic!("{env:?} {name}: SIGINT was not seen in 20 s");
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            assert_eq!(status.signal(), Some(2), "{env:?} {name}");
        }
    }
}

/// A signal while a backquote waits for its command: the handler runs at once, not at the command's end.
#[test]
fn signals_in_backquotes() {
    let src = "t = Process.clock_gettime(Process::CLOCK_MONOTONIC); $d = nil\ntrap(:USR1) { $d ||= Process.clock_gettime(Process::CLOCK_MONOTONIC) - t }\nx = `(sleep 0.3; kill -USR1 #{$$}; sleep 3; echo out)`\np x, $d < 2.5, $?.success?\ntrap(:USR1) { raise 'x' }\nbegin; `(sleep 0.3; kill -USR1 #{$$}; sleep 3)`; rescue => e; p e.message; end\ntrap(:CHLD, 'IGNORE'); p `echo a`, $?.nil?";
    for env in [&[][..], JIT] {
        let (out, err, ok) = garuby_env(&["-e", src], env);
        assert_eq!((out.as_str(), ok), ("\"out\\n\"\ntrue\ntrue\n\"x\"\n\"a\\n\"\ntrue\n", true), "{err}");
    }
}

/// Signals in the first milliseconds, while the core library is loaded: the process ends by them (the first
/// version failed in half a prelude, with a NoMethodError and the status 1).
#[test]
fn signals_at_the_start() {
    use std::os::unix::process::ExitStatusExt;
    for (name, n) in [("-TERM", 15), ("-HUP", 1), ("-USR1", 10), ("-INT", 2)] {
        for i in 0..60u64 {
            let mut child = Command::new("env").args(["--default-signal", env!("CARGO_BIN_EXE_garuby"), "-e", "while true; end"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
            std::thread::sleep(Duration::from_micros(1000 + 250 * i));
            Command::new("kill").args([name, &child.id().to_string()]).status().unwrap();
            let start = Instant::now();
            let status = loop {
                if let Some(s) = child.try_wait().unwrap() {
                    break s;
                }
                if start.elapsed() > Duration::from_secs(20) {
                    child.kill().unwrap();
                    child.wait().unwrap();
                    panic!("{name} after {} us was lost", 1000 + 250 * i);
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            assert_eq!(status.signal(), Some(n), "{name} after {} us: {status:?}", 1000 + 250 * i);
        }
    }
}

/// An IO of a socket: `close_write` ends that direction (shutdown(2)), or both sides wait; and a read first writes out what
/// the IO has in its buffer (koruby docs/io_design.md: streams of two directions).
#[test]
fn a_socket_has_two_directions() {
    use std::io::{Read, Write};
    let src = "io = IO.for_fd(0, 'r+'); io.write \"name?\\n\"; p io.gets; io.write 'q'; io.close_write; p io.read; p((io.write 'x' rescue $!.message)); io.close_read; p io.closed?";
    let (mut ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
    ours.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_garuby")).args(["-e", src]).stdin(std::os::fd::OwnedFd::from(theirs)).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut b = [0; 6];
    ours.read_exact(&mut b).expect("the question is in the buffer still");
    ours.write_all(b"me\n").unwrap();
    let mut rest = String::new();
    ours.read_to_string(&mut rest).expect("no end of the data came");
    ours.write_all(b"answer").unwrap();
    drop(ours);
    let out = child.wait_with_output().unwrap();
    assert_eq!((rest.as_str(), String::from_utf8_lossy(&out.stdout).as_ref()), ("q", "\"me\\n\"\n\"answer\"\n\"not opened for writing\"\ntrue\n"));
}

/// `| head -1`: a STDOUT that nobody reads ends the program as SIGPIPE does, without a word; a rescue still gets EPIPE.
#[test]
fn a_closed_stdout_ends_quietly() {
    use std::io::Read;
    use std::os::unix::process::ExitStatusExt;
    let run = |src: &str| {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_garuby")).args(["-e", src]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let mut b = [0; 6];
        let mut out = c.stdout.take().unwrap();
        out.read_exact(&mut b).unwrap();
        drop(out);
        let r = c.wait_with_output().unwrap();
        (r.status.signal(), r.status.code(), String::from_utf8_lossy(&r.stderr).to_string())
    };
    assert_eq!(run("50_000.times { |i| puts \"line#{i}\" }"), (Some(13), None, String::new()));
    let src = "begin; 50_000.times { |i| puts \"line#{i}\" }; rescue Errno::EPIPE; $stderr.puts $!.message; exit 7; end";
    assert_eq!(run(src), (None, Some(7), "Broken pipe @ rb_sys_fail_on_write - <STDOUT>\n".to_string()));
}

/// The status of `system` is the child's, also when a handler of SIGCHLD waits for children.  (In CRuby the handler is now and
/// then first, and `system` says true: so this is no program of tests/rb.)
#[test]
fn system_waits_before_the_handlers() {
    let (out, err, ok) = garuby_env(&["-e", "trap('CHLD') { begin; Process.wait(-1, Process::WNOHANG); rescue Errno::ECHILD; end }; r = Array.new(30) { [system('exit 3'), $?.exitstatus] }; p r.uniq"], &[]);
    assert!(ok && out == "[[false, 3]]\n", "{out}{err}");
}
