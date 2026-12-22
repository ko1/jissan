# Instance variables: shapes and inline caches

2026-12-09, ivar-1.  For the Optcarrot goal (docs/current_goals.md): the lead's profile of
863ad83 had `get_ivar` 19.8 % and `set_ivar` 5.6 % of the instructions.

## 1. What it was

Each heap object had `ivars: Vec<(Sym, Value)>` in the order the names were first set, and
`get_instance_variable` / `set_instance_variable` scanned it in `slow_op`.  Optcarrot's PPU and
CPU objects have tens of ivars, so each access scanned tens of pairs.

## 2. Design

- **Shapes** (shape.rs), as CRuby since 3.2 and koruby (`korb_shape`): a shape is the list of
  names in the order they were first set, a tree from the root (no ivars) with one edge per
  added name.  An object holds `shape: u32` (in the padding next to `class`; `Object` did not
  grow) and `ivars: Vec<Value>`, the values in the shape's order.  The table is in `Vm`, outside
  the heap, and holds no `Value`: the collector does not see it, and moving an object keeps its
  shape.  The collector (heap.rs's `each_value_mut`) visits the slots as before.
- **Inline cache** in the op itself (opt-7, 2026-12-10): `Code::ops` are `Cell<Op>`s, and
  `get_instance_variable(dest, shape, index)` / `set_instance_variable(value, shape, index)`
  carry the cache; the miss path writes it back (`Cell::set`, no `unsafe`).  The name, needed
  only on a miss and by `--dump-code`, is in `Code::ivar_names` (sorted by pc; `lower` leaves
  it in the slot operand until the `Code` is made, `take_ivar_names`).  `Op` stays 16 bytes and
  BASSAN (`Insn`) does not change.  Before opt-7 the cache was `IvarCache` in `Vm::ivcs`, indexed
  by an operand: a hit paid the operand, the table's bounds check and the entry load.
  - get: hit if `self` is a heap object whose shape is `shape`; the value is `ivars[index]`, or
    nil when `index` is `u32::MAX` (the shape has no such name; the bounds check of `get` gives
    that without a branch of its own).
  - set of a slot the object has: hit as the get, a store.  The op is filled only by a set that
    did not change the shape.
  - set that adds the slot: `IvarCache { shape, next }` in `Vm::ivcs`, by the index kept in
    `Code::ivar_names` (`Tables::ivc`, `first_ivc` / `nivcs` in `Unit`, as the send sites).
- A miss walks the shape's parents (`Shapes::index`) and fills the cache (`get_ivar_miss`,
    `set_ivar_miss`, `#[inline(never)]`).
- **`attr_reader`** (opt-8, 2026-12-10): the call site's `Cache` holds the shape in `args` and
  the slot in `nargs` (`u16::MAX`: the shape has no such name, nil) when the method is
  `Method::AttrReader`.  `send_miss` leaves `args = NO_SHAPE`; `send_slow` fills it for the
  receiver's shape (`fill_attr_cache`).  `send_op_other` (past `send_op`'s fast call) serves a hit
  for a heap object of the cached class and shape without `send_slow`.
- **Where**: the hits of get and of the set of an existing slot are in `run_body` (a shape
  compare and a load or store; no call, no allocation, cannot raise).  The set that adds a slot
  (it can grow the `Vec` and charges the heap) and the misses are in `slow_op`.  fib / tak /
  while / gcd did not change in instructions (3.), so the larger `run_body` did not spill its
  variables (cf. 6c1d403).
