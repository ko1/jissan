# jitfuzz: a differential fuzzer for garuby's modes

Generates Ruby programs from seeds and runs each under CRuby master (the oracle) and under
garuby without the JIT, with `--jit`, and with the JIT's test switches.  What a program prints
must be the same everywhere.  Nothing here is part of `make test`.

## Use

```sh
G=/path/to/garuby                    # a build of its own, not the shared target/
ruby tools/jitfuzz/gen.rb 42 > t.rb  # the program of seed 42 (the same text every time)
ruby tools/jitfuzz/run.rb --garuby $G --out /scratch/fuzz 1 3000   # seeds 1..3000, 2 jobs
ruby tools/jitfuzz/one.rb --garuby $G 42            # one seed (or a file): every mode, first differences
ruby tools/jitfuzz/reduce.rb --garuby $G --mode jit1 --match 'TypeError' found.rb > small.rb
```

`run.rb` writes `log.txt` (one line per finding: seed, class, mode, key), `summary.txt` (the
findings grouped by key) and `found/<class>/<seed>.rb` with a `.txt` report.  A seed means
something only together with the commit of `gen.rb`.  Limits: 2 jobs at most, 10 s and 1 GiB
resident per run (no address-space limit: each fiber of garuby reserves 32 MiB); run the whole thing under `systemd-run ... timeout` as any test here.

## Modes (lib.rb `MODES`)

| mode | switches | compared with |
|---|---|---|
| `interp` | none | CRuby |
| `noopt` | `GARUBY_NO_OPT=1` | `interp` |
| `jit` | `--jit` (threshold 30) | `interp` |
| `jit3` | `--jit`, `GARUBY_JIT_THRESHOLD=3` (a profile of 2 calls) | `interp` |
| `jit1` | `--jit`, `GARUBY_JIT_THRESHOLD=1` (no profile) | `interp` |
| `jit-exit` | `--jit`, `GARUBY_JIT_EXIT_STRESS=3` | `interp` |
| `jit1-exit` | threshold 1, `GARUBY_JIT_EXIT_STRESS=2` | `interp` |
| `jit1-noopt` | threshold 1, `GARUBY_NO_OPT=1` | `noopt` |
| `jit1-gc` | threshold 1, `GARUBY_GC_STRESS=1` | `gc` (run only when it differs from `interp`) |

stdout, the exit status and stderr are compared between garuby's modes; stdout and the status
(and the first line of stderr) with CRuby.

## Classes of findings

* `jit`: a JIT mode differs from its base mode.  A bug of the JIT.
* `crash`: a signal, a Rust panic (status 101) or an abort; `timeout`: no end within the limit
  while CRuby ended.  (`slow`: GC stress alone does not end in time either, or the
  program takes over a fifth of the limit without the JIT: not a finding.)
* `noopt` / `gc`: the interpreter with and without the `opt_*` instructions / GC stress differs.
* `interp`, `interp_stderr`: the interpreter differs from CRuby.  Not about the JIT; only the
  first three programs of each key are kept.
* `invalid`: CRuby itself ran out of stack or memory, or did not end.  Nothing is compared.

The key of a finding is its first differing pair of lines with the digits blanked, so one
cause mostly has one key.

## What is generated (gen.rb)

Two to six functions, up to three classes, and one to three driver loops that call a function
70 to 220 times (more than twice the JIT threshold: the loop itself is compiled at its 30th turn, OSR) with arguments from a "warm" pool (one type; in a quarter of the programs other
types too, so that sites are compiled with a profile that is not Integer) and then from a mixed pool, and
print each result or exception (class, message, lines of the backtrace in the script).

* Integer arithmetic around the Fixnum limits (`2**62`, `2**63`, `2**64`, overflow into
  Bignum, negative `/` and `%`, zero division, shifts by 0..70), Float (NaN, infinities,
  `-0.0`, values that are no flonum: the ends of the flonums' exponents, 2^-255 whose word
  would be 0.0's, Integers past 2^53, the ends of `to_i`'s Fixnums at 2^62), `Math` (`sqrt` mostly; negative, Integer, Rational,
  Bignum, NaN, infinite, subnormal and nil arguments; also by `include Math`, with no receiver), mixed Integer / Float, comparisons, `while` / `until` /
  `begin ... end while` / `loop`, nested, with `break` / `next`; loop counts on both sides of
  the JIT threshold (1..6, 28..36, 40..300).
