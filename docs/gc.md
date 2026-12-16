# garuby: the heap and the garbage collector

A precise, moving collector in safe Rust: Cheney's copying GC on two semispaces, with the
trigger policy of ASTro's `copy` backend (as koruby_precise builds it), so that the two can be
compared.  Code: `crates/garuby/src/heap.rs`, the roots and the collection in `src/vm.rs`, the
builtin ABI in `src/builtins.rs`.

## The heap

* An object is an entry of a table, a semispace (`Vec<Object>`): its class, its id, its
  instance variables, and a body (`Plain`, `String(Vec<u8>)`, `Array(Vec<Value>)`, ...).  The
  payload of a body is a Rust `Vec`: copying an object moves the Rust value (the slot), not the
  contents of its payload.
* A `Value` that refers to an object holds its index and the GC count at the time it was made
  (16 bits): `(index << 24) | (gc count << 8) | 0x1c`.
* The id of an object is assigned at allocation and never changes: `object_id` and identity
  hashes use it, since an index changes at every collection.
* Classes and modules are not on the heap.  They are entries of `Vm::classes` and never move
  (a non-moving space chosen by kind).  Their instance variables are roots.

## The collector

Cheney's algorithm.  `Heap::start` takes the active semispace (from-space) and the other one
(to-space, empty); every root is passed to `Collector::forward`, which copies the object it
refers to into to-space the first time (and leaves `Body::Moved(new index)` behind, the
forwarding pointer) and rewrites the reference; `Heap::finish` scans to-space in order and
forwards the references inside the copied objects, until the scan reaches the end (to-space is
its own queue).  Then the semispaces trade places: from-space is cleared and kept for the next
collection.  The GC count goes up by one, so **every index changes meaning at every
collection**: objects move.

## When it collects

* **Allocation is counted in bytes**: an object counts for its slot, the capacity of its
  instance variables and the capacity of its payload (`object_bytes`); when a payload grows
  later (`Array#<<`, `String#<<`, ...: `Vm::with_array`, `Vm::with_string`, a new instance
  variable), the growth of its capacity is charged too (`Heap::charge`, as ASTro charges a
  realloc).
* **A collection is due** when the bytes allocated since the last collection are over the
  threshold.  After each collection the threshold is `max(THRESHOLD_MIN, live bytes × 2)`;
  `THRESHOLD_MIN` is 4 MiB, koruby_precise's (`GARUBY_GC_THRESHOLD_MIN=<bytes>` changes it).
* **It collects in the allocation**, as ASTro and ASTrust do: `Vm::alloc` checks the threshold
  and collects before it puts the new object in the heap.  So **every allocation is a GC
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
* the object being allocated (`Collector::forward_fields`, ASTrust's `pending`): the values
  inside it are not in any register;
* the `self` and the environment of each block on the context's `blocks`;
* constants, global variables, the instance variables of classes, the top-level `self`;
* the context's `roots` (`Vm::push_root`), where builtins keep values across calls.

A frame's registers start nil (`Vm::invoke`, `Vm::invoke_block`, `run_main`; design.md 7.2),
before anything in the frame's setup allocates (the Array of `*rest`): a register the frame has
not written yet holds no value of an earlier frame, so every root is a current reference.  A dead value in a register keeps its object alive until the frame writes
the register again or returns (no liveness-based root maps yet: design.md 7.3, the next step
if filling the registers costs too much).

## Fibers (fiber-gc-1, 2026-12-16)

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
   has been copied (`Collector::reached`: its from-space slot is `Moved`) is traced the same way;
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

* **The GC count in references is a debugging aid.**  In a debug build, or a release build with
  `--features garuby/gc_check`, `Heap::get` panics on a reference from before the last
  collection ("a stale reference ... not rooted across a GC?"), and so does the collector on such
  a root.  A release build does not check.
* `GARUBY_GC_STRESS=N` collects at every N-th allocation (ASTro's `ASTRO_GC_STRESS=N` /
  koruby's `BARUBY_GC_STRESS=N`), and prints a line to stderr saying so (`GARUBY_GC_QUIET=1`
  hides it).  With `N=1` every allocation collects, so a value that some Rust code keeps
  outside of the roots across one is stale at its next use.
* The tests run every program of `tests/rb` three ways: as it is, with `GARUBY_GC_STRESS=1`, and
  with `GARUBY_GC_THRESHOLD_MIN=65536`; they are debug builds, so the GC count is checked.
  `tests/rb/fiber_builtin.rb` suspends fibers inside builtins (their blocks and callbacks) while
  the other side allocates.
* `GARUBY_GC_STATS=1` prints the collections, the bytes allocated, the live bytes after the last
  collection and the objects at the end.

## Compared with ASTro's `copy` backend (docs/gc_runtime.md 2.4 in ASTro)

| | ASTro `copy` (koruby_precise) | garuby |
|---|---|---|
| algorithm | Cheney, two semispaces used in turn | the same |
| forwarding | `HDR_FORWARDED` + the new address over the old payload | `Body::Moved(new index)` in the old slot |
| what is copied | the object (header and payload) | the slot; the payload is a Rust `Vec` that moves with it |
| large objects (>= 4 KiB) | a non-moving malloc'd list | none: payloads are never copied |
| trigger | bytes since the last GC + external bytes + this allocation > threshold | bytes since the last GC > threshold (no external bytes yet) |
| threshold | `max(MIN, live × 2)`, MIN 16 MiB (koruby_precise: 4 MiB) | `max(4 MiB, live × 2)` |
| payload growth | charged (`gc_realloc`) | charged (`Heap::charge`) |
| where it collects | in the allocation (`aro_gc_alloc`) | the same (`Vm::alloc`) |
| heap size | 64 GiB virtual per semispace, no growth | Rust `Vec`s, grow as needed, kept for the next cycle |
| stress | `ASTRO_GC_STRESS=N`: every N allocations | `GARUBY_GC_STRESS=N`: the same |
| stale references | `ASTRO_GC_PURGE=1`: retired planes are PROT_NONE (SEGV) | the GC count check (debug builds, `gc_check`) |
| roots in native code | slots (koruby_precise's rooting guide; ASTrust: values in slots, `pending`) | registers (`Args`), `Vm::roots`, the object being allocated |
| frames | (AST interpreter) | registers start nil |

## Not yet

* External bytes (memory outside the heap that should make a collection due).
* Liveness-based root maps (dead registers are roots).
* A generational collector, write barriers.
* Dropping the Rust values on the native stack of a released fiber (see "Fibers").
* Whether this runtime is replaced by astrust's (saruby's) when that has precise moving GC.
