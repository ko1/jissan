# JISSAN / BASSAN / garuby

A Ruby implementation on an SSA-based register VM, in Rust.  Design: [docs/design.md](docs/design.md)
(most documents under `docs/` are in Japanese).

Open issues: [docs/todo.md](docs/todo.md).  Done: [docs/done.md](docs/done.md).

BASSAN instruction reference: [docs/bassan.html](docs/bassan.html), published at
https://claude.ai/artifact/AvPkGzbZbzpiRVoGPetK3T (republish it when instructions change).

| crate | what |
|---|---|
| `crates/bassan` | BASSAN, the SSA bytecode: functions, blocks with parameters, builder (variables to SSA), verifier, liveness, disassembler.  `#![forbid(unsafe_code)]`. |
| `crates/garuby` | garuby: prism (C, vendored) -> AST -> BASSAN -> interpreter.  `unsafe` kept to a minimum and catalogued in [docs/unsafe.md](docs/unsafe.md): the prism FFI (`src/prism.rs`) and the Fiber machine stacks (`src/fiber_os.rs`); every other module is `#![deny(unsafe_code)]`. |

```sh
cargo build --release
target/release/garuby prog.rb
target/release/garuby prog.rb a b        # ARGV == ["a", "b"] (everything after the script)
target/release/garuby -e 'p 1 + 2'
target/release/garuby --dump prog.rb       # the BASSAN code
target/release/garuby --dump-code prog.rb  # the linear code the interpreter runs
cargo test                                 # also runs crates/garuby/tests/rb/*.rb without opt_* and under GC stress
```

Linux x86-64 only for now (Fiber switches machine stacks with x86-64 assembly).

## What runs

Each item below was run as a small program on garuby and on CRuby master (2026-12-01), and the output matched.

* Fixnum arithmetic and comparison, a minimal Float (arithmetic, comparison, `round`, `to_s`,
  `Float::INFINITY`, Float-ended Ranges), `nil` / `true` / `false`, Symbols, local / global /
  instance / class variables, constants, `||=` / `&&=`
* `if` / `unless` / `case` / `case ... in` (pattern matching) / `while` / `until` / `break` / `next` /
  `return`, flip-flops, `&.`, `defined?`, `__method__`, `BEGIN { }`
* `def` with every parameter kind (optional, `*rest`, required after `*rest`, keywords, `**opts`,
  `**nil`, `&b`, `...` forwarding, destructuring), `def self.x`, `def obj.x`, `class << x`,
  `define_method`, `alias` / `alias_method` / `undef`, `private` / `public` / `private_constant`,
  `method_missing` / `respond_to_missing?`, `super` (also bare `super` in blocks)
* classes (reopening built-in ones too), modules, `include`, `A::B`, `Module.nesting`, `Struct`, `Data`
* blocks, Proc and lambda (`proc`, `lambda`, `->`, `.()`, `parameters`, `arity`), `it` and `_1`,
  enumerators without a block (`each_with_index.map`, `each_slice`, `lazy`)
* multiple assignment, nested and with splats
* String, Array, Hash, Range, Set and the common methods on them; `sub` / `gsub` with a Regexp
  (a stand-in Regexp: see below)
* exceptions: `raise`, `rescue` (also `rescue => @iv` and other targets) / `else` / `ensure` /
  `retry`, the built-in exception classes; an uncaught exception prints its backtrace as CRuby does
* Fiber (`resume` / `Fiber.yield`; each Fiber has its own machine stack, so Rust builtins that call
  back into Ruby can be suspended)
* `puts`, `p`, `$stdout` / `$stderr` (minimal), `ENV`, `ARGV`, `require` / `require_relative` of files
* a precise moving GC (`GARUBY_GC_STRESS=1` collects at every allocation; `GARUBY_GC_STATS=1` prints counts)
* [Optcarrot](https://github.com/mame/optcarrot) runs unmodified (`--benchmark -f 180`, checksum 59662)

Not yet (each fails with "not supported yet", NoMethodError, NameError or NotImplementedError):
`eval` of a String, `catch` / `throw`, `at_exit` / `END`, Bignum, Rational and Complex literals,
Encoding (`encoding`, `force_encoding`, `encode`), `frozen?`, refinements, `String#[]` with a
Regexp, backquotes, Thread, Time, Marshal, ObjectSpace, and most of the standard library
(`stringio`, `tmpdir`, ...).  The Regexp is a stand-in until a real engine is shared with
[ASTrust](docs/design.md).  See [docs/todo.md](docs/todo.md) and [docs/coverage.md](docs/coverage.md).

## Status (2026-12-01, master 1315658)

* [rubyharness](docs/coverage.md) (differential tests against CRuby master): 805 of 2731 files
  run to the end (output equality checked separately); 59,414 matching output lines; 0 crashes,
  0 timeouts.  Under GC stress: 0 crashes, 4 timeouts.
* Wall time on an AMD Ryzen 9 8945HS, median of 10 runs (CRuby master interpreter in parentheses):
  fib(35) 0.943 s (0.631), tak 2.925 s (1.936), `while` loop 5e7 0.570 s (0.607), gcd 0.537 s (0.872);
  Optcarrot 15.5 fps (64.8).  No JIT yet.

## Internals

The interpreter does not walk BASSAN: each function is lowered once to a linear code
(`src/code.rs`; `--dump-code` prints it).  Ruby calls do not recurse on the Rust stack
(control frame stack, [docs/frames.md](docs/frames.md)).  GC: [docs/gc.md](docs/gc.md).

`crates/garuby/vendor/prism` and `src/prism*.rs` are copied from astrust's saruby;
`tools/gen_prism_ast.rb` regenerates `src/prism_ast.rs` from `vendor/prism/config.yml`.
