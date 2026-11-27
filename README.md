# JISSAN / BASSAN / garuby

A Ruby implementation on an SSA-based register VM, in Rust.  Design: [docs/design.md](docs/design.md).

Open issues: [docs/todo.md](docs/todo.md).

BASSAN instruction reference: [docs/bassan.html](docs/bassan.html), published at
https://claude.ai/artifact/AvPkGzbZbzpiRVoGPetK3T (republish it when instructions change).

| crate | what |
|---|---|
| `crates/bassan` | BASSAN, the SSA bytecode: functions, blocks with parameters, builder (variables to SSA), verifier, liveness, disassembler.  No `unsafe`. |
| `crates/garuby` | garuby: prism (C, vendored) -> AST -> BASSAN -> interpreter.  `unsafe` kept to a minimum (the prism FFI, `src/prism.rs`; any other is listed in `docs/unsafe.md`). |

```sh
cargo build --release
target/release/garuby prog.rb
target/release/garuby prog.rb a b        # ARGV == ["a", "b"] (everything after the script)
target/release/garuby -e 'p 1 + 2'
target/release/garuby --dump prog.rb       # the BASSAN code
target/release/garuby --dump-code prog.rb  # the linear code the interpreter runs
cargo test
```

## What runs

Each item below was run as a small program on garuby and on CRuby master, and the output matched.

* Fixnum arithmetic and comparison, `nil` / `true` / `false`, Symbols, local and global variables,
  constants, `||=` / `&&=`
* `if` / `unless` / `case` / `while` / `until` / `begin ... end while` / `break` / `next` /
  `&&` / `||` / `!` / `return`
* `def` with required, optional, `*rest` and keyword parameters, `def self.x`, `def obj.x`,
  `class << self`, method calls, splat arguments, `super`
* classes (reopening built-in ones too), instances with instance variables and `attr_*`,
  inheritance, modules and `include`, constants in classes and modules (`A::B`)
* blocks: `yield`, `block_given?`, captured variables, `break` / `next` / `return` in blocks,
  `it` and `_1`; `times`, `upto`, `downto`, `loop`, `tap`, `then`
* Proc and lambda (`proc`, `lambda`, `->`; `call`, `.()`, `[]`), closures over local variables
* heap objects: String (`+`, `*`, `==`, `length`, interpolation), Array, Range, Hash (literals,
  `[]` / `[]=`, `each`, `fetch`, `Hash.new { }`); `map` / `select` / `inject` / `join` and the
  like; multiple assignment (`a, b = b, a`, `x, *y = ...`)
* a precise copying GC (also with `GARUBY_GC_STRESS`; `GARUBY_GC_STATS=1` prints the counts)
* exceptions: `raise "msg"`, `e.message`, `rescue` / `else` / `ensure` / `retry`, the built-in
  exception classes and subclasses of them; an uncaught exception prints its backtrace as CRuby does
* `puts` and `p`

Not yet (each fails with a "not supported yet" or NoMethodError): Float, Bignum, Regexp, `alias`,
`undef`, `extend`, `private`, `defined?`, `&.`, `__FILE__`, class variables, `define_method`,
`singleton_class`, `Method`, `e.backtrace`, enumerators without a block (`each_with_index.map`),
`case ... in`, `when *list`, required parameters after `*rest`, nested multiple assignment.
See [docs/todo.md](docs/todo.md) and [docs/coverage.md](docs/coverage.md).

The interpreter does not walk BASSAN: each function is lowered once to a linear code
(`src/code.rs`; `--dump-code` prints it).

`crates/garuby/vendor/prism` and `src/prism*.rs` are copied from astrust's saruby;
`tools/gen_prism_ast.rb` regenerates `src/prism_ast.rs` from `vendor/prism/config.yml`.
