# JISSAN / BASSAN / garuby

garuby is a Ruby implementation in Rust: an interpreter (OBVM) on a register bytecode made from an SSA form, a
JIT compiler to x86-64 with a backend of its own, and a precise moving GC.

Where it is (2026-12-26; in full: [docs/status.md](docs/status.md), Japanese):

* It runs most of the Ruby language, Threads and Fibers, CRuby's C extensions from their unchanged sources, and
  Optcarrot unmodified.  An unmodified railsbench runs in a branch, not in master yet.
* With `--jit` it is faster than YJIT and ZJIT on the programs it was tuned on.  On 42 other programs it is faster than
  YJIT on 24 and slower on 17, some of them by far (see Speed).
* It starts in 2 ms (CRuby: 21 ms).  It takes about twice CRuby's memory where many objects are live.
* It is an experiment, for Linux x86-64 only, developed against CRuby master.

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

`unsafe` is kept to a minimum: it is confined to a few modules (the prism FFI, the Fibers' machine
stacks, signals and timers, file descriptors, the heap, the JIT's entry points, code memory, the C API),
each use is catalogued in [docs/unsafe.md](docs/unsafe.md), and it is denied everywhere else.  There are no crates
of others in what is built (`cc` is used by the build).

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

The standard library is the one of an installed CRuby, which the build looks for: `GARUBY_REF_RUBY=/path/to/ruby cargo build
--release` (default: `~/ruby/install/master/bin/ruby`).  Without it garuby runs, with no standard library.  The parts of it that are C extensions (`json`, `date`, which
`yaml` needs, `openssl`, `socket`, ...) must be built for garuby first, from CRuby's sources:

```sh
export CRUBY_SRC=~/ruby/src/master                                     # a source tree of CRuby; for gems: GEMS=<dir of installed gems>
crates/garuby/cext/build-ext.sh /path/to/ext json date psych digest    # what it knows: racc json digest date psych escape
                                                                       # openssl bigdecimal sqlite3 etc zlib socket nokogiri
GARUBY_EXTDIR=/path/to/ext target/release/garuby -e 'require "json"; puts JSON.generate([1])'
```

## Speed

Wall time of the whole process in seconds (startup and compilation included; Optcarrot in
frames per second, higher is better).  Median of 5 runs on an AMD Ryzen 9 8945HS, 2026-12-26,
garuby 8772c90, CRuby 4.1.0dev fc64ea34e8, monoruby 3ddbd0275d5c.

| bench | garuby | garuby --jit | CRuby | YJIT | ZJIT | monoruby |
|---|---:|---:|---:|---:|---:|---:|
| Optcarrot (fps) | 77.5 | 826.0 | 60.0 | 310.7 | 342.8 | 1349.6 |
| startup (`puts 1`) | 0.002 | 0.002 | 0.021 | 0.021 | 0.021 | 0.032 |
| fib | 0.500 | 0.052 | 0.623 | 0.087 | 0.087 | 0.108 |
| tak | 1.613 | 0.192 | 1.982 | 0.259 | 0.260 | 0.348 |
| loop | 0.315 | 0.022 | 0.534 | 0.489 | 0.492 | 0.052 |
| gcd | 0.444 | 0.111 | 0.753 | 0.256 | 0.263 | 0.151 |
| nbody | 0.580 | 0.062 | 0.891 | 0.215 | 0.201 | 0.092 |
| mandelbrot | 0.355 | 0.024 | 0.825 | 0.234 | 0.260 | 0.047 |
| binary_trees | 0.327 | 0.044 | 0.262 | 0.097 | 0.079 | 0.072 |
| alloc_small | 0.294 | 0.186 | 0.496 | 0.373 | 0.309 | 0.297 |
| blocks | 0.160 | 0.037 | 0.203 | 0.101 | 0.100 | 0.054 |
| yield | 0.237 | 0.012 | 0.409 | 0.064 | 0.056 | 0.047 |
| inline_getter | 0.299 | 0.017 | 0.434 | 0.068 | 0.063 | 0.044 |
| inline_arith | 0.482 | 0.018 | 0.668 | 0.183 | 0.181 | 0.069 |

These are the programs the work was aimed at, not a sample of Ruby programs.  Of 42 programs of
ruby-bench that need no gems, which it was not aimed at, garuby `--jit` is slower than YJIT on 17:
by 120 times on calls of `define_method`'s methods and 80 times on `respond_to?`, by 29 times on
`Struct.new`, and by 1.05 to 15 times on the rest.  It is faster on 24, and one cannot be compared.
Without `--jit`, garuby is slower than CRuby's interpreter on 21 of the 42.  When these were measured garuby
had no threads; the instruction counts of the 13 benchmarks are the same with them.

Memory (max RSS): 8 MB for `puts 1` (CRuby 16), but 1.7 to 2 times CRuby's where many objects are
live (Optcarrot 95 MB against 53), as the collector copies between two spaces.

The tables, and what is slow and why: [docs/status.md](docs/status.md) (Japanese).  Method, spread and raw
output: `~/ruby/src/trials/2026-12-26-garuby-status/`.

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

Checked by [rubyharness](docs/coverage.md) (differential tests against CRuby master): 706,660
output lines match and 256,816 do not (2026-12-26, 3,636 files, no crash).  A file
that stops at something missing loses all its later lines, so the second number is mostly what
is listed below.

* The language: every parameter kind, blocks, Proc and lambda, pattern matching, `eval` of
  Strings and `Binding`, exceptions, `catch` / `throw`, `method_missing`, `prepend`, `super`,
  singleton classes, refinements, `autoload`, `at_exit` / `END`, backtraces as CRuby prints them
* Integer (with Bignum), Float, Rational, Complex, `Math`, String, Symbol, Array, Hash, Range,
  Set, Struct, Data, Comparable, Enumerable, Enumerator (external and lazy), Fiber, Random,
  Time, IO (files, pipes, `popen`, `select`, non-blocking reads: docs/io.md), File and Dir (`File::Stat`, `FileTest`, `Dir.glob`, `fnmatch`), backquotes, `pack` / `unpack`
* Thread, Mutex, Monitor, ConditionVariable, Queue, `Timeout` ([docs/threads.md](docs/threads.md)): one runs at a time, on
  Fibers, switched by time as well; finalizers and weak maps
* `require` of files, and the pure-Ruby parts of the standard library (`stringio`, `tmpdir`,
  `optparse`, `erb`, `fileutils`, ...)
* CRuby's C extensions, built from their unchanged sources (Use, above; [docs/cext.md](docs/cext.md)), and with them
  `yaml`, `net/http`, TLS, ...
* [Optcarrot](https://github.com/mame/optcarrot) unmodified (checksum 59662)

Strings have an encoding ([docs/encoding.md](docs/encoding.md)): all of CRuby's by name, conversion
between UTF-8/16/32, US-ASCII, BINARY, ISO-8859-1 and Windows-1252 only.

Regular expressions are all of Onigmo's Ruby syntax, by an engine of our own ([docs/regexp.md](docs/regexp.md)).

Not there: Marshal, rubygems and bundler (in a branch, on their way in; an unmodified railsbench runs there with
CRuby's responses), Ractor (but the main one), `TracePoint`, `fork`, `Encoding::Converter` and the other
conversions (EUC-JP, Shift_JIS, ...), `DATA`.
What is known to be missing or different is in [docs/todo.md](docs/todo.md).

## Tests

```sh
cargo test                  # unit tests, and crates/garuby/tests/rb/*.rb in every mode: plain, without
                            # opt_*, GC stress, a small heap, interrupts, JIT, JIT with GC stress / exit stress
make test                   # rubyharness against CRuby master (CAT=array narrows; JIT=1, STRESS=1)
ruby tools/jitfuzz/run.rb   # random programs: CRuby, the interpreter and the JIT's modes must agree
ruby tools/gc_audit.rb --check   # places where a heap value may be held across a collection
```

tools/gate.sh runs these in stages (quick, jit, gc, lang, full), against an older binary if one is given; the larger
levels also run ruby/spec and CRuby's bootstraptest (tools/upstream/run.rb), the C extensions, and random programs with
Threads and with regular expressions.
What each test guards, what to run for which change, and what nothing guards: [docs/tests.md](docs/tests.md).

Switches that make rare paths common: `GARUBY_GC_STRESS=1` (collect at every allocation),
`GARUBY_JIT_THRESHOLD=1`, `GARUBY_JIT_EXIT_STRESS=N` (take every N-th side exit),
`GARUBY_INT_STRESS=N` (an interrupt at every N-th check), `GARUBY_THREAD_STRESS=SEED` (switch Threads
at random checks), `GARUBY_NO_OPT=1`.  The rest: docs/gc.md, docs/jit.md 4.7, tools/jitfuzz/README.md.

## Documents

| | |
|---|---|
| [design.md](docs/design.md) | the design as a whole, and what was decided since (Japanese) |
| [status.md](docs/status.md), [history.md](docs/history.md) | **where garuby is now**: speed, memory, compatibility, size, what comes next; earlier goals and numbers (Japanese) |
| [current_goals.md](docs/current_goals.md), [todo.md](docs/todo.md), [done.md](docs/done.md) | what comes next, open issues, finished work (Japanese) |
| [bassan.html](docs/bassan.html) | the BASSAN instructions (also at https://claude.ai/artifact/AvPkGzbZbzpiRVoGPetK3T: update it when they change) |
| [frames.md](docs/frames.md), [ivar.md](docs/ivar.md), [eval.md](docs/eval.md), [require.md](docs/require.md), [lazy-compile.md](docs/lazy-compile.md) | the interpreter: control frames and Fibers, shapes and inline caches, `eval` and Binding, `require`, methods compiled at their first call |
| [gc.md](docs/gc.md), [heap2.md](docs/heap2.md) | the heap and the collector as they are; how the layout was chosen |
| [jit.md](docs/jit.md), [jit-opt.md](docs/jit-opt.md), [jit-inline.md](docs/jit-inline.md) | the JIT: design and as built; the optimizer; the design of inlining |
| [optimizations.md](docs/optimizations.md) | the JIT's optimizations by level, with their effect, and the candidates (Japanese) |
| [jit-survey.md](docs/jit-survey.md) | other JITs, and what to take from them |
| [koruby-lessons.md](docs/koruby-lessons.md), [survey-gc-points.md](docs/survey-gc-points.md), [optcarrot.md](docs/optcarrot.md) | read before starting: what koruby learned, where others collect; the way to Optcarrot (Japanese) |
| [unsafe.md](docs/unsafe.md) | every `unsafe`, why, and the alternative |
| [tests.md](docs/tests.md), [bug-ledger.md](docs/bug-ledger.md) | the tests: what each guards, what to run when, what is not guarded; the bugs found and by what (Japanese) |
| [coverage.md](docs/coverage.md) | how far rubyharness runs |
| [cext.md](docs/cext.md), [rails-plan.md](docs/rails-plan.md) | C extensions; the way to railsbench (Japanese) |
| [threads.md](docs/threads.md), [encoding.md](docs/encoding.md), [regexp.md](docs/regexp.md), [io.md](docs/io.md), [interrupts.md](docs/interrupts.md), [hash.md](docs/hash.md), [autoload.md](docs/autoload.md), [refinements.md](docs/refinements.md), [super.md](docs/super.md), [keywords.md](docs/keywords.md), [ruby2_keywords.md](docs/ruby2_keywords.md), [lazy-core.md](docs/lazy-core.md) | the runtime, by topic |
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
