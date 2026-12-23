# garuby: the heap and the garbage collector

A precise, moving collector: Cheney's copying GC on two semispaces of raw memory, with the
trigger policy of ASTro's `copy` backend (as koruby_precise builds it), so that the two can be
compared.  Code: `crates/garuby/src/heap/` (the only module of the heap with `unsafe`,
docs/unsafe.md 4), the roots and the collection in `src/vm.rs`, the builtin ABI in
`src/builtins.rs`.  The design and its history (the heap until 2026-12-22 was a table of Rust
values behind handles, `heap.rs`): docs/heap2.md.

## The heap

* A reference is **the address of the object** (a `Value` whose low 3 bits are 0 and that is
  not 0, which is `false`).  It changes when the object moves.
* An object is a 16-byte header (class, shape word, kind, flags, size in words, identity) and
  its words in line: the slots of a plain object (its instance variables, by the shape's
  index), the variables of an environment, the fields of a Proc / Binding / Method, a Float's
  bits, a Range's ends.  An Array or a String is a small object that points to a **block**
  (capacity, elements or bytes) in the same space; a block of 4 KiB or more is a separate
  allocation that does not move (`LARGE`).  A Hash, a Bignum, a Regexp, a MatchData and an
  exception's data are Rust values in a `Box` the object points to (`External`): the collector
  traces them through the trait and drops the box of an object it did not copy.
* A plain object that gets more instance variables than it was born with has its slots in a
  block (`SHAPE_EXT` in the shape word) until the next collection puts them in line again; the
  class remembers the number (`Class::slots_hint`).  The instance variables of an object that
  is not plain are in a table keyed by its address (`SHAPE_SIDE`).  docs/heap2.md 6.4.1, 6.10.
* Allocation is a bump of `top` up to `limit`.
* The identity of an object (`object_id`, identity hashes) is 32 bits in the header, given at
  the first call and copied with the object.
* Classes and modules are not on the heap.  They are entries of `Vm::classes` and never move
  (a non-moving space chosen by kind).  Their instance variables are roots, but for the
  singleton classes of objects, which are released with their objects ("Singleton classes").

## The collector