* Loops that turn Floats in locals (mandelbrot's inner loop; scalings that leave the flonums
  for infinities, NaN, subnormals and zeros of both signs), whose locals are read after the
  loop and, at a chosen turn, by `binding`, a block, a `rescue` / `ensure` around the loop or
  the message of an exception raised in the turn.
* Floats that leave a loop as objects (`st_fflow`): an accumulator read after its loop, a
  local that is a Float on one branch and an Integer on the other, the same Float in an
  Array, an ivar, an argument and a return value (`equal?` of them), and a Float with an
  Integer at 2^53, 2^53 + 1, 2^62 - 1 and 2^62 (`+ - * /`, the comparisons, `==`).
* Calls: recursion (linear and tree), optional / splat / keyword parameters, wrong numbers of
  arguments, `send` / `public_send` / `method(...).call` / `inject(:op)`; `yield`, blocks with
  `break` / `next` / `return`, writes to captured variables, procs and lambdas, closures that
  outlive their frame, `catch` / `throw`, Fiber and external enumerators, the iterators of the
  prelude (`times`, `upto`, `each`, `map`, `inject`, `select`, ...).
* Instance variables, `attr_*`, `super`, `method_missing`, `respond_to_missing?`, `coerce`;
  Array / Hash / String `[]`, `[]=`, `<<`, `size`.
* Exceptions: `raise` / `rescue` / `ensure` / `retry`, `rescue` modifiers, the message and
  the lines of ZeroDivisionError, NoMethodError, TypeError, ...; `caller`, `binding`.
* A `yield` in a `begin` whose `rescue` / `ensure` reads a local that nothing else reads (a
  constant, a value, one assigned again after the `yield`), in the functions that yield
  (`st_tryyield`); the blocks given to them raise for some arguments.  The same alone, and
  with a call or a `send` for the `yield` (`try_driver`).
* Loops of nothing but an `attr_*` method, which a proc changes at a turn (`attr_driver`).
* Methods that send to `self` in a loop, a block, a recursion, a fiber or around a `yield`
  (`gen_self_methods`), run by `self_driver` with a hook that gives `self` a singleton class in
  the middle and then runs the same methods for other objects of the class.
* Changes of the world after a number of calls or loop turns (2, 5, 28..33, 40, 50: before and
  after compilation), once each: a function or method redefined, aliased, removed, undefined;
  `prepend` / `include` / `extend`; singleton methods; `freeze`; operators of Integer and Float
  redefined (wrapped and counted, replaced, undefined, prepended, restored); functions of
  `Math` redefined (replaced, wrapped, undefined, prepended), the constant `Math` bound to
  another module and back; `Float#abs` / `-@` / `to_i` / `to_f` / `==` / `!=` and
  `Integer#to_f` more often than the other operators (the JIT has instructions for them,
  docs/jit-opt.md 10); methods added to
  NilClass, String, Array, Object; other types and objects sent into integer sites.

The programs end: every loop has a counter of its own with a literal bound, recursion a
literal depth, a work budget bounds nested loops and calls, values that could grow without
bound go through `__lim`, and the operators the counters use (`+ - < > <= >= ==` of Integer)
are only ever wrapped, never replaced.

## Known noise

* A program that redefines operators of core classes carries `# jitfuzz: no-oracle` and is not
  compared with CRuby: builtins written in Ruby on one side (CRuby's `Integer#times`, garuby's
  prelude) call the operators a different number of times.  garuby's modes are still compared.
* The backtrace of an ArgumentError for a wrong number of arguments is not printed (CRuby
  starts it at the callee's `def`, garuby at the caller), and repeated lines of a backtrace are
  printed once (frames of builtins written in C carry the caller's line).
* Methods garuby does not have (`Hash#<`, `Range#clamp`, `raise` with a backtrace, ...) show as
  `interp` findings with a NoMethodError / NotImplementedError key.
* The generator avoids, and so does not cover: object ids, addresses, `hash` values, time,
  randomness, the order of anything unordered, Struct, Regexp, refinements, threads, deep
  recursion to a SystemStackError, `ObjectSpace`, frozen string literals.

## Files

`gen.rb` generator, `lib.rb` modes / running / classifying, `run.rb` many seeds, `one.rb` one
program, `reduce.rb` reducer (whole constructs, then their wrapping, single lines, operands of
parenthesized operators, loop bounds, statement modifiers), `found/` reduced findings with the
outputs of each side.
