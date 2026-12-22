# garuby: JIT state of the art, and what to take from it (survey)

Status (2026-12-22, jit-survey): a research memo.  No code, no measurement of our own.  It feeds
stage 5 of docs/jit.md (the optimizer) and challenges some decisions of the earlier stages
(section 2).  docs/jit.md itself is not edited here.

How to read the marks:

* **[V]** = read for this memo, in the source cited next to it (a URL fetched on 2026-12-22, or a
  local file:line).  Web pages were read through a fetch tool that summarizes; numbers marked [V]
  were in that summary together with their context, but nobody should quote them further
  without opening the page.
* **[R]** = recalled from knowledge of the system, not re-read.  Treat as a lead, not a fact.
* Local CRuby lines are of `~/ruby/src/master` at 3732ab9a9f (2026-12-21); garuby lines are of
  docs/jit.md at 1f78ded.
* "Expected effect" figures are **estimates derived from the model of docs/jit.md 1.2**, not
  measurements.  Nothing here was timed.  Effects are given per benchmark, never as a mean.

## 1. Summary: what pays most for garuby

Benchmarks: fib, tak, gcd, loop, Optcarrot (docs/jit.md 1.1).  Stages are those of docs/jit.md 6.
"Model" = the 52.5 instructions per call of docs/jit.md 1.2 (frame record 16, nil-fill 6, serial
and redefinition checks 7, exception check 1).

