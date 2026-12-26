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
* where a C extension runs (docs/cext.md): the handles that its native stack and registers
  may hold, the variables it registered, and what the `dmark` of a struct marks.  Only words
  that are a handle in use count, and only from the innermost Rust frame up to the outermost
  call of an extension; the rule for Rust code does not change;
* the `self` and the environment of each block on the context's `blocks`;
* constants, global variables, the instance variables of classes, the top-level `self`;
* the context's `roots` (`Vm::push_root`), where builtins keep values across calls;
* each Thread that lives (docs/threads.md 6): its object, the fiber it goes on in and its first one, what was sent to it, its masks.

A frame's registers start nil (`Vm::invoke`, `Vm::invoke_block`, `run_main`; design.md 7.2),
before anything in the frame's setup allocates (the Array of `*rest`): a register the frame has
not written yet holds no value of an earlier frame, so every root is a current reference.  A variable of the
program keeps its object until it is assigned again or the frame ends, as in CRuby (docs/design.md 6.6, 6): its register
is lent to no other value.  Another dead value in a register keeps its object alive until the frame writes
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

## Weak references (thr-1, 2026-12-25)

`src/weak.rs`: finalizers, `ObjectSpace::WeakMap`, `WeakKeyMap`.  Their tables are in the `Vm` (`Vm::weak`, None until objspace.rb
is loaded), not in the heap; a map's object has its index there.

1. Roots: what a finalizer calls.  Nothing else of the tables.
2. In the loop that traces the fibers whose objects were reached: a map whose object was reached holds the values of a WeakKeyMap
   (as CRuby's), and what is no reference.  (A value that refers to its key keeps the entry for ever, as in CRuby.)
3. After that loop nothing more is reached: an entry whose key (or, in a WeakMap, whose value) was not is dropped, a map whose object was not
   goes, and the finalizers of an object that was not are **due**.
4. Due finalizers run at the next check of interrupts (`interrupt::poke`), where a handler of a signal may; `GC.start` runs them before it
   returns; those left run at the end of the program, after the `at_exit` blocks and the other Threads.  One does not run in another.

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
  effort); it and a checking build also overwrite the block that an Array or a String outgrew.  A `GARUBY_GC_*` variable that does not parse ends the process with a message.
* `GARUBY_GC_STRESS=N` collects at every N-th allocation (ASTro's `ASTRO_GC_STRESS=N` /
  koruby's `BARUBY_GC_STRESS=N`), and prints a line to stderr saying so (`GARUBY_GC_QUIET=1`
  hides it).  With `N=1` every allocation collects, so a value that some Rust code keeps
  outside of the roots across one is stale at its next use.
* `GARUBY_CHECK_LOCALS=1` (any build; without `--jit`) keeps a table of what each variable of the program is
  assigned, apart from the registers and from the analysis of held.rs (`Op::Shadow`, locals.rs), and before each
  collection looks for each object of it in the registers of its frame: one that is not there is a variable that
  has lost its object (design.md 6.6, 6), a panic.  The table is no root.
