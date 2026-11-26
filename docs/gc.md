# garuby: the heap and the garbage collector

A precise, moving collector in safe Rust: Cheney's copying GC on two semispaces, with the
trigger policy of ASTro's `copy` backend (as koruby_precise builds it), so that the two can be
compared.  Code: `crates/garuby/src/heap.rs`, the roots and safepoints in `src/vm.rs`, the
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
* **It collects at the next safepoint**, not in the allocation: after each op that `run` does
  not do itself (`slow_op`), when every value of every frame is in a register.  Rust code
  therefore sees a collection only where it calls Ruby code (a method call, `yield`), never in
  an allocation.

## The roots

* the registers of the frames: `regs[0 .. top]`, `top` the end of the frame at the safepoint
  (every frame below it is suspended in a call);
* the `self` of each block on `Vm::blocks`;
* constants, global variables, the instance variables of classes, the top-level `self`;
* `Vm::roots`, where builtins keep values across calls.

A frame's registers start nil (`Vm::invoke`, `Vm::invoke_block`, `run_main`; design.md 7.2):
a register the frame has not written yet holds no value of an earlier frame, so every root is a
current reference.  A dead value in a register keeps its object alive until the frame writes
the register again or returns (no liveness-based root maps yet: design.md 7.3, the next step
if filling the registers costs too much).

## The rule for Rust code

* A builtin gets its receiver and arguments **in registers** (`Args`: `at`, `argc`): read them
  with `vm.recv(&a)` / `vm.arg(&a, i)`, and **read them again after anything that may run Ruby
  code** (`vm.send`, `vm.yield_block`, ...).  The frames of what it calls start after its
  arguments (`Args::top`).  This is design.md 7.4's slots ABI.
* Another heap value that a builtin needs after such a call goes on `Vm::roots`
  (`push_root`, then `root(i)` / `pop_root()`), and is popped on the error path too.
* Allocation (`heap.alloc`, `vm.new_string`) never collects: a builtin may allocate several
  objects and keep them in locals as long as it does not call Ruby code in between.
* The interpreter itself keeps no heap value in a Rust local across a call: the receiver and
  the arguments are copied into the callee's registers before the call, and the result is
  written to a register after it.

## Validation

* **The GC count in references is a debugging aid.**  In a debug build, or a release build with
  `--features garuby/gc_check`, `Heap::get` panics on a reference from before the last
  collection ("a stale reference ... not rooted across a GC?"), and so does the collector on such
  a root.  A release build does not check.
* `GARUBY_GC_STRESS=N` makes a collection due after every N allocations (ASTro's
  `ASTRO_GC_STRESS=N` / koruby's `BARUBY_GC_STRESS=N`), and prints a line to stderr saying so
  (`GARUBY_GC_QUIET=1` hides it).
* The tests run every program of `tests/rb` three ways: as it is, with `GARUBY_GC_STRESS=1`, and
  with `GARUBY_GC_THRESHOLD_MIN=65536`; they are debug builds, so the GC count is checked.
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
| where it collects | in the allocation (`aro_gc_alloc`) | at the next safepoint after it |
| heap size | 64 GiB virtual per semispace, no growth | Rust `Vec`s, grow as needed, kept for the next cycle |
| stress | `ASTRO_GC_STRESS=N`: every N allocations | `GARUBY_GC_STRESS=N`: the same, at the next safepoint |
| stale references | `ASTRO_GC_PURGE=1`: retired planes are PROT_NONE (SEGV) | the GC count check (debug builds, `gc_check`) |
| frames | (AST interpreter) | registers start nil |

## Not yet

* External bytes (memory outside the heap that should make a collection due).
* Liveness-based root maps (dead registers are roots).
* A generational collector, write barriers.
* Whether this runtime is replaced by astrust's (saruby's) when that has precise moving GC.