| # | technique | stage | expected effect, per benchmark | how sure |
|---|---|---|---|---|
| 1 | Type-specialized code from the profile, guards with side exits (the plan as it is) | 2 | gcd, loop: the whole gain of stage 2 (jit.md expects gcd about 1.5G from 7.04G). fib, tak: a small part. Optcarrot: little until 4 | high: every engine surveyed does it |
| 2 | Direct JIT-to-JIT calls guarded on the receiver's class | 3 | fib, tak: 337 -> about 52 instructions a call (jit.md's model). Optcarrot: its method calls | high for the count, medium for time |
| 3 | **A one-store frame**: the call writes one pointer to a static per-call-site descriptor instead of the 8-field record; `home` lazily (C6) | 3, not 5 (f) | fib, tak: model 52.5 -> about 39 (16 -> about 3). Optcarrot: every call and block call | medium-high. ZJIT measured its own version: 10 memory writes a call -> 3 [V] |
| 4 | **Inlining**: small methods, `attr_*`, `yield`, and blocks into the prelude's iterators, in a fixed-point loop with specialization | 5 (c) | Optcarrot: the largest single item (getters, `step`/`each` blocks). fib, tak: none (recursive). gcd, loop: none | high that it is needed; the size of the gain is unmeasured |
| 5 | **Environment scalar replacement**: once a block is inlined, its captured variables return to registers and the environment object is not allocated | 5 (c) + new 5 (i) | Optcarrot: every loop written with a block that touches a local. Others: none | medium: nothing published for Ruby; it is how Truffle and LuaJIT get their numbers on closures [R] |
| 6 | Shape guard + slot load, with redundant guards and loads removed per call-free region (load/store forwarding) | 4, 5 (a) | Optcarrot: ivar-heavy CPU/PPU code. Others: none | high. ZJIT's block-local pass: setivar 2 ms against YJIT's 5 ms [V] |
| 7 | Patch points for world assumptions (method, operator, constant, "no singleton class") instead of in-line checks; zero bytes of code each | 5 (b) | fib, tak: model -7 a call. gcd, loop: one test per `opt_*`. Optcarrot: every call and constant | high |
| 8 | Root maps: no nil-fill, dead values not kept | 5 (g) | fib, tak: model -6 a call. Optcarrot: every call | high for the count |
| 9 | **A richer profile**: an "executed" bit, a small class histogram per send site, a type mask per `opt_*` site (C8) | 0 / 2 | Enables 4, 5, 6 and 12. Without it stage 5 speculates blind. Optcarrot: `send(*DISPATCH[@opcode])` and polymorphic sites | high. JSC, V8, SpiderMonkey and ZJIT all tier on this [V] |
| 10 | **A collection is a side exit**: JIT code allocates in line (bump pointer) and keeps values in machine registers across the allocation; only when the bump fails does it leave (C2) | 4 / 5 | Optcarrot: its allocations. fib, tak, gcd, loop: none (they do not allocate) | medium. LuaJIT does a form of it [V]; whether Optcarrot's allocation rate makes it matter is unmeasured |
| 11 | Loop work: OSR entry (planned), loop-invariant guard hoisting, loop peeling | 4, 5 (a) | loop: OSR alone wins it (the JITs compile nothing there, jit.md 1.1). Optcarrot: `while` loops of CPU and PPU. gcd: its loop | high for OSR; medium for hoisting. ZJIT has neither today (3.1.1) |
| 12 | Polymorphic and megamorphic dispatch: 2–4 class cases in line, then a global cache and an indirect call | 5 | Optcarrot: opcode dispatch. Others: none | medium. Self's PICs: median 11 % on its programs [V] |
| 13 | Compact deopt metadata: snapshots as shared HIR instructions, one exit trampoline, exits as data (C4) | 2 | Code size and compile time on Optcarrot (hundreds of guards a method); speed indirectly (i-cache) | medium-high. JSC and LuaJIT both designed around this [V] |
| 14 | Code layout: hot path falls through, stubs out of line, compare+branch pairs kept adjacent for fusion | 1 | All: a few percent of cycles at best; costs nothing if done in the first emitter | medium; fusion rules for sp4's core only partly verified (3.4.9) |
| 15 | Unboxed Float (and Integer) values in call-free regions | 5 (d) | **None of the five benchmarks** is float-bound (Optcarrot's emulation is integer code [R]). Matters when nbody/mandelbrot-like programs join the set | high that it does not help the current set |
| 16 | Tooling: perf map, `--jit-dump`, exit-stress (planned), **JIT-against-interpreter differential fuzzing** | 1–2 | Not speed: the rate at which stages 3–5 can land without miscompiles | high. Jit-Picker found 32 engine bugs with exactly this oracle [V] |

What is *not* on the list, and why: a separate template/baseline tier (C7), tracing or basic block
versioning as the unit (C9), Cranelift or a graph-colouring allocator (C5), table-driven exception
unwinding (C3), generational GC before a benchmark needs it (3.5).

Where garuby can pass ZJIT rather than follow it: ZJIT at 3732ab9a9f has inlining, lazy frames,
load/store forwarding and in-line allocation, but **no OSR entry, no loop-invariant code motion,
no allocation removal beyond its environment-pointer invariant, and Float arithmetic that still
allocates** (3.1.1, each with its line).  Items 5, 10, 11 and 15 are that gap.

## 2. Corrections and challenges to docs/jit.md

### C1. "Every live value in its VM slot across every call" (3.1): keep the GC half, drop the layout half at stage 5

docs/jit.md states one invariant that does two jobs: (a) *roots*: across a GC point no heap value
is outside `ec.regs`; (b) *layout*: each SSA value sits in the register `lower` gave it, so the
frame is at all times an interpreter frame.

Evidence:

* For (a) with interpreter-compatible frames as a first tier: V8's Sparkplug keeps the
  interpreter's frame layout so that OSR, the debugger, unwinding and stack traces work unchanged
  [V: https://v8.dev/blog/sparkplug, 2021-05-27].  Wizard's single-pass compiler shares the
  interpreter's value stack and lets the GC find references through tags instead of stack maps;
  storing tags only at observable points costs 1–5 % [V: Titzer, "Whose baseline compiler is it
  anyway?", CGO 2024, https://ar5iv.labs.arxiv.org/html/2305.13241].  So stages 2–4 as designed are
  in good company.
* Against (b) as a long-term rule: ZJIT started with the VM stack as home and listed "deferred
  frame-state writes, which currently cause heavy traffic to the VM frame" among what it lacked
  [V: https://railsatscale.com/2025-12-24-launch-zjit/, 2025-12-24].  A year later its operand
  stack "lives in registers and native stack slots, so the stack map describes it and
  materialization writes it back" [V: zjit/src/codegen.rs:3830–3832]; a per-call-site bit stream
  says how to rebuild the VM frame on demand [V: zjit.h:16–28, 42–53; zjit/src/jit_frame.rs:103–113].
  Inlined frames have no VM frame at all until something asks (`PREV_FRAME`, jit_frame.rs:212–215).
* (b) is also what inlining breaks first: an inlined callee has no `Frame` and no register window
  of its own.

Recommendation:

* Keep (a) for good.  It is what makes a precise moving collector free of stack maps, and garuby,
  unlike CRuby, has no conservative stack scan to fall back on.  ZJIT can keep Ruby values on the
  native stack because CRuby pins what it finds there [R]; garuby cannot.
* Restate (b) as: **"at every point where the frame can be observed, a snapshot says where each
  interpreter register's value is"** — which stages 2–4 satisfy trivially (it is in its slot).
  Stage 5 then lets (1) an inlined callee's values live in spare slots of the *caller's* frame
  (still in `ec.regs`, so still roots), (2) values dead in the interpreter's sense not be stored,
  (3) unboxed values live in the native frame (already in jit.md 3.1).  Observers (`frame_places`,
  `binding`, `unwind`, a side exit) materialize from the snapshot.
* Nothing in stages 0–4 changes; what changes is that stage 2's snapshot format must be able to
  say "register r of frame k is at location L" from the start (C4), not only "store these".

### C2. "Every allocation and every call is a GC point" (4.2): make the allocation fast path not a GC point

docs/jit.md treats a helper call that allocates like any call: everything to its slot first.

Evidence: LuaJIT's JIT code checks the GC threshold in line and, when the collector is in a phase
that would need the on-trace state, **leaves the trace** rather than describing it: "Exit trace if
in GCSatomic or GCSfinalize. Avoids syncing GC objects." [V: `asm_gc_check`,
https://raw.githubusercontent.com/LuaJIT/LuaJIT/v2.1/src/lj_asm_x86.h].  ZJIT emits the
allocation fast path in line (`zjit/src/codegen/gc_fastpath.rs`, hir.rs:5159
`try_inline_object_alloc`) under an invariant that no allocation hook is installed (hir.rs:229–232)
[V].  V8 and JSC inline bump allocation in optimized code [R].

Recommendation (stage 4 for the helper form, stage 5 for the in-line form; needs docs/heap2.md's
allocator to be a bump pointer with a limit): the in-line sequence is "load top, add size, compare
with limit, store top, write the header".  When the compare fails, take a **side exit** to the
interpreter at the allocating op, which then allocates and collects by its own rules.  JIT code
then needs its values in slots only across calls that can run Ruby code, not across allocations.
The price is one exit per collection per JIT frame on top (the callers are already at a call, so
already in their slots); with a recompile counter that ignores this exit reason.

### C3. Native `call`/`ret` and the `EXC` status word (3.3, 3.4): right; keep

Evidence: JSC's tiers pair call and return natively and treat OSR exit as the rare path, with an
exit costing about 2,499 ns in the DFG against a best-case gain of 1.48 ns per speculation [V:
https://webkit.org/blog/10308/speculation-in-javascriptcore/, 2020-07-29].  ZJIT and YJIT `call`
between compiled methods [R; ZJIT: `SendDirect`, hir.rs:2442].  Table-driven ("zero-cost") unwinding
buys one fused compare-and-branch per call (jit.md: 1 of 52.5) and costs a native stack walker,
which garuby's fibers and the "no native stack walk" rule make expensive.

Recommendation: no change.  Revisit only if, after inlining, a profile on sp4 shows the check
itself (not the frame) in the top entries.  The user's answer to question 3 ("call/ret, look again
with inlining") matches: inlining removes calls, it does not change how the remaining ones return.

### C4. Snapshots as each guard's own argument list (2.2), exits as one stub each (2.3): share both

docs/jit.md 2.2 puts the live values of a snapshot in the guard's `arg_list`, and 2.3 turns each
exit into its own out-of-line stub.

Evidence:

* JSC: a full state map on every node is "O(n²)"; it stores deltas (`MovHint`, which emit no code)
  and recovers the state lazily when an exit is actually compiled [V: Speculation in
  JavaScriptCore, as above].
* ZJIT: `Snapshot` is an instruction of its own (hir.rs:1282) and guards name it by id
  (`FixnumAdd { left, right, state }`, hir.rs:1423), so consecutive guards share one; an inlined
  frame's state points to the caller's snapshot instruction (hir.rs:9616–9621) [V].
* LuaJIT: exit stubs are generated in groups, each stub pushing its exit number and jumping to one
  handler that reads the snapshot [V: `asm_exitstub_gen`, lj_asm_x86.h as above]; the group size
  formula there is `(2+2)*EXITSTUBS_PER_GROUP`, i.e. 4 bytes a stub.

Recommendation (stage 2, cheap now, expensive later): `Hir::Snapshot { pc, frame chain, values }`
as an instruction that guards and calls reference; lowering emits per exit only "push exit id; jmp
common" and a data record (location of each register: slot / machine register / constant / boxed
double).  One trampoline per function (or global) interprets the record.  This is also the format
C1 needs.  The dead-snapshot cost on bassan's liveness is the same as with `arg_list`.

### C5. Linear scan (2.3): right family; say which linear scan

Evidence: Maglev allocates in a single forward pass and spills values at their definition [V:
https://v8.dev/blog/maglev, 2023-12-05]; LuaJIT allocates while emitting backwards, with a cost
heuristic for eviction and rematerialized constants [V: lj_asm.c comments,
https://raw.githubusercontent.com/LuaJIT/LuaJIT/v2.1/src/lj_asm.c]; ZJIT uses interval-based
linear scan with lifetime holes (zjit/src/backend/lir.rs:1441–1448, 2282) [V] and named a register
allocator rewrite as the thing blocking polymorphic sends [V: launch post, as above].  regalloc2's
backtracking allocator gave Cranelift 10–20 % on register-pressure benchmarks [V:
https://cfallin.org/blog/2022/06/09/cranelift-regalloc2/, 2022-06-09] — that is the ceiling an
allocator buys, on code with pressure.

For garuby the problem is easier than for any of these: every allocatable register is
caller-saved and every Ruby value has a home slot, so no interval ever survives a call in a
register.  Allocation is local to call-free regions.

Recommendation: linear scan over SSA intervals with holes, plus three rules written into stage 1's
tests: (1) **spill at definition**: a value live across any call is stored to its home once, where
it is defined, never again; (2) **reload lazily** after a call, at first use; (3) a block
parameter prefers its predecessor's register (the back edge of a call-free loop must be move-free).
Backwards allocation is not worth adopting: it pays when emission is one backwards pass over a
linear trace, which a method JIT's CFG is not.  Reserve `r14 r15 rbp` as planned.  Do not plan a
second allocator; 10–20 % on pressure code is below items 3–8 of section 1.

### C6. The frame record (3.3; stage 5 (f)): do it with stage 3

The model's largest single cost is the 48-byte record (16 of 52.5).  docs/jit.md leaves it to
stage 5 (f).

Evidence: Kokubun's count of memory writes per method call: interpreter 14, YJIT 12, ZJIT 10,
ZJIT with lightweight frames 3; about 10 % of time in JIT code went to method calls before it [V:
"Lightning-Fast Method Calls with Ruby 4.1 ZJIT", RubyKaigi 2026, 2026-04-24,
https://speakerdeck.com/k0kubun/rubykaigi-2026].  The mechanism: a static `JITFrame { pc, iseq,
stack_map }` per call site, allocated below 2 GiB so that a call site stores it as a 32-bit
immediate (jit_frame.rs:78–79), and the frame push writes that one pointer [V: zjit.h:16–28,
106–124].  Sparkplug goes further and stores nothing: the pc is found from the return address
[V: sparkplug post].

docs/jit.md 3.3 already observes that "all but `base` and `home` are constants of the call site".

Recommendation: at stage 3 the callee's record becomes `{ site: &'static SiteDesc, base }` for a
JIT-pushed frame, where `SiteDesc` holds func, cref, method, flags, block, **and the caller's
resume pc** (so the caller's "store my pc before the call" disappears too); `home` is assigned on
first read.  Every reader of `Frame` goes through accessors that branch on "is this a JIT frame".
The interpreter keeps writing full records.  It touches the same code stage 3 writes anyway, and it
moves the first sp4 measurement (jit.md 7, first risk) closer to the real design.  Not the
return-address version: it needs a native stack walk per fiber.

### C7. No baseline tier (10, "a template JIT"): agree, with one addition

Evidence for a baseline tier: JSC's Baseline is more than 2x its interpreter on JetStream 2 and
its DFG more than 2x again, FTL 1.1x [V: Speculation in JavaScriptCore]; Sparkplug gave 5–15 % on
real pages [V]; Deegen's generated baseline JIT is about 34 % slower than LuaJIT's optimizing JIT
at 19 M bytecodes/s of compile throughput [V: https://sillycross.github.io/2023/05/12/2023-05-12/].
Evidence against, for a dynamic language whose interpreter already has inline caches: CPython's
copy-and-patch JIT was "about as fast as the specializing interpreter" at 3.13 [V:
https://peps.python.org/pep-0744/] and reached 5–6 % (x86-64 Linux) only after a trace-recording
frontend and optimizer work [V: https://blog.python.org/2026/03/jit-on-track/, 2026-03-23].
Removing dispatch alone does not pay; types do.

Recommendation: no separate tier; stage 2's 1:1 HIR *is* the baseline.  The addition: make the
tiers **two runs of the same pipeline**, as ZJIT (recompile after `num_exits_until_invalidate`
exits, at most 4 versions: options.rs:19, 25–26, 713–717 [V]) and JSC (each recompile doubles the
thresholds [V]) do.  First compile early and without inlining (cheap, collects exit counts and
keeps the profile filling through `jit_op`); second compile after a much larger count with the
optimizer on.  Count calls and loop turns into one counter (JSC: a call is 15 points, a loop turn
1; thresholds 500 / 1,000 / 100,000 [V]) so that OSR and call thresholds are one mechanism.

### C8. The profile (4.5): too thin for stage 5; fix at stage 0/2 while the ops are being touched

docs/jit.md relies on the interpreter's caches: last class per send site, `opt_*` caches written
only by the slow path, no "was run" bit.

Evidence:

* ZJIT profiles operand types into a small histogram (`Distribution`, zjit/src/distribution.rs:9–14)
  and classifies a site as monomorphic, skewed polymorphic or polymorphic (hir.rs:768–771); it
  profiles the last 5 of the 30 calls before compiling (options.rs:22, 31, 59–63); a send with no
  profile is handled by its own pass (`convert_no_profile_sends`, hir.rs:8672) [V].
* JSC does not tier up until more than 3/4 of the profiling sites have data, and calls inline
  caches "negative cost profiling" [V: Speculation in JavaScriptCore].
* SpiderMonkey dropped global type inference and builds its optimizer's input from the baseline
  tiers' inline-cache IR alone: Speedometer +10–12 %, memory −8 % [V:
  https://hacks.mozilla.org/2020/11/warp-improved-js-performance-in-firefox-83/, 2020-11-13].
* JSC's arithmetic: a wrong speculation costs about 2,499 ns, a right one saves at most 1.48 ns;
  a speculation must hold with p > 0.9994 [V].  Guessing "Fixnum" at a site that was never run is
  not that.

Recommendation, JIT mode only: (1) an **executed bit** per op that has a slow path (never run =
compile as an exit, typed as unreachable: smaller code, exact types after it); (2) per send site a
2–4 entry class histogram or at least a "more than one class" flag next to `Cache`; (3) per `opt_*`
site a byte OR-mask of operand kinds (Fixnum / flonum / heap Float / Array / other): one `or` in
the fast path.  (1) and (3) are a few instructions on paths the JIT soon replaces.

### C9. The compilation unit (4.5): a method JIT is right; take two things from the others

Evidence: YJIT's authors on why they left lazy basic block versioning: it "is very limited when it
comes to optimizations that cross YARV instruction boundaries" [V: https://bugs.ruby-lang.org/issues/21221,
2025-04-07]; LBBV itself removes 71 % of type tests with no profile at all [V:
https://arxiv.org/abs/1411.0352].  HHVM moved from tracelets to profile-guided regions: +21.7 %
[V, through https://blog.acolyer.org/2018/08/08/hhvm-jit-a-profile-guided-region-based-compiler-for-php-and-hack/].
V8 (Maglev, Turbofan), JSC, SpiderMonkey: method at a time with OSR [V/R].  The outlier is
CPython 3.15, which moved *to* trace recording and gained 50 % code coverage by it [V: jit-on-track].
Graal's partial evaluation needs the Graal compiler and its warm-up (TruffleRuby on Optcarrot in
2020: 188 fps native, 267 fps on the JVM, against 45 for CRuby 2.7 [V:
https://gist.github.com/eregon/7a33f9fff1d8e084c4f65614ebe513c5]; RSS on Optcarrot 806.8 MiB against
YJIT's 20.7 [V: https://speakerdeck.com/sisshiki1969/running-optcarrot-faster-on-my-own-ruby, 2024]).

Recommendation: keep the method as the unit.  Take (1) from LBBV and Self: **specialize on what is
known at entry** — when a callee is inlined its arguments' types come with it for free (this is
most of what versioning buys); for a hot callee that is polymorphic only across callers, compile a
second body per receiver class (Truffle calls it splitting [V:
https://www.graalvm.org/latest/graalvm-as-a-platform/language-implementation-framework/splitting/Splitting/]);
(2) from tracing JITs: allocation sinking driven by snapshots (3.4.5) and loop peeling.

### C10. Smaller points

* **Patch points must be designed in stage 1**, though used in stage 5: JSC's invalidation point
  emits no code and is overwritten with a 5-byte jump [V].  The assembler must guarantee 5 bytes
  that are not a jump target after each one.  ZJIT merges redundant ones
  (`remove_redundant_patch_points`, hir.rs:8678) [V].
* **Assumption keys** (4.3): beside (class, name), ZJIT needs `NoSingletonClass { klass }`
  (hir.rs:237–239), constants by *name path and lexical scope* (`StableConstantNames`,
  hir.rs:217–225) and "the environment did not escape" (`NoEPEscape`, hir.rs:233–234) [V].  garuby
  needs the first two; the third it has statically (captured locals are decided by the compiler,
  design.md 6.6) — an advantage worth keeping.
* **Exit thresholds** (3.5): use a backoff (JSC: 100·2^R exits before recompiling [V]) and a
  version cap, or a site that flips between two types recompiles for ever.
* **`Interp` for a failed assumption about the world vs a side exit for a value** (4.3) is a good
  split and matches JSC's rule that an exit goes to an instruction boundary with no effect done
  (`exitOK`, checked by its IR validator [V]).  Add the same check to the HIR verifier: no effect
  between a snapshot and the guards that use it.
* **Heap (4.1, question 4)**: see 3.5; one input for docs/heap2.md: V8's pointer compression is
  `base + 32-bit offset` and reached parity with full pointers (after an initial 35 % gap on
  Octane) while cutting heap size by up to 43 % [V: https://v8.dev/blog/pointer-compression,
  2020-03-30].  garuby's handle is already "index from a base"; what makes it slow is the base
  that moves (a reload after every call), the multiply by 120 and the `Vec` behind each object —
  not the indirection as such.

## 3. The survey

### 3.1 Ruby

#### 3.1.1 ZJIT (CRuby; read at 3732ab9a9f)

* **What**: a method JIT; YARV -> HIR (SSA, `zjit/src/hir.rs`, 13,119 lines) -> LIR -> x86-64 /
  arm64.  Profile from interpreter instructions that are swapped in for the last calls before the
  threshold (options.rs:59–63).  Types are a bit-set lattice including C-level types (`CInt64`,
  `CDouble`, `Flonum`, `HeapFloat`: hir_type/hir_type.inc.rs:15–46) [V].
* **Pipeline** (hir.rs:8609–8683) [V]: a fixed-point loop of `type_specialize` -> `inline_methods`
  -> `convert_no_profile_sends` -> `remove_trivial_block_params` -> `optimize_load_store` ->
  `canonicalize` -> `fold_constants` -> `clean_cfg` -> `remove_redundant_patch_points` ->
  `remove_duplicate_check_interrupts` -> `eliminate_empty_inline_frames` -> `eliminate_dead_code`,
  repeated while inlining finds something (cap 10 rounds, options.rs:48).
* **Inlining** [V]: callee at most 30 YARV words, caller at most 200 HIR instructions
  (options.rs:34–43; both carry a TODO "tune across more workloads" dated 2026-06-25); builtins
  marked `always_inline` skip the limits (hir.rs:6457–6460); callees whose environment can escape
  are refused (hir.rs:6418).  C functions carry hand-written properties `no_gc`, `leaf`,
  `return_type`, `elidable` and an inline expansion (cruby_methods.rs:34–44).  The inliner turned
  `Array#each` + block into a loop with a direct block call; inlining the block itself was "next"
  as of 2026-07-28, and "larger Rails benchmarks: little change" [V:
  https://bernsteinbear.com/blog/zjit-inliner-invokeblock/].
* **Frames**: lightweight frames and lazy materialization from stack maps (C1, C6) [V].
* **Invalidation**: `Invariant` (hir.rs:202–244): operator redefined, method redefined, stable
  constant names, no TracePoint, no allocation hook, no environment escape, single ractor, no
  singleton class, root box only [V].
* **Load/store forwarding**: block-local, keyed by (object, offset); setivar benchmark 2 ms a turn
  against YJIT's 5 ms [V: https://railsatscale.com/2026-03-18-how-zjit-removes-redundant-object-loads-and-stores/].
* **What it does not have** (grep of zjit/src at this commit) [V as absence in the lines read]:
  no OSR entry (`grep -i osr zjit/src/codegen.rs`: nothing; docs/jit.md 1.1 measured that a
  top-level `while` is not compiled); `LoopInfo` (hir.rs:12407) is used only for the graph dump, no
  hoisting pass is in the pipeline; "escape" appears only for the environment pointer; `FloatAdd`
  has effect `Any` (hir.rs:2112), i.e. it is not an unboxed operation.
* **Status** [V]: experimental in Ruby 4.0, "to be productionized at Ruby 4.1"; faster than YJIT
  on some micro-benchmarks, "not as fast as YJIT on Rails (yet)" (Kokubun, 2026-04-24).
* **For garuby**: the closest design to docs/jit.md, and the source to read before each stage-5
  task.  Adopt its HIR conventions (snapshot instructions, invariants, pass order); do first what it
  lacks (section 1, last paragraph).

#### 3.1.2 YJIT

* **What**: lazy basic block versioning: code is generated per basic block when first reached,
  specialized on the types known at its entry, up to 4 versions a block (yjit/src/options.rs:102)
  [V].  No profile, no IR above a machine-level one.  LBBV removed 71 % of type tests in its
  original JavaScript setting [V: arXiv 1411.0352].
* **Limits** (its authors) [V: bugs.ruby-lang.org #21221]: optimizations across instruction
  boundaries, little inlining, exits to the interpreter for the hard cases.  Maxime
  Chevalier-Boisvert's counter-point in the same thread: LBBV handles "a few frequent paths with
  different types" better than one profile per method does.
* **For garuby**: not the model.  Keep the counter-point in mind for C9 (specialize on entry).

#### 3.1.3 TruffleRuby / Graal

* **What**: an AST interpreter whose nodes rewrite themselves; Graal compiles a method by partially
  evaluating the interpreter over its tree, then applies its Java optimizer (inlining, partial
  escape analysis, which in Stadler's thesis cut allocated bytes by up to 58.5 % and time by up to
  33 % on Java suites [V as reported by a search summary of the thesis abstract; not opened]).
* Method and constant redefinition are **assumptions with no check in compiled code**;
  invalidation deoptimizes at safepoints; `binding` and `ObjectSpace` work by deoptimizing and
  materializing frames [V: https://chrisseaton.com/truffleruby/deoptimizing/, 2014-11-17].
* Objects: a shape per object describing property locations, typed (unboxed) fields [V for the
  shape model: PPPJ 2014 abstract]; Arrays change representation by content (int / double / object)
  [R].  Splitting: C9.
* **Cost**: warm-up and memory (C9's numbers).
* **For garuby**: the ceiling to aim at for peak speed.  Take: assumptions without checks (5 (b)),
  frames that exist only on demand (C1), typed array storage later (3.1.6).  Do not take: partial
  evaluation.

#### 3.1.4 JRuby, MJIT, RJIT, monoruby

* **JRuby**: binds call sites with `invokedynamic` and lets the JVM inline through them.
  Optcarrot 2020: 27 fps without, 86 fps with indy (CRuby 2.7: 45) [V: eregon's gist, as above].
  The mailing list of 2011 shows polymorphic sites as the hard part (falling back to a plain inline
  cache) [V: mlvm-dev threads found by search].  For garuby: nothing to adopt; it shows that the
  host's inliner is the whole value.
* **MJIT** (C compiler as the backend) and **RJIT** (a JIT in Ruby): [R] MJIT's code could not
  inline across methods in practice and paid a process-level compile latency; Optcarrot 2.7:
  45 -> 83 fps with `--jit` [V: same gist].  Lesson: the unit and the IR matter more than the
  quality of the backend's instruction selection — the argument of docs/jit.md 2.4.
* **monoruby** (Rust, own assembler, x86-64 and aarch64): a method JIT that also compiles loops,
  tracks the class of each register to drop guards and Float conversions, embeds small Array /
  String payloads in the object, non-moving mark-sweep GC (generational since) [V: RubyKaigi 2024
  slides, as above; README, https://github.com/sisshiki1969/monoruby].  It claims to be "comparable
  to ruby 4.0.9+YJIT/ZJIT on many benchmarks"; no figure was readable from the page.  For garuby: a
  second comparator worth adding to the bench table (same scope: no C extensions), and evidence
  that a one-person Rust JIT with its own backend reaches YJIT's range.

#### 3.1.5 Ruby-specific problems, and where garuby stands

| problem | state of the art | garuby |
|---|---|---|
| object shapes | CRuby: shape id per object, embedded slots (`load_ivar_embedded`, hir.rs:6962) [V]; Truffle, V8, JSC: the same idea [V/R] | shapes exist (docs/ivar.md); slots are behind a `Vec` pointer: docs/heap2.md |
| method / constant invalidation | patch points keyed by (class, method), constant path + scope (3.1.1) | global `serial` until stage 5 (b); keys as C10 |
| `binding` / `Proc` capturing a frame | CRuby: the environment "escapes" at run time, JIT guards with `NoEPEscape` and reloads locals after sends (hir.rs:7171–7196) [V]; Truffle: deopt and materialize [V] | decided at compile time (captured -> environment object); no invariant needed.  The cost moves to "every captured local is a heap access": item 5 of section 1 |
| block inlining | ZJIT: in progress (3.1.1); YJIT: annotation-driven splitting of `Integer#times` etc. [V: bernsteinbear post]; Truffle: by inlining + PE | stage 5 (c).  The prelude's iterators are Ruby (`while` loops with `yield`), which is the best case: inline iterator, then inline block |
| Integer / Float representation | CRuby: 63-bit Fixnum, flonum for most doubles; JSC, LuaJIT, SpiderMonkey: NaN-boxing with 32-bit integers [R] | CRuby's encoding (value.rs:1).  Keep: Ruby's Integer needs the 63 bits; a flonum decodes in a few instructions |
| String, frozen literals, Symbols | CRuby: chilled / frozen literals resurrected by a fast path (`rb_zjit_str_resurrect_fastpath`, zjit.h:88) [V]; Symbols are immediates | Symbols immediate; String fast paths are not on the benchmark set's path |
| Array / Hash strategies | Truffle and PyPy: typed storage [R]; CRuby: embedded small arrays, in-line `dup`/`new` (zjit.h:89–93) [V] | later: 3.1.6 |
| C extension boundary | CRuby: frames, the VM stack and object layout are an ABI; cfuncs are opaque unless annotated (cruby_methods.rs) | **none.**  Every builtin can carry `no_gc` / `leaf` / return-type facts, or be written in Ruby and inlined; frames and objects can change shape at will; no pinning |
| TracePoint, Ractor, boxes | invariants `NoTracePoint`, `SingleRactorMode`, `RootBoxOnly` [V] | none of them exists; nothing to guard |

#### 3.1.6 Arrays and Hashes

Typed element storage (Array of Fixnum / of Float without boxes) is what Truffle and PyPy use to
make numeric array code fast [R; Bolz et al., "Storage strategies for collections in dynamically
typed languages", OOPSLA 2013 — not opened].  With flonums and Fixnums as immediates, garuby's
`Vec<Value>` already avoids boxes for both; a strategy would only save tag checks.  **Not
recommended** for the current benchmarks.  What matters for Optcarrot is the access path (class
check, length, element: jit.md 4.1) and bounds-check removal in `while i < a.size` loops (3.4.7).

### 3.2 JavaScript engines

#### 3.2.1 V8

* **Tiers**: Ignition (bytecode interpreter) -> Sparkplug (no IR, one pass, interpreter-compatible
  frame, 2021) [V] -> Maglev (SSA over a CFG, specialized while building the graph from feedback,
  10x slower to compile than Sparkplug and 10x faster than Turbofan, 2023) [V] -> Turbofan, whose
  IR is being replaced.
* **Sea of nodes abandoned** [V: https://v8.dev/blog/leaving-the-sea-of-nodes, 2025-03-25]:
  nearly every JavaScript operation is on the effect or control chain, so little actually floats;
  effect/control bookkeeping caused bugs; visitation order made peephole passes revisit nodes
  (changed once in 20 visits); 3x (up to 7x) the L1 data-cache misses of the CFG IR; with the CFG
  compiler (Turboshaft) compile time was halved and load elimination became up to 190x faster.
  **For garuby**: confirms BASSAN-style SSA over a CFG with block parameters for KASSAN.  Do not
  build a graph IR.
* **Feedback vectors**: per-function arrays of per-site slots filled by the interpreter and
  baseline code; the optimizers read them [R].  Hidden classes ("maps") in the first word of every
  object; Maglev "records learned shape information so later checks can be skipped" [V].
* **Smis and pointer compression**: low bit 0 = small integer, 1 = pointer; with compression a
  31-bit Smi and a 32-bit offset from a cage base; heap −43 %, speed at parity after tuning [V].
  Doubles are boxed (`HeapNumber`) unless a field or a value is proven double and unboxed by
  representation selection (Maglev unboxes into float registers once the type is known) [V].
* **Allocation and barriers**: bump allocation in line in optimized code, generational (a
  scavenged young space) with a write barrier that the compiler removes for stores into
  just-allocated objects [R].
* **Deopt**: nodes that can deopt carry an abstract interpreter frame state; Maglev reuses
  Turbofan's deoptimizer [V].  *Eager* deopt = a failed check jumps out now; *lazy* deopt = code
  invalidated while frames are inside it is left when control returns to it [R].  docs/jit.md 4.3
  describes the lazy kind ("frames leave at their next patch point"): correct.
* **OSR**: at loop back edges into optimized code; trivial between Ignition and Sparkplug because
  the frames match [V].

#### 3.2.2 JavaScriptCore

* **Tiers and thresholds** [V: Speculation in JavaScriptCore]: LLInt -> Baseline (500 points) ->
  DFG (1,000) -> FTL (100,000); a call is 15 points, a loop turn 1; thresholds scale with code
  size and double per recompile.  Per-bytecode cost measured there: LLInt 3.97 ns, Baseline 1.71,
  DFG 0.349, FTL 0.225.  The step that matters is Baseline -> DFG (5x): **speculation on profiled
  types**, not the backend (FTL adds 1.5x with 93 phases).
* **Profiling**: value profiles (last value seen, merged into a 64-bit type set), inline caches
  read back by the compilers as profile ("negative cost"), exit counts by kind (26 kinds).
* **OSR exit**: to an instruction boundary; state recovered from `MovHint`s and liveness at exit
  compile time; `exitOK` forbids an exit after an effect.  DFG keeps inline caches for polymorphic
  sites; only FTL turns them into a switch on the structure (`MultiGetByOffset`).
* **Watchpoints**: structure transitions, property replacement, global mutability; a fired
  watchpoint jettisons the code at once.  Structure ids are 32 bits in the object's 64-bit header.
* **B3 / Air**: its own SSA backend with graph-colouring allocation [V: https://webkit.org/docs/b3/];
  it replaced LLVM because of compile time [R].
* **NaN-boxing** (doubles unboxed in the value word, 32-bit integers, pointers in the low 48
  bits) [R].
* **For garuby**: the thresholds (C7), the exit arithmetic (C8), `MovHint`/`exitOK` (C4, C10), and
  the order of investment: speculation first, backend last.

#### 3.2.3 SpiderMonkey

* Baseline Interpreter and Baseline JIT share inline caches written in **CacheIR**, a small linear
  IR for cache stubs; Warp (2020) builds the optimizer's graph by transpiling the CacheIR that the
  baseline tiers attached to each site, and dropped engine-wide type inference: Speedometer
  +10–12 %, Google Docs load +20 %, JS memory −8 %, but slower than before on Octane and Kraken
  [V: hacks.mozilla.org post, as above].
* **For garuby**: one description of each fast path, used by both the interpreter's cache and the
  JIT, is the direction docs/jit.md 4.5 already takes for `--no-opt` sends ("the same code for
  both forms").  Extending it to "the cache entry names the fast path, the HIR builder emits that
  path" keeps the two tiers from diverging.  Stage 5.

### 3.3 Other runtimes

* **LuaJIT** (tracing).  A linear SSA IR built while recording; snapshots that map Lua stack slots
  to IR references at each exit; code emitted *backwards* with allocation in the same pass ("Assemble
  a trace in linear backwards order") [V: lj_asm.c]; NaN-tagged values [R].  **Allocation sinking**
  [V: https://ujit.readthedocs.io/en/latest/public/tut-allocation-sinking.html, a copy of the
  LuaJIT wiki page]: classic escape analysis fails in dynamic languages because "almost any object
  inevitably escapes through at least one of these uncommon code paths"; sinking moves the
  allocation and its stores to the exits (the snapshot says how to rebuild the object).  On the
  page's point-class loop: 26.9 s without sinking, 0.2 s with, equal to C++, the JVM of the time
  1.2 s.  For garuby: 3.4.5.
* **PyPy** (meta-tracing): traces the interpreter; "virtuals" remove allocations and type checks
  by partial evaluation over the trace [V for the description: Bolz et al., PEPM 2011 abstract].
  Same lesson as sinking; the meta level is not for garuby.
* **CPython**: tier-2 micro-ops and a copy-and-patch backend; equal to the interpreter at 3.13,
  5–6 % (x86-64 Linux) / 11–12 % (macOS arm64) ahead in the 3.15 alpha, individual benchmarks from
  −20 % to over +100 % [V: PEP 744; blog.python.org 2026-03-23].  Copy-and-patch itself: compiles
  two orders of magnitude faster than LLVM -O0, its code 14 % faster than -O0's [V:
  https://arxiv.org/abs/2011.13127].  Lesson: C7.
* **HHVM**: profile first (profiling translations run at 39.8 % of final speed), then compile
  regions chosen by weight with guard relaxation, partial inlining, reference-count sinking, and
  function sorting onto huge pages [V, through the Acolyer summary].  For garuby: *guard
  relaxation* (do not specialize to Fixnum where the code works on any Integer) is a cheap
  refinement of 5 (a); function sorting is a later code-layout item.
* **Self / Strongtalk**: polymorphic inline caches (median 11 % on Self's programs; 27 % when the
  cache contents feed recompilation) [V: ECOOP 1991 abstract via https://bibliography.selflanguage.org/pics.html];
  customization (a body per receiver class) and type feedback are where every engine above comes
  from [R].
* **Cog (Pharo / Squeak)**: contexts (frame objects) are created only when someone asks for one;
  frames live on a stack and are "married" to a context object on demand [R; the blog post could
  not be found by search].  It is ZJIT's lazy frame and C1's rule, 15 years earlier.
* **Julia**: compiles a method per concrete argument-type tuple at first call, by inference, with
  no deopt [R].  Customization without guards; relevant only as the limit case of C9 (1).

### 3.4 Compiler techniques

#### 3.4.1 Tiering and thresholds
ZJIT: 30 calls, the last 5 profiled; recompile after as many exits as the call threshold (min 5);
4 versions [V].  JSC: C7.  **Adopt**: stage 2 an early first compile; stage 5 (e) a second compile
with backoff.

#### 3.4.2 Type feedback vs inference
All surveyed optimizers combine a profile at the leaves with forward propagation in SSA
(`infer_types`, hir.rs:4184; JSC's prediction propagation) [V].  Whole-program inference was
removed where it existed (SpiderMonkey) [V].  **Adopt**: 5 (a) as planned, on the profile of C8.

#### 3.4.3 Inlining heuristics
ZJIT's numbers: 3.1.1.  JSC and V8: bytecode-size limits by tier and a total budget [R].  General
rule from Self onward: inline when the target is known *and* small, or when it receives a block
(because the block can then be inlined too).  **Adopt** for 5 (c): always inline `attr_*`, builtin
leaf wrappers and prelude iterators called with a literal block; a size limit and a caller budget
for the rest; recursion not inlined at first (fib and tak gain from items 3, 7, 8 instead).

#### 3.4.4 Inline caches
Monomorphic check in line -> polymorphic stub that switches on the class/shape -> megamorphic
global cache (Self, JSC [V]).  Code-patching caches (JSC Baseline, Deegen: "inline slab" saves
about 4 % [V]) against data caches (V8's feedback vector, CRuby, garuby): data caches need no
writable code and serve the interpreter too.  **Adopt**: keep data caches; in JIT code a
monomorphic site is a guard, a polymorphic one a short compare chain generated at (re)compile
time from the histogram (C8), a megamorphic one a helper.  No self-modifying stubs.

#### 3.4.5 Escape analysis, scalar replacement, allocation sinking
Three strengths: whole-method (rarely succeeds in dynamic code: LuaJIT's page [V]); *partial*
(Graal: materialize on the branch where it escapes; up to −58.5 % allocated bytes on Java [V*]);
*sinking to exits* (LuaJIT, PyPy).  With side exits and snapshots (C4) the third is the natural
one: an object allocated and not stored anywhere escaping before the next call becomes a set of
SSA values, and each snapshot that mentions it carries a recipe.  **Adopt** in this order: (i)
environment objects of inlined blocks (item 5); (ii) Arrays built and destructured in place
(multiple assignment, `[a, b].max`-style temporaries); (iii) Float boxes (same mechanism: a box
is an allocation whose only field is the double); (iv) Ranges and Procs of inlined iterators.
A new stage-5 task, after (c); it needs C4's snapshot format and nothing else.

#### 3.4.6 Unboxing and floats
Maglev selects representations once types are known and treats loop phis in a separate phase [V].
garuby: flonum decode/encode is a rotate and a few instructions, so "unboxing" a flonum saves
little per operation; the real cost is the heap Float outside the flonum range and the tag checks
between consecutive operations.  **Adopt** 5 (d) as planned but last among 5's tasks for the
current benchmark set (section 1, item 15).

#### 3.4.7 Range, overflow and bounds checks
Tagged Fixnum `add` + `jo` is one fused pair or two instructions; removing the overflow check needs
a range, which in practice comes only from loop bounds (`i < n` with `i += 1`: `i` cannot overflow)
and from `a.size`.  **Adopt** in 5 (a): induction-variable ranges for counted `while` loops
(removes `jo`, and with `i < a.size` the bounds check of `a[i]`).  Affects loop and Optcarrot's
inner loops; not fib / tak / gcd.

#### 3.4.8 Guard hoisting, LICM, loop peeling
LuaJIT gets loop-invariant code out by emitting the loop body twice (the first copy establishes
every guard, the second is the loop) [R].  In a method JIT the equivalent is peeling one iteration
or hoisting guards whose inputs are loop-invariant *to a point with a valid snapshot before the
loop*.  With "world" guards as patch points (item 7), what remains to hoist is shape and class
guards of loop-invariant objects (`self`'s shape in a `while` inside a method) and the loads behind
them.  **Adopt** in 5 (a), after load/store forwarding is extended from one block to call-free
regions.  ZJIT has no such pass yet [V, 3.1.1].

#### 3.4.9 Code layout and the target CPU
* Hot path as fall-through, exits and slow paths out of line: HHVM (hot/cold splitting after
  Pettis–Hansen) [V], Deegen [V], all production JITs [R].  docs/jit.md 2.3 already makes exits
  stubs; do the same for `Interp` fall-backs of `opt_*`.
* Fusion: AMD cores from Bulldozer fuse `cmp`/`test` + `jcc`; from Zen 3 also `add`/`sub`/`and`/
  `or`/`xor`/`inc`/`dec` + `jcc` [V: https://www.corsix.org/content/x86-macro-op-fusion-notes,
  2021-05-09].  The page does not cover Zen 4 by name or memory-operand forms; sp4's Ryzen 9
  8945HS is a Zen 4 core [R].  **Not verified**: whether `add` + `jo` and `cmp [mem], imm` + `jcc`
  fuse on sp4.  A stage-1 micro-test on sp4 (`perf stat` uops of a loop of each pair) settles it
  for the three patterns the JIT emits most: `test r, 1; jz`, `add r, r; jo`, `cmp [rbx+d], imm; jne`.
* Alignment: align loop headers and function entries only; measure before padding more [R].

#### 3.4.10 Invalidation, deopt, OSR, exceptions, calling convention
Covered by C1, C3, C4, C6, C10.  One addition on calling convention: once frames are one store
(C6), passing the first arguments in machine registers *as well as* in slots is still not a gain
(jit.md 1.2 measured +0.5), but after C1 (layout relaxed) a leaf callee that never calls out can
take its arguments in registers and never store them — the "frameless leaf" of every native ABI.
A stage-5 item after (f); affects Optcarrot's small helpers that are too big to inline.

### 3.5 GC and object model, as the JIT sees them

What the fastest engines do, and why:

| aspect | V8 | JSC | LuaJIT | CRuby (ZJIT) | consequence for garuby |
|---|---|---|---|---|---|
| reference | direct pointer, or 32-bit offset from a fixed cage base [V] | direct pointer in a NaN-box [R] | pointer in a NaN-tag [R] | direct pointer | an index is acceptable **if the base never moves and the scale is a shift** (C10) |
| header | map pointer in word 0 [R] | 32-bit structure id + flags in one word [V] | type in the tag [R] | flags + class, shape id in flags [R] | class and shape in the first word; one load for both guards |
| slots | in the object, overflow in a backing store [R] | inline + "butterfly" [R] | table parts | embedded up to the slot size (hir.rs:6962) [V] | first N ivars in line (jit.md 4.1 option (c)) |
| allocation | bump, in line [R] | bump / free-list, in line [R] | helper | in-line fast path (gc_fastpath.rs) [V] | bump in line, exit on failure (C2) |
| moving | young: copying; old: mark-compact [R] | non-moving, conservative stack [R] | non-moving | non-moving except explicit compaction; conservative stack | precise + moving is V8's choice: keep, with roots as C1 (a) |
| generations / barrier | yes; barrier elided for new objects [R] | yes (sticky marks) [R] | no | yes (RGenGC) | a barrier is a cost on every stored reference; **no evidence yet that garuby needs generations** |

* **Immix** (mark-region with opportunistic copying; lines within blocks, bump allocation into
  holes): designed to get space efficiency, fast collection and mutator locality at once; as a
  mature space it "matches or beats" a tuned generational collector [V for the design, V* for the
  claim: https://www.cs.cornell.edu/courses/cs6120/2019fa/blog/immix (a course summary of the PLDI
  2008 paper)].  LXR (PLDI 2022) builds a low-pause collector on it [V: title and claims via
  https://arxiv.org/abs/2210.17175].  Concurrent / parallel collection: all production engines [R].
* **Recommendation**: for the JIT what counts is (1) allocation in a handful of in-line
  instructions, (2) header + slots reachable in one or two loads, (3) no write barrier until a
  benchmark with a large live heap demands generations.  A semispace collector gives (1) for free.
  Before choosing between generational and Immix-style designs, **measure the collector's share of
  Optcarrot and of an allocation-heavy benchmark** (binary-trees) on sp4; none of the five current
  benchmarks is known to be GC-bound.  This is input for docs/heap2.md, not a decision here.
* **Tagging**: keep CRuby's (3.1.5).  NaN-boxing would give unboxed doubles everywhere at the
  price of 32-bit immediates for integers [R], the wrong trade for Ruby's Integer.

### 3.6 Tooling

* **perf**: ZJIT writes `/tmp/perf-<pid>.map` per ISEQ or per HIR instruction (`--zjit-perf`,
  zjit/src/perf.rs:1–47, doc/jit/zjit.md:160–211) [V].  The map file is enough for `perf report`;
  `perf annotate` of JIT code needs jitdump.  **Adopt** at stage 2: `GARUBY_JIT_PERF=1` writes the
  map (function name per code range; later per HIR op).  It is the tool docs/jit.md 4.1 already
  assumes ("`perf annotate` of the JIT code").
* **Dumps and stats**: ZJIT has HIR dumps before/after each pass, an Iongraph export, side-exit
  tracing by reason, and counters for every "send fell back because …" reason (hir.rs:768–911,
  doc/jit/zjit.md:312–447) [V].  docs/jit.md 4.7 has the same set; add **fallback reasons per
  send** — it is the to-do list of stage 5 in one table.
* **Differential fuzzing**: Jit-Picker (CCS 2022) used the interpreter as the oracle for the JIT
  and found 32 bugs; FuzzJIT (USENIX Security 2023) and Dumpling (NDSS 2025) refine the oracle to
  full state at deopt points; the same idea was applied to Pharo's Cogit (2025) [V: abstracts via
  search].  regalloc2 pairs a random SSA generator with a symbolic checker of the allocation and
  reports no miscompile since [V: cfallin post].  **Adopt**: (1) stage 1: random LIR programs,
  executed by a tiny LIR interpreter and by the emitted code, results compared (catches encoder and
  allocator bugs with no Ruby in the loop); (2) stage 2 on: every `tests/rb` and harness program
  under `--jit-threshold=1` against the interpreter (planned), plus a small Ruby program generator
  over the specialized ops; (3) `GARUBY_JIT_EXIT_STRESS` (planned) is the deopt half of Dumpling's
  oracle: keep it.
* **Verifiers**: JSC validates `exitOK`; ZJIT validates the HIR after every pass in debug builds
  (hir.rs:8637) [V].  **Adopt**: KASSAN verifier after every pass; C10's rule in it.

## 4. Reading list (most useful first)

1. `~/ruby/src/master/zjit/src/hir.rs` (the `Insn` set from 1105, `Invariant` 202–244, `optimize`
   8609–8683, `should_inline` 6431–), `jit_frame.rs`, `zjit.h`, `options.rs` — the closest design,
   current, with tests (`hir/opt_tests.rs`).
2. Filip Pizlo, "Speculation in JavaScriptCore", 2020-07-29,
   https://webkit.org/blog/10308/speculation-in-javascriptcore/ — tiers, profiling, OSR exit,
   watchpoints, with numbers; the best single text.
3. "Land ahoy: leaving the Sea of Nodes", 2025-03-25, https://v8.dev/blog/leaving-the-sea-of-nodes
   — why a CFG.
4. "Maglev - V8's Fastest Optimizing JIT", 2023-12-05, https://v8.dev/blog/maglev — a mid-tier of
   the size garuby is building.
5. Takashi Kokubun, "Lightning-Fast Method Calls with Ruby 4.1 ZJIT", 2026-04-24,
   https://speakerdeck.com/k0kubun/rubykaigi-2026 — the frame push, write by write.
6. LuaJIT's allocation sinking page (copy at
   https://ujit.readthedocs.io/en/latest/public/tut-allocation-sinking.html) and `lj_asm.c` /
   `lj_snap.c` / `lj_opt_sink.c` — snapshots as the basis of everything.
7. Ben Titzer, "Whose Baseline Compiler Is It Anyway?", CGO 2024, https://arxiv.org/abs/2305.13241
   — shared frames, value tags, what a one-pass compiler can and cannot do.
8. CRuby Feature #21221 (2025-04-07), https://bugs.ruby-lang.org/issues/21221 — YJIT's authors and
   a TruffleRuby author arguing method JIT against LBBV.
9. Max Bernstein's ZJIT posts: https://railsatscale.com/2025-12-24-launch-zjit/,
   https://railsatscale.com/2026-03-18-how-zjit-removes-redundant-object-loads-and-stores/,
   https://bernsteinbear.com/blog/zjit-inliner-invokeblock/ (2026-07-28).
10. Chris Fallin, "Cranelift, Part 4: A New Register Allocator", 2022-06-09,
    https://cfallin.org/blog/2022/06/09/cranelift-regalloc2/ — for the fuzzing and checker method
    more than for the allocator.

Also read for this memo: https://v8.dev/blog/sparkplug, https://v8.dev/blog/pointer-compression,
https://hacks.mozilla.org/2020/11/warp-improved-js-performance-in-firefox-83/,
https://peps.python.org/pep-0744/, https://blog.python.org/2026/03/jit-on-track/,
https://sillycross.github.io/2023/05/12/2023-05-12/, https://chrisseaton.com/truffleruby/deoptimizing/,
https://speakerdeck.com/k0kubun/rebase-2025, https://www.corsix.org/content/x86-macro-op-fusion-notes.

## 5. Questions for the user

1. **Do we restate the frame invariant now as "roots stay in `ec.regs`; where each register's value
   is, the snapshot says" (C1), so that stage 2's snapshot format carries locations?**
   Yes: stage 2 writes a slightly more general snapshot (a location per register instead of a list
   of stores); stages 2–4 behave as designed; stage 5 can inline without a second deopt format.
   No: stage 2 is a little simpler; inlining at stage 5 starts by replacing the snapshot format
   and every consumer of it.  Recommendation: yes.  Until answered: nothing waits; the stage-2
   brief would say "snapshots are instructions with locations" unless told otherwise.
2. **Do we move the one-store frame (C6) from stage 5 (f) into stage 3?**
   Into 3: fib/tak's first sp4 number is of the real design (model: about 39 instead of 52.5
   instructions a call); stage 3 is larger and touches every reader of `Frame`.  Leave in 5: stage
   3 lands sooner and is simpler to check against the interpreter; the first time measurement
   includes 13 instructions a call that are known to go.  Recommendation: into 3, as a second
   commit of the same task (full records first, then the descriptor), so that both are measured.
3. **Do we add the profile fields of C8 (executed bit, class histogram, operand-kind mask) to
   stage 0?**  Yes: stage 0 grows by three small interpreter changes behind `--jit`, each with the
   ±0.3 % gate with the JIT off; stage 5 has data from the first day.  No: stage 5 begins by
   adding them and re-validating the interpreter.  Recommendation: yes for the executed bit and
   the mask (one instruction each); the histogram at stage 3 with the call caches.
4. **Is "a collection in JIT code is a side exit" (C2) acceptable as a rule for docs/heap2.md to
   design against?**  Yes: the heap needs a bump pointer and a limit readable from JIT code, and
   allocation stops being a GC point for JIT frames.  No: allocation stays a helper call with all
   values stored first (simple; costs stores and reloads around every `Array`/`String`/object
   creation in compiled code).  Recommendation: yes as a requirement on heap2 (it is cheap to
   provide), to be used at stage 4–5.
5. **Should monoruby join the comparison table next to YJIT and ZJIT?**  It has the same scope (no
   C extensions, own backend in Rust) and claims YJIT-range results; adding it costs a build on
   sp4 and a row per benchmark.  Recommendation: yes, at the next sp4 run.
6. **Do we add benchmarks that the stage-5 items need before choosing their order: one float
   kernel (nbody or mandelbrot), one allocation-heavy (binary-trees), one block-heavy iterator
   loop?**  Without them items 5, 10 and 15 of section 1 have no benchmark that shows them, and
   Optcarrot alone will set the order.  Recommendation: yes, three programs from ruby-bench that
   garuby already runs, added before stage 5 starts.

## 6. What was checked, and what was not

Checked (read in the cited source on 2026-12-22): every statement marked [V].  For local files the
lines were read directly.  For web pages the text came through a summarizing fetch; I did not see
figures, so anything a page gives only in a chart is absent here (ZJIT against YJIT per benchmark,
monoruby's and TruffleRuby's current Optcarrot fps).

Marked [V*]: read only in a secondary summary (Stadler's numbers from a search summary of the
thesis abstract; the Immix claim from a course summary).

Not checked:

* everything marked [R], in particular: V8's write barrier and in-line allocation, lazy deopt
  mechanics, JSC's and LuaJIT's value encodings, Cog's context marriage, Julia, MJIT/RJIT history,
  Array strategies in Truffle/PyPy, LuaJIT's loop duplication, that sp4's CPU is a Zen 4 core,
  that CRuby pins conservatively found objects;
* Zen 4 fusion of the exact pairs the JIT will emit (3.4.9: a micro-test is proposed);
* any claim about garuby's speed: all "expected effect" entries are arithmetic on docs/jit.md's
  model or qualitative;
* whether Optcarrot under garuby is bound by calls, ivars, blocks or allocation — docs/jit.md 7
  says the same; the order of items 4–6 and 10 in section 1 depends on it;
* papers that could not be opened (PDFs: Graal's "Practical Partial Evaluation" PLDI 2017, Immix
  PLDI 2008, HHVM PLDI 2018 itself; pages that failed: the LuaJIT wiki and mailing list
  originals, Jan de Mooij's CacheIR post);
* koruby / saruby: their docs have specialization notes for the AST interpreters
  (`~/ruby/astro/sample/koruby/docs/copy_and_patch.md`, `pgo.md`) but no JIT design to compare; not
  surveyed further.
