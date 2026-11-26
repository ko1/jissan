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
    let prog = match compile::compile(&pr) {
        Ok(p) => p,
        Err(e) => die(&format!("{file}:{}: {}", e.line, e.msg)),
    };
    if dump {
        print!("{prog}");
    }
    if dump_code {
        for (i, code) in prog.codes.iter().enumerate() {
            println!("; func{i}\n{code}");
        }
        for (i, (name, body, module)) in prog.class_defs.iter().enumerate() {
            println!("; class_def{i}: {} :{}, func{}", if *module { "module" } else { "class" }, name.name(), body.0);
        }
        for (i, s) in prog.sites.iter().enumerate() {
            println!("; site{i}: :{}, {} arguments{}", s.mid.name(), s.args.len, if s.vcall { ", vcall" } else { "" });
        }
    }
    if dump || dump_code {
        return;
    }
    // One Ruby call is one native call of the interpreter, so MAX_DEPTH of them must fit in the
    // native stack: run on a thread with a large one.
    let run = move || {
        let out = Box::new(std::io::BufWriter::new(std::io::stdout()));
        vm::Vm::new(&prog, out).run_main()
    };
    let r = std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap();
    if let Err((class, msg)) = r {
        die(&format!("{file}: {} ({class})", if msg.is_empty() { "unhandled exception" } else { &msg }));
    }
}

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    exit(1)
}