* `GARUBY_GC_STRESS_CALLS=1` (a checking build only; another build refuses it) collects where
  a GC point is one only on some paths, so that what the caller keeps in a variable across
  it is stale on every path: a call whose callee does not allocate (`to_ary` that returns
  nil, `Encoding#to_s`), a conversion of a value that needs none.  The places are the macro
  `gc_point!(vm, x, ..)` (lib.rs; `x`: the function's own references, the collection's
  pending roots, bound again) and three calls of `Vm::gc_point_*`, all compiled only in a
  checking build: the functions of a plain release build are byte for byte the size they
  were without them (heap5-tools, 2026-12-23: `nm -S` of both builds).  They are at:
  * **every way into a call**: `run_body` when it takes up a frame at its start (pc 0: a
    function or a block, whoever pushed the frame: `call_site`, `send_op*`, `send_symbol`,
    the `yield` ops, `invoke` from Rust, a helper of machine code); `invoke` of what is not a
    function (a builtin, an attribute, a `define_method` method, `method_missing`), which is
    how `call_site`, `send_op_other`, `send_builtin` and `call_kw` (so `send`, `call`, every
    conversion) call one; `invoke_block` (`yield_block`);
  * **machine code**: `run_jit`, `block_yield`, `send_symbol_body` (a body entered from
    Rust), `jit_op` and `jit_direct` (the helpers that may reach an allocation: before the
    op, with `sp` set, so a value that machine code has not written to its register is
    stale after it), `jit_yield_to` (a native `yield`, once the block's frame is pushed),
    `jit_exit_box` (an exit that makes Floats of doubles: before each one).
    `jit_new_float` always allocates.
    Not: a native call (machine code calls the callee's body with no helper between; the
    callee's first helper or allocation collects), an exit whose places hold no double, and
    the helpers that never collect (`jit_aset`, `jit_ltlt`, `jit_setivar*`, `jit_attr_*`, `jit_const`, the
    locals): machine code may keep references in machine registers across those;
  * **the functions that call Ruby only for some values**: `key_hash`, `key_eql`,
    `hash_find_rooted` (under `hash_get` / `hash_set` / `hash_delete`: `hash` / `eql?` of a
    key that is no builtin), `int_at`, `num2long` (`num2int`), `to_int_arg`,
    `check_funcall_arg`, `implicit`, `str_bytes_at` (`str_at`), `to_s`;
    array.rs `equal`, `compare`, `compare_or_none`; math.rs `dbl`;
    float.rs `num2int`, `int_operand`; `hook`, `splat_to_a`, `check_array_type`;
  * **the constructors that allocate only for some values**: `new_float` (not for a
    flonum), `new_integer` / `new_integer_i128` and float.rs `to_integer` (not for a
    Fixnum), `block_to_proc` (not without a block).  Only builtins call them: the
    interpreter's and machine code's Float cases make flonums only (`flo_op`).
  Not: a function that collects only when it fails and returns the error (`check_frozen`,
  `recv_mut`, `check_class_frozen`, `frozen_error`): a caller that passes
  the error on with `?` uses nothing afterwards, and all 57 calls of the four frozen checks
  do (a search: no call without `?` or `return`).  A caller that goes on after such an
  error would have to be read.
  An allocation itself needs no such place: with `GARUBY_GC_STRESS=1` every constructor of
  `Vm` (`new_string`, `new_array`, ..: the only callers of `Heap::due`) collects whatever
  room there is; the growth of an Array's or a String's block and of a Rust payload
  (`Heap::charge`) never collects, by design ("Never a GC point", heap/object.rs).
  How to run it: `cargo build --release --features garuby/gc_check`, then
  `GARUBY_GC_STRESS=1 GARUBY_GC_STRESS_CALLS=1 GARUBY_GC_BACKING=fresh-ranges garuby x.rb`
  (also with `--jit`, `GARUBY_JIT_THRESHOLD=1`); a stale use ends with "a stale reference
  0x.. of collection N (now M)" (the handler aborts), and `GARUBY_GC_BACKING=semispaces
  RUST_BACKTRACE=1` names the place.  It costs 5 to 7 times the collections of
  `GARUBY_GC_STRESS=1` alone (a loop of 1,000 calls, 1,000 `h[k]`, 1,000 `times` turns:
  35 collections; 1,054 with the two places of heap4-e; 7,074 with these, 8,200 under
  `--jit`).
* A checking build asserts in `Vm::arg(a, i)` that `i < a.argc` ("argument 0 of 0 read by
  Array#fetch"): a builtin of any arity (`-1`) that reads an argument before it looks at the
  number given reads the register past the call's arguments, which holds what an earlier
  call left there (after a collection, a reference to where an object was).  That is no
  variable kept across a GC point, so the reading list does not have it; STRESS_CALLS found
  the first two as stale references, the assertion (no stress needed) the rest: 15 files of
  rubyharness `t/hand`, 12 methods (heap5-tools, the table below).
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
| array.rs `Array#[]` / `slice`, `fetch`, `insert`; builtins.rs `String#center` / `ljust` / `rjust` (`pad`), `byteslice`; regexp_stub.rs `Regexp#match`, `match?`, `String#match`, `match?` | argument 0 (or 1) that was not given: the register past the call's, with what an earlier call left | STRESS_CALLS as widened (heap5-tools: rubyharness `cov_branch44_1129`, `cov_fn199_1130`), then the assertion in `Vm::arg` | yes (`tests/rb/gc_root_tools.rb`: 15 calls; CRuby raises ArgumentError) |
| builtins.rs `Thread#[]=` | the value returned, after `hash_set` | STRESS_CALLS as widened (`key_hash`; rubyharness `cov_prelude13_1128`, `cov_setconv204_1130`, `cov_tls174_1130`) | in a checking build only: with the Symbol key it takes, `hash_set` does not collect in a plain run |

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
    call, so `sp` is the interpreter's; `run_jit`, `block_yield` set the
    callee's and put the caller's back; `jit_yield`, `jit_send_sym`, `jit_fill`, `jit_exit` (before
    `jit_leave`), the retiring and profiling functions do not allocate.  `sp` is never put
    back to a value saved while it was a returned frame's.
  * Every way into a frame writes all `Code::frame` registers before the first GC point in
    it (`enter_func` + `lay_out_params`, `enter_block*`, `block_args`, `send_op*`,
    `send_symbol`, `jit_send_sym`, `block_yield`, `jit_yield_to`, `run_toplevel`), so a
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

* re-1 (2026-12-24, regexp/mod.rs, which took the place of regexp_stub.rs): every function that takes a `Vm`
  and every method read whole, and the places of `gc_audit.rb --all` judged one by one (78 in regexp/mod.rs, 3 of
  `unit_warnings` in binding.rs and require.rs).  No leak found.  The files under it (pre.rs, parse.rs, class.rs,
  tree.rs, compile.rs, exec.rs, uni.rs) take no `Vm` and know no `Value`.
  * Not references, 64: programs, `Core`s, copies of bytes (`Own`, `Arc<[u8]>`), captures, positions, flags,
    encodings, `Subject` (it says *which* argument, and reads it again each time), `ClassId`s, `Unit`s.
  * An index of a root, read again at each use, 6: `r` of `union` (its closure `item` too), `ro` and `ri` of
    `scan`, `ro` of `split`, `r` of `String#match`.
  * A reference whose use is not after the GC point, 11: `x` of `union`, `ks` of `__named`, `m` of
    `special_global` and of `gsub`'s block (the last argument of the call that collects, or another arm of
    the `match`); `md` of `strings_array` is read from its root in each turn; `x` of `offset` / `byteoffset`
    is an Integer or nil; `r` of `sub_gsub` is after `strings::set`, which grows a block and does not collect.
  * Read again after the reviews (23 places new or renamed): `x` of `split`'s pieces and `m` of `String#match` are the
    last argument of the `yield`; a MatchData of a frozen String has the String itself (`shown`, traced), and
    `part_string` copies the bytes out before it allocates; the Hash that `gsub` made by `to_hash` is a root.
  * What this rests on: `with_array` / `with_string` are not GC points, `inspect_plain` and `operand_name`
    take `&Vm`, and `new_external` traces its payload before it is on the heap.
  * A match holds its text by the `Value` and borrows the bytes for one turn of the matcher.  When a signal
    is due the matcher stops, the text is copied, and only then the handler runs (`find`, `__scan`): after
    that the copy is matched, not the String.

* heap5-tools (2026-12-23), the runs with STRESS_CALLS as widened ("Validation"): a
  `gc_check` build with `GARUBY_GC_STRESS=1 GARUBY_GC_STRESS_CALLS=1
  GARUBY_GC_BACKING=fresh-ranges`, each file's output compared with the plain release build
  of the same commit without the variables (so a difference is the checks', not CRuby's),
  120 s per file, two at a time.  SAME: the same output and status.
  * `tests/rb` (387 files): interpreter SAME 383, TIMEOUT 4; `--jit` threshold 1 SAME 385,
    TIMEOUT 2; no CRASH, no difference.  One at a time with 600 s: 5 of the 6 SAME; the
    sixth (`enum_dup_frozen_loop_range_sum.rb`) ends in 5 min 33 s on an idle machine
    (26.0M collections; 2.1 s without STRESS_CALLS).
  * jitfuzz `jit1-gc`, seeds 560001 to 561000, `--jit` threshold 1 against the plain
    interpreter (60 s): SAME 987, TIMEOUT 13, no CRASH, no difference; the 13 are SAME
    with 600 s.
  * rubyharness `t/hand` (3,204 files; `tools/known-hangs-stress.list` skipped),
    interpreter: SAME 3,139, CRASH 7, DIFF 30, TIMEOUT 26, the reference timed out too 2
    (`bf25_invalid_retry_1218`, `w88fix_time_class_dup_1223`: docs/todo.md).  The 7
    CRASH are the two rows of the table above (4 files: an argument not given; 3:
    `Thread#[]=`), SAME with the fixes.  The 30 DIFF: 17 are the same once addresses and
    the program's name are masked, 11 differ between two runs of the plain build too
    (`Array#sample`, a reference read as a number: docs/todo.md), 1 prints `GC.count`,
    1 is `w71a_frozen_sing_import_1221` (the FrozenError of a frozen object's singleton
    class names the class under `GARUBY_GC_STRESS=1`, in the plain build of 9b71a41 too:
    docs/todo.md; not a variable of Rust code).  The 26 TIMEOUT: 14 are SAME with 600 s
    (70 to 460 s each); 3 (`ary_shared_slice_1115`, `for_loop_preempt_1120`,
    `range_nmin_stream_1125`) pass 600 s and are SAME in 6 to 16 s without STRESS_CALLS;
    the 9 `uniprop_*` build an Array of 1.1M Integers, and a collection in `new_integer`
    for each element copies it: 5 collections per element, 0.87 / 2.74 / 9.68 / 35.35 s
    for 5,000 / 10,000 / 20,000 / 40,000 elements (quadratic: hours for 1.1M), 0.9 s
    without STRESS_CALLS.  So: slow, none seen hung.
  * `t/hand` with `--jit` threshold 1 against the plain interpreter: SAME 3,142, DIFF 38,
    TIMEOUT 22 (all among the 26 above; not run again), the reference timed out too 2, no
    CRASH.  The 38 DIFF: 7 left after the masking and the two-run test; 2 are the
    `GC.count` and `w71a` above, 5 are the plain interpreter's own (a `nil` after a call
    with a splat, docs/todo.md: `--jit` without any check prints the same as here).
  * `GARUBY_GC_STRESS=1 GARUBY_GC_POISON=1`, the plain release build: `tests/rb` SAME 387
    (and 387 with `--jit`); `t/hand` SAME 3,174, DIFF 29 (18 masked, 10 two-run, `w71a`),
    the reference timed out too 1, no CRASH, no TIMEOUT.
  * The assertion of `Vm::arg`, no stress, `tests/rb` and `t/hand` (3,591 files): 15 files
    stopped by it before the fixes (`Array#[]` 5, `fetch` 2, `insert` 2, `String#center`
    2, `byteslice` 2, `match?` 1, `Regexp#match` 1), none after.
  * Another team's jitfuzz ran on the machine during most of this (load 12 to 50): the
    timeouts of the first pass are of a loaded machine.
