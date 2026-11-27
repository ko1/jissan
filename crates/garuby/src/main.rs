use garuby::{compile, prism, vm};
use std::process::exit;

const USAGE: &str = "usage: garuby [--dump | --dump-code] (FILE | -e SOURCE)\n  --dump       print the BASSAN code instead of running it\n  --dump-code  print the linear code the interpreter runs";

fn main() {
    let (mut dump, mut dump_code, mut source) = (false, false, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--dump" => dump = true,
            "--dump-code" => dump_code = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            "-e" => {
                let Some(src) = args.next() else { die(USAGE) };
                source = Some(("-e".to_string(), src.into_bytes()));
            }
            file => match std::fs::read(file) {
                Ok(src) => source = Some((file.to_string(), src)),
                Err(e) => die(&format!("garuby: {file}: {e}")),
            },
        }
    }
    let Some((file, src)) = source else { die(USAGE) };

    let opts = prism::ParseOpts { filepath: file.as_bytes(), line: 1, scopes: vec![], main_script: true, frozen_string_literal: 0, encoding: b"" };
    let pr = prism::parse(&src, &opts);
    if let Some(e) = pr.errors.first() {
        die(&format!("{file}:{}: {} (SyntaxError)", pr.line_of(e.loc.start), e.msg));
    }
    let prelude_opts = prism::ParseOpts { filepath: b"<internal:prelude>", line: 1, scopes: vec![], main_script: false, frozen_string_literal: 0, encoding: b"" };
    let prelude = prism::parse(include_bytes!("prelude.rb"), &prelude_opts);
    if let Some(e) = prelude.errors.first() {
        panic!("<internal:prelude>:{}: {}", prelude.line_of(e.loc.start), e.msg);
    }
    let prog = match compile::compile(&prelude, &pr, &file) {
        Ok(p) => p,
        Err((compile::PRELUDE, e)) => panic!("<internal:prelude>:{}: {}", e.line, e.msg),
        Err((_, e)) => die(&format!("{file}:{}: {}", e.line, e.msg)),
    };
    if dump {
        print!("{prog}");
    }
    if dump_code {
        for (i, code) in prog.codes.iter().enumerate() {
            println!("; func{i}\n{code}");
        }
        for (i, d) in prog.class_defs.iter().enumerate() {
            let under = d.under.map(|u| format!(" under v{u}")).unwrap_or_default();
            println!("; class_def{i}: {} :{}, func{}{under}", if d.module { "module" } else { "class" }, d.name.name(), d.body.0);
        }
        for (i, s) in prog.sites.iter().enumerate() {
            println!("; site{i}: :{}, {} arguments{}", s.mid.name(), s.args.len, if s.vcall { ", vcall" } else { "" });
        }
    }
    if dump || dump_code {
        return;
    }
    // A Ruby call from Ruby takes no native stack (docs/frames.md), but Rust calling Ruby (a
    // builtin's block, `to_s` in an interpolation, ...) nests the interpreter: up to MAX_FRAMES
    // deep, about 14 MB in a release build and 148 MB in a debug one (measured 2026-11-27).  The
    // thread's stack is sized for that; the interpreter raises SystemStackError NATIVE_MARGIN
    // before its end, for what a builtin uses past the check.
    const STACK_BYTES: usize = 256 << 20;
    const NATIVE_MARGIN: usize = 32 << 20;
    let file_name = file.clone();
    let run = move || {
        let out = Box::new(std::io::BufWriter::new(std::io::stdout()));
        let mut vm = vm::Vm::new(&prog, out);
        vm.set_native_limit(STACK_BYTES - NATIVE_MARGIN);
        let r = vm.run_main(&file_name);
        if std::env::var("GARUBY_GC_STATS").is_ok_and(|v| v == "1") {
            let s = vm.gc_stats();
            eprintln!("gc: {} collections, {} bytes allocated, {} bytes live after the last one, {} objects at the end", s.collections, s.total_bytes, s.live_bytes, vm.heap_len());
        }
        r
    };
    let r = std::thread::Builder::new().stack_size(STACK_BYTES).spawn(run).unwrap().join().unwrap();
    if let Err(e) = r {
        // As CRuby prints it: the innermost frame with the message, then the callers, the
        // middle of a long backtrace left out.
        let first = e.backtrace.first().cloned().unwrap_or_else(|| file.clone());
        let mut out = if e.msg.is_empty() && e.class == "RuntimeError" { format!("{first}: unhandled exception") } else { format!("{first}: {} ({})", e.msg, e.class) };
        let rest = e.backtrace.get(1..).unwrap_or(&[]);
        let (head, tail) = if rest.len() > 12 { (&rest[..8], &rest[rest.len() - 4..]) } else { (rest, &rest[..0]) };
        for b in head {
            out += &format!("\n\tfrom {b}");
        }
        if !tail.is_empty() {
            out += &format!("\n\t ... {} levels...", rest.len() - 12);
            for b in tail {
                out += &format!("\n\tfrom {b}");
            }
        }
        die(&out);
    }
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    exit(1)
}
