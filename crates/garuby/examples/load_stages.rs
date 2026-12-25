//! What reading a source file costs, by stage (docs/lazy-compile.md): `load_stages STAGE LIST`, where LIST has a path a
//! line, does the stages up to STAGE for each file.  The cost of a stage is the difference of `perf stat -e
//! instructions:u` between it and the one before.  `dump` prints all the code: a change of the compiler that is only for
//! speed leaves it the same.
use garuby::compile::{CompileState, compile_unit};
use garuby::prism::{ParseOpts, read_serialized, serialize};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, stage, list] = &args[..] else { panic!("usage: load_stages (read|parse|ast|compile|dump) LIST") };
    let order = ["read", "parse", "ast", "compile", "dump"];
    let stage = order.iter().position(|s| s == stage).expect("no such stage");
    let list = std::fs::read_to_string(list).unwrap();
    std::thread::Builder::new().stack_size(256 << 20).spawn(move || run(stage, &list)).unwrap().join().unwrap();
}

fn run(stage: usize, list: &str) {
    let mut st = CompileState::new(true);
    st.eager |= stage == 4;
    let (mut source, mut bytes, mut lines, mut files) = (0, 0, 0, 0);
    for (i, path) in list.lines().enumerate() {
        let src = std::fs::read(path).unwrap();
        source += src.len();
        files += 1;
        if stage == 0 {
            continue;
        }
        let opts = ParseOpts { filepath: path.as_bytes(), line: 1, scopes: vec![], main_script: false, frozen_string_literal: 0, encoding: b"" };
        let b = serialize(&src, &opts);
        bytes += b.len();
        if stage == 1 {
            continue;
        }
        let pr = read_serialized(b, (!st.eager).then_some(&src));
        lines += pr.line_offsets.len();
        if stage >= 3 {
            // (file 0 is the prelude's number, whose compilation leaves things out)
            let u = compile_unit(&mut st, pr, i as u32 + 2, path, "<top>").unwrap_or_else(|e| panic!("{path}:{}: {}", e.line, e.msg));
            if stage == 4 {
                print!("{u}");
                u.codes.iter().for_each(|c| println!("{c}{:?}", c.handlers));
            }
            std::mem::forget(u);
        }
    }
    println!("{files} files, {source} bytes of source, {bytes} serialized, {lines} lines");
}