* heap-5's takeover (2026-12-23), the same checks over the JIT code that came later: heap
  reads and writes in line (docs/jit.md 5.14), allocation in line (5.15), Floats as doubles
  (jit-opt.md 8 to 10).  jit/lower/heap.rs, the shared part of jit/lower/alloc.rs, and the
  changes of rt.rs were read; no leak found, no CRASH, no DIFF in any run.
  * Under `GARUBY_GC_STRESS=1` an allocation in line never takes its path in line (`limit`
    is the space's base), so those runs test the slow path only.  The path in line needs
    `GARUBY_GC_STRESS_CALLS=1` with STRESS off and `GARUBY_GC_THRESHOLD_MIN=4096`: a
    collection at every call and helper, objects made in line between them.
  * 21dcda0 (master ef740f8): `tests/rb` `--jit` threshold 1 SAME 392 of 394; with
    `GARUBY_JIT_EXIT_STRESS=5` and a collection in `jit_exit` SAME 393; jitfuzz 610001 to
    610500 SAME 499, both ways.  The files that timed out are SAME with 2,400 s.
  * 7f6de74 (master 860b1bd): `tests/rb` (415 files) interpreter, `--jit`, `--jit` with the
    path in line, the last with exit stress 5: SAME 414 each; jitfuzz 650001 to 650500 with
    the path in line SAME 499.  Not finished in 300 s: `enum_dup_frozen_loop_range_sum.rb`
    (SAME in 676 s on 21dcda0); the one seed (650129, 120 s) is SAME with 1,800 s on 1b4ae8d.
  * 1b4ae8d (master 9eaa7f3): the same files but that one, `--jit`, and the path in line
    with exit stress 5: SAME 415 of 415 each.

Not read (so not audited; docs/todo.md):

* jit/build.rs, jit/lower.rs: the machine code's side of the rule (a value is written to its
  slot before a call) was not read by heap-5.  (jissan's verifier refuses a `derived` address that is live across a call; a value
  without a home that is live across one it does not refuse, and the lowering has to keep
  that no such value is a reference.)
