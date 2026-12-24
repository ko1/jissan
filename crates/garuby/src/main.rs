use garuby::{compile, prism, vm};
use std::os::unix::ffi::OsStringExt;
use std::process::exit;

/// The buffered stdout.  A write to a closed pipe ends the process (CRuby raises Errno::EPIPE there; the
/// builtins ignore write errors, so `loop { puts }` would spin for ever once its reader is gone).
struct Stdout(std::io::BufWriter<std::io::Stdout>);

impl std::io::Write for Stdout {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.write(b).inspect_err(epipe) }
    fn flush(&mut self) -> std::io::Result<()> { self.0.flush().inspect_err(epipe) }
}

fn epipe(e: &std::io::Error) {
    if e.kind() == std::io::ErrorKind::BrokenPipe {
        std::process::exit(1);
    }
}

const USAGE: &str = "usage: garuby [--dump | --dump-code] [--no-opt] [--jit] [-I DIR]... [-r LIB]... (FILE | -e SOURCE) [ARGUMENT...]\n  -I DIR       put DIR before the others in $LOAD_PATH (as CRuby: -IDIR too, several in order)\n  -r LIB       require LIB before the script (as CRuby: -rLIB too, several in order)\n  --dump       print the BASSAN code instead of running it\n  --dump-code  print the linear code the interpreter runs\n  --no-opt     compile without the opt_* instructions: their sends instead (also GARUBY_NO_OPT=1)\n  --jit        compile the functions called often to machine code (also GARUBY_JIT=1)\n  --jit-threshold=N  the calls, or loop turns, before a function is compiled (default 30; also GARUBY_JIT_THRESHOLD=N); only with --jit\n  --jit-code-size=N  MiB of machine code (default 64); --jit-dump=kassan,tossan,asm  print what is compiled (to stderr)\n  GARUBY_JIT_STATS=1 (2: all counters) reports at the end; GARUBY_JIT_EXIT_STRESS=N takes every N-th side exit\n  GARUBY_JIT_EXIT_LIMIT=N  a side exit taken N times: its function is compiled again (default 100, twice that each time, 3 times in all; 0: never)\n  GARUBY_JIT_HEAP=0  heap reads and writes by helpers, not in line (docs/jit.md 5.14)";

