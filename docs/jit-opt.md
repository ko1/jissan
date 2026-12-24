# garuby JIT: the optimizer (stage 5)

Status (2026-12-24, master c69ed6a): **built: O1 (section 7), O3 (8, 9), O7 (10), O5 but for
forwarding loads (heap accesses in line: docs/jit.md 5.14 to 5.16; one shape test: 12)**.  O6 is in
docs/jit-inline.md.  Not begun: loads forwarded, O2, O4, O8, O9, O10.  Sections 1 to 6 are the design as written on 2026-12-23
from the machine code of master 8d24686 (the JIT of stage 3: docs/jit.md 5.9): their counts are
of that code.  A list of all optimizations by level: docs/optimizations.md.  docs/jit.md 6 lists stage 5 as (a)–(h); this memo orders them by what the breakdown
says and cuts them into bundles a team can take.  Names: KASSAN (HIR), TOSSAN (LIR).

Before O1 the JIT had no pass: the builder (jit/build.rs) translates BASSAN 1:1 and decides
guards while it builds (a guard is left out if a constant, a typed op's result or a guard in a
dominating block proves it; redefinition guards are kept as a set per block; a loop of typed
ops alone gets its guards before it, `Pre`).  Everything below runs on the KASSAN after that.

## 1. Where the instructions are

`--jit`, this machine, instructions:u.  Method: `--jit-dump=kassan,tossan,asm`, `objdump` of the
bytes, every machine instruction of the hot path put in a category by a script (static: the
blocks one turn or one call runs), checked against `perf stat` totals; `perf record -e
instructions:u` with `GARUBY_JIT_PERF_MAP=1` for the split between machine code and helpers
(by symbol only: this CPU has no precise instruction event, so samples are not attributed to
single instructions).  Scripts and raw output:
`~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/jit-opt/breakdown/`.  Counts of turns and
calls are from CRuby running the same program with counters.

### 1.1 fib and tak: a call

| per call | fib, a call that recurses | fib, a leaf | tak, a call that recurses | tak, a leaf |
|---|---:|---:|---:|---:|
| share of the calls | 50 % | 50 % | 25 % | 75 % |
| **instructions** | **69** | **12** | **136** | **16** |
| `call` / `ret`, moving `rbx` `r13`, the native frame | 13 | 3 | 23 | 3 |
| stores to VM slots (arguments, values live across a call) | 5 | 0 | 18 | 0 |
| loads from VM slots (entry, after a call) | 5 | 2 | 16 | 4 |
| register moves | 7 | 1 | 16 | 2 |
| nil into the callee's other registers | 4 | 0 | 12 | 0 |
| depth check | 4 | 0 | 8 | 0 |
| `EXC` check | 4 | 0 | 8 | 0 |
| the frame record (one store a call) | 2 | 0 | 4 | 0 |
| patch points (5-byte `nop`) | 6 | 1 | 8 | 1 |
| Fixnum guards (`test`, `je`) | 6 | 2 | 6 | 4 |
| overflow checks (`jo`) | 3 | 0 | 3 | 0 |
| the program's arithmetic, compares and branches | 10 | 3 | 14 | 2 |

Averaged: fib 40.5 a call (measured 41.14 with the start), tak 46.0 (99.2M calls, 4.46G).
What the program itself needs is 10 of 69.  Per pass:

* redundant patch points: fib 2 of the 6 (a `guard_not_redefined` and the patch point of the
  `Call` after it, nothing with an effect between), tak 3 of 8.  The call's patch point is
  made by the lowering, so it is bundle O2, not O1: fib −1.0 a call (−2.4 %), tak −0.75.
* `x - 1` is `mov; sub 3; jo; add 1` and can be `sub 2; jo` (the same overflow): fib −1.0 a
  call, tak −0.75 (O2, a lowering peephole).
* the two Fixnum guards on the results of the recursive calls (fib 4 of 6 instructions):
  nothing in the function proves them.  They go with inlining or with a return type the
  callee's body proves (a fact with a dependency on that body): fib −2.0 a call.
* nil-fill: fib −2.0, tak −3.0 a call with a map of written slots (O8).
* depth check + `EXC` check + `call`/`ret` + argument stores and reloads: only inlining
  removes them (one level of the recursion inlined halves the calls).
* register moves and reloads: the allocator (O9); 2–4 a call.

### 1.2 gcd: a turn of the loop

15 instructions a turn (39.1M turns, 0.59G of the 2.20G): `idiv` with its `cqo` and tag
arithmetic 6, the loop's compare and the rounding test 5, register moves 4.  No guard, no
patch point (`Pre` took them).  The other 1.6G is the caller's top-level loop in the
interpreter and `enter_jit` (3M entries): OSR and the entry, not the optimizer.  A pass can
take 1 (`xor; cmp 0; jge` -> `xor; jns`) and the allocator 2 of the moves.

### 1.3 mandelbrot: a turn of the inner loop

7.03M turns; machine code is 84 % of the run's 1.83G; one turn's path is 237 instructions:

