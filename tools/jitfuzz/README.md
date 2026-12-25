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
something only together with the commit of `gen.rb` and `focus.rb`: a change of either
changes the programs (2026-12-23 JST: `focus.rb` was added, and 30 % of the seeds became focused programs; the
others are what they were before).  Limits: 2 jobs at most, 10 s and 1 GiB
resident per run (no address-space limit: each fiber of garuby reserves 32 MiB); run the whole thing under `systemd-run ... timeout` as any test here.

## Modes (lib.rb `MODES`)

| mode | switches | compared with |
|---|---|---|
| `interp` | none | CRuby |
| `noopt` | `GARUBY_NO_OPT=1` | `interp` |
| `eager`, `jit1-eager` | `GARUBY_EAGER_COMPILE=1`: each method compiled when it is read (docs/lazy-compile.md) | `interp` |
| `jit` | `--jit` (threshold 30) | `interp` |
| `jit3` | `--jit`, `GARUBY_JIT_THRESHOLD=3` (a profile of 2 calls) | `interp` |
| `jit1` | `--jit`, `GARUBY_JIT_THRESHOLD=1` (no profile) | `interp` |
| `jit-exit` | `--jit`, `GARUBY_JIT_EXIT_STRESS=3` | `interp` |
| `jit1-exit` | threshold 1, `GARUBY_JIT_EXIT_STRESS=2` | `interp` |
| `jit1-noopt` | threshold 1, `GARUBY_NO_OPT=1` | `noopt` |
| `jit1-gc` | threshold 1, `GARUBY_GC_STRESS=1` | `gc` (run only when it differs from `interp`) |
| `locals` | `GARUBY_CHECK_LOCALS=1`, `GARUBY_GC_STRESS=3`: a variable that lost its object is a panic | `interp` |

Every mode with `--jit` also sets `GARUBY_JIT_CHECK=1` (docs/jit.md 4.6): an exit that does not store a
register the interpreter reads is a panic (class `crash`, `a body of func...` on stderr), whether or not
the program would have shown it.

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

## What is generated

30 % of the seeds are focused programs (focus.rb; `family=` in their first line names the
pieces), the others are of the grammar of gen.rb.

### Focused programs (focus.rb)