* The first reading of the builtin files (heap5-builtins) left the `sprintf` body of float.rs
  and did not check the `let?` lines of `--all` as a list; a second reading that starts from
  the GC points (heap5-b2) is recorded above; the checking runs after it (heap5-tools) found
  13 more places in those files, so the readings do not show that none is left.

What the reading does not see: a reference inside a Rust struct or a closure's capture; an
error in flight that a builtin holds while it allocates (`RubyError` has the exception object
once it was a value, and the value of a `break`: `let r = vm.send(..); <an allocation>; r?`
is listed, `Err(e) => { <an allocation>; Err(e) }` is not: a search for that shape over
`src/*.rs` and `jit/*.rs` gave 3 blocks, none holding a `RubyError` across the call;
`lazy_const` keeps its `e` across a load, and that `e` names a class only); and a function that is a GC point only through a callee in another file with the same name as a
local one (the script resolves a name in its own file first).  What STRESS_CALLS does not see:
a path no test takes.

## Preventing it by construction (heap5-tools, 2026-12-23; a study, nothing of it is built)

The rule is kept by reading and by running.  Of the leaks in the table above, most were on
paths no test took (found by reading), and reading is done once for a commit.  What could
make a leak not compile, or fail a check that needs no test to reach it?  The size of the
question in garuby (c2b696a..9b71a41, the files of the runtime, without the compiler and
prism): 1,620 functions, 642 of them take `&mut Vm` (so may be GC points), 365 have a
`Value` among their parameters (131 of those with `&mut Vm`), 622 builtins are closures
`|vm, a|`; `let x = vm.recv(..)` / `vm.arg(..)` 176 times, `push_root` 138 times.