| | instructions |
|---|---:|
| flonum box and unbox (`movq`, rotate, sign, the 0.0 case) | 88 |
| flonum tag tests (3 `guard_flonum`, the "has a flonum" test of each box, `FloatOrInterp`'s test) | 47 |
| register moves (most of them inside box / unbox sequences) | 32 |
| integer adds and subtracts (all but the loop counter's belong to box / unbox) | 21 |
| compares and branches (the loop, the escape test, the 0.0 cases) | 13 |
| **the Float operations themselves** (`mulsd` `addsd` `subsd` `ucomisd`) | **11** |
| patch points | 8 |
| VM slot loads / stores, double spills | 10 |
| the rest (the tests of two Fixnum guards, `movzx`, a Float constant, the overflow check) | 7 |

So 135 of 237 are the encoding of flonums for sure, about 170 with the moves and adds inside those sequences.  10 doubles are boxed a turn; 6 of the 10
tagged words (`zr*zr`, `zi*zi`, their difference, the two squares of the test and their sum)
are read by nothing but snapshots: **they exist only for a side exit that is not taken**.

* O1 (types, redefinition guards): the loop counter's guard (2), `guard_flonum` of `zr` and
  `zi` (3 + 3; `zi` needs the type through the back edge after a guard), 7 of the 8 patch
  points: −15 a turn, about −6 % of the run.  The guard of `max_iter` (2) needs hoisting (O4).
* O3 (doubles not boxed): the six exit-only boxes alone are about −60; with loop-carried
  doubles in xmm registers and no "has a flonum" test the turn is about 50 (11 Float ops, the
  loop, the moves): the run about 0.5G (monoruby 0.41G).  The 16 % outside machine code
  (0.29G) is mostly the two mixed operations a pixel (`2.0 * x / size`: a flonum with a
  Fixnum is `Interp` today, through `jit_do_binary` / `opt_float`), which the same bundle types.

### 1.4 nbody: a turn of the inner loop of `advance`

2.0M turns, 5.56G.  By symbol: machine code 32.7 %, `jit_attr_get` 21.5 %, `jit_attr_set`
11.4 %, the send of `Math.sqrt` 22 % (`send_slow` 8.1, `math::sqrt` 4.3, `send_op_full` 3.7,
`send_op` 2.3, `invoke` 2.1, `jit_do_send` 1.5), the constant `Math` 4.5 % (`jit_do_const`,
`get_constant`), `jit_aref` 3.5 %.  The 866 instructions of machine code a turn:

| | instructions |
|---|---:|
| flonum box and unbox | 235 |
| flonum tag tests (18 `guard_flonum` of attribute values, the boxes) | 117 |
| register moves (helper arguments, around boxes) | 185 |
| loads from VM slots after helper calls | 87 |
| helper result checks (`MISS`, 0) | 46 |
| helper calls | 23 |
| patch points | 22 |
| the Float operations themselves, double spills | 48 |
| stores to VM slots | 18 |
| the rest (loop, compares, integer adds) | 85 |

* O1: the two loop counters' guards (4) and about 10 patch points: −14 of 2,780 (−0.5 %).
* O7 (`Math.sqrt` as `sqrtsd` under a patch point, the constant under one): up to −26 % of the run.
* O5 (`attr_*` and `Array#[]` in line, after the heap change): up to −36 %, and the reloads and
  moves around 20 helper calls (about 250 of the 866).
* O3: the boxes of the 18 intermediate results (about 200 of the 866); attribute values are
  still unboxed when read (11 each) and boxed when stored.

### 1.5 What the breakdown says about order

The operations the programs ask for are 10–15 % of the instructions everywhere.  The rest is,
by size: (1) flonum encoding (mandelbrot 75 %, nbody's machine code 40 %); (2) helper calls
for things that are a load (nbody 60 % of the run; Optcarrot's ivars, docs/jit.md 5.9);
(3) the call sequence (fib, tak: 75 %); (4) guards and patch points a pass can prove away
(mandelbrot 6 %, fib 2.4 %, nbody 0.5 %).  O1 is (4): the smallest, but the type facts it
computes are what (1) and inlining need first, and it touches no file of another team.

## 2. What a pass may rely on, and must keep

1. **SSA, block parameters.**  A value is defined once; `bassan::Cfg` gives dominators.  A VM
   register that holds an SSA value is written by nobody else while the value is live
   (`Binding` does not see register locals, design.md 6.6; a moving collector rewrites a
   reference but not a class).  So "v is a Fixnum" is a fact of the value, true wherever it is
   read, across `Interp` and `Call`.
2. **Every way into machine code is a KASSAN edge.**  Facts flow along edges; an entry that
   the KASSAN does not show (an OSR entry added by the lowering alone) would make every pass
   and the builder's own dominance reasoning wrong.  An OSR body must have an entry block
   whose jump to the header passes values of unknown type.  (Team jit-3b is building OSR: this
   is the one thing O1 asks of it.)
3. **Effects.**  `Kassan::has_effect()` (`Interp`, `FloatOrInterp`, `Call`) is the only way
   the world changes: methods and operators are redefined, objects change shape, the heap
   moves.  The verifier's rule stays: no effect between a snapshot and a guard naming it.
4. **Snapshots.**  A snapshot is the interpreter's state at a pc: for each register the
   interpreter may read from there, where its value is.  A pass may delete a snapshot nothing
   names; may replace a place by an equal one (a constant, later an unboxed double or a field
   of an object not allocated); may **not** drop an entry (the builder computed the list from
   liveness: a register left out is read as garbage after the exit).  A guard may be deleted,
   or moved **earlier** to a snapshot of its own (leaving early is sound, it only speculates:
   docs/jit.md 5.4); never moved later across an effect.
5. **A value used only by snapshots is exit-only.**  Its computation must stay possible at
   the exit, not on the path: that is what O3 (boxes) and O10 (allocations) use.  Dead-code
   removal must count a snapshot's use as a use.
6. **Redefinition and method dependencies are taken from the KASSAN before the passes**
   (jit/mod.rs `redef`, `deps`), so deleting a guard never deletes the dependency that
   invalidates the body.
7. **Roots are in `ec.regs`** (docs/jit.md 3.1, 1): a value that may be a heap reference has
   a register and is in it across every call.  A pass that makes a value (none in O1) gives it
   `NO_REG` only if it is an immediate.
8. **The verifier runs again after the passes** (`kassan::verify`), and jissan's after the
   lowering, at every compile.  `GARUBY_JIT_OPT=0` runs no pass; `--jit-dump=kassan` prints
   the function before and after.

## 3. The passes, in pipeline order

`crates/garuby/src/jit/opt/`: `mod.rs` (`run`, the order, the switch), one file a pass.

| # | pass | needs | ZJIT / YJIT (docs/jit-survey.md 3.1) | waits for the heap (heap-4) | bundle |
|---|---|---|---|---|---|
| 1 | **types**: a fixpoint over the CFG of "is a Fixnum / flonum" per value and point (constants, typed results, guards, block parameters whose arguments all are); deletes proven `guard_fixnum` / `guard_flonum` | 1, 2 | ZJIT `infer_types` + guard removal in `optimize`; YJIT tracks types per basic block version | no | O1 |
| 2 | **redef**: which redefinition guards hold on every path with no effect since; as patch points, any one covers all the body's (invalidation patches the whole body) | 3, 6 | ZJIT `remove_redundant_patch_points`; YJIT none (asserts per block) | no | O1 |
| 3 | **fold / dce**: typed ops on constants; pure values nothing reads; snapshots nothing names | 4, 5 | ZJIT `fold_constants`, `eliminate_dead_code`; YJIT none | no | O1 |
| 4 | **lowering-side checks**: the `Call`'s patch point when one is available, `FloatOrInterp`'s load of the redefinition byte as a patch point, `x - const` without the retag | 2's result | — | no | O2 |
| 5 | **unboxed doubles**: Float-typed values live in xmm registers; a snapshot's place says "box me"; mixed Fixnum / Float ops | 1, 5 | ZJIT and YJIT box every Float result (heap or flonum); monoruby keeps doubles in xmm | no (a heap Float made at an exit uses the allocator as it is) | O3 |
| 6 | **guards out of loops**: type guards of values from outside a loop, and of parameters proven per turn, before the loop (`Pre` for loops with effects); later loads | 1, 4 | ZJIT, YJIT: none | type guards no; loads yes | O4 |
| 7 | **heap reads in line + load forwarding**: `attr_*`, ivars, `Array#[]` / `size`; one shape guard per object per effect-free region; store-to-load forwarding | 3 | ZJIT has both; YJIT in line, no forwarding | **yes** | O5 |
| 8 | **inlining**: small Ruby methods, `yield` and the block into prelude iterators; snapshots with several frames | 1, 4, patch points by (class, name) | ZJIT inlines small methods and has lazy frames; YJIT inlines only trivial leaf builtins | no for methods; ivar-heavy callees pay off after O5 | O6 |
| 9 | **builtins as instructions**: `Math.sqrt`, `Integer#[]`, `Float#abs` ... under a patch point for the method | 3 | both (cfunc specialization, `sqrt` not) | no | O7 |
| 10 | **no nil-fill**: the call site's descriptor says which callee slots are written; `jit_fill` nils the rest when a record is made | — | ZJIT / YJIT: conservative stack scan, no fill | no | O8 |
| 11 | **allocator quality** | — | — | no | O9 |
| 12 | **allocations removed**: objects, Arrays, environments that do not escape; rebuilt at exits | 5, 8 | ZJIT: none beyond its environment invariant | **yes** | O10 |

Passes 1–3 run once, in the order fold, types, redef, dce (today nothing one of them does
feeds another but dce; with inlining they repeat to a fixpoint); 5 and 6 run after them; 8 runs first of all once it exists (it creates the redundancy the others remove) and
the group is run again.

## 4. The passes one by one

### 4.1 Types and guards (O1)

Facts: two bits a value (Fixnum, flonum).  A fact is made by a `Const`, a `FixnumArith` /
`FloatArith` result (true everywhere), a guard (true after it), and a block parameter all of
whose incoming arguments have the fact at the end of their blocks.  Solved as a forward
"must" problem over the blocks in reverse postorder, optimistic at back edges, to the
greatest fixpoint: this proves a loop counter (entered with a constant, stepped by
`fixnum_add`) and a value guarded once on every turn before the back edge, which the
builder's dominator rule does not (it knows loop parameters only in loops without effects).
A handler block's exception parameter is unknown.

Types from comparisons (`x == 1` true, `nil?` false): nothing consumes them yet; they come
with class guards (O5).  Class facts (`GuardHeapClass`, shapes) are the same analysis with a
larger fact set and a kill at effects for shapes.

### 4.2 Redefinition guards and the checks that are left (O1, O2)

Since docs/jit.md 5.8 a `guard_not_redefined` is a patch point when no operator the body
names is redefined at compile time, and an invalidation patches every patch point of the
body.  So a patch point is needed only as the first thing after an effect on each path
(nothing between two patch points can redefine anything): "available" is one bit, set by a
guard, cleared by an effect, met over predecessors.  When the body is not patchable (an
operator is redefined already) the guards are loads and tests of different bits: then only a
guard of the same (operator, class) covers another.

What machine code still checks after O1, from the breakdown: the entry's patch point (1 a
call: redundant, a retired body is not entered; an OSR entry needs its own); the `Call`'s
patch point (O2); depth and `EXC` (2 + 2 a call); `MISS` and error results of helpers (2 a
helper call); `FloatOrInterp`'s load of `Vm::redefined` (2 an op: can be a patch point, O2);
the class guard of a receiver that is not `self` or a Fixnum (a helper call: a load and
compare after the heap change); the method serial, class and shape inside the `attr_*`
helpers (O5); overflow (`jo`); the record test of a `full` call site.

### 4.3 Constants, common subexpressions, dead code (O1; CSE with O5)

Folding is cheap and nearly idle today (BASSAN has few constant operands of typed ops); it
matters after inlining.  Dead code: a pure value (`Const`, typed results) nothing reads; a
`FixnumArith` nothing reads may go with its overflow exit (the interpreter would compute a
value nobody reads), its guards stay.  CSE of typed ops is not worth a pass (Ruby code rarely
repeats `a + b`); of loads and guards it is O5.

**What a snapshot keeps alive.**  Liveness for snapshots is the interpreter's (the builder
computes it): a value the interpreter would read after the exit stays computable.  The cost
is not the value but its *materialized form*: mandelbrot boxes 6 doubles a turn for exits
only.  The rule (2.5) lets each later pass move the materialization into the exit's
description instead of deleting the entry.

### 4.4 Doubles not boxed (O3)

Today every KASSAN value is a tagged word; `FloatArith` unboxes operands (8 instructions
each unless a dominating use did), computes, boxes (12) and leaves if the result has no
flonum.  Design:

* **A representation per value, chosen by a pass, not new instructions.**  `repr[v]` is
  `Word` or `Double`.  `Double`: results of `FloatArith`, and block parameters whose
  arguments are all `Double` or flonum constants and whose type is Float (4.1 gives it).  The
  lowering keeps a `Double` value in an xmm register (class `F64`, spilled to the native
  frame: not a root) and makes the word only where a word is needed: an `Interp` / `Call`
  operand (before the store to its slot), `return`, an edge into a `Word` parameter.
* **The type becomes Float, not flonum**: a `Double` value need not have a flonum.  Making
  its word is `rb_float_new_inline`'s test and, if it fails, a helper that allocates a Float
  (a GC point like any helper call: the word goes to its slot).  So `FloatArith` no longer
  leaves, and the `FloatOrInterp` form (docs/jit.md 5.3) is needed only where an operand may
  not be a Float.
* **Snapshots**: `Place::Double(n)`: value `n` is a double; the exit boxes it (flonum or
  allocation) after it stored the other registers (docs/jit.md 4.2).  jissan: a stub's place
  can be an xmm register or a native-frame double; the exit tail saves the xmm registers
  (cold path).  `Vm::jit_exit` boxes.
* Mixed operands: a Fixnum with a Float is `cvtsi2sd` (exact up to 2^53; above, `Interp`).
* A heap Float as an operand (a guard that accepts both forms and a load) waits for the heap.
* Files: jit/opt (repr), kassan.rs (`Place`), lower.rs, rt.rs (`jit_exit`), jissan (F64
  places, the tail).  Not startable while jit-3b works in lower.rs / rt.rs.

### 4.5 Inlining (O6)

* **What**: a `Call` whose callee is small (by BASSAN instructions) and has no `Try`; then
  `yield` whose block is the literal block of an inlined call (`each`, `times`, `step` are
  Ruby in the prelude: inlining the iterator makes the block's function a constant).
* **Frames**: the callee's values keep the registers they would have in a real frame: slot
  `caller.frame + r` (C1: spare slots of the caller's window, still in `ec.regs`).  Nothing
  is written for the frame until something needs it.
* **What needs it, and how it is made**: (a) a helper call inside the inlined body: machine
  code first writes the one-word `COMPACT` record of docs/jit.md 5.7 (one store) and
  advances `r13`; `jit_sync` / `jit_fill` then make the real record, so `sp`, backtraces,
  `binding` and the collector see an ordinary frame.  (b) a side exit: the snapshot lists
  entries of frame 1.. (`Entry::frame` exists), and the exit record names the call sites'
  descriptors; `jit_exit` pushes the records and resumes the innermost frame; the outer
  frames are then frames whose callee returns into the interpreter (`jit_leave` does that
  for native frames today).  A callee without helper calls (an accessor, arithmetic) never
  writes anything.
* **Invalidation**: by (class, name) as for native calls (docs/jit.md 5.6); the patch point
  before the inlined body.
* **Budget**: callee size, depth 2–3, total growth; recursion one level (fib: half the calls).
* Environments of inlined blocks (captured variables back in registers) are O10.

### 4.6 Allocations removed; work moved out of loops (O10, O4)

* Escape analysis after inlining: an object / Array / environment / Float box that reaches no
  `Interp`, no store into the heap and no `return` is not allocated; its fields are values; a
  snapshot's place says "allocate with these fields" (2.5).  Needs in-line allocation and
  field layout: after the heap change.
* LICM, first step (no heap): a type guard of a value defined outside the loop, sitting in a
  block every turn runs, moves before the loop under a snapshot of the entering edge (`Pre`'s
  form, docs/jit.md 5.4), also for loops with effects (types do not change, 2.1).  A failing
  hoisted guard is a speculation gone wrong: the exit limit and `Jit::no_hoist` bound it.
  Second step: loads and shape guards, with "no effect in the loop writes this" from O5's
  alias classes.

### 4.7 Where values live (O8, O9)

The invariant stays (2.7).  From the breakdown:

* **Stores to slots.**  A store of `v` to its home before a call is needed if `v` is live
  after the call and (a) may be a heap reference (a root), or (b) is read back from the slot
  (every value is today: all allocatable registers are caller-saved), or (c) an exit or
  `Interp` after the call reads the slot.  With 4.1's types, (a) is false for Fixnums and
  flonums: such a value could live across a call in a callee-saved register (`r14 r15 rbp`
  are reserved) at the price of a save and restore in bodies that use them.  Not before the
  call sequence itself is smaller.
* **A store that no root map needs**: the argument stores into the callee's frame and the
  one-word record are the call; the caller's own stores (tak 18 a call that recurses) are
  values live across the call and stay until inlining.
* **nil-fill** (fib 4, tak 12 a call that recurses): the collector must not read a slot
  nobody wrote, and the interpreter expects nil in some.  A callee that returns without a
  helper call is never scanned.  So: the descriptor of a call site (and the pc a helper is
  called with, for the top frame) says which slots machine code has written; `jit_fill`
  writes nil into the others when it makes the record.  This is a root map for frames of
  machine code only; the interpreter's nil-fill is docs/jit.md 4.2's stage 5g.
* **Allocator** (jissan): parameters loaded at entry though one arm does not read them (tak's
  leaf: 4 loads for 3 reads), a value reloaded after each call though read after the next
  one only, moves between a call's result and the next block's parameter.  docs/jit-survey.md
  C5 (live-range splitting at calls is there; splitting by use position is not).

## 5. Bundles

In the order recommended.  "Files" says what a team would collide on.

| bundle | what | files | expected (from section 1) | after |
|---|---|---|---|---|
| **O1** | types, redef, fold / dce (4.1–4.3) | jit/opt/ (new), 10 lines of jit/mod.rs | mandelbrot −6 %, nbody −0.5 %, the others within noise | — (this memo's agent) |
| **O3** | doubles not boxed, mixed ops (4.4) | jit/opt, kassan.rs, lower.rs, rt.rs, jissan | mandelbrot 1.83G -> about 0.5G; nbody −4 % now, more after O5 / O7 | jit-3b out of lower.rs / rt.rs |
| **O7** | `Math.sqrt` and the constant under patch points; then the other hot builtins by the stats | build.rs, lower.rs, mod.rs (deps) | nbody up to −26 % | jit-3b's builtin calls |
| **O5** | `attr_*`, ivars, `Array#[]` in line; shape-guard and load forwarding | build.rs, lower.rs, kassan.rs, jit/opt | nbody up to −36 %; Optcarrot's 273M ivar reads | **heap-4** |
| **O6** | inlining: methods, then `yield` and blocks | jit/opt, build.rs (a callee's KASSAN on demand), lower.rs, rt.rs (`jit_exit` with frames) | fib one level: about −35 %; Optcarrot unmeasured | jit-3b's native `yield`; O1 |
| **O2** | lowering-side checks (4.2), `x - const` | lower.rs, kassan.rs (a bit on `Call`) | fib −5 %, tak −3 %, mandelbrot −2 % | O1 |
| **O8** | no nil-fill for native frames | lower.rs, rt.rs / enter.rs (`jit_fill`), descriptors | fib −5 %, tak −6.5 % | jit-3b |
| **O4** | type guards out of loops with effects | jit/opt, build.rs (`Pre`'s snapshot as a function) | mandelbrot −1 %, nbody −0.2 %; loads later | O1; loads after O5 |
| **O9** | allocator | jissan | fib, tak 2–4 a call | — |
| **O10** | escape analysis, environments | jit/opt, heap | Optcarrot's blocks; unmeasured | O5, O6 |

O3, O7 and O5 are where the instructions are (1.5).  O1 is first because it is free of
collisions and O3 / O6 read its facts.

## 6. Checked, and not

Checked: the tables of section 1 (the scripts' output, the totals against `perf stat`: fib
40.5 computed / 41.14 measured a call, tak 46.0 / 44.9, nbody's machine code 866 a turn x
2.0M = 1.73G against 32.7 % of 5.56G = 1.82G, mandelbrot 237 x 7.03M = 1.67G against 84 % of
1.83G = 1.54G: the static path is the longest one, a turn that escapes is shorter).  The
builder's rules quoted in the introduction (jit/build.rs `known`, `redef`, `hoist`).  That an
invalidation patches every patch point of a body (jit/mod.rs, `BodyInfo::sites` / `len`).

Not checked: time (instruction counts only; a 5-byte `nop` costs less time than its count
says, a mispredicted guard more).  Every "expected" figure of section 5 beyond O1's is an
estimate from the tables, not a build.  ZJIT's and YJIT's passes are as docs/jit-survey.md
3.1 read them at 3732ab9a9f, not read again.  Optcarrot has no table here (its hot code is
ivar helpers, docs/jit.md 5.9; a breakdown is useful after heap-4 changes them).  The
category script reads instruction text: moves and adds inside a box sequence are counted as
moves and adds (the notes under 1.3 say how many).

## 7. O1 as built (jit-opt, 2026-12-23)

`crates/garuby/src/jit/opt/`: `mod.rs` (`run`, `Stats`), `fold.rs`, `types.rs`, `redef.rs`,
`dce.rs`; safe Rust, no new `unsafe`, no new KASSAN instruction.  `Vm::compile` (jit/mod.rs)
calls `opt::run(&mut k, patch_redef)` after it read the body's redefinition dependencies from
the KASSAN and decided `patch_redef` (2.6), then `kassan::verify`, then the lowering.

* **types.rs**: 4.1 as written.  Facts are kept for guarded values and block parameters only
  (two bits each, a bit set per block).  A definition forgets what was known of the value's
  earlier instance, so the result does not rest on the CFG being reducible.
* **redef.rs**: 4.2.  One `u64` (a bit per operator and class) and "any" per block.
* **fold.rs**: `+ - * & |` of two Fixnum constants and `+ - *` of two flonum constants, when
  the result is of the class; not a value that is a branch's condition; no division.
* **dce.rs**: constants, typed results and snapshots with no use.
* **Verified once, after the passes** (before them too in a debug build, or with
  `GARUBY_JIT_OPT=0`): a second run of the verifier on every compile cost more than the
  passes (Optcarrot, 294 bodies: the passes 2.7M instructions, a verifier run 4.8M).  The
  verifier no longer formats the place of every instruction (`kassan::At`), which pays for
  the passes: Optcarrot with `GARUBY_JIT_OPT=0` is 1.9M below, with the passes 3.2M below the
  build before (`-f 20`).
* **A wrong result, found after the merge and fixed** (jitfuzz seed 700155, and 8 of the 9
  seeds of 130001..131000 that differed): dce removed a Fixnum `/` or `%` whose result
  nothing reads, and with it the ZeroDivisionError of a zero divisor (`t0 /= (t1 % (-1))`
  with `t0` assigned again: actual no exception, expected ZeroDivisionError).  The rule
  "a typed op that is removed takes its way out with it" holds only for an op whose way out
  the interpreter finishes with no effect: an overflow does (a Bignum nobody reads), a zero
  divisor does not.  dce now keeps `FixnumArith` Div / Mod (and a Float Mod, should one be
  typed: `Float#%` raises too).  fold never touched a division; types and redef remove
  guards only.  The passes were off by default between 3d8356d and the fix.  The fuzzer
  was run after the merge, not before: it shows this in 9 of 1,000 seeds.
* `--jit-dump=kassan` prints `; kassan of funcN` (before) and `; opt of funcN (types -a,
  redef -b, folded c, dead -d)` with the function after.

**instructions:u**, min of 3, `--jit`, before (master 49e21bc's binary: OSR, builtins called
by the cache) -> after (with the fix of dce below):

| bench | before | after | |
|---|---:|---:|---:|
| fib | 1,228,542,463 | 1,213,611,403 | −1.22 % |
| tak | 4,459,646,301 | 4,434,855,264 | −0.56 % |
| loop | 568,753,504 | 568,753,524 | +20 |
| gcd | 789,446,447 | 783,445,872 | −0.76 % |
| Optcarrot | 29,563,322,407 | 29,547,706,704 | −0.05 % |
| nbody | 4,982,425,057 | 4,944,551,361 | −0.76 % |
| mandelbrot | 1,791,128,865 | 1,684,459,776 | −5.96 % |
| binary_trees | 7,385,484,985 | 7,385,508,046 | +23061 |
| alloc_small | 19,383,207,051 | 19,394,050,380 | +0.06 % |
| blocks | 2,692,374,421 | 2,690,497,991 | −0.07 % |
| yield | 1,717,684,572 | 1,687,694,917 | −1.75 % |

Against section 1: mandelbrot −6 % expected, −5.78 %; nbody −0.5 %, −0.67 %; fib "none in the
KASSAN" was wrong: the `Minus` guard of the arm that recurses is covered by the entry's `Lt`
guard (−0.5 a call).  loop's body has no guard to remove.  binary_trees' +23,061 and alloc_small's +0.06 % are
inside what their runs differ by: 5 runs each, binary_trees before 7,388,157,094 –
7,388,195,198, after 7,388,091,535 – 7,388,198,244; alloc_small before 19,396,774,159 –
19,413,036,234, after 19,374,444,930 – 19,405,020,432, after with `GARUBY_JIT_OPT=0`
19,408,823,541 – 19,418,926,727.  Without `--jit` the 11 are within 32K of before, but
alloc_small (−7,962,430; the passes do not run without `--jit`).

**Tests.**  7 unit tests in `opt/mod.rs` (KASSAN built by hand, before and after, verified);
tests/rb/jit_opt.rb (CRuby master's output: counters that pass the Fixnums or become Floats,
a loop parameter typed by a guard, guards on every way in, an operator redefined where its
guard was covered, in a loop, and in a body whose guards are not patch points, constants
that overflow or are redefined, unread results of operands that are not numbers, exceptions,
GC) in the modes of tests/run.rs (threshold 1 / 3 / 30, GC stress, exit stress, no `opt_*`);
`jit_opt_passes` in tests/run.rs (the dump, `GARUBY_JIT_OPT=0`, "0 not compiled").
**Mutations** (`gates/jit-opt/mutate.rb` of the trial; each put in, the unit tests and
jit_opt.rb in 5 modes run, taken out): 12, each caught by the unit tests or by jit_opt.rb
differing from CRuby, 8 by both; a 13th with the fix (dce removes an unread division: both).  types: a parameter is a Fixnum whatever is passed; a fact
holds if one way in has it; `guard_flonum` proves a Fixnum (unit tests only: the lowering
still tests the tag of a Float it unboxes); everything holds at the entry.  redef: any guard
covers in a body without patch points; an effect clears nothing; the entry starts with
everything checked.  mod.rs: the dependencies read after the passes (jit_opt.rb only).  fold:
a product that wraps in 64 bits (not caught at first: `3037000500 * 3037000500` wraps to a
number that is no Fixnum either; `2**32 * 2**32` added to both); a sum past the Fixnums; a
Float result that is no flonum (jit_opt.rb only).  dce: a snapshot's list is no use (unit
tests only: the verifier refuses the body, which then runs in the interpreter).

**`make test JIT=1`**, three times, each against the master of the day (the harness moved
between most runs; a file is compared alone where the runs differ):

| base | PASS lines, base | with the passes | files that differ |
|---|---:|---:|---|
| 1867449 | 422,055 | 421,592 | cov_fn88_1129.rb timed out with the passes (8 s alone with either binary, limit 15, another `make test` beside; 483 PASS / 1,176 FAIL alone with both) |
| 52390b9 | 421,798 | 421,795 | cstack_overflow_1206.rb timed out with the passes (3 PASS / 9 FAIL alone with both) |
| 49e21bc | 421,844 | 421,844 (180866e, after the merge and the fix) | cstack_overflow_1206.rb timed out again; by file the two runs are equal but for it (941 files with no failing line in both) |

In the third run the lines do not add up: without cstack_overflow_1206.rb's 3 PASS / 9 FAIL
the run with the passes has 3 PASS more and 3 FAIL fewer than the base's (the harness was
4a18ec3 for one and f5d9932 for the other; the file that commit adds, 8 PASS / 10 FAIL alone
with both, does not explain it either way).  Where those 3 lines are was not found.

cstack_overflow_1206.rb takes 15 s with master's binary and 17.7 s with this one (3 runs
each, alone), against the limit of 15, **with the same instructions** (72,088,072,714 and
72,087,898,485) and 26 % more cycles (42.3G -> 53.4G, one run each on the loaded
development machine), also with `GARUBY_JIT_OPT=0` (17.6 s): not the passes, the binary.
90 % of the cycles of both are in `code::allocate` (BASSAN's register allocation of a body
of 200,000 lines that the test `eval`s), a loop whose cycles differ between the binaries.
Cycles of fib, loop, mandelbrot and alloc_small show no such difference.  In the todo.

**jitfuzz** (generator 5c016ed, with the fix): seeds 700001..701000: jit 0, crash 0 (964
clean, 28 interp, 6 invalid, 1 timeout, 1 slow); 130001..131000: jit 1, crash 0.  The one is
seed 130061 (ZeroDivisionError expected, IndexError printed), the same with
`GARUBY_JIT_OPT=0` and with master 49e21bc's binary: not the passes (in the todo).  Before
the fix 130001..131000 had jit 9.

**Not done / not checked.**  Time.  Class and shape facts, types from comparisons (4.1).
`make test` under GC stress and exit stress with the passes (only `cargo test`'s modes and
`make test JIT=1`).  The entry's patch point and the `Call`'s (O2).

## 8. O3, stages 1 and 2 as built (jito3-float, 2026-12-23)

4.4 in four stages (the brief of the bundle); these are the first two.  Not built: doubles
through block parameters and the word made where a word is needed (stage 3), a Fixnum with a
Float (stage 4).  No new `unsafe`, no new KASSAN instruction.

**Stage 1: an exit makes the Float of a double** (9d5e9a5; the machine code of a body does
not change but for the tail of its exits).

* jissan: an exit's store may be an `F64` value.  Its place is `Place::Xmm(n)` (word
  `XMM_WORD + n` of the saved words) or `Place::StackF64(n)` (the native frame, as
  `Stack(n)`).  The tail reserves 16 words above the seven integer registers
  (`SAVED_WORDS` 8 -> 24: one `lea` where the `push` of the padding was) and writes
  xmm0-15 there only in a function one of whose stubs has a double in a register (16
  `movsd`, cold).
* garuby: `ExitInfo::doubles` counts the stores whose place is a double; they are kept
  after the others.  `Vm::jit_exit` stores the words, then `jit_exit_box` (cold) makes
  each Float: `Value::flonum`, or `new_float_object` with `sp` set, and stores it in its
  register before it makes the next (docs/jit.md 4.2: every root of the frame is in the
  frame when the allocation collects).  One double in two registers is one object.
* KASSAN: `Place::Double(n)`, value `n` of the snapshot's list as its double.

**Stage 2: `Repr`** (edf8318).  `Kfunc::repr[v]` is `Word` or `Double`; `opt/repr.rs`
runs last (after dce) and makes `Double` every `FloatArith` result whose uses are all
operands of `FloatArith` / `FloatCmp` or entries of snapshots; it rewrites those entries to
`Place::Double`.  A use by anything else (an `Interp`, a guard, an argument of an edge, a
return or a branch) keeps the word, so a value that goes round a loop is a word (stage 3).
The verifier: the word of a `Double` value is read nowhere, `Place::Double` names a
`FloatArith` result, only such results are `Double`.  The lowering (`FloatArith`) makes
no word of a `Double` result.

* **A `Double`'s op does not leave** (4.4 says so of stage 3; the brief kept "leaves if
  the result has no flonum" for stage 2).  The test for a flonum is the box itself (the
  rotated word's low bits), and nothing in machine code reads the word; the double of
  -0.0, an infinity or 1e300 is right as it is for the float ops that read it, and the
  exit makes the Float object.  So the op's snapshot is used by its redefinition guard
  only, and dce's "a typed op that is removed takes its way out with it" is not needed
  for it.
* **What that does to the profile.**  Before, a product that was -0.0 left machine code,
  the interpreter did the op and recorded "a Float with no flonum" at the op that read
  it, and the next body had `float_* or interp` there (docs/jit.md 5.3).  A `Double` is
  not seen by the interpreter unless an exit is taken with it alive.  mandelbrot: the
  last body of `mandel_row` had 2 such forms (`2.0 * zr * zi` and `+ ci`); it has none
  (`--jit-dump=kassan`, both binaries), 5 bodies are compiled where 6 were, 1 exit is
  taken where 2 were.  The other way round, an exit that makes a Float object teaches the
  interpreter's profile at the op it resumes at, and the next body reads words there
  (the value is no `Double` any more): right, and slower, until stage 3 makes the word in
  machine code.
* `GARUBY_JIT_OPT=0` runs no pass, so no value is `Double`.  `--jit-dump=kassan` prints
  `doubles N` in the `; opt of` line and `rN <- double #n` in a snapshot.
  `GARUBY_JIT_STATS`: `exits: N records with doubles; doubles boxed at exits: N as
  flonums, N as Float objects`.

**instructions:u**, min of 3, master 315f990's binary -> stage 2:

| bench | `--jit` before | after | | no JIT before | after |
|---|---:|---:|---:|---:|---:|
| fib | 1,213,608,730 | 1,213,605,554 | −3,176 | 9,916,641,198 | 9,916,635,518 |
| tak | 4,434,832,928 | 4,434,830,727 | −2,201 | 32,558,576,104 | 32,558,572,186 |
| loop | 568,747,593 | 568,744,161 | −3,432 | 5,717,761,617 | 5,717,756,140 |
| gcd | 783,445,899 | 783,435,934 | −9,965 | 7,023,550,949 | 7,023,545,631 |
| Optcarrot | 25,478,948,886 | 25,479,431,392 | +0.002 % | 45,336,712,572 | 45,336,657,954 |
| nbody | 4,669,776,311 | 4,282,032,583 | −8.30 % | 14,240,677,486 | 14,240,672,655 |
| mandelbrot | 1,680,154,150 | 628,222,246 | −62.61 % | 6,911,389,096 | 6,911,384,407 |
| binary_trees | 5,120,832,296 | 5,120,840,499 | +8,203 | 7,135,767,074 | 7,135,761,197 |
| alloc_small | 11,571,371,297 | 11,571,401,565 | +30,268 | 12,068,264,458 | 12,068,262,668 |
| blocks | 1,753,928,258 | 1,753,914,742 | −13,516 | 3,393,658,946 | 3,393,652,924 |
| yield | 1,292,100,249 | 1,292,104,042 | +3,793 | 5,482,082,191 | 5,482,076,763 |

`p 1`: 17,652,401 -> 17,646,929; with `--jit` 18,329,318 -> 18,323,736 (min of 3, measured
together).  Stage 1 alone, `--jit`: every bench within 0.008 % of before (Optcarrot
+1,842,910, nbody −71,959, the others under 30,000).

**A turn of mandelbrot's inner loop: 217.7 -> 69.0 instructions.**  Measured, not counted in
the dump: the run with `max_iter` 1000 less the run with 100, divided by the 54,541,787
turns between them (61,572,343 − 7,030,556, counted by CRuby); the same rows and pixels in
both, so what differs is full turns.  (1.3's 237 is the static path before O1; O1 took 15.)
4.4 expected about 180 for this stage: the six exit-only boxes.  It is less because 10 of
the 12 Float results of the loop are `Double` (also `2.0 * zr`, its product, `cr` and
`ci`), because their ops have no flonum test, and because the two `float_* or interp`
forms are gone.  Which of the three gives how much was not measured.  nbody was not
looked at.

**Tests.**  jissan: `random_programs_d` (500 programs with doubles among the stores of
their exits, compared with the reference evaluator; it checks that more than 20 exits read
a double from a register and more than 20 from the native frame).  garuby: unit tests of
the verifier's rules (kassan.rs `doubles`) and of the pass (opt/mod.rs `doubles`);
tests/rb/jit_float_exit.rb against CRuby master's output, in the modes of tests/run.rs:
exits taken with doubles alive that have a flonum and that have none (-0.0, NaN, the
infinities, 2^-255 and its neighbours, 1e300), read after the exit by float ops, across a
call, 18 at once (some in the native frame), three Float objects at one exit, by
`ensure`, with an operator redefined in the
middle, with a heap value read before the double is made (whether it is in a machine
register at the exit was not looked at); `jit_doubles_at_exits`
(tests/run.rs) reads the statistics: threshold 1, with GC stress, with exit stress 3, with
both: more than 10 flonums and more than 4 Float objects made at exits each; none with
`GARUBY_JIT_OPT=0`; mandelbrot's loop has `doubles 8`.

* **Exit stress and doubles.**  `GARUBY_JIT_EXIT_STRESS=N` leaves at every N-th guard run
  of the VM.  With N = 1 or 2 no exit is ever taken with a double alive (a double exists
  after its op's guards passed: jit_float_exit.rb makes 0 Floats at exits under them).
  With 3 the functions whose first float op guards two operands made none either; those
  with one operand to guard (`x * 2.5`) do.
  A function is compiled again after its exits, and a site that saw a Float object is
  typed no more, so each function of the test is exercised a few times only: the test
  defines one function per pair of operands (`first0` ...).

**Mutations** (21 one-line wrong edits, each put in, built, the tests run, taken out):
caught 20.  By jissan's tests: the offset of the xmm words in the tail, the tail never
saving them, saving 8 of the 16, a double of the native frame reported as a word.  By the
unit tests: the pass ignoring a terminator's use, an `Interp`'s use, not rewriting the
places.  By `jit_doubles_at_exits` (the output or the counts): -0.0 made 0.0, the sign
of a flonum, the sign of a Float object, a flonum for a double that has none, no Float
made at all, `sp` not set before the allocation, another xmm word, an integer register
read for an xmm word, the doubles stored before the words, a native-frame double taken
for a word, the lowering boxing the wrong half.  Two were not caught at first and are
since the test has `frame0`... and `order0`...: the native frame's slot off by one (18
doubles alive, each another value), and the Floats of an exit stored only after all were
made (three objects at one exit, under GC stress).  **Not caught: `same_place` always
false** (one double in two registers makes two objects): no stage-2 program can see it.

**jitfuzz.**  The generator first (c6c1ba7): Float `while` loops (the shape of
mandelbrot's), `Math` (also with -1, Integers, a Rational, and `Math`'s functions
redefined, undefined, prepended), Floats at the edges of the flonums (2^-255 and its
neighbours, 2^257, 1e300, 1e-300, 2^53) and Integers past 2^53.  With it, master
315f990's binary, seeds 800001..800300: jit 0, crash 0 (293 clean, 4 interp, 2 invalid,
1 timeout: seed 800254, the interpreter's `Integer#gcd` with `%` redefined, in the todo).
Stage 2's binary (edf8318): 130001..131000: jit 0, crash 0 (961 clean, 34 interp, 4 slow,
1 invalid); 700001..701000: jit 0, crash 0 (972 clean, 23 interp, 2 slow, 3 invalid).
rubyharness, the files `float* math* numeric* complex* rational* integer*` with
`GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1`, with GC stress and with exit stress 3: the same
PASS and FAIL lines as master's binary in each (float 362 / 34, math 107 / 0, numeric
458 / 101, complex 231 / 64, rational 391 / 116, integer 148 / 47).

**Not done / not checked.**  Time.  `make test` as a whole (the manager's gate).  The
identity of one double in two registers (`same_place`): no stage-2 program can see it,
since a `Double` has no word use.  The part of the gain that each of the three causes
above gives.  The variant that keeps the flonum test for `Double`s.

## 9. O3, stages 3 and 4 as built (jito3-float, 2026-12-23)

The rest of 4.4, on stage 2 (8).  No new `unsafe`.  One new KASSAN instruction,
`int_to_float` (a conversion of a Fixnum; there is still no `Box` / `Unbox`: which values
are doubles is `Kfunc::repr`, and the lowering makes the conversions).

**Stage 3: a block's parameter is a double** (bd8f782).  `kassan::Doubles` holds what makes
a set of values the `Repr::Double`s of a function; `opt/repr.rs` takes the most that hold
together (it starts from every float result and every parameter and takes out what breaks
a rule, until nothing does), and `kassan::verify` asks the same questions of the result.

* A double is a `float_*` or `int_to_float` result, or a parameter of a block other than
  the first that every edge into the block has an argument for.
* A parameter is a double if each argument is (a) a flonum constant, (b) a value with a
  `guard_flonum` in the edge's block or one that dominates it, or (c) a double that
  nothing reads after the edge and that the edge passes once (**one owner**: see below).
  The pass also takes out a parameter that no double comes into (its arguments have
  words: making their doubles on the edge and the word again later gains nothing).
* A double is read by float ops, by snapshots (`Place::Double`, in one register only),
  and as the argument of an edge into a parameter that is a double.  An instruction of
  the interpreter (`Interp`, `Call`, `Attr`, `float_* or interp`, a `Try`'s, `return`)
  reads its **word**, if nothing reads the value after it.  Not a guard, a Fixnum op, a branch or
  an edge into a parameter with a word.
* The lowering: a double parameter is an `F64` parameter of TOSSAN with no home
  (`Lower::check` allows that); `Lower::edge` gives it the double of its argument
  (`Fconst`, the flonum's decoding, or the double it is).  `Lower::word` makes the word
  where the interpreter reads it: `box_float`, and for a double with no flonum a call of
  `Vm::jit_new_float` (cold; `jit_new_float_top` in a body that is not native, which has
  no frame record of its own to bring up to date).
* With the heap paths in line (jit.md 5.14, merged later): `Lower::interp` and `Lower::attr`
  make the words before the path in line and its other path part, `attr` after its patch
  point (an exit there makes the Float itself).

**One Float of one double.**  A Float that is no flonum is an object: CRuby's `equal?`
tells two apart (`a = x * y; [a, a]`: one object; `x * y` twice: two).  So a double may
become a word once: at the one instruction that reads its word (the last thing that reads
the value), or at an exit taken before that (the body ends there).  An edge hands the
double on to the parameter (c), which is then the one that may be made a word.  A value
that would need two words (read by the interpreter and again later, passed twice, in two
registers of a snapshot) is not a double: it has its word from its op, as in stage 2.
`jit_exit_box`'s branch for one double in two registers is gone (a `debug_assert`).

**The allocation is in machine code, so a collection is.**  `jit_new_float` sets `frames`
and `sp` as `jit_exit_box` does and calls `new_float_object`.  What is live across the call
is in its register of the frame (jissan's rule for a value with a home that lives across
a call) or is a double (xmm or the native frame: no root).  A word made just before, for
the same instruction, has the double's register as its home.

**Not as 4.4 has it: a result's word is made by its op, not where it is needed.**  Built
first the other way (every float result a double, its word made late or, with a word, by
a call instead of leaving) and measured: nbody 4,282.0M -> 4,327.3M (+45M).  jissan's
allocator cuts the range of every value that is live across a call *where the call stands
in the layout*, also when the call is in a cold block that the fast path jumps over: each
such call costs a store and a reload of the values around it.  So: a float **result**
that the interpreter reads has its word from its op, which leaves if there is no flonum
(stage 2); only a **parameter**'s word is made late (what goes round a loop pays once,
after the loop).  With that nbody is 4,283.0M.  To do: a call that the allocator need not
cut for (the callee saves every register), then results too (todo).

**Stage 4: a Fixnum with a flonum** (bd8f782).

* The interpreter's own case (`Vm::opt_float`) does `+ - * /` and `< <= > >=` on a flonum
  and a Fixnum with |n| <= 2^53 as doubles, and the send otherwise.  2^53 is where a
  double holds every Integer: there the double is the Integer, so the op on doubles is
  the op on the numbers, for the comparisons too.  (CRuby adds with `(double)n` for any
  Fixnum but compares exactly: `9007199254740992.0 < 9007199254740993` is true, and the
  doubles are equal.  The JIT takes the same range as the interpreter, for both.)
* The profile has two new bits, `SAW_FIX_FLO` and `SAW_FLO_FIX` (which operand is the
  Fixnum; `opt_float` recorded `SAW_FLOAT` for both before).  `Build::typed_at`: a site
  that saw one of the two and nothing else, or was never run and has one sure operand of
  each class, is typed (not in a function's last body); a site with more is as with
  `SAW_FLOAT` before.
* KASSAN: `guard_fixnum` of the one operand, `guard_flonum` of the other,
  `guard_not_redefined` of the **receiver's** class, `vN = int_to_float v @state`, and the
  `float_*` op.  `int_to_float` leaves unless |n| <= 2^53 (`sar`, `add 2^53`, an unsigned
  compare with 2^54, `cvtsi2sd`); its result has no register and is always a double.  Of
  a constant, the lowering computes it (`Fconst`); the instruction is still there, under
  the op's snapshot, so that the constant's register is live in that snapshot (the
  interpreter's op reads it if the op leaves: found by tests/rb/jit_float_mixed.rb, where
  `x * 2` read nil after an exit).  A comparison that cannot leave has a `const` instead.
* `Build::hoist` takes each operand's class (a loop of mixed ops alone has its guards
  before it).  `Vm::jit_exit_learn`: an exit at a site typed this way is given up as for
  flonums (two Fixnums there are recorded; anything else the interpreter's send records).
* `==` / `!=` of a Fixnum and a Float, `%`, `**`, `divmod`, `Float#coerce`: the
  interpreter's op, as before.

**instructions:u**, min of 3, master 315f990's binary -> bd8f782 (the stage 2 column of 8
is between them; the branch has master 903e2e9 merged since):

| bench | `--jit` before | after | | no JIT before | after |
|---|---:|---:|---:|---:|---:|
| fib | 1,213,608,730 | 1,213,614,960 | +6,230 | 9,916,641,198 | 9,916,642,158 |
| tak | 4,434,832,928 | 4,434,842,976 | +10,048 | 32,558,576,104 | 32,558,577,178 |
| loop | 568,747,593 | 568,753,630 | +6,037 | 5,717,761,617 | 5,717,762,775 |
| gcd | 783,445,899 | 783,456,928 | +11,029 | 7,023,550,949 | 7,023,552,376 |
| Optcarrot | 25,478,948,886 | 25,480,255,357 | +0.005 % | 45,336,712,572 | 45,342,749,496 |
| nbody | 4,669,776,311 | 4,282,971,735 | −8.28 % | 14,240,677,486 | 14,240,679,951 |
| mandelbrot | 1,680,154,150 | 235,800,879 | −85.97 % | 6,911,389,096 | 6,911,390,460 |
| binary_trees | 5,120,832,296 | 5,120,855,528 | +23,232 | 7,135,767,074 | 7,135,767,958 |
| alloc_small | 11,571,371,297 | 11,571,430,822 | +59,525 | 12,068,264,458 | 12,068,266,589 |
| blocks | 1,753,928,258 | 1,753,946,011 | +17,753 | 3,393,658,946 | 3,393,660,061 |
| yield | 1,292,100,249 | 1,292,110,343 | +10,094 | 5,482,082,191 | 5,482,083,014 |

`p 1`: 17,652,799 -> 17,653,324; with `--jit` 18,330,280 -> 18,330,615 (min of 3, measured
together).  mandelbrot from stage 2: 628,222,246 -> 235,800,879.

**A turn of mandelbrot's inner loop: 69.0 -> 29.0 instructions** (8's method: the run with
`max_iter` 1000 less the run with 100, 1,817,969,068 − 235,966,075, over 54,541,787
turns).  `mandel_row`'s last body has no `interp` and no `float_* or interp`: `zr` and `zi`
are parameters of the inner loop's header as doubles, `2.0 * x / w - 1.5` is
`int_to_float` and float ops (`doubles 22`), and the body takes no exit in the run but its
last.  Left in a turn: the 9 float ops and the compare, the counter's add with its
overflow check, the two compares and branches of the loops, moves between xmm registers
on the back edge.  `int_to_float` of `w` is computed again for every pixel (no CSE yet).

**Why nbody lost 8.3 % in stage 2** (asked after 8; nothing in stages 3 and 4 changes
nbody: its loops call `Math.sqrt` and read attributes, so no parameter is a double and the
same 20 values are).  The last body of `advance` has 30 float results; 20 are doubles: 17
of the 24 in the pair loop's block and 3 of the 6 in the block that moves a body
(counted in `--jit-dump=kassan`: the values that a snapshot has as `double #n`, by
block).  A step runs the first block 10 times and the second 5: 185 results a step
that get no word.  The run has about 220,000 steps (2,199,931 sends of `Math.sqrt`, 10 a
step), and 387.7M instructions less is 1,762 a step: **9.5 instructions for each result
that is not boxed**.  That is the size of what the lowering emits for a word (the bits out
of the xmm register, the rotation, the test for a flonum with its branch, and the store
into the frame's register, which every value that lives across one of the loop's calls
gets); which of these instructions it is was not measured one by one.

**The findings of 8, after this.**

* `zr`, `zi` go round the loop as words: no more (above).
* An exit that makes a Float object teaches the profile, and the next body has
  `float_* or interp` at the op it resumed at: still so.  Such an op reads its operands'
  words; a double parameter that it reads last stays a double (its word is made there, by
  the call if there is no flonum), a result does not.  Built and taken out again: a pass
  that turns `float_* or interp` whose operands are proved Floats back into the typed op.
  It needs the result not to leave for want of a flonum, or the body leaves at that op
  for ever (the profile has nothing new to learn there), and a result with a word leaves
  (above).  It waits for the same call as results do.
* `same_place` (one double in two registers) could be made always false with no test
  failing: the case cannot arise any more (the rule above, and the verifier's test of
  it), and the branch is gone.
* Exit stress: the box counts are of `GARUBY_JIT_EXIT_STRESS` 6, 7 and 8 for
  jit_float_flow.rb (with 2 and 3 no exit is taken with a double alive there; 3 is what
  jit_float_exit.rb is built for).

**Tests.**  Unit tests of `Doubles` through the verifier (kassan.rs `doubles`: the word
read as the last use or before it, by an instruction that may leave, two registers) and
of the pass (opt/mod.rs `doubles`: an edge into a parameter that `return` reads).
tests/rb/jit_float_flow.rb and jit_float_mixed.rb against CRuby master's output, in
tests/run.rs (`jit_float_flow`, `jit_float_mixed`): thresholds 1, 3 and 30, GC stress, exit
stress 3, 6, 7, 8, `GARUBY_JIT_OPT=0`; `jit_float_flow` checks that Floats are made at
exits (as flonums and as objects) and in machine code (more than 15 objects, also under
GC stress).  flow: accumulators read after their loop, by `return`, in an Array, an ivar,
an argument, `binding`, a block, the message of an exception raised in the turn; `equal?`
of the same value at two places; a local that is a Float on one branch and an Integer on
the other; the loop entered while it runs (OSR); Integers, Rationals and nil at the same
sites; `Float#*` redefined.  mixed: 15 Floats (flonums and not, NaN, infinities, both
zeros, 2^53, 2^62) with 15 Integers (0, ±1, 2^53 − 1, 2^53, 2^53 + 1, 2^62 − 1, −2^62,
2^62, 2^64, −2^70) through every typed op both ways round, constants, loops whose counter
is an operand, then `Float#coerce`, `Integer#+`, `Float#*`, `Integer#<`, `Integer#*`
redefined one after the other.  Then bodies that saw a flonum and a small Fixnum only, called
at 2^53 − 1, 2^53, 2^53 + 1 and 2^62 − 1 (the comparisons tell `int_to_float`'s range), and
in flow two loops in a row whose Floats the second takes over (`two_loops`, `twice`).

**The fuzzer** (generator 7ff95e0: `st_fflow`, Floats that leave a loop as objects and a
Float with an Integer at 2^53), the binary of bd8f782: seeds 130001-131000, 700001-701000
and 820001-821000 have no crash; one seed of 3,000 is counted `jit` (820897), and is the
interpreter's bug, not the JIT's: a method with a required and a rest parameter whose
value is nil, called with a splat, returns a value of the caller's frame without `--jit`
(master 315f990's binary too; `tools/jitfuzz/found/interp_splat_call_nil_result.rb`, todo).

## 10. O7, sends of known builtins as instructions (jito3-float, 2026-12-23)

The first part of the bundle O7 (5): six builtins whose send becomes one instruction, on
the doubles of 8 and 9.  No new `unsafe` (102 before and after).  Commit 6019a5c; the
generator is 42e2204.

**Which sends.**  `Vm::jit_known` (rt.rs) reads a send site's inline cache when the body is
built.  The site is known if the cache holds a builtin that `Vm::def` made for the
receiver's own class under the name of the send (not an alias, not a module's method, no
block, splat or keywords), and it is one of:

| send | instructions (after one snapshot and `guard_method`) | leaves when |
|---|---|---|
| `Math.sqrt(x)` | `guard_is recv, <Math>`; `num_to_float x` (or `guard_flonum`); `float_sqrt` | the receiver is not the module; `x` is no flonum and no Fixnum of at most 2^53; `x` < 0 or NaN |
| `Float#abs`, `-@`, `to_f` | `guard_flonum recv`; `float_abs` / `float_neg` / `float_same` | the receiver is no flonum |
| `Float#to_i` | `guard_flonum recv`; `float_to_int` | no flonum; the result is no Fixnum (NaN and the infinities too) |
| `Integer#to_f` | `guard_fixnum recv`; `int_to_float`; `float_same` | no Fixnum; \|n\| > 2^53 |

Whatever leaves is done by the interpreter's send at the same pc, so an exception
(`Math::DomainError`, `FloatDomainError`, `TypeError`), its message and its backtrace are
the interpreter's, and so are a Bignum, a Rational, a Float that is no flonum.  The results
are `Repr::Double` where the rules of 9 allow (`float_to_int`'s is a Fixnum word).

**The new instructions** (kassan.rs; printed by `--jit-dump=kassan`, checked by `verify`):

* `guard_method dN @state`: a patch point and nothing else in machine code.  `Kfunc::deps`
  is the list of (class, name) the body depends on (printed `dN: class C, :name`); they go
  into `Jit::deps`, the same list as a native call's, so `Vm::jit_methods_changed` throws
  the body away when a method of that name is defined, removed or mixed in anywhere.  A
  body with a dependency and no native call is told too (`Jit::has_deps`).  `redef.rs`: a `guard_method` is a patch point
  passed, so the redefinition guards after it in the block are covered as by any other.
* `guard_is v, bits @state`: the word of `v` is `bits`.  Classes and modules are
  immediates, so "the receiver is `Math`" is one compare with a constant and reads nothing
  from the heap.  The constant `Math` itself is still read by `jit_const` (below).
* `num_to_float v @state`: the double of a flonum or of a Fixnum of at most 2^53, leaves
  for anything else.  types.rs makes it `int_to_float` or `float_same` when it knows which.
  It has no register: its word is never read (`verify` says so).
* `float_sqrt` / `float_abs` / `float_neg` / `float_same` (`FloatUn`), `float_to_int`.
  `float_sqrt` is `guard x >= 0.0` (false for NaN), `x + 0.0` (so that -0.0 gives 0.0, as
  the builtin does), `fsqrt` (TOSSAN's new op: `sqrtsd`).  `float_abs` and `float_neg`
  work on the bits.  `float_to_int` is `cvttsd2si`, whose answer for what has no i64 is
  `i64::MIN`; doubling it for the tag overflows there as it does past a Fixnum.
* `Float#to_f` gives its receiver, the same object.  So a `float_same` breaks "one Float of
  one double" (9) if both are doubles and the receiver is read later: `Doubles::faults`
  takes the result out then (it has a word, or leaves if there is no flonum).  6019a5c had
  not that rule: `s.equal?(s.to_f)` #=> false for a Float past the flonums that had gone
  round a loop (expected: true; the audit before the merge, 2026-12-23).  The generator now asks it
  (`__ftf`): it found the old binary's error in 4 of 200 programs.
* dce: `float_abs`, `float_neg`, `float_same` are pure; `float_sqrt`, `float_to_int` and
  `num_to_float` stay when nothing reads them, because they may leave (the mistake of O1
  with the zero divisor).

**What tells the cases apart.**

* `Math.sqrt` redefined (a singleton method of `Math`, or `sqrt` defined anywhere): the
  patch point of d(Math's singleton class, :sqrt).
* `Math` rebound to another module: the receiver is another word, `guard_is` leaves.
* `sqrt(x)` after `include Math`: the cache's class is not Math's singleton class, the
  site is not known and stays a send.
* `Integer#to_f` redefined: CRuby's `Math.sqrt` calls it for an Integer.  `jit_known` looks
  at build time whether it is the builtin; if so the body depends on (Integer, :to_f) too
  and converts Fixnums itself; if not, the argument has `guard_flonum`.  (Found by the
  test at threshold 2 and exit stress 11: a body rebuilt after the redefinition converted
  the Fixnum itself; the dependency alone guards later changes only.)
* A site that keeps leaving: when a body is given up for the exits of a `Send`'s pc,
  `SAW_OTHER` is recorded at the site, and the next body has the send there.  In a
  function's last body (`MAX_BODIES`) no site is known.

**`==` and `!=` of a flonum and a Fixnum** (left as `Interp` in 9): `jit_profile` records
`SAW_FIX_FLO` / `SAW_FLO_FIX` for them when the Fixnum is of at most 2^53, and the site is
`int_to_float` and `float_eq` / `float_neq`.  Comparing the doubles is exact in that range,
as CRuby's comparison is; past it the op leaves.  The test for the mixed case is in a
function of its own (`jit_profile_mixed`) that only two immediates reach: inside
`jit_profile` it cost alloc_small 11 instructions an op done by the interpreter (+0.62 %;
its `+` of a String comes through there), found with callgrind by function.

**A guess taken back.**  A body built before the profile saw anything guesses Fixnums and
puts what it assumed into the profile (so that an exit there teaches nothing new, 5.3 of
jit.md).  In nbody the first body of `advance` assumed "Fixnum and flonum" at sites that
only ever see flonums (a `float_sqrt` result is surely a Float, the other operand was
guessed); after it was given up the profile had `SAW_FIX_FLO` and `SAW_FLONUM` there, and
the next body had `float_* or interp`.  With the sqrt as an instruction nbody went from
4,283M to 4,206M only.  `Jit::assumed` now holds (body, site, bits newly set), and
`jit_record_new` takes them out again when that body is given up for types it had not
seen (but for the bit just seen).  tests/run.rs `jit_guess_taken_back`.

**Numbers** (instructions, user mode, the development machine; `garuby-s4` = 2df74ed
against 6019a5c, one run each: runs of one binary differ by less than 0.001 % here).

| bench | `--jit` before | `--jit` after | | no JIT before | no JIT after |
|---|---|---|---|---|---|
| fib | 1,213,615,034 | 1,213,617,799 | +0.000 % | 9,916,642,090 | 9,916,642,010 |
| tak | 4,434,842,260 | 4,434,845,500 | +0.000 % | 32,558,576,694 | 32,558,577,614 |
| loop | 568,753,784 | 568,755,005 | +0.000 % | 5,717,762,584 | 5,717,761,975 |
| gcd | 783,456,305 | 783,454,005 | -0.000 % | 7,023,551,702 | 7,023,552,406 |
| optcarrot | 25,481,509,694 | 25,482,945,912 | +0.006 % | 45,336,702,067 | 45,336,708,385 |
| nbody | 4,283,058,737 | 3,577,714,230 | -16.468 % | 14,240,678,837 | 14,240,680,138 |
| mandelbrot | 235,804,996 | 235,845,493 | +0.017 % | 6,911,390,029 | 6,911,391,028 |
| binary_trees | 5,120,876,278 | 5,120,897,875 | +0.000 % | 7,135,767,838 | 7,135,768,323 |
| alloc_small | 11,571,389,393 | 11,559,447,784 | -0.103 % | 12,068,268,029 | 12,068,269,271 |
| blocks | 1,753,939,138 | 1,753,963,824 | +0.001 % | 3,393,659,579 | 3,393,659,698 |
| yield | 1,292,129,932 | 1,292,104,664 | -0.002 % | 5,482,083,378 | 5,482,083,961 |

`p 1`: 17,654,150 -> 17,653,894 without the JIT, 18,330,045 -> 18,330,275 with `--jit`.
As merged, on master f63990b (heap paths and allocation in line; the least of 3 runs), with
`--jit`: nbody 2,506,225,627 -> 1,795,879,512, alloc_small 9,172,416,463 -> 9,160,516,024,
mandelbrot 235,449,974 -> 235,536,176, optcarrot 14,028,824,572 -> 14,033,240,963; the
other seven at most +0.006 %; without `--jit` all eleven within 0.001 %.
nbody's ops done by the interpreter's code: `Send` 2,199,931 -> 199,971 (the 1,999,960
sends of `Math.sqrt` are gone; `GARUBY_JIT_STATS`).  A loop of `s += Math.sqrt(x)`: 462 ->
135 instructions a turn, most of what is left being the constant's read.  Time was not
measured (no sp4 run).

**Not done.**

* The constant `Math` is still `jit_const` (a call into the VM each time; about 1 % of
  nbody).  A constant under a patch point needs the VM to tell the JIT when a constant is
  set or removed and a guard of the cref; that is in the frames' and caches' area.
* Other `Math` functions by a helper (`sin`, `cos`, ...): none of the 11 benches calls one.
* A loop with a known send keeps its guards inside (the hoisting of 4.6 is not built).
* `Float#==` with a Float that is no flonum, `Integer#to_f` past 2^53, `Float#to_i` past a
  Fixnum: the interpreter's send, as before.

**Tests.**  tests/rb/jit_known_sends.rb against CRuby master's output, in
tests/run.rs `jit_known_sends`: the interpreter, `GARUBY_NO_OPT=1`, thresholds 1, 2, 3 and
30, `GARUBY_JIT_OPT=0`, GC stress with poison, exit stress 2, 3 and 11; then that the
instructions are in the dump, that a body whose only dependency is a builtin is thrown
away when the method is defined, and that a site that keeps leaving becomes a send.  The
program: `Math.sqrt` of negatives, -0.0, NaN, the infinities, Fixnums up to 2^53 and past
it, a Bignum, a Rational, a String, nil; `Math.sqrt` redefined in the middle of a loop,
`Math` rebound, `include Math`, `Integer#to_f` redefined; `Float#to_i` at the Fixnum
limits, of NaN and the infinities; `-0.0.abs`, `-(0.0)`, `0.0 == -0.0`, `NaN == NaN`,
`1 == 1.0`, `2**53 + 1 == (2**53 + 1).to_f`; each of the Float methods redefined; the line
of an exception in the backtrace.  Unit tests `known_sends` (kassan.rs: the verifier;
opt/mod.rs: the passes).

**Mutations** (each applied alone, the tests of known sends and of Floats run): the
receiver's guard, the class guard, `x >= 0`, the Fixnum range of `to_i`, NaN under `==` and
`!=`, `float_sqrt` / `float_to_int` made pure in dce, the `Integer#to_f` question, the
flonum test of `num_to_float`, `SAW_OTHER`, the guess taken back, the second site's
dependency: each fails a test.  Two passed at first and have tests now: no patch point (the
method redefined by the very call that makes the argument, with no other patch point
between) and no `x + 0.0` (`1.0 / Math.sqrt(-0.0)`, where only a double op reads the
result's sign).  One passes and is no error: without the 2^53 test of `num_to_float`,
`cvtsi2sd` rounds as `(double)n` in C does, which is what CRuby takes the root of.

## 11. What Optcarrot's steady frame did outside of machine code (oc-5, 2026-12-24)

The breakdown is ~/ruby/src/trials/2026-12-24-garuby-optcarrot-gap/README.md.  Numbers: `--jit`, instructions,
the development machine.  A turn of a loop with the operation, the empty loop (7) included:

| operation | before | after |
|---|---:|---:|
| `@r.rotate!(8)`, 16 elements | 430 | 168 |
| `@r[3, 8] = @s` | 738 | 191 |
| `@t.pack("v*")`, 10 elements | 45,651 | 1,132 |
| `@o << 1`, 512 elements and more | 94 | 57 |
| `-@a` | 294 | 22 |
| `K`, a constant | 54 | 15 |
| `@a % 8` | 31 | 19 |
| `case` of an Integer, the third of `when 2, 3, 4, 5` | 834 | 19 |
| `case` of a Symbol, the third of three | 1,282 | 17 |
| `case` of a Float, `when Integer, String, Float` | 1,232 | 553 |

**Leaves** (`kassan::Leaf`): a builtin with a helper of its own.  `rotate!(n)` and `a[i, n] = b` are plain sends; when the
site's cache holds Array's builtin as the body is made, machine code calls `Vm::jit_rotate` / `jit_aset_part` with the
operands.  The helper asks the cache again (serial, class, owner and name of the method), the frozen bit and its own usual
case; anything else is `MISS` and the send as before, so errors and conversions have one place.  A helper of this kind
does not collect, raise or call Ruby code.  There is no patch point: the cache's test is the guard.

**A push to a large block**: `words` 0 in the block's header says "large", the capacity is in the word before
(`heap::LARGE_CAP_BACK`).  Read only when the small test failed, so a small Array pays nothing.

**`>>`** is `fixnum_shr`: a width of 0 to 62, any other leaves.  On tagged words `(x sar k) | 1`.  dce keeps it, for a negative
width may raise.  `even?`, `odd?`, `zero?`, `-@`, `~`, `succ`, `pred` are known sends (10) made of the ops there are.

**Constants** (jit/consts.rs).  A `get_constant` is the value that the lookup gives when the body is made:

* A Fixnum or a flonum is a `const`, so that the ops on it are typed and fold.  Anything else is `load_const kN`, one load from
  `Jit::const_vals`, an array at a fixed place in the VM that the collector traces; the code holds no address.
* `guard_method dN` with a dependency of the kind `CONST_DEP` is the patch point.  `Vm::consts_changed(name)` is called after
  whatever changes a table of constants or what is searched (a constant set, a class made, `remove_const`,
  `deprecate_constant`, `include`): each constant of the name is looked up again, and the bodies that depend on one whose value
  is another now are thrown away.  A constant that changed three times stays the interpreter's.  A checking build compares all
  of them after each helper (`Vm::jit_check_consts`): a missing notice is a panic there.
* `guard_cref c`: the frame's lexical scope is the one the constants were found in.  Once a body (a frame's scope does not
  change).  The record of a frame that machine code pushed does not say its scope: `Jit::scopes` has the scope of each function
  as far as the compiler met it, and when it meets a second one the function's bodies with constants are thrown away.  A block's
  record is made for the question (`Vm::jit_cref`).
* Not in line: a constant that is not defined yet, one of a scope with an object's singleton class (it would keep the class
  alive), and any once a constant is deprecated.

**`%` and `/` by 2^k**: `x and (2^(k+1) - 1)` and `(x sar k) | 1` on the tagged word.  Ruby rounds down, so both hold for a negative `x`.
Another constant divisor would be a multiplication by its reciprocal.  Counted by hand, not built: about 8 instructions
for the 10 there are, and a new op of jissan (the high half of a product).  So it saves next to no instructions, only the
latency of the division, which was not measured.  Not done.

**`opt_eqq`** (docs/bassan.html) is `===`.  `Vm::eqq` answers without a call while the method is the builtin.  In a body a Fixnum of a
`when` is `fixnum_cmp`; a Symbol, nil, true or false is the same compare of words, under patch points of `===` and `==` of its class;
the rest is the helper `jit_eqq`.

**What tests found.**  `Sites` of a function made again too often (`MAX_REDONE`) is the default one: `same: 0` there said "`===` is not
redefined" (`words(1)` #=> nil, expected :false, after four classes had `===` redefined in turn).  It is an `Option` now.

**Mutations** (gates/oc-5/mut.py: 28, each built and run on the new tests in 21 modes): 24 are found, six of them only after
tests/rb/jit_const_scopes.rb and two more cases were written.  The other four change no output: `push-room` compares a tagged
length with an even number, so `<=` is `<`; without the two that ask for deprecated constants only a warning is missed, which
garuby does not print to a program that has not set `Warning[:deprecated]`; `const-branch` makes a number that a branch tests an
immediate: the backend takes one there (tried: compiled, same results), but opt/fold.rs promises that it does not get one, and
the builder keeps to that.

**Not done.**  The tests of `Vm::redefined` in line (`[]`, `[]=`, `<<`, `size`: a load and a test each): as patch points they need a
snapshot each, and a patch point after every op with an effect, for half of about 1M a frame.  A String literal of a `when`
is made each time (about 200 instructions).

## 12. One shape test of an object until something may change it (oc-6, 2026-12-24)

**Counted first** (exact counts, frames 60 to 90 of Optcarrot, master ea1eb91): 1,900,694 tests of an instance variable's
object a frame, 3 instructions each.  They could be about 0.35M: one after each entry of a body (159K), native call (129K)
and helper (61K).

**The fact** is "the object of the value `v` has the shape word S" (or S and the class C: `attr_*`).  It is one of the
value, so it is known wherever the value is, in clones too: a clone of a method sent to `self` has the caller's value for its
own `self`.

**What ends it.**  A shape or a class changes only while the interpreter's code, a helper that calls Ruby code, or a set
that adds a variable runs.  So `freeze`, `remove_instance_variable`, `instance_variable_set`, a singleton class, an
assignment in another method or block, by whatever name the object goes there, are all inside an instruction with an effect,
and that ends **every** fact, not only those of the values it names: two values may be one object.

| instruction | facts after it |
|---|---|
| `heap` get or set of a variable that the object has, `heap` ops on Arrays and environments, typed ops, guards, `iter_*` | as before: they change no shape |
| `interp` of an op that runs no Ruby code and sets no variable (`Kfunc::plain`: literals, environments, reads of `self`'s variables) | as before |
| any other `interp`, `call`, `attr`, `float_* or interp`, `finish` | none, but for those tested again (below) |
| the definition of `v` | none of `v` (a loop's next turn defines it again) |
| a block's start | those that hold at the end of every way in; none of its own parameters |
| the entry of a function, also of a loop's body (OSR) | none |

The collector moves objects and changes no shape number, but one bit: `SHAPE_EXT`, the slots are out of line, is cleared.  No
fact is of a word with that bit.  The address is not remembered: the value is read from its register after a call as before.

**Tested again on the slow path only.**  Most instructions with an effect have a usual case in line without one (`a[i]`,
`a << x`, `attr_*`, Float ops) and a slow path that joins it.  A fact that held before such an op holds after its usual case,
so it is the slow path that tests the shape again, at its end: `guard_shape` under a snapshot *after* the op.  The same after
a `finish`, which is on the rare branch of a clone.  Such a snapshot is the frame at the pc after the op, with its value.

**Which instance variable ops leave.**  An op whose shape test fails goes to its helper today, and the paths join, so nothing
is known after it.  For the test to count it must leave.  `Ivar` is an op that may be either; the pass makes it

* `heap` without a test (`checked`), if the fact holds before it;
* `heap` with the test, which leaves, if a later op uses the fact;
* `interp` as before, if nothing uses it.  So a function with one access has no new exit.

A body left often there is made again (the caches have the new shape by then), and after the second time the function's
ops are all `interp` (`Jit::shapes_left`).  It is not counted against the function.  A body made while `self`'s slots are out of
line has no such ops either, and is made again after the next collection.

**The order**: fold, **shapes**, types, redef, dce, repr.  Before redef, because an op that became `heap` has no effect, so
the patch points after it go.  `GuardShape` is made by this pass only.  `kassan::verify` solves the facts again on the result:
each `checked` op and each `guard_shape` must have its fact.

**The classification is asked of the objects** (`GARUBY_JIT_CHECK=1`, always in a debug build).  Whether an op may change a
shape is written once (`Shapes::step`, `Kfunc::plain`, `Build::keeps`), so the verifier agrees with a mistake in it.  With the
check every access whose test was left out first calls `Vm::jit_check_shape`, which panics if the object has another shape
or class than was taken for granted.  So every program run with the check (jitfuzz, `make test` with it) tests the
classification, also where the wrong slot would hold the right value.  Without it the machine code is the same as before.

`opt_ltlt` has a usual case in the helper too (`jit_ltlt`): the push past the capacity, and since str-1 the append to
a String (`Vm::append_string`).  It writes the String's length, its block's address and the `LARGE` flag, neither the shape
word nor the class, and calls nothing; a `<<` of the program's, of a subclass or of a singleton class, and a frozen String
give `MISS` and go the slow path, which tests again (tests/rb/jit_shape_string_push.rb).

The five ops of `plain` besides reads and constants (`NewString`, `NewArray`, `NewEnv`, `NewLambda`, `BlockProc`) were read in vm.rs:
each allocates, may collect, and calls nothing of the program; `freeze` of a literal is of the new String.

**Tests.**  tests/rb/jit_shape.rb (nine changes by what stands between two uses, in seven forms of code), jit_shape_ops_0 to _3
(jit_shape_ops/ops.rb: about 200 ops and builtins that may run a method of the program), jit_shape_finish.rb (the rare branch
of a clone), run.rs `jit_shapes`, unit tests of the pass and the verifier in opt/mod.rs, jitfuzz `shapes` and `shapes_mix`.
In all of them what changes the shape has run before without a change: a call that never ran is an exit in the machine code,
and a test of one sees nothing.

**Mutations** (gates/oc-6/, each built and run with the check on): 16 broken versions of the pass, the lowering and the splice.  13
are found by tests/rb or by the unit tests (facts kept over effects, over calls, over `attr`, over a `begin`'s op, over a `finish`;
a set taken for a read; the facts of two ways in joined with "or"; no test after a slow path; the wrong pc or a lost value after an
op or a `finish`; any fact taken for the one needed, which the verifier refuses).  Three change no output and are not thought to be able
to: `defined` (a definition ends the facts of its value: every way to the definition from the entry has none), `says` and `noclass` (the class of a value is compared
by an `attr_*` in a clone only, and a class that changes there comes with a patch point of the method).  With one op at a time
left out of the classification (28 kinds of instruction), 13 of them change what the tests print or make the check panic: all
that in-line code, sends, blocks, `super`, constants, `to_s`, a splat and definitions of methods come from.  For the others
(`Not`, `ToArray`, `CheckMatch`, `NewHash`, `NewRange`, `Defined`, class variables, globals and the like) no program here shows it; `Not` and
`ToArray` were seen by an earlier choice of forms.  They are ops with an effect today.

**What the fuzzer found besides** (seed 1900169, on master too): the literal of `255 < y.to_f` was no value anything read once
its double stood for it, so an exit before the comparison did not store it, and the interpreter compared what was in the
register.  `int_to_float` of a constant is made under a snapshot of the comparison now (jit/build.rs; tests/rb/jit_mixed_literal_exit.rb).
