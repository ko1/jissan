# JISSAN / BASSAN / garuby

A Ruby implementation on an SSA-based register VM, in Rust.  Design: [docs/design.md](docs/design.md).

BASSAN instruction reference: [docs/bassan.html](docs/bassan.html), published at
https://claude.ai/artifact/AvPkGzbZbzpiRVoGPetK3T (republish it when instructions change).

| crate | what |
|---|---|
| `crates/bassan` | BASSAN, the SSA bytecode: functions, blocks with parameters, builder (variables to SSA), verifier, liveness, disassembler.  No `unsafe`. |
| `crates/garuby` | garuby: prism (C, vendored) -> AST -> BASSAN -> interpreter.  `unsafe` only in the prism FFI (`src/prism.rs`). |

```sh
cargo build --release
target/release/garuby prog.rb
target/release/garuby -e 'p 1 + 2'
target/release/garuby --dump prog.rb     # the BASSAN code
cargo test
```

## What runs

A small subset, to try the design: Fixnum arithmetic and comparison, `nil` / `true` / `false`,
local variables, `if` / `unless` / `while` / `until` / `break` / `next` / `&&` / `||` / `return`,
`def` with required parameters, method calls without blocks, `puts` and `p`, exceptions
(`rescue` / `else` / `ensure` / `retry`, the built-in exception classes).

Not yet: heap objects (String, Array, ...) and therefore the GC, class definitions, blocks,
Bignum, Float.  Exception objects and classes are entries of VM tables for now.  Anything unsupported is reported as `not supported yet: <prism node>`.

`crates/garuby/vendor/prism` and `src/prism*.rs` are copied from astrust's saruby;
`tools/gen_prism_ast.rb` regenerates `src/prism_ast.rs` from `vendor/prism/config.yml`.
