# garuby: the heap and the garbage collector

A precise, moving (copying) collector in safe Rust.  Code: `crates/garuby/src/heap.rs`, the
roots and safepoints in `src/vm.rs`, the builtin ABI in `src/builtins.rs`.

## The heap

* An object is an entry of a table (`Heap::objs: Vec<Object>`): its class, its instance
  variables, and a body (`Plain`, `String(Vec<u8>)`, `Exception(...)`, ...).  The payload of a
  body is a Rust `Vec`: copying an object moves the Rust value, not its contents.
* A `Value` that refers to an object holds its index and the **epoch** of the heap (the number
  of collections so far, 16 bits): `(index << 24) | (epoch << 8) | 0x1c`.
* Classes and modules are not on the heap.  They are entries of `Vm::classes` and never move
  (a non-moving space chosen by kind).  Their instance variables are roots.

## The collector

Cheney's algorithm on the table.  `Heap::start` takes the old table and begins an empty one;
every root is passed to `Collector::forward`, which copies the object it refers to into the
new table (the first time) and rewrites the reference; `Heap::finish` scans the new table in
order and forwards the references inside the copied objects.  The epoch goes up by one, so
**every index changes meaning at every collection**: objects move.

A reference whose epoch is not the current one is **stale**.  `Heap::get` panics on one (with
"not rooted across a GC?"), so a reference that some code kept outside of the roots is found
where it is used, not later as a wrong value.  The collector turns a stale root into nil: a
register of a frame that the frame has not written yet may hold a value of a dead frame (see
below), and the program never reads it before writing it (SSA).

## When it collects

An allocation never collects; it only makes a collection **due** (`Heap::due`: the table has
reached its limit, twice the live objects after the last collection, at least 4096).  The
interpreter collects at a **safepoint**: after each op that `run` does not do itself
(`slow_op`), when every value of every frame is in a register.  Rust code therefore sees a
collection only where it calls Ruby code (a method call, `yield`), never in an allocation.

## The roots

* the registers of the frames: `regs[0 .. top]`, `top` the end of the frame at the safepoint
  (every frame below it is suspended in a call);
* the `self` of each block on `Vm::blocks`;
* constants, global variables, the instance variables of classes, the top-level `self`;
* `Vm::roots`, where builtins keep values across calls.

Registers above `top` are not roots.  They hold values of frames that have returned, which go
stale at the next collection.  A new frame there reads none of its registers before writing it,
so they are harmless; if a collection sees one inside a frame (written by an earlier frame,
not yet by this one), it is stale and becomes nil.  A dead value in a register that is still
current keeps its object alive until the frame writes the register or returns (no liveness
root maps yet: design.md 7.3).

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

* `GARUBY_GC_STRESS=1` collects at every safepoint after an allocation.  The tests run every
  program of `tests/rb` both ways (`ruby_programs`, `ruby_programs_under_gc_stress`); together
  with the epoch check, a value used after it moved panics.
* `GARUBY_GC_STATS=1` prints the number of collections and the live objects at the end.

## Not yet

* Liveness-based root maps (dead registers are roots).
* Object identity that survives moving (`object_id`, identity hashes): an index is not one.
* A generational collector, write barriers.
* Whether this runtime is replaced by astrust's (saruby's) when that has precise moving GC.