One to three pieces, each a hot loop of 45 to 120 turns (`while`, `times`, `Range#each`,
`Array#each`, or a method, at times in a Fiber) that calls small methods and prints the value or
the exception of every turn, with up to three changes of the world at a turn (1, 2, 4, 28..34,
40..42; in the loop's own code or in a proc).  Half of the small methods have the thing they are
about in a `begin` whose `rescue` / `else` / `ensure` / `retry` reads locals that nothing else reads
(`site_body`).

* `construct`: one to three classes, at times each other's superclass, with a random `initialize`:
  0..3 parameters, optional, rest, keyword, block; variables set in different orders and only
  for some arguments, more than 16 of them; `raise`, `return`, `yield`, `super` in its forms.
  Sites with the right and at times a wrong number of arguments, a splat, a block, `send(:new)`,
  one site for several classes.  Changes: `initialize` / `new` redefined, removed, prepended,
  private, also from inside a running `initialize`; the constant given another class; the object
  frozen.  `tree`: small trees made and walked again and again.
* `iterate`: a class of methods that yield and callers that give them, `times`, `each` and `map` a
  block literal over captured variables, with a jump out of the block, an op with no form in line, a
  change of the Array or another type at some turns (docs/jit-inline.md 8, 9).
* `small`: a class of getters, setters, predicates and arithmetic of two or three levels of small
  methods, called on an object by callers that keep locals across the calls and read them after
  them and in handlers: what the JIT inlines (docs/jit-inline.md).  From a turn on, or at some, an
  argument is nil, a Float, a String, past the Fixnums or an object whose `coerce` records
  `caller_locations`; the variables get other types and another shape; a method of any level is
  redefined, aliased, made private, undefined, prepended, or is the object's own; some have a branch
  seldom taken with `raise`, `caller_locations`, `binding`, an interpolation.
* `literals`: Arrays of 0..12 elements, Strings of 0..40 bytes and interpolations (around the
  sizes made in line), with Floats, thrown away or kept, changed after they were made.
* `locations`: labels and lines of `caller_locations` in `initialize`, a method, a block, through
  `new`, `new { }`, `send(:new)`, `map`, `method(:new)`, `yield`.
* `dispatch`: `send` / `__send__` / `public_send` of a name from an Array or a Hash (Symbols, a
  String, names that do not exist), to `self` and to another object, one to three classes; the
  methods are public, private, protected, raise for some arguments, take optional / rest / keyword
  arguments, return from a block, throw, have 20 registers, send on.  Changes: undefined,
  removed, redefined, aliased, made private, `send` itself redefined, `method_missing`, a
  singleton method, `prepend`, new classes at the site.
* `yields`: `yield` in its forms to blocks that raise, `break`, `next` for some arguments or from a turn
  on, in a function or in a method that also calls `self`, to which the block may give a singleton
  class.
* `receivers`: one call site (a method or an `attr_*`) whose receivers grow to 2..6 classes.
* `struct`: readers, writers, `[]` by name and number (also out of range), `==`, `to_a`, splat,
  patterns, `dup`, a subclass; readers redefined (then `no-oracle`: see found/interp_focus.rb).
* `recursion`: 500..3,000 levels, direct, mutual, by `send`, a block, `yield`, `new`, with
  `ensure`; an exception or a redefinition at the bottom; endless recursion rescued as
  SystemStackError, after which the same methods run on; no depth is printed.
* `branches`: `case` in a `while` with Integers, Symbols, Classes, Ranges, a lambda, a splat,
  an object with its own `===`; `||=`, `&&=`, multiple assignment, `next` / `break`.
* `after_loop` (alone, in the seeds with `seed % 25 == 18`; the other seeds' programs did not change
  when it was added): a method of one to three loops of 2..33 turns that set locals, mostly to
  literals, which only the code after the loop or a handler reads, with an op that sees another type
  at some calls.  On 9e75f24, whose loops' exits lost such literals (seed 1300218), 100
  programs: 2 differ in what they print (`jit3`), 46 fail the check (`jit` and `jit3`; `jit1` 25).
* `shapes` (alone, `seed % 25 == 3`) and `shapes_mix` (`seed % 25 == 12`, shapes_mix.rb), 2026-12-24: reads and sets of
  instance variables of `self` and of an object that may be the same one, in methods, blocks, loops and
  small callees, with what changes a shape in between at some calls (a hook that otherwise runs and
  changes nothing, operands with methods of their own): the shape tests the JIT leaves out
  (docs/jit-opt.md 12, with what broken versions of it these find).
* `refine_mix` (alone, `seed % 25 == 7`, refine_mix.rb), 2026-12-24: classes and modules, refinements of them
  and of Integer, String and Array, functions before, between and after `using`s that may not run or run in a
  loop or a block, code of another file (an `eval` with and without a `using`), a class body with one, and
  changes of plain and refined methods while the functions are hot (docs/refinements.md).
* `super_mix` (alone, `seed % 25 == 21`, super_mix.rb), 2026-12-24: class trees with `super` in blocks, lambdas,
  `define_method` and modules that are there more than once, called in many ways and changed in between; every
  other program with refinements.
* `args_mix` (alone, `seed % 25 == 9`, args_mix.rb), 2026-12-24: arguments passed on by `ruby2_keywords` methods,
  `*a, **k`, `...`, `send`, Procs, `define_method`, `super` and `method_missing`; constants that an `autoload`
  puts nearer while hot code reads them (`require` is the program's own and evaluates a String); hooks of
  constants and mixins that come and go; subclasses of Module (docs/ruby2_keywords.md, docs/autoload.md).
* `kw_mix` (alone, `seed % 25 == 14`, kw_mix.rb), 2026-12-25: hot calls whose keywords and optional arguments
  the code says, to methods of every shape of parameters, with defaults that are code, calls that are wrong,
  one site for several classes, `new`, both forms of `super`, blocks, lambdas, and methods redefined with other
  parameters (docs/keywords.md).  Its first 100 programs found, in the first version of that: the registers of
  the keywords not set before `*rest` is allocated (GC stress, 12 programs), and the order of the checks.
  `L.call(*[1], k: 1)` with a wrong number of arguments differs from CRuby (docs/keywords.md 7).
  Its layers (`def f(...) = m(...)`, `*r, **o, &b`) were not enough: two deliberate faults, a Hash or an Array of the
  caller handed on without a copy, passed 160 programs.  The `hand` form (`seed / 25 % 4 == 0`) hands on variables that
  the callee, the block argument or a later argument changes, and shows them after each call: it finds both, and found
  the marked Hash to `*rest, **nil`.  Known differences it still shows: docs/keywords.md 7 (`send` and an empty Hash).
* `hash_mix` (alone, `seed % 25 == 23`, hash_mix.rb), 2026-12-25: Hashes under random operations with keys of many kinds;
  some keys delete from the Hash, add so many that it is laid out anew, clear it, raise or throw when they are asked for
  `hash`, `eql?`, `==` or `inspect` (only in steps that ask as often as CRuby does).  After each turn every key that is
  there is looked for: without that it missed a key that was not in the index.  Left: when `hash` changes the Hash in
  the middle of `h[k] = v` or `each`, CRuby may put a key in twice or not see the change.
* `imm_mix` (alone, `seed % 25 == 5`, imm_mix.rb), 2026-12-25: small methods that call builtins of Integers, Floats,
  Symbols, nil and true, always or on a branch, in line in hot callers; the builtins are redefined, prepended,
  private or undefined at a turn.
* `strings_mix` (alone, `seed % 25 == 16`, strings_mix.rb), 2026-12-24: `+`, `<<`, interpolation, `==`, `[]`,
  `size`, Hash keys, `sub`, `setbyte`, `force_encoding` ... on Strings of three encodings, ASCII, of
  several bytes a character, broken, empty: what a header says of a String goes from one
  operation to the next (docs/encoding.md).  `--step 25` from 16 runs this family only.
* `def_mix` (alone, `seed % 25 == 1`, def_mix.rb), 2026-12-25: methods compiled at their first call (docs/lazy-compile.md):
  `def` in `def`, blocks, evals and class bodies, the order of the first calls, redefinition, kept Method objects,
  refinements and `import_methods`; the modes `eager` and `jit1-eager` are what they are compared with.  Some differ
  from CRuby in `interp` (old differences: docs/todo.md)
* `regexp_mix` (alone, `seed % 25 == 10`, regexp_mix.rb), 2026-12-24: hot loops of matches: literals, `/o`, `$~` and `$1`
  across calls, blocks and iterations, `case`, `gsub` and `scan` with blocks that match too, and handlers.  What a
  pattern matches is for tools/refuzz.
* `mixins`: a class with Comparable, one with Enumerable.
* `fibers`: a Fiber, an external Enumerator, `catch` / `throw`, `define_method` and
  `instance_exec`, all in one loop, past the end of both.
* `hash_keys`: default values and procs, keys of all kinds (also Strings changed after), reading
  in `each`, `delete`, `delete_if`, `shift`, a subclass, a frozen Hash.

Paths reached with `--jit` (of 40 programs of each piece, `GARUBY_JIT_STATS=1` and
`--jit-dump=kassan,tossan`, 860b1bd): a loop's own body (OSR) in 31..40 (`recursion`: 0, it has
no such loop), a body patched by a redefinition in 36..40, `new` made in line in 40 of `tree`,
19 of `construct`, 17 of `recursion`, native calls in 27 of `construct`, 29 of `dispatch`, 24 of
`receivers`, 12 and more of the others.

What finds known bugs (2026-12-23, seeds 950001..950600, about 180 of them focused; the binaries
before the fixes, class `jit`): ef740f8 (`yield` in a `begin`, loops of `attr_*` only, `self` that gets a
singleton class) 54 seeds, 3 of them focused (all `yields`; the first is 950292), the others by
the grammar of gen.rb (`st_tryyield`, `try_driver`, `attr_driver`, `self_driver`); 7bf8629 (a native
`send` in a `begin`, tests/rb/jit_send_symbol.rb 25) 59 seeds, the one that is new against ef740f8
in a focused program is 950430 (`dispatch`).  Of 300 programs of one piece: `yields` 18 on ef740f8,
`dispatch` 9 on 7bf8629; `construct`, `receivers`, `struct` and `dispatch` 0 on ef740f8.  So for the last
two shapes of ef740f8 the focused programs are no substitute for the grammar.  On 9eaa7f3: seeds
970001..970600 clean 596, interp 4; 1,500 focused programs (`PCT = 100`, 980001..981500) clean 1,499,
interp 1.

### The grammar of gen.rb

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
* Focused programs avoid what found/interp_focus.rb shows (a block of `Hash#delete`, `Hash#dig` with a
  redefined `[]`, `new` of a class of `Struct.new` redefined, equal elements in `sort`, whose order
  is not specified).
* The generator avoids, and so does not cover: object ids, addresses, `hash` values, time,
  randomness, the order of anything unordered, Struct, refinements, threads, deep
  recursion to a SystemStackError, `ObjectSpace`, frozen string literals.

## Files

`gen.rb` and `focus.rb` generator, `lib.rb` modes / running / classifying, `run.rb` many seeds, `one.rb` one
program, `reduce.rb` reducer (whole constructs, then their wrapping, single lines, operands of
parenthesized operators, loop bounds, statement modifiers), `found/` reduced findings with the
outputs of each side.
