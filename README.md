# JISSAN / BASSAN / garuby

garuby is a Ruby implementation in Rust: an interpreter (OBVM) on a register bytecode made from an SSA form, a
JIT compiler to x86-64 with a backend of its own, and a precise moving GC.

```
Ruby -> prism AST -> BASSAN (SSA) -> OBASSAN (bytecode)        OBVM, the interpreter
                          |
                          v
                     KASSAN (guards, typed ops, snapshots)      the optimizer works here
                          |
                          v
                     TOSSAN (machine-level SSA) -> x86-64       with --jit
```

| crate | what |
|---|---|
| `crates/bassan` | BASSAN, the SSA form of a program: functions, blocks with parameters, builder (variables to SSA), verifier, liveness, disassembler.  `#![forbid(unsafe_code)]`. |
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
target/release/garuby --dump-code prog.rb  # OBASSAN, the bytecode the interpreter runs
target/release/garuby --jit --jit-dump=kassan,tossan,asm prog.rb   # what the JIT makes (to stderr)
GARUBY_JIT_STATS=1 target/release/garuby --jit prog.rb             # what it compiled, and its exits
```

`garuby --help` lists the other options.  Linux x86-64 only: the JIT's emitter and the Fibers'
stack switch are x86-64 (arm64 is planned, docs/jit.md 6).

## Speed

Wall time of the whole process in seconds (startup and compilation included; Optcarrot in
frames per second, higher is better).  Median of 5 runs on an AMD Ryzen 9 8945HS, 2026-12-24,
garuby ce1fe7c, CRuby 4.1.0dev 97ba7325bc, monoruby 3ddbd0275d5c.  Every run's output was
compared with CRuby's.

| bench | garuby | garuby --jit | CRuby | YJIT | ZJIT | monoruby |
|---|---:|---:|---:|---:|---:|---:|
| Optcarrot (fps) | 78.2 | 809.7 | 60.7 | 304.6 | 348.8 | 1346.2 |
| fib | 0.489 | 0.051 | 0.622 | 0.087 | 0.086 | 0.107 |
| tak | 1.560 | 0.188 | 2.003 | 0.259 | 0.260 | 0.352 |
| loop | 0.270 | 0.032 | 0.549 | 0.540 | 0.531 | 0.051 |
| gcd | 0.441 | 0.112 | 0.734 | 0.252 | 0.268 | 0.150 |
| nbody | 0.587 | 0.063 | 0.834 | 0.218 | 0.200 | 0.091 |
| mandelbrot | 0.359 | 0.020 | 0.771 | 0.241 | 0.264 | 0.046 |
| binary_trees | 0.361 | 0.045 | 0.263 | 0.087 | 0.071 | 0.070 |
| alloc_small | 0.286 | 0.183 | 0.509 | 0.387 | 0.317 | 0.309 |
| blocks | 0.159 | 0.037 | 0.202 | 0.100 | 0.100 | 0.052 |
| yield | 0.230 | 0.013 | 0.297 | 0.055 | 0.046 | 0.045 |
| inline_getter | 0.298 | 0.017 | 0.433 | 0.067 | 0.064 | 0.043 |
| inline_arith | 0.488 | 0.018 | 0.676 | 0.184 | 0.179 | 0.066 |

These are the thirteen programs the work was aimed at, not a sample of Ruby programs.  With
`--jit` garuby is slower than monoruby on Optcarrot only.  garuby does less than the others: it
has no threads.  The table is from before Strings had an encoding (in instructions: docs/encoding.md 7)
and from before it looked for interrupts
(signals; [docs/interrupts.md](docs/interrupts.md)), which costs, in cycles with
`--jit`, 0.1 % on Optcarrot, 9 % on yield, 3 % on inline_getter, 2 % on blocks and under 0.5 %
on the others (`~/ruby/src/trials/2026-12-24-garuby-interrupt-check/`); the rest is not measured.
Without `--jit`, garuby is slower than CRuby's interpreter on binary_trees.  Method,
spread and raw output:
`~/ruby/src/trials/2026-12-24-garuby-string-builtins/sp4/`.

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
  singleton classes, refinements, `autoload`, `at_exit` / `END`, backtraces as CRuby prints them
* Integer (with Bignum), Float, Rational, Complex, `Math`, String, Symbol, Array, Hash, Range,
  Set, Struct, Data, Comparable, Enumerable, Enumerator (external and lazy), Fiber, Random,
  Time (part), IO (files, pipes, `popen`, `select`, non-blocking reads: docs/io.md), File and Dir (`File::Stat`, `FileTest`, `Dir.glob`, `fnmatch`), backquotes, `pack` / `unpack`
* `require` of files, and pure-Ruby parts of the standard library (`stringio`, `tmpdir`,
  `optparse`, ...)
* [Optcarrot](https://github.com/mame/optcarrot) unmodified (checksum 59662)

Strings have an encoding ([docs/encoding.md](docs/encoding.md)): all of CRuby's by name, conversion
between UTF-8/16/32, US-ASCII, BINARY, ISO-8859-1 and Windows-1252 only.

Regular expressions are all of Onigmo's Ruby syntax, by an engine of our own ([docs/regexp.md](docs/regexp.md)).

Not there: `Encoding::Converter` and the other conversions (EUC-JP, Shift_JIS, ...),
Thread (beyond a stub), Ractor, Marshal, `ObjectSpace.each_object`, `TracePoint`, C
extensions but those built for garuby (docs/cext.md: `cext/build-ext.sh` has `json`, `racc`,
`digest`, `date`, `psych`, `openssl`, `bigdecimal`, `sqlite3` and the `escape`s so far).  Builtins are added only as needed; what is known to be missing or different is in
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
| [frames.md](docs/frames.md), [ivar.md](docs/ivar.md), [eval.md](docs/eval.md), [require.md](docs/require.md), [lazy-compile.md](docs/lazy-compile.md) | the interpreter: control frames and Fibers, shapes and inline caches, `eval` and Binding, `require`, methods compiled at their first call |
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
BASSAN: Block-Argument Static Single Assignment Notation.
OBASSAN: Ordered Bytecode Allocated from Static Single Assignment Notation.
OBVM: OBASSAN Virtual Machine, the interpreter.
KASSAN: Knowledge-Annotated Static Single Assignment Notation.
TOSSAN: Target-Oriented Static Single Assignment Notation.
garuby: Grand Ancestor Ruby.

`crates/garuby/vendor/prism` and `src/prism*.rs` are copied from ASTrust's saruby;
`tools/gen_prism_ast.rb` regenerates `src/prism_ast.rs` from `vendor/prism/config.yml`.
