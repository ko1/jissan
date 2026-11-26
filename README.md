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

A subset without heap objects, to try the design:

* Fixnum arithmetic and comparison, `nil` / `true` / `false`, Symbols
* local and global variables, constants, `||=` / `&&=`
* `if` / `unless` / `case` / `while` / `until` / `begin ... end while` / `break` / `next` /
  `&&` / `||` / `!` / `return`
* `def` with required and optional parameters, `def self.x`, method calls, `super`
* classes (reopening built-in ones too), modules and `include`
* blocks: `yield`, `block_given?`, captured variables, `break` / `next` / `return` in blocks,
  `it` and `_1`; `times`, `upto`, `downto`, `loop`, `tap`, `then`
* exceptions: `rescue` / `else` / `ensure` / `retry`, the built-in exception classes and
  subclasses of them; an uncaught exception prints its backtrace as CRuby does
* `puts` and `p`

Not yet: heap objects (String, Array, Hash, instances of user classes, ...) and therefore the
GC, Proc, Bignum, Float.  Exception objects are entries of a VM table for now, so the only
instances a user class can have are exceptions.  See [docs/todo.md](docs/todo.md).

The interpreter does not walk BASSAN: each function is lowered once to a linear code
(`src/code.rs`; `--dump-code` prints it).

`crates/garuby/vendor/prism` and `src/prism*.rs` are copied from astrust's saruby;
`tools/gen_prism_ast.rb` regenerates `src/prism_ast.rs` from `vendor/prism/config.yml`.
