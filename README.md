# JISSAN / BASSAN / garuby

A Ruby implementation on an SSA-based register VM, in Rust.  Design: [docs/design.md](docs/design.md).

Open issues: [docs/todo.md](docs/todo.md).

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
target/release/garuby --dump prog.rb       # the BASSAN code
target/release/garuby --dump-code prog.rb  # the linear code the interpreter runs
cargo test
```

## What runs

A small subset, to try the design: Fixnum arithmetic and comparison, `nil` / `true` / `false`,
local and global variables, constants, `if` / `unless` / `while` / `until` / `break` / `next` /
`&&` / `||` / `!` / `return`, `def` with required parameters, method calls without blocks,
`puts` and `p`, exceptions (`rescue` / `else` / `ensure` / `retry`), class definitions with
methods (reopening built-in classes too), blocks (`yield`, captured variables, `break` / `next` /
`return` in blocks, `it` and `_1`) and the iterators of Integer (`times`, `upto`, `downto`).

Not yet: heap objects (String, Array, instances of user classes, ...) and therefore the GC,
Proc, Bignum, Float.  Exception objects and classes are entries of VM tables for now, so the
only instances a user class can have are exceptions.

The interpreter does not walk BASSAN: each function is lowered once to a linear code
(`src/code.rs`; `--dump-code` prints it).

`crates/garuby/vendor/prism` and `src/prism*.rs` are copied from astrust's saruby;
`tools/gen_prism_ast.rb` regenerates `src/prism_ast.rs` from `vendor/prism/config.yml`.