Cheney's algorithm over bytes.  `Heap::start` takes the space in use (from-space) and the other
one (to-space, empty); every root is passed to `Collector::forward`, which copies the object it
refers to into to-space the first time (header and words; a block that is not large with it),
leaves the new address in the old header (`FORWARDED`), and rewrites the reference;
`Collector::drain` scans to-space in order and forwards the references inside the copied
objects (by kind: slots, elements, the `Value` fields of the in-line structs, what an
`External` traces, the side table's values of a copied object), until the scan reaches the end.
Dead objects are not visited, except those with a box or a large block to free (two lists).
Then the spaces trade places.  **Every reference changes at every collection**: objects move.

## When it collects

* **Allocation is counted in bytes**: what an object takes in the space (header, words, and
  the block of an Array or a String: `Heap::object_bytes` and the like), and what grows outside
  of it later (a large block, the Rust payload of a Hash or a Bignum: `Heap::charge`, as ASTro
  charges a realloc).
* **A collection is due** when the bytes allocated since the last collection are over the
  threshold.  After each collection the threshold is `max(THRESHOLD_MIN, live bytes × 2)`;
  `THRESHOLD_MIN` is 4 MiB, koruby_precise's (`GARUBY_GC_THRESHOLD_MIN=<bytes>` changes it).
* **It collects in the allocation**, as ASTro and ASTrust do: each typed constructor of the VM
  (`Vm::new_array` ...) checks the threshold and collects before it makes the new object.  So **every allocation is a GC
  point**, and so is every call (a method, `yield`, `send`), since the callee may allocate.
* Collecting at a safepoint instead (an allocation only makes a collection due) was the
  feature `gc_at_safepoint` until 2026-11-27; it was removed (the idea:
  `~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md`, the code: the git history before its
  removal).

## The roots

* the registers below `sp` of the execution context running (`Vm::ec`, a `Ctx`: `regs`, `sp`,
  `blocks`, `frames`, `roots`, `$!`): the frames (`run` sets `sp` to the end of the frame on top
  of the control frame stack whenever it goes on in a frame, and a nested `run` puts it back
  when it returns; docs/frames.md), and the receiver and arguments of a builtin (`invoke` sets
  `sp` to their end while the builtin runs).  The control frame stack (`frames`) itself holds no
  heap values;
* the same of the root fiber, of the fibers that wait in `resume`, and of every other fiber
  that does not run **once its Fiber object is reached** (the contexts in `Vm::fibers`,
  fiber.rs; "Fibers" below): its registers below its `sp`, its blocks, its roots, its `$!`, its
  `$~`, its block (a Proc); and the values a switch is passing.  **The native stack of a
  suspended fiber is not a root**: the rule below holds across a switch as across any call, so
  Rust code suspended there uses no heap value it read before (docs/frames.md 8.3);
* what the allocation was handed for the object it is about to make (`heap::Pending`,
  ASTrust's `pending`; docs/heap2.md 6.8): those values are not in any register;
* the `self` and the environment of each block on the context's `blocks`;
* constants, global variables, the instance variables of classes, the top-level `self`;
* the context's `roots` (`Vm::push_root`), where builtins keep values across calls.

A frame's registers start nil (`Vm::invoke`, `Vm::invoke_block`, `run_main`; design.md 7.2),
before anything in the frame's setup allocates (the Array of `*rest`): a register the frame has
not written yet holds no value of an earlier frame, so every root is a current reference.  A dead value in a register keeps its object alive until the frame writes
the register again or returns (no liveness-based root maps yet: design.md 7.3, the next step
if filling the registers costs too much).

## Fibers (fiber-gc-1, 2026-12-16)

Read again for the heap of addresses (heap4-e, 2026-12-23): the steps are the same.  A context
that does not run holds addresses (`regs[..sp]`, `blocks`, `roots`, `errinfo`), and tracing it
rewrites them in place; the Fiber object is a heap object whose payload is the index in the
table, so the table is what the collector reads, not the native stack.  The value a switch
carries (`xfer`) is traced; the error it carries (`xfer_err`) is not, and nothing allocates
between its store and its take (fiber.rs `switch`, read).  The figures below are of the heap
of 2026-12-16.

A fiber that does not run is reachable only through its Fiber object, as in CRuby (cont.c: the
fiber's stack is marked from the fiber object, and a fiber nothing refers to is freed without
running its `ensure`).  Before this, every fiber that had not ended was a root until the end of
the run: each abandoned `Enumerator#next` / `peek` kept its suspended fiber (about 8 objects,
its context and its native stack) forever.  `200.times { e = [1,2,3].each; e.next }` under
`GARUBY_GC_STRESS=1` left 1,632 objects live (40 after), 200,000 of them took 2.9 GB (54 MB
after), and `cov_enum114_1130.rb` took 106–348 s under stress (1.7 s after).

**The collection** (`Fibers::trace`, the last step of `collect_heap`, after every other root):

1. The roots of the table are traced (their context, Fiber object and block): the root fiber,
   the one running (its context is `Vm::ec`, already traced), one with `prev` or `resuming`
   set (it waits in `resume`, or was resumed: something switches back to it without its
   object), and one whose object is not allocated yet (`Fiber.new` allocates it after the entry).
2. Cheney's scan runs to the end (`Collector::drain`); then each other fiber whose Fiber object
   has been copied (`Collector::reached`: its old header has `FORWARDED`) is traced the same way;
   repeat until a pass traces none (a context can refer to another fiber's object).
3. Every fiber left is released (`State::Free`, its index on `Fibers::free` for the next
   `Fiber.new`): its context is dropped and its native stack goes back to the pool.  An ended
   fiber keeps its Fiber object in the table (weakly, `alive?` still works) and is released
   the same way when the object goes.  Its index cannot be met again: no object refers to it.
   `default_visibility` entries of a released fiber are dropped.

**The cost**: nothing on the paths that do not collect.  In a collection, one pass over the
table more per link of a chain of fibers that refer to each other only from their contexts
(usually 1–2 passes).  First version pushed the index of each Fiber object copied from inside
`Collector::forward` instead of the passes: that made `forward` slower for every object
(`string_more.rb` under stress +33 % instructions, 206.5 G to 274.7 G); the passes keep it at
206.6 G.

**What is not freed**: the Rust frames suspended on a released native stack are never
continued, so their destructors do not run and Rust heap memory they own leaks (no undefined
behaviour: nothing refers into that stack).  At `Fiber.yield` in a block called from a builtin,
they own nothing measurable: 200,000 and 400,000 abandoned `Enumerator#next` both peak at 54 MB.
CRuby skips `ensure` in such a fiber too.

Alternatives not taken:

* **Keep every fiber until it ends** (before): leaks, see above.
* **Run the fiber to an unwinding exit** (resume it with a kill that no `rescue` catches, so its
  Rust frames drop): it runs Ruby code (`ensure`) at an arbitrary allocation, which CRuby does
  not, and a collection cannot run code; it would have to be queued and done later.
* **Trace a suspended native stack conservatively** (saruby): not needed, the rule below holds
  across a switch (docs/frames.md 8.3), and it costs `unsafe`.
* **Mark Fiber objects while copying** (a hook in `Collector::forward`): slower GC for every
  object (above).

Tests: `tests/rb/fiber_gc.rb` (kept and abandoned enumerators, a fiber reached only from another
suspended fiber, the resumer chain, `Fiber.current`, an ended fiber's object, a chain of 20,
transfer), and `abandoned_fibers_are_collected` in tests/run.rs (live objects under stress after
2,000 abandoned `Enumerator#next` below 500).  With step 2 removed, `fiber_gc.rb` panics under
stress ("a fiber without a native stack").

## Singleton classes (sclass-gc-1, 2026-12-16)

Read again for the heap of addresses (heap4-e, 2026-12-23): unchanged in what is weak and what
marks.  "A heap object copied" is read from to-space: `Collector::each_copied` walks the
objects copied since the position the last pass ended at, and `Collector::class` /
`class_refs` read the class and the `ClassId`s of each.  The figures below are of the heap of
2026-12-16.

The singleton class of an object (`extend`, `def o.x`, `define_singleton_method`,
`class << o`, `singleton_class`) is released when nothing names it any more, as CRuby frees it
with its object.  Before this, each one stayed in `Vm::classes` to the end of the run and every
collection walked it: `20.times { 3000.times { [].extend(m) }; GC.start }` under
`GARUBY_GC_STRESS=1` grew quadratically (1 / 4 / 8 turns: 0.44 / 4.15 / 14.97 s, perf: 82.5 % in
`collect_heap` itself), and a long run that extends objects leaked a class each time.

**What is weak.**  A *family*: the singleton class of an object (`is_singleton`, no `attached`)
and the singleton classes made above it (`o.singleton_class.singleton_class`, whose `attached`
leads to it).  In a collection that sweeps (below), a family's constants, instance and class
variables, and the Procs of its `define_method`s (`Vm::bmethods`, now with their owner in
`bmethod_owners`) are not roots; they are traced once a class of the family is *marked*.

**What marks a class** (`sclass_gc.rs`):

* a class value (`Value::class`) the collector forwards: from a register, a constant, a heap
  object (`Collector::forward` sets `class_marks`, only while sweeping, on its non-object path);
* a heap object copied: its class (the object itself, or a clone that shares it), and the
  `ClassId`s and lexical scopes inside it: a Proc's or Binding's method and cref, a
  Method / UnboundMethod's owner, `from` and entry, an Exception's backtrace;
* the frames and blocks of every context (the running one and every fiber not released): their
  method and cref.  A cref marks the class of each scope of its chain and the class of an eval
  scope (`eval_scopes`);
* the method entries of the classes outside any family (an entry copied out by `define_method`
  or `alias_method` keeps its owner, its cref and its Proc's index), and those of a family once
  it is live.

The fixpoint (`Vm::trace_weak`, in place of `Fibers::trace`): drain, trace the fibers reached
(fiber.rs), mark from the objects copied since the last pass, trace the families newly marked;
repeat until a pass adds nothing.  The families left are released: the slot becomes
`Class::released()` (`Class::is_free`) and goes on `Vm::free_classes`, and their entries go from
`methods`, `visibility`, `user_defs`, `attr_locs`, `const_places`, `string_index` and
`bmethods` (the index on `bmethod_free`).

**Reusing a `ClassId`.**  The next singleton class (or a singleton class's singleton class)
takes a released slot; other classes always take a new one (`Class#subclasses` lists in id
order).  What may still hold a released id: the inline caches and `send_cache` (by class, valid
while `Vm::serial` is theirs) and the constant caches (`CONST_SERIAL`): a release bumps both.
`cref_index` / `eval_index` entries stay: a scope is the pair (class, outer scope), so the same
pair for the next class means the same scope.  A `string_index` entry is dropped, as its scope
keeps the receiver's class for `Module.nesting`.  Nothing else outlives the family: everything
that names it marks it.  An exception in flight (a `RubyError`, not yet an object) keeps the
labels of its backtrace as `ClassId`s and does not mark them: a singleton method's label is its
bare name either way (`method_label`), unless the slot was taken meanwhile by the singleton
class of a singleton class.

**When it sweeps.**  Not at every collection: when as many object singleton classes were made
since the last sweep as that sweep left (at least 64; under `GARUBY_GC_STRESS` at least 1, so
that stress runs exercise it).  A sweep costs a pass over `methods`, `classes`, `bmethods` and
the objects copied, so it is paid once per that many classes made.  A collection that does not
sweep traces every class as before (strong).  A singleton class made is charged to the heap as
an allocation (its `Class` and name) so that making many makes a collection due.

**The cost.**  Collections that do not sweep: one test of `class_marks` per root that is not a
reference (`forward`); the copy loop (`drain`) tests it once per drain.  No change on the paths
that do not collect.  `weak_side_tables.rb` under stress:
4.4 s for the 20 turns, load 5 (8 turns took 14.97 s before); 60,000 singleton classes made under
stress leave 279 slots (`dead_singleton_classes_are_released` in tests/run.rs;
`GARUBY_GC_STATS=1` prints the classes and slots).  instructions:u (2 runs each, 832eade ->
this): fib 10,096,273K -> 10,096,281K, tak 33,154,307K -> 33,154,315K, loop 5,718,239K ->
5,718,247K, gcd 7,042,023K -> 7,042,031K, `p 1` 18,097.5K–18,097.9K -> 18,105.9K–18,106.0K
(+8K; callgrind puts it in `memcpy` called from `Compiler::function`, which this does not
touch: a code generation difference), Optcarrot `-f 180` 47,867.3M -> 47,801.7M (checksum 59662;
the plain copy loop of `drain`).

Alternatives not taken:

* **Leave empty singleton classes out of the walk** (an index of the classes with constants,
  ivars or class variables, kept by the ~30 places that write them): fixes the quadratic walk
  but not the leak (the `Class`, its method entries and its Procs stay).
* **Never reuse ids, only drop the contents**: the table and every walk over it still grow with
  each singleton class made.
* **Mark from inside the copy loop** (`drain` testing each object's class): a cost in every
  collection, not only the sweeping ones (fiber-gc-1 measured +33 % for a push per Fiber object).
* **Sweep at every collection**: a pass over all method entries per collection.
* **A weak `attached` reference from the class to its object** (CRuby's `__attached__`, here the
  reverse): a clone may share the singleton class (fix-30), and the class value or a Method may
  outlive the object, so the object alone does not decide.

Tests: `tests/rb/sclass_gc.rb` (dropped and kept extended objects, a class kept only by its
value / by its singleton class / by an UnboundMethod / Method / Proc / lambda, a method copied
out, a singleton object kept by another's singleton constant, inline caches after reuse).

## The rule for Rust code (as ASTrust's, docs/gc_moving.md 2 there)

A **GC point** is any allocation (`vm.alloc`, `new_string`, `new_array`, `new_hash`,
`hash_set` of a String key, ...) and anything that may reach one: a call (`vm.send`,
`vm.yield_block`, `inspect` / `to_s` / `hash` / `eql?` of an arbitrary object, ...).  A call may
also switch fibers (`Fiber.yield`, `resume`): other fibers run, allocate and collect before it
returns.

* A heap value held in a Rust local is **stale after a GC point**.  Values the code needs
  after one live in a root and are read again from it:
  * a builtin gets its receiver and arguments **in registers** (`Args`: `at`, `argc`): read them
    with `vm.recv(&a)` / `vm.arg(&a, i)` after each GC point (design.md 7.4's slots ABI); the
    frames of what it calls start after its arguments (`Args::top`);
  * anything else goes on the context's roots (`push_root`, then `root(i)`, `pop_root()` on
    every path, the error path too).  They are a stack along the Rust frames, so each fiber has
    its own.
* An argument of an allocation is safe: the values inside the object being allocated are
  forwarded by the collector (a `Vec` of elements passed to `new_array`).
* Loop over a heap object by index and read the element (and the object, from its root) in
  every iteration; do not keep a copied `Vec` of values across an allocation or a call.
* The interpreter itself keeps no heap value in a Rust local across a GC point: the receiver
  and the arguments are copied into the callee's registers before the call, and the result is
  written to a register after it.  In the setup of a frame (`invoke`), the registers are filled
  and the keyword Hash is put in its register before the Array of `*rest` is allocated.

## Validation

* **Stale references.**  A release build does not check: following a reference from before a
  collection reads another object or the middle of one.  A checking build (debug, or
  `--features garuby/gc_check`) uses fresh ranges by default (next); with
  `GARUBY_GC_BACKING=semispaces` it asserts that a reference is inside the space in use ("a
  stale reference ... not rooted across a GC?", and "a stale root" in the collector), and a
  reference two collections old is inside the space again and passes.  In both, `Vm::invoke`
  names a builtin that returns a stale reference and `Vm::check_roots` the frame and register
  that holds one, where the space can tell (semispaces).
  `GARUBY_GC_BACKING=fresh-ranges` (any build) never reuses an address range and makes the
  ranges it left `PROT_NONE`: a stale use faults, and the handler prints "a stale reference
  0x... of collection N (now M)".  `GARUBY_GC_POISON=1` overwrites from-space instead (best
  effort).  A `GARUBY_GC_*` variable that does not parse ends the process with a message.
* `GARUBY_GC_STRESS=N` collects at every N-th allocation (ASTro's `ASTRO_GC_STRESS=N` /
  koruby's `BARUBY_GC_STRESS=N`), and prints a line to stderr saying so (`GARUBY_GC_QUIET=1`
  hides it).  With `N=1` every allocation collects, so a value that some Rust code keeps
  outside of the roots across one is stale at its next use.
* `GARUBY_GC_STRESS_CALLS=1` (a checking build only; another build refuses it) collects before
  every call from Rust code into a method or a block (`Vm::call_kw`, `Vm::invoke_block`): what
  a builtin keeps in a variable across `send` / `yield_block` / a conversion is stale even when
  the callee does not allocate (`to_ary` that returns nil, `Encoding#to_s`).  The values of
  the call are the collection's pending roots.  Not on the paths of the interpreter's own
  calls (`call_site`) or of machine code.
* The tests run every program of `tests/rb` three ways: as it is, with `GARUBY_GC_STRESS=1`, and
  with `GARUBY_GC_THRESHOLD_MIN=65536`; they are debug builds, so stale references are checked.
  `tests/rb/fiber_builtin.rb` suspends fibers inside builtins (their blocks and callbacks) while
  the other side allocates.
* `GARUBY_GC_STATS=1` prints the collections, the bytes allocated, the live bytes after the last
  collection, the objects at the end, and the classes and modules (and the slots of `Vm::classes`).

## The audit of the rule (heap4-e, 2026-12-23)

Before this the rule was checked by what the tests reach.  Two more ways, both partial:

* **Reading**, from the list of `ruby tools/gc_audit.rb FILE.rs` (a variable that may hold a
  reference, a GC point after it, a use after that; no types, no control flow, so most lines
  are false: `count_arg(&Vm)` cannot collect, a `usize` is not a reference).
* **`GARUBY_GC_STRESS_CALLS=1`** with `GARUBY_GC_STRESS=1` and fresh ranges, a `gc_check`
  build: `tests/rb` (380 files) and rubyharness.  29 categories first (r1), which gave the two finds below marked
  STRESS_CALLS; then the whole of `t/` with the fixes (r2, 120 s per file): CRASH 0, WCRASH 0,
  TIMEOUT 19 (docs/todo.md; not looked at), PASS 416,628 / FAIL 480,571 lines.  The FAIL
  lines were not compared with a run without the checks (one file, `sort_merge_paths.rb`,
  was: the same output as the release build).

Found and fixed (7; "repro" is a case of `tests/rb/gc_root_conv.rb` that faults on 9f6b3d1
under `GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges` and equals CRuby after):

| where | what was read after the GC point | found by | repro |
|---|---|---|---|
| hash.rs `elem_pair` (`to_h` with a block) | the element, for the TypeError after `to_ary` gave nil | STRESS_CALLS, `to_h_block.rb` | yes (3 cases) |
| builtins.rs `int_at_value` (`String#[]` with a Range) | the end of the Range, after its `to_int` | reading | yes |
| builtins.rs `String.try_convert` | the argument, after its `to_str` | reading | yes |
| float.rs `sprintf` (`%1$*2$s`, `%<a>*d`) | the value of `n$` / `<name>`, after the `to_int` of `*`; the Hash, before `default` | reading | yes (3 cases) |
| builtins.rs `Module#const_set` | the value returned, after `Warning.warn` | reading | yes |
| structs.rs `struct_build` | `keyword_init`, after the allocation of the members' Array | reading | no: struct.rb passes only `true` / `false` / `nil` |
| builtins.rs `Integer#chr` | the argument, after `Encoding#to_s` | STRESS_CALLS, rubyharness `cov_chr318` | no: `to_s` does not allocate, and the result (NotImplementedError) is not CRuby's |
| builtins.rs `const_get_or_missing` (`Module#const_get` of a deprecated constant) | the value returned, after `Warning.warn` | reading (heap5-builtins) | yes (2 cases, `tests/rb/gc_root_builtins.rb`, faults on c2b696a) |
| random.rs `random_rand` (`Random.rand` / `Random#rand`) | the argument, for the ArgumentError after its `to_int` gave 0 or less | reading (heap5-builtins) | yes (2 cases, `tests/rb/gc_root_builtins.rb`) |

Read (the function, every path; "hits" are the lines of gc_audit.rb for the file):

* vm.rs (333 functions, 24 hits, all viewed), about 50 read whole: `other_op`, `enter_block`,
  `block_args`, `lay_out_params`, `enter_values_block`, `yield_values`, `call_site`,
  `splat_args`, `yield_splat`, `check_match`, `to_ary`, `splat_to_a`, `block_arg0`,
  `check_array_type`, `set_constant`, `make_lazy_classes`, `missing_error_named`,
  `method_missing`, `defined`, `set_global_checked`, `check_special_global`, `op_super`,
  `yield_under`, `block_to_proc`, `push_proc`, `push_passed_block`, `push_to_proc`,
  `call_proc_with`, `unwind`, `exception_value`, `after_block_call`, `send_kw`, `call_kw`,
  `invoke`, `send_miss`, `send_slow`, `through_send_slow`, the `opt_*` of send / plain / aset /
  not / size / block_given; `singleton_class` (it charges the heap and does not collect),
  `open_class`, `open_module`, `hook`, `call_method_added`; the head of `invoke_bmethod`.
* jit/rt.rs: `jit_direct`, `send_builtin`, `jit_yield` / `_to` / `_miss`, `jit_aset`,
  `jit_size`, `jit_ltlt`.
* The rest of vm.rs, jit/ and require.rs, sclass_gc.rs (heap5-vm, 2026-12-23, at c2b696a;
  each function on every path, not only the hits): vm.rs whole (312 `fn`s: the about 260
  outside the list above, among them `get_constant`, `lazy_const` / `const_missing` /
  `lazy_lib_const` / `lazy_file_const`, `opt_ltlt`, `opt_float`, `send_op*`, `send_symbol`,
  `through_send`, `define_method` / `alias_method` / `undef_method`, `global_miss`, `warn_*`,
  `run_eval`, `enter_func`, `invoke_missing`, the rest of `invoke_bmethod`, `run_body`,
  `frozen_error`, the `new_*` constructors); jit/rt.rs whole (81), jit/enter.rs (12),
  jit/osr.rs (7), jit/mod.rs (24); require.rs (18); sclass_gc.rs (9).  **No leak found in
  them.**  Why the places that look like one are not:
  * An error in flight (`RubyError`: the exception object, the receiver of a NameError, the
    value of a `break` / `return`) is a reference outside the roots.  In vm.rs and jit/rt.rs
    nothing allocates between the `Err` and `unwind`'s `exception_value`, whose allocation
    takes them as its pending roots (`ExceptionData`, the instance variables); `Vm::jit_err`
    holds one only while machine code takes its `EXIT_EXC` exit, which calls no helper that
    allocates before `jit_leave` takes it.  `run_main` keeps the error across `at_exit`'s
    blocks and reads only its class, message and places after (the status of a SystemExit
    is read before).  `lazy_const` / `const_missing` keep a NameError whose receiver is a
    class (not a heap object).
  * `Ctx::sp` (the end of the roots) under machine code, the cause of
    `jit_gc_stale_root_after_unwind.rb` (ff852b1): every helper that reaches an allocation
    or a nested `run` sets it for its own frame first (`jit_op` of a native body,
    `jit_direct`, `jit_leave`, `jit_run`); `jit_op_top` is of a body that makes no native
    call, so `sp` is the interpreter's; `run_jit`, `block_yield`, `send_symbol_body` set the
    callee's and put the caller's back; `jit_yield`, `jit_fill`, `jit_exit` (before
    `jit_leave`), the retiring and profiling functions do not allocate.  `sp` is never put
    back to a value saved while it was a returned frame's.
  * Every way into a frame writes all `Code::frame` registers before the first GC point in
    it (`enter_func` + `lay_out_params`, `enter_block*`, `block_args`, `send_op*`,
    `send_symbol`, `send_symbol_body`, `block_yield`, `jit_yield_to`, `run_toplevel`), so a
    register below `sp` is never a value from before a collection that did not see it.
  * jit/mod.rs and jit/osr.rs hold no `Value` of the heap (`compile` reads the type bits
    of the registers a loop is entered with; a literal that is a heap object is not put in
    a body).  sclass_gc.rs is the collector's own pass; a class id that Rust code keeps
    across a GC point is of a class some root reaches (the object in a register, the
    frame's cref).  The words `jit_exit` reads from machine registers are written to the
    frame before anything allocates.
  * Probes (`tests/rb/gc_root_vm.rb`, 118 cases: a callee, a conversion, a hook
    (`method_added`, `inherited`, `const_missing`, `Warning.warn`, `to_proc`, `to_ary`,
    `to_str` of `$0 =`), a lazy load (ext.rb through `method_missing`, the lazy constants)
    or an `ensure` allocates while the call's values are heap objects; also under `--jit`)
    do not fault on c2b696a in a `gc_check` build with `GARUBY_GC_STRESS=1
    GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges`: a regression test, not a
    repro.  One probe faulted outside these files: builtins.rs `const_get_or_missing`
    (the value of a deprecated constant, read before `Warning.warn`).
* hash.rs (41 functions, 44 builtins, 13 hits, all viewed): the hashing and comparing
  (`key_hash`, `range_hash`, `hash_contents_hash`, `array_hash`, `key_eql`,
  `hash_eql_entries`, `hash_find*`, `hash_get` / `hash_set_as` / `hash_delete`), `to_h_block`,
  `elem_pair`, `Hash.[]`, `to_h`, `[]`, the iteration, `__except`, `dup`.
* array.rs (62 functions, 96 builtins, 48 hits, all viewed): the functions of the hits
  (element access, `fetch`, `pop` / `shift`, `rindex`, `uniq`, `transpose`, `fill`, `inspect`,
  `flatten`, `<=>`, min / max, `sort`, `sum`, `[]=`, `unshift` / `insert` / `concat` /
  `rotate!`, the Range methods).
* builtins.rs (156 functions, 313 builtins, 58 hits, all viewed): every call of a conversion
  (`to_s`, `to_str`, `to_int`, `to_ary`, `coerce`, `<=>`; 43 places over the files), `__conv`,
  `raise`, Integer `**` / `to_s` / `chr`, `Kernel#Array` / `String`, String `<=>` and `[]`,
  `coerce_op`, `key_cmp`, `int_at*`, `str_at`, `minmax_by`, the Integer operators, `puts` /
  `print` / `p`, `public_send`, `dup_with`, the backtrace methods, `Exception#initialize` /
  `==`, `NameError#initialize`, `Thread.current` / `[]` / `[]=`, `const_get` / `const_set`,
  `warn`, `count`, `split`, `include_modules`, `eval_target` and its two callers.
* The hits and the conversions of: regexp_stub.rs (`strings_array`, `do_match`, `=~`, the heads
  of `sub_gsub` and `scan`, `special_global`), float.rs (`float_arith`, `float_cmp`, `<=>`,
  `fdiv`, `%`, `sprintf`), math.rs (`sqrt`, the converters), random.rs (`rand_range`,
  `random_rand`, `shuffle`, the head of `sample`), method.rs (`call`, `unbind`, `==`, `bind`,
  `bind_call`, `super_method`, `inspect`), binding.rs (`eval`, the local variable methods),
  fiber.rs (the switch and its callers), structs.rs (`struct_build`, `lazy_stub`), bignum.rs
  (`count`).

* heap5-builtins (2026-12-23, c2b696a; every function and builtin read whole, with the `&Vm` /
  `&mut Vm` of each callee looked up to decide whether it is a GC point): builtins.rs (156
  functions, 313 builtins), array.rs (62, 96), hash.rs (41, 44), strings.rs (8, 22), proc.rs
  (3, 15), stdio.rs (4, 11), cvar.rs (4, 5), env.rs (3, 5), structs.rs (17, 40), bignum.rs
  (21, 2), math.rs (29, 2), method.rs (11, 25), binding.rs (22, 15), fiber.rs (25, 7);
  regexp_stub.rs from `fn define` on and every function that takes a `Vm` (the engine above
  it has none); float.rs but the body of `sprintf` (read by heap4-e); random.rs but the
  generator (no `Vm`).  bigint.rs holds no `Value` / `ObjRef` (a search).  Two leaks (the
  table).
* heap5-b2 (2026-12-23, 3979d2d): the same files a second time, **from the GC points**
  instead of from the functions.  `ruby tools/gc_sites.rb FILE.rs` lists every call of a
  function that may collect (the functions that reach `Vm::collect`: 436, of 414 names) with the
  variables bound before the call and used after it; `--review` drops the variables that are
  not references by their binding and the calls left with none.  No leak found.

  | file | calls of GC points | read with the source (a variable or a flag left) |
  |---|---|---|
  | builtins.rs | 515 | 156 |
  | array.rs | 266 | 101 |
  | hash.rs | 107 | 32 |
  | regexp_stub.rs | 62 | 21 |
  | float.rs | 69 | 31 |
  | strings.rs | 29 | 8 |
  | structs.rs | 59 | 6 |
  | method.rs | 32 | 18 |
  | binding.rs | 26 | 9 |
  | fiber.rs | 17 | 5 |
  | random.rs | 64 | 41 |
  | math.rs | 58 | 12 |
  | proc.rs | 8 | 0 |
  | stdio.rs | 9 | 3 |
  | cvar.rs | 2 | 1 |
  | env.rs | 14 | 3 |
  | bignum.rs | 26 | 11 |

  1,363 calls.  The 458 of the right column were read in their functions, each variable
  judged (201 of them are bound to a reference: an argument, the receiver, a root's value, the
  result of a call, the ends of a Range, a `BindingData` / `MethodData`): the use is in
  another branch or after a `return`, or the variable is assigned again from its root, or the
  use tests bits only (`== Value::NIL`, `is_fixnum`, `kind()` of a Symbol), or the call
  collects only when it fails (`check_frozen`, `set_ivar`) or only on a path that returns
  (`coerce_op` and `rand_range` give `None` before they call anything).  The other 905 have no
  such variable by the script and were **not read one by one**: 45 picked at random were, and
  none was wrong.  Also read whole: the 53 functions of these files that take a `Value` (or a
  `Vec<Value>`, a `RubyError`, a `BindingData`) and `&mut Vm`, and the body of `sprintf`.
  Searched over the files: a GC point in a struct literal or an iterator's closure (2, both
  right), a closure that captures a value and is called after a GC point (none: `chr`'s tests
  bits), an exit between `push_root` and its `pop_root` (34 lines, each in a closure whose
  caller pops, or below a `truncate`; nothing restores `roots` when an error is rescued, so
  one missed there would hand a caller another builtin's root), an indirect call with a `Vm`
  (none).  `tests/rb/gc_root_builtins2.rb` (71 lines of calls through these paths, not
  reproductions) gives CRuby's output in a `gc_check` build with `GARUBY_GC_STRESS=1
  GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges` (3,715 collections).
  What this reading does not see: a binding the script does not parse (it knows `let`, `if
  let` chains, `for`, `match` arms, closure parameters and the parameters of the function), a
  GC point reached only through a method of another receiver (`x.f(vm)`), and what the first
  reading's "What the reading does not see" says of types and names.

Not read (so not audited; docs/todo.md):

* jit/build.rs, jit/lower.rs: the machine code's side of the rule (a value is written to its
  slot before a call) was not read by heap-5.
* The first reading of the builtin files (heap5-builtins) left the `sprintf` body of float.rs
  and did not check the `let?` lines of `--all` as a list; a second reading that starts from
  the GC points (heap5-b2) is recorded below when it lands.

What the reading does not see: a reference inside a Rust struct or a closure's capture; an
error in flight that a builtin holds while it allocates (`RubyError` has the exception object
once it was a value, and the value of a `break`: `let r = vm.send(..); <an allocation>; r?`
is listed, `Err(e) => { <an allocation>; Err(e) }` is not: a search for that shape over
`src/*.rs` and `jit/*.rs` gave 3 blocks, none holding a `RubyError` across the call;
`lazy_const` keeps its `e` across a load, and that `e` names a class only); and a function that is a GC point only through a callee in another file with the same name as a
local one (the script resolves a name in its own file first).  What STRESS_CALLS does not see:
a path no test takes.

## Compared with ASTro's `copy` backend (docs/gc_runtime.md 2.4 in ASTro)

| | ASTro `copy` (koruby_precise) | garuby |
|---|---|---|
| algorithm | Cheney, two semispaces used in turn | the same |
| forwarding | `HDR_FORWARDED` + the new address over the old payload | `FORWARDED` + the new address in the old header |
| what is copied | the object (header and payload) | the same (header, words, the block of an Array / String); a `Box` payload stays |
| large objects (>= 4 KiB) | a non-moving malloc'd list | the same, for the blocks of Arrays and Strings |
| trigger | bytes since the last GC + external bytes + this allocation > threshold | bytes since the last GC > threshold (no external bytes yet) |
| threshold | `max(MIN, live × 2)`, MIN 16 MiB (koruby_precise: 4 MiB) | `max(4 MiB, live × 2)` |
| payload growth | charged (`gc_realloc`) | charged (`Heap::charge`) |
| where it collects | in the allocation (`aro_gc_alloc`) | the same (the VM's typed constructors) |
| heap size | 64 GiB virtual per semispace, no growth | a reserved virtual range per semispace (`Config::reserve`), no growth |
| stress | `ASTRO_GC_STRESS=N`: every N allocations | `GARUBY_GC_STRESS=N`: the same |
| stale references | `ASTRO_GC_PURGE=1`: retired planes are PROT_NONE (SEGV) | `GARUBY_GC_BACKING=fresh-ranges`: the same; range asserts in checking builds |
| roots in native code | slots (koruby_precise's rooting guide; ASTrust: values in slots, `pending`) | registers (`Args`), `Vm::roots`, the pending values of the allocation |
| frames | (AST interpreter) | registers start nil |

## Not yet

* External bytes (memory outside the heap that should make a collection due).
* Liveness-based root maps (dead registers are roots).
* A generational collector, write barriers.
* Dropping the Rust values on the native stack of a released fiber (see "Fibers").
* Whether this runtime is replaced by astrust's (saruby's) when that has precise moving GC.