| way | what it catches | what it misses | change to garuby | run time | `unsafe` |
|---|---|---|---|---|---|
| 1. run with checks (now): `gc_check` + STRESS + STRESS_CALLS + fresh ranges | a stale use on a path a test takes, in Rust code and in machine code | a path no test takes | none (32 places, compiled in checking builds only) | none in a plain build; the test run is 5 to 7 times `STRESS=1` | 0 |
| 2. the reading list as a ratchet (now): `gc_audit.rb --check` | a new variable + GC point + later use, by name (no types, no control flow) | what the script takes for no reference, or for no GC point; about 580 places of the baseline are false | none | none | 0 |
| 3. a lint on MIR ("hazard analysis") | a local whose type holds a reference, live across a call that may collect: every path, tested or not, with types and control flow; fields of structs, captures of closures, `RubyError` | machine code (jit/lower.rs emits it; its values are not Rust locals); a reference kept as a `u64`; false hits where a `Value` is always an immediate | none to the runtime, but for a few attributes on functions that collect only when they fail; a crate of its own, about 1,000 lines, built with nightly (`rustc_private`) | none | 0 |
| 4. a lint on types (`#[must_root]`) | a marked type in a local, anywhere | n/a: garuby holds `Value` in locals between GC points everywhere (that is the rule), so every function is a hit | all of it | none | 0 |
| 5. a borrow: `Value<'gc>` | the same as 3, as a compile error, and a `Value` stored where no root is | machine code; whatever is turned into the raw form by hand | every function with a `Value` or a `&mut Vm` in its signature and their callers: on the order of 10,000 of the 35,000 lines; `RubyError` must become a root | none (a zero-sized token) | 0 more, in principle |
| 6. handles for everything (`Rooted<T>`, a handle scope) | a reference outside a root cannot be written | machine code | as 5, and every access is through the root | a load more for every use of a value (the registers already are this for a builtin's arguments) | 0 |

**1 and 2** are what there is.  1 was widened here (Validation); 2 got `--check` against
`tools/gc_audit.baseline` (the places already read): a change that adds a place fails it, and
the new place is read, then `--update`.  It is a list for a reader, not a proof.

**3, the lint on MIR**, is what SpiderMonkey does for C++: its engine keeps values in
`Rooted<T>` by convention, and a static analysis of the whole program (the rooting hazard
analysis: the call graph says which functions can GC, and a GC pointer that is live across a
call of one of them, outside a root, is a hazard) is a build's gate; `AutoCheckCannotGC` /
`AutoSuppressGCAnalysis` mark what the analysis cannot know.  V8 has the same kind of tool
(gcmole, over clang) beside its handle scopes.  For garuby it would be: the functions that
may collect = the call graph from `Vm::collect` over MIR `Call` terminators (a call through a
`Builtin` pointer or a closure: may collect); in each body, the liveness of the locals whose
type reaches `Value` (through `Option`, `Vec`, tuples, `Box<RubyError>`, a closure's
captures); a hit = such a local live after a call that may collect and not given to it.  The
false hits expected: a function that collects only where it returns an error
(`check_frozen`: an attribute, and the lint checks that the callers pass the error on), a
`Value` that is an immediate by construction (a Symbol, a class), the interpreter's `run`
(its window of the registers is a slice, not a `Value`: no hit).  A baseline file as in 2
takes what was read.  It needs `rustc-dev` of a pinned nightly (nightly is here for Miri;
`rustc-dev` is not installed) and breaks when rustc's internals change: the pin is moved by
hand.  It changes no line of the runtime, costs nothing at run time, and is the only one of
these that covers the paths that reading covered until now.  **Recommended next.**

**4**, Servo's `#[must_root]` (the `crown` lint), forbids a marked type on the stack unless
it is inside a root type.  It fits a design where nothing unrooted is ever held (6); garuby's
rule allows a `Value` in a local up to the next GC point, which a lint on types cannot see.

**5, a borrow**: the collector's right to move is a `&mut` of something, and a `Value<'gc>`
borrows that thing shared, so the compiler ends every `Value` at a call that may collect.
gc-arena (`Gc<'gc, T>`) has the brand but collects only between `mutate` calls, when no
`Gc` is on the stack: garuby collects inside an allocation ("When it collects"; the safepoint
variant was removed 2026-11-27), so that shape does not fit.  Josephine (SpiderMonkey from Rust) and
ocaml-interop (`OCaml<'a, T>` borrowed from `&'a OCamlRuntime`, an allocation takes
`&mut OCamlRuntime`, `BoxRoot` keeps a value) are the shape that does.  In garuby the thing
borrowed cannot be `Vm` itself: a builtin changes the VM with `&mut Vm` all the time without
collecting (`set_ivar`, `with_array`, `push_root`, a register), and each such call would end
its values too.  So a token of its own (zero-sized: `&mut Gc` to collect, `&'gc Gc` in a
`Value<'gc>`) next to `vm` in every one of the 642 functions and 622 closures, the registers
and roots hold a raw form, and what holds a reference outside them (`RubyError` in flight,
the `Vec<Value>` of `splat_to_a`) has to become a root or a raw form that is
read back under the token.  No run-time cost and no `unsafe`, but it is a rewrite of the
builtin files' signatures while two JIT teams write the same files, and the hole moves to
wherever the raw form is made.  **Not now**; if 3 shows many real leaks over time, again.

**6**, V8's and SpiderMonkey's own way (`Local<T>` in a `HandleScope`, `Rooted<T>`): a
value lives in a root from the start and code holds the root's index.  garuby already does
this for a builtin's receiver and arguments (`Args`: registers) and with `push_root`; doing
it for every temporary costs a load per use in the builtins and the same rewrite as 5.
CRuby needs none of this for C locals: it scans the machine stack conservatively and does
not move what the stack points to (`RB_GC_GUARD` for what the compiler optimizes away);
garuby's collector moves every object and has no pinning, and a conservative scan would
need it (a mostly-copying collector: a design change of the heap, docs/heap2.md).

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