- **Not done**:
  - Class-level ivars (`Kind::Class`, `@x` in a class body or a class method) keep the
    `Vec<(Sym, Value)>` in `Class` and the linear scan (the cache misses for them, every time).
  - Immediates (Integer, Symbol, ...) still have no ivars (FrozenError on set, nil on get).
  - There is no frozen state (`freeze` is a no-op), so the cache has no frozen check.  When
    `freeze` comes, a frozen object needs a shape of its own (CRuby's frozen shape bit) or a check
    on the set hit.
  - No "too complex" shape: a program that makes many different names (`instance_variable_set`
    with generated names) grows the table without limit (CRuby falls back to a hash table per
    object then).
- **Why shapes and not a per-class index table** (saruby's `ivar_index` per class, CRuby's
  pre-3.2 `iv_index_tbl`): a per-class table orders `instance_variables` by the class's first
  sight of each name, not the object's (CRuby before 3.2 had that), and keys the cache by class,
  so a subclass misses on its parent's methods.  With shapes objects of different classes with the
  same names in the same order share the cache entry, and `instance_variables` keeps each
  object's order.
- `remove_instance_variable` (new; there was none): removes the slot and rebuilds the shape of the
  remaining names from the root, so the order of the rest is kept and objects that set the same
  names again meet the same shape.  `dup` copies the shape and the slots.

- **Forwarding** (2026-12-10, ivar-2; `Compiler::known_ivar`, `Insn::keeps_ivars`): a read of
  `@x` uses the value of an earlier `get_instance_variable :@x` or `set_instance_variable :@x, v`
  (its `v`) in the same JISSAN block when every instruction between keeps ivars: `lit`,
  `get/set_local`, `outer_env`, `argument_missing`, `get/set_instance_variable` (of other names;
  a set of the same name is itself the newer source), `new_string`, `new_array`, `new_env`,
  `new_lambda`, `block_proc`.  These run no Ruby code (no call, no `to_*`, no hook) and set no
  ivar of self; anything else (send, `opt_*` (may call), yield, super, `define_*`, constants and
  globals (autoload, hooks), `new_hash` / `new_range` (`hash`, `<=>`)) ends the search, as does
  the start of the block (a raising op inside a `rescue` region ends its block, `Try`).  The
  search is backwards over the block's instructions so far, at most 32.  Why it keeps the
  semantics: `self` is fixed in a frame; an unset ivar reads nil each time without a warning
  (3.x); GC moves objects but changes no ivar; frozen does not affect a read, and a set that
  raises does not reach the read.  There are no threads or finalizers that run between ops.
  Threads, if added with a GVL as CRuby's, switch only at interrupt checks (calls, `leave`,
  backward branches), none of which is inside a forwarding range, so they keep this too; so do
  finalizers and signal traps, which CRuby defers to those checks.  TracePoint (`:line` and other
  events between statements, none in garuby yet) would break it: a hook may set the ivar between
  the two reads, so enabling one must stop forwarding (recompile, as YJIT discards its code).
  A loop's back edge enters a block (its header), so it already ends the search: a signal trap
  run at a back-edge check (none in garuby yet) cannot fall inside a range.  Forwarding across
  blocks, if added, must keep back edges (and calls) as boundaries.
  Optcarrot's `wait_one_clock` (`@hclk += 1; Fiber.yield if @hclk_target <= @hclk`) loses its
  second read of `@hclk`.

## 3. Measurements

Instruction counts (`perf stat -e instructions:u`, release, dev machine, 3 runs each, min and the
spread max - min; base c8471b4 = master 863ad83 + docs).  Benches are
`~/ruby/rubyharness/bench/*.rb`; optcarrot is
`bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes` in
`~/ruby/var/ruby-bench/benchmarks/optcarrot` (checksum 59662 in both).

| bench | base | shapes + IC |
|---|---:|---:|
| fib | 14,241,365,509 .. +848 | 14,241,368,630 .. +1,067 (+0.00 %) |
| tak | 28,137,425,142 .. +962 | 28,137,429,248 .. +707 (+0.00 %) |
| while | 12,416,495,207 .. +419 | 12,416,498,853 .. +934 (+0.00 %) |
| gcd | 26,722,982,465 .. +842 | 26,722,986,843 .. +214 (+0.00 %) |
| ivar | 29,141,635,506 .. +547 | 24,149,583,997 .. +149 (−17.13 %) |
| optcarrot -f 180 | 196,849,944,334 .. +17,892 | 107,314,273,724 .. +4,658 (−45.48 %) |

Profile of optcarrot after (`perf record -e instructions:u`, 1 run): `run_body` 45.9 %,
`slow_op` 29.0 %, `invoke` 5.8 %, Array builtin 4.3 %, `class_of` 2.7 %; the only ivar function
left is `try_get_ivar` 0.36 % (the slow path: class-level ivars, `defined?(@x)`, the builtins; which of them was not checked); `get_ivar_miss` 0.00 %,
`set_ivar_miss` not sampled.  The hits are inside `run_body` and not separated by symbol.
Time was not measured (no sp4 run).