fn main() {
    let (mut dump, mut dump_code, mut source) = (false, false, None);
    let mut opt = !std::env::var("GARUBY_NO_OPT").is_ok_and(|v| v == "1");
    let mut jit = garuby::jit::Options::from_env().unwrap_or_else(|e| die(&format!("garuby: {e}")));
    // As CRuby: the options end at the script's path (or, with -e, at the first argument that is
    // not an option); what follows is ARGV.  `--` ends the options too.
    let mut args = std::env::args_os().skip(1);
    let mut script_args: Vec<Vec<u8>> = Vec::new();
    let mut options_done = false;
    let mut includes: Vec<String> = Vec::new();
    let mut requires: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        let text = if options_done { None } else { arg.to_str() };
        match text {
            Some("--dump") => dump = true,
            Some("--dump-code") => dump_code = true,
            Some("--no-opt") => opt = false,
            Some("-v" | "--version") => {
                println!("{}", garuby::builtins::ruby_description());
                return;
            }
            Some("-h" | "--help") => {
                println!("{USAGE}");
                return;
            }
            Some("-e") => {
                let Some(src) = args.next().and_then(|s| s.into_string().ok()) else { die(USAGE) };
                source = Some(("-e".to_string(), src.into_bytes()));
            }
            Some("-I") => {
                let Some(dir) = args.next().and_then(|s| s.into_string().ok()) else { die(USAGE) };
                includes.push(dir);
            }
            Some(a) if a.starts_with("-I") => includes.push(a[2..].to_string()),
            Some("-r") => {
                let Some(lib) = args.next().and_then(|s| s.into_string().ok()) else { die(USAGE) };
                requires.push(lib);
            }
            Some(a) if a.starts_with("-r") => requires.push(a[2..].to_string()),
            Some("--") => options_done = true,
            Some(a) if a.starts_with("--jit") && let Some(r) = jit.arg(a) => r.unwrap_or_else(|e| die(&format!("garuby: {e}\n{USAGE}"))),
            _ => {
                if source.is_none() {
                    let Some(file) = arg.to_str() else { die("garuby: the script's path is not UTF-8") };
                    match std::fs::read(file) {
                        Ok(src) => source = Some((file.to_string(), src)),
                        Err(e) => die(&format!("garuby: {file}: {e}")),
                    }
                } else {
                    script_args.push(arg.into_vec());
                }
                script_args.extend(args.by_ref().map(|a| a.into_vec()));
            }
        }
    }
    let Some((file, src)) = source else { die(USAGE) };

    // A Ruby call from Ruby takes no native stack (docs/frames.md), but Rust calling Ruby (a
    // builtin's block, `to_s` in an interpolation, ...) nests the interpreter: up to MAX_FRAMES
    // deep, about 14 MB in a release build and 148 MB in a debug one (measured 2026-11-27).  The
    // thread's stack is sized for that; the interpreter raises SystemStackError NATIVE_MARGIN
    // before its end, for what a builtin uses past the check.
    const STACK_BYTES: usize = 256 << 20;
    const NATIVE_MARGIN: usize = 32 << 20;
    // The heap's settings; the heap itself is made on the interpreter's thread (docs/heap2.md 6.5.4).
    let heap_cfg = garuby::heap::Config::from_env().unwrap_or_else(|e| die(&e));
    garuby::heap::init_checks(&heap_cfg);
    if let Some(b) = garuby::heap::stress_banner(&heap_cfg).filter(|_| std::env::var_os(garuby::heap::config::QUIET).is_none()) {
        eprintln!("{b}");
    }
    let file_name = file.clone();
    // On the thread of the large stack: the parse and the compilation too (and those of `require`).
    let run = move || {
        let file = file_name;
        let opts = prism::ParseOpts { filepath: file.as_bytes(), line: 1, scopes: vec![], main_script: true, frozen_string_literal: 0, encoding: b"" };
        let pr = prism::parse(&src, &opts);
        if let Some(e) = pr.errors.first() {
            die(&format!("{file}:{}: {} (SyntaxError)", pr.line_of(e.loc.start), e.msg));
        }
        let prelude_opts = prism::ParseOpts { filepath: b"<internal:prelude>", line: 1, scopes: vec![], main_script: false, frozen_string_literal: 0, encoding: b"" };
        let prelude_pr = prism::parse(include_bytes!("prelude.rb"), &prelude_opts);
        if let Some(e) = prelude_pr.errors.first() {
            panic!("<internal:prelude>:{}: {}", prelude_pr.line_of(e.loc.start), e.msg);
        }
        let mut st = compile::CompileState::new(opt);
        st.jit = jit.on;
        let prelude = match compile::compile_unit(&mut st, &prelude_pr, compile::PRELUDE, "<internal:prelude>", "<main>") {
            Ok(u) => u,
            Err(e) => panic!("<internal:prelude>:{}: {}", e.line, e.msg),
        };
        let script = match compile::compile_unit(&mut st, &pr, compile::SCRIPT, &file, "<main>") {
            Ok(u) => u,
            Err(e) => die(&format!("{file}:{}: {}", e.line, e.msg)),
        };
        // The code lives as long as the process (docs/require.md 1.6): nothing frees it at the end.
        let units: [&'static compile::Unit; 2] = [Box::leak(Box::new(prelude)), Box::leak(Box::new(script))];
        if dump {
            print!("{}", units[1]);
        }
        if dump_code {
            for u in units {
                for (i, code) in u.codes.iter().enumerate() {
                    println!("; func{}\n{code}", u.first_func as usize + i);
                }
            }
            for u in units {
                for (i, d) in u.class_defs.iter().enumerate() {
                    let under = d.under.map(|u| format!(" under v{u}")).unwrap_or_default();
                    println!("; class_def{}: {} :{}, func{}{under}", u.first_class_def as usize + i, if d.module { "module" } else { "class" }, d.name.name(), d.body.0);
                }
            }
            for u in units {
                for (i, s) in u.sites.iter().enumerate() {
                    println!("; site{}: :{}, {} arguments{}", u.first_site as usize + i, s.mid.name(), s.args.len, if s.vcall { ", vcall" } else { "" });
                }
            }
        }
        if dump || dump_code {
            return Ok(());
        }
        let out = Box::new(Stdout(std::io::BufWriter::new(std::io::stdout())));
        let mut vm = vm::Vm::new(st, out, heap_cfg);
        let jit_stats = jit.stats != 0;
        vm.set_jit(jit);
        for u in units {
            vm.add_unit(u);
        }
        vm.set_argv(&script_args);
        vm.set_includes(&includes);
        vm.set_requires(&requires);
        vm.set_native_limit(STACK_BYTES - NATIVE_MARGIN);
        let r = vm.run_main(&file);
        if std::env::var(garuby::heap::config::STATS).is_ok_and(|v| v == "1") {
            eprintln!("{}", vm.gc_stats_line());
        }
        if jit_stats {
            eprint!("{}", vm.jit_stats());
        }
        r.map(|_| ())
    };
    let r = std::thread::Builder::new().stack_size(STACK_BYTES).spawn(run).unwrap().join().unwrap();
    if let Err(e) = r {
        if let Some(code) = e.exit_status {
            exit(code);
        }
        let causes = e.causes.iter().map(|c| "\n".to_string() + &printed(c, &file));
        let out: String = std::iter::once(printed(&e, &file)).chain(causes).collect();
        die(&out);
    }
}

/// As CRuby prints it: the innermost frame with the message, then the callers, the middle of a
/// SystemStackError's long backtrace left out.
fn printed(e: &garuby::vm::Uncaught, file: &str) -> String {
    let first = e.backtrace.first().map_or(file, |s| s.as_str());
    let mut out = if e.msg.is_empty() && e.class == "RuntimeError" {
        format!("{first}: unhandled exception")
    } else {
        // CRuby puts "(Class)" after the first line of a multi-line message.
        let (line1, more) = e.msg.split_once('\n').unwrap_or((&e.msg, ""));
        let more = more.strip_suffix('\n').unwrap_or(more);
        if more.is_empty() { format!("{first}: {line1} ({})", e.class) } else { format!("{first}: {line1} ({})\n{more}", e.class) }
    };
    let rest = e.backtrace.get(1..).unwrap_or(&[]);
    let (head, tail) = if rest.len() > 12 && e.class == "SystemStackError" { (&rest[..8], &rest[rest.len() - 4..]) } else { (rest, &rest[..0]) };
    for b in head {
        out += &format!("\n\tfrom {b}");
    }
    if !tail.is_empty() {
        out += &format!("\n\t ... {} levels...", rest.len() - 12);
        for b in tail {
            out += &format!("\n\tfrom {b}");
        }
    }
    out
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    exit(1)
}
