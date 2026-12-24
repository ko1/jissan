# JISSAN / BASSAN / garuby

garuby is a Ruby implementation in Rust: an interpreter on an SSA-based register bytecode, a
JIT compiler to x86-64 with a backend of its own, and a precise moving GC.

```
Ruby -> prism AST -> BASSAN (SSA bytecode) -> linear code      the interpreter
                          |
                          v
                     KASSAN (guards, typed ops, snapshots)      the optimizer works here
                          |
                          v
                     TOSSAN (machine-level SSA) -> x86-64       with --jit
```

| crate | what |
|---|---|
| `crates/bassan` | BASSAN, the SSA bytecode: functions, blocks with parameters, builder (variables to SSA), verifier, liveness, disassembler.  `#![forbid(unsafe_code)]`. |
| `crates/jissan` | The JIT's backend: TOSSAN, its verifier, the linear-scan register allocator, the x86-64 assembler, code memory and patching.  Knows nothing of Ruby. |
| `crates/garuby` | Ruby: prism (C, vendored) -> AST -> BASSAN, the interpreter, the heap and collector, the builtins, and the JIT's front half (`src/jit/`: BASSAN -> KASSAN, the passes, the lowering to TOSSAN). |

`unsafe` is kept to a minimum: it is confined to five modules (the prism FFI, the Fibers'
machine stacks, the heap, the JIT's entry points, code memory), each use is catalogued in
[docs/unsafe.md](docs/unsafe.md), and every other module is `#![deny(unsafe_code)]`.

## Use

```sh
cargo build --release
target/release/garuby prog.rb a b          # ARGV == ["a", "b"]
target/release/garuby --jit prog.rb        # the JIT is off unless asked for (also GARUBY_JIT=1)
target/release/garuby -e 'p 1 + 2'
target/release/garuby --dump prog.rb       # the BASSAN code
target/release/garuby --dump-code prog.rb  # the linear code the interpreter runs
target/release/garuby --jit --jit-dump=kassan,tossan,asm prog.rb   # what the JIT makes (to stderr)
GARUBY_JIT_STATS=1 target/release/garuby --jit prog.rb             # what it compiled, and its exits
```

`garuby --help` lists the other options.  Linux x86-64 only: the JIT's emitter and the Fibers'
stack switch are x86-64 (arm64 is planned, docs/jit.md 6).

## Speed

Wall time of the whole process in seconds (startup and compilation included; Optcarrot in
frames per second, higher is better).  Median of 5 runs on an AMD Ryzen 9 8945HS, 2026-12-24,
garuby ea1eb91, CRuby 4.1.0dev 97ba7325bc, monoruby 3ddbd0275d5c.  Every run's output was
compared with CRuby's.

| bench | garuby | garuby --jit | CRuby | YJIT | ZJIT | monoruby |
|---|---:|---:|---:|---:|---:|---:|
| Optcarrot (fps) | 75.5 | 670.2 | 60.7 | 305.5 | 348.6 | 1334.5 |
| fib | 0.522 | 0.050 | 0.620 | 0.087 | 0.086 | 0.107 |
| tak | 1.599 | 0.188 | 1.994 | 0.258 | 0.259 | 0.368 |
| loop | 0.279 | 0.032 | 0.524 | 0.531 | 0.503 | 0.051 |
| gcd | 0.446 | 0.112 | 0.727 | 0.253 | 0.278 | 0.149 |
| nbody | 0.629 | 0.062 | 0.821 | 0.217 | 0.199 | 0.090 |
| mandelbrot | 0.359 | 0.019 | 0.771 | 0.235 | 0.265 | 0.045 |
| binary_trees | 0.381 | 0.045 | 0.267 | 0.087 | 0.070 | 0.069 |
| alloc_small | 0.559 | 0.487 | 0.507 | 0.396 | 0.321 | 0.308 |
| blocks | 0.161 | 0.037 | 0.201 | 0.099 | 0.099 | 0.052 |
| yield | 0.240 | 0.012 | 0.298 | 0.055 | 0.046 | 0.045 |
| inline_getter | 0.304 | 0.021 | 0.436 | 0.067 | 0.063 | 0.043 |
| inline_arith | 0.496 | 0.026 | 0.677 | 0.182 | 0.178 | 0.068 |

These are the thirteen programs the work was aimed at, not a sample of Ruby programs.  With
`--jit` garuby is slower than YJIT and ZJIT on alloc_small, and slower than monoruby on
Optcarrot and alloc_small.  The numbers are from before garuby looked for
interrupts (signals), which CRuby and its JITs do at loop ends and returns.  It does since 2026-12-24
([docs/interrupts.md](docs/interrupts.md)): two instructions more for each turn of a loop in machine code
(instructions: loop +18 %, gcd +12 %, yield and mandelbrot +6 to 7 %, Optcarrot below +1 %), none in the interpreter's
loops and calls.  There are still no threads.  Without `--jit`, garuby is slower than CRuby's interpreter on
binary_trees and alloc_small.  Method, spread and raw output:
`~/ruby/src/trials/2026-12-24-garuby-jit-blocks-sp4/`.

## The JIT, by level

A method, a block or a running loop is compiled after 30 calls or turns.  What is done where
(every item with its effect, and what may come next: [docs/optimizations.md](docs/optimizations.md)):

* **BASSAN -> KASSAN** (`jit/build.rs`, `osr.rs`): typed operations and call targets from what
  the interpreter saw, checks moved before loops, a loop entered while it runs (OSR), values of
  constants, `case` / `when` compared in place, builtins such as `Math.sqrt` as instructions
* **on KASSAN** (`jit/opt/`): type propagation, redundant redefinition checks, constant folding,
  dead code, Floats kept out of their boxes (also around loops), small methods inlined into
  their callers, and `yield`, `times`, `each` and `map` with their blocks
* **KASSAN -> TOSSAN** (`jit/lower.rs`): instance variables, Array elements, captured variables
  and allocation in line; native calls of methods, blocks (`yield`) and `send(:name)`;
  redefinition checks as patch points
* **TOSSAN -> x86-64** (`crates/jissan`): linear-scan register allocation, rare paths out of line
* **at run time**: a call writes one word of its control frame; a failed check writes the values
  back to the interpreter's registers and the interpreter goes on from there; a function that
  fails too often is compiled again with the types seen

## The collector

Precise and moving: Cheney's copying collector on two semispaces.  A reference is the object's
address; allocation advances a pointer, and a collection runs where the space ends.  It is not
generational.  Machine code keeps every value that lives across a call in the interpreter's
registers, so the collector looks at one place and needs no stack maps.  [docs/gc.md](docs/gc.md)

## What runs

Checked by [rubyharness](docs/coverage.md) (differential tests against CRuby master): 440,072
output lines match and 485,924 do not (2026-12-23, 3,357 files, no crash, 3 timeouts).  A file
that stops at something missing loses all its later lines, so the second number is mostly what
is listed below.

* The language: every parameter kind, blocks, Proc and lambda, pattern matching, `eval` of
  Strings and `Binding`, exceptions, `catch` / `throw`, `method_missing`, `prepend`, `super`,
  singleton classes, `at_exit` / `END`, backtraces as CRuby prints them
* Integer (with Bignum), Float, Rational, Complex, `Math`, String, Symbol, Array, Hash, Range,
  Set, Struct, Data, Comparable, Enumerable, Enumerator (external and lazy), Fiber, Random,
  Time (part), File and Dir (part), backquotes, `pack` / `unpack`
* `require` of files, and pure-Ruby parts of the standard library (`stringio`, `tmpdir`,
  `optparse`, ...)
* [Optcarrot](https://github.com/mame/optcarrot) unmodified (checksum 59662)

Not there: encodings other than UTF-8 per String (`force_encoding`, `encode`), refinements,
Thread (beyond a stub), Ractor, Marshal, `ObjectSpace.each_object`, `TracePoint`, `autoload`, C
extensions (so `json`, `date`, `ripper`, ...).  The Regexp engine is a stand-in (no look-behind,
for one).  Builtins are added only as needed; what is known to be missing or different is in
[docs/todo.md](docs/todo.md).

## Tests

```sh
cargo test                  # unit tests, and crates/garuby/tests/rb/*.rb in every mode: plain, without
                            # opt_*, GC stress, a small heap, JIT, JIT with GC stress / exit stress
make test                   # rubyharness against CRuby master (CAT=array narrows; JIT=1, STRESS=1)
ruby tools/jitfuzz/run.rb   # random programs: CRuby, the interpreter and the JIT's modes must agree
ruby tools/gc_audit.rb --check   # places where a heap value may be held across a collection
```

tools/gate.sh runs these in stages (quick, jit, gc, full), against an older binary if one is given;
tools/upstream/run.rb runs ruby/spec and CRuby's bootstraptest, which are not part of the gates yet.
What each test guards, what to run for which change, and what nothing guards: [docs/tests.md](docs/tests.md).

Switches that make rare paths common: `GARUBY_GC_STRESS=1` (collect at every allocation),
`GARUBY_JIT_THRESHOLD=1`, `GARUBY_JIT_EXIT_STRESS=N` (take every N-th side exit),
`GARUBY_NO_OPT=1`.  The rest: docs/gc.md, docs/jit.md 4.7, tools/jitfuzz/README.md.

## Documents

| | |
|---|---|
| [design.md](docs/design.md) | the design as a whole, and what was decided since (Japanese) |
| [current_goals.md](docs/current_goals.md), [todo.md](docs/todo.md), [done.md](docs/done.md) | what comes next, open issues, finished work (Japanese) |
| [bassan.html](docs/bassan.html) | the BASSAN instructions (also at https://claude.ai/artifact/AvPkGzbZbzpiRVoGPetK3T: update it when they change) |
| [frames.md](docs/frames.md), [ivar.md](docs/ivar.md), [eval.md](docs/eval.md), [require.md](docs/require.md) | the interpreter: control frames and Fibers, shapes and inline caches, `eval` and Binding, `require` |
| [gc.md](docs/gc.md), [heap2.md](docs/heap2.md) | the heap and the collector as they are; how the layout was chosen |
| [jit.md](docs/jit.md), [jit-opt.md](docs/jit-opt.md), [jit-inline.md](docs/jit-inline.md) | the JIT: design and as built; the optimizer; the design of inlining |
| [optimizations.md](docs/optimizations.md) | the JIT's optimizations by level, with their effect, and the candidates (Japanese) |
| [jit-survey.md](docs/jit-survey.md) | other JITs, and what to take from them |
| [unsafe.md](docs/unsafe.md) | every `unsafe`, why, and the alternative |
| [tests.md](docs/tests.md), [bug-ledger.md](docs/bug-ledger.md) | the tests: what each guards, what to run when, what is not guarded; the bugs found and by what (Japanese) |
| [coverage.md](docs/coverage.md) | how far rubyharness runs |
| [float.md](docs/float.md), [bignum.md](docs/bignum.md), [frozen.md](docs/frozen.md), [enumerator.md](docs/enumerator.md) | single topics |

## Names

JISSAN: JIT Interpreter with Static Single Assignment and Native compilation, the framework.
BASSAN: Bytecode As Static Single Assignment Notation.  KASSAN: Knowledge-Annotated Static
Single Assignment Notation.  TOSSAN: Target-Oriented Static Single Assignment Notation.
garuby: Grand Ancestor Ruby.

`crates/garuby/vendor/prism` and `src/prism*.rs` are copied from ASTrust's saruby;
`tools/gen_prism_ast.rb` regenerates `src/prism_ast.rs` from `vendor/prism/config.yml`.
