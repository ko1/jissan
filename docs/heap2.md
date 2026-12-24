# garuby: the heap and the object layout for the JIT (design)

**Now (2026-12-23, heap4-e): H1b is done through E.  The heap of this memo is `Vm::heap`, in
`crates/garuby/src/heap/` (it was `heap2/` until E, and this memo keeps that name for it; the
old heap.rs is deleted).  As built: 6.7 to 6.11; what it is today: docs/gc.md.**

Status (2026-12-22, heap-0): **design and measurements only; no code in `crates/` changed.**
Since then: H1a (section 6.1) is built as `crates/garuby/src/heap2/`, not wired in; H0a
(section 6.2) put the accessor API on today's heap and moved vm.rs's helpers to it, and H0b
(heap2-builtins) moved the builtin files to it: `Body` / `heap.get` are left in heap.rs and
in vm.rs's H1b part only.  heap3-design decided what was still open (6.4: the side table, the
slot hints, one `Value`, `identity`, allocation in JIT code) and wrote H1b's brief (6.5).
docs/jit.md 4.1 kept `Value` = handle and `Vec<Object>` until stage 4 was measured, mainly to
keep heap.rs safe Rust.  Asked whether to keep it or to redesign first (docs/jit.md 8,
question 4), the user answered "性能を最優先で", and of `unsafe`: "最小限でいきましょう。ただ、
要るのもわかるので、躊躇しないでいいです。"  So this memo decides the layout by the machine
code it allows, and says how to get there without stalling the JIT stages.  It replaces
docs/jit.md 4.1 and question 4; the rest of docs/jit.md stands.

What was measured and what is estimated or from knowledge is listed in section 9; the questions
for the user are in section 8.  Line numbers are of 19e90ed (`crates/` is that of 1193b78).
The measurements are in `~/ruby/src/trials/2026-12-22-garuby-heap-layout-model/` (instruction
counts on the development machine; no time was measured).

## 0. The decisions in short

| question | decision | why (section) |
|---|---|---|
| What is a reference? | **The address of the object** (low 3 bits 0), not an index | 2, 3 |
| What is an object? | A 16-byte header (`class`, `shape`, kind, flags, size, identity) and its slots **in line** in raw memory; no Rust enum, no `Vec` per object | 4.1 |
| Arrays, Strings, environments | Elements and bytes in the same heap, behind the object (one bump allocation); environments have their variables in line | 4.2 |
| The collector | Still Cheney on two semispaces, precise, moving, collecting in the allocation: the same roots, the same rule for Rust code.  Over raw memory, and it no longer visits dead objects | 4.4 |
| Allocation | A bump pointer and a limit in `Vm`; 13 instructions in line in JIT code | 3, 4.3 |
| Is "the VM register frame is home, re-read after every call" (docs/jit.md 3.1) still enough? | **Yes**, unchanged, and one thing fewer to re-read (no heap base) | 5.1 |
| `Value` encoding of Fixnum and Float | As today (63-bit Fixnum, CRuby's flonum); no NaN-boxing | 2 (e) |
| Generations, write barriers | Not now; the layout leaves room, decided on numbers after stage 4 | 4.6 |
| The GC count in references (stale-reference check) | Replaced in checking builds by address ranges that are never reused and are unmapped (`PROT_NONE`) once left: a stale use faults, in Rust and in JIT code alike | 5.5 |
| `unsafe` | About 60 keywords (H1a: 19), all in `crates/garuby/src/heap/`; the rest of the crate stays `#![deny(unsafe_code)]` | 5.6 |
| Ivars of a String, an Array, an exception ... | A table in the heap keyed by the object's address; a bit of the shape word (`SHAPE_SIDE`) keeps them out of the inline caches | 6.4.1 |
| `object_id` / identity hash | 32 bits in the header, given at the first call, through `&self` | 5.4, 6.4.4 |
| When | Preparation (H0, H1a) **in parallel now**; the switch (H1b, H2) **between JIT stage 3 and stage 4**; stage 4 is written for the new layout only | 6 |

## 1. Today's layout and what it costs

A reference is `(index << 24) | (gc count << 8) | 0x1c` (value.rs:165) into `Heap::objs:
Vec<Object>` (heap.rs:201).  `Object` (heap.rs:139–149) is 120 bytes: `ivars: Vec<Value>`,
`body: Body` (a Rust enum of 16 variants, heap.rs:111–136, whose payloads are `Vec`s and
`Box`es), `id`, `class`, `shape`.  A collection moves the 120-byte entries to the other `Vec`
(heap.rs:405–421) and then drops every entry of from-space (heap.rs:327), which frees the
payload of each dead object.

Measured on 19e90ed (`today.out`, `oc.out`, `opcounts.out`):

* **Allocation is expensive.**  One `[i, i + 1, i + 2]` costs 661.7 instructions, one `"abc"`
  742.7 (the bench with the allocation minus the same loop without, over 8M).  In gcchurn.rb
  glibc malloc / free are 29.0 % of all instructions, `new_array` 18.1 %, `Heap::place` 10.5 %,
  `Vec::from_iter` 5.2 %, `drop_glue<Body>` 1.9 %; the copying itself (`collect_heap`) 1.4 %.
  So about half of an allocation is the `Vec` payload's malloc and its free at the next
  collection, and most of the rest is building and moving a 120-byte enum.
* **Optcarrot hardly allocates**: 501,266 allocations and 4 collections in `-f 180`
  (47.8G instructions); heap and malloc together are about 1.1 % of the profile.  What it does
  is read and write: 277.9M ivar gets, 60.8M ivar sets, 44.3M `Array#[]`, 13.6M `Array#<<`,
  9.7M outer locals, 78.1M sends.  For Optcarrot the layout matters through the access paths.
* `Class#new` costs about 3,600 instructions (object.rb, binary_trees.rb), but not because of
  the heap: `alloc_body` (builtins.rs:968: 16 walks of the superclasses and two `intern`s per
  call) 17–18 %, `intern` 10–14 %, `send_slow`, `send_kw`.  A separate todo (section 7).

What the interpreter does per access today (all in `run_body`, vm.rs): `Heap::get` is a tag
test, a shift, a bounds check against `objs.len()` and a multiply by 120 (heap.rs:293–301);
an ivar hit then compares the shape, loads the `Vec`'s pointer and length, checks the index
and loads the slot (vm.rs:3916–3926); `Array#[]` tests the class and the `Body` tag, then the
`Vec` (vm.rs:3873–3889); an outer local walks `Body::Env` per hop and then a `Vec`
(vm.rs:3891–3898).

## 2. The candidates

(a) **today**: handles, 120-byte `repr(Rust)` objects, `Vec` payloads.

(b) **handles kept, `Object` made `repr(C)`** with the first slots in line (128 bytes), fixed
offsets.  Stays safe Rust.  JIT code still loads the heap base and scales the index; the
allocator, the collector and the Array path do not change.

(c) **direct pointers to movable objects**: `Value` = address; objects are a header and slots
in raw memory; small Arrays and Strings have their payload behind them; Cheney's collector
copies bytes.  Large payloads go to a non-moving list.

(d) **direct pointers, non-moving** (free lists per size, mark and sweep; generations and
write barriers to bound the marking): CRuby's and JavaScriptCore's shape.

(e) **another `Value` encoding** (NaN-boxing) so that every Float is immediate.

| | (a) today | (b) handles, inline slots | (c) direct, moving | (d) direct, non-moving |
|---|---|---|---|---|
| ivar get in JIT code (section 3) | 9 instr, 4 loads | 8, 3 loads | **5, 2 loads** | 5, 2 loads |
| `a[i]`, guards hoisted | 11, 4 loads | 11 (payload still a `Vec`) | **7, 3 loads** | 7 (CRuby: a flag test and `cmov` more for embedded arrays) |
| allocation | a call; 660–740 instr measured | the same | **13 in line; 36 through a call, collections included (model)** | a free-list pop in line (about the same), plus a sweep over the whole heap |
| collection cost | copies 120 bytes per live object, visits and frees every dead one | the same | copies the live bytes; dead objects are not visited | marks the live, sweeps everything; no copying of large live heaps |
| heap stores | plain | plain | plain | **a write barrier on every store** once generational (+3 instr measured for a card mark) |
| "re-read after every call" | needed | needed | needed, and enough (5.1) | not needed for the address; still needed for everything a callee can change |
| fibers, precise roots | as today | as today | as today | as today (values could stay in machine registers only with stack maps or a conservative scan, which docs/jit.md 10 rejected) |
| fragmentation | none | none | none (compacts at every collection) | yes; CRuby added compaction for it |
| stale-reference check | GC count in the handle (panic) | the same | unmapped ranges in checking builds (5.5) | not needed (nothing moves); a use after free is found by poisoning |
| `unsafe` | 0 in heap.rs | 0 | about 60, in `heap/` | about the same, plus the barrier in every store path |
| size of the change | — | heap.rs, shape.rs, the ivar paths: about 600 lines | section 6: heap.rs rewritten (about 1,500 lines), value.rs, the heap ops of vm.rs, 150 `Body::` matches in the builtins turned into accessors first | (c) plus free lists, sweeping, barriers in every store |

**(b)** buys 1 of the 4 instructions and 1 of the 2 loads of an ivar access and nothing of the
allocation cost.  It would be thrown away by (c).  Not taken.

**(d)** reads as (c) does.  Its advantage is that an address never changes, which pays only if
values may stay in machine registers across calls, and that needs stack maps or a conservative
stack scan in every fiber: docs/jit.md 3.1 and 10 chose the VM frame as home precisely to avoid
both, and Rust code already follows the moving rule (docs/gc.md).  Its costs are real: no bump
allocation, a sweep proportional to the heap, fragmentation, and barriers once it is
generational (which a non-moving collector needs sooner, since it cannot cheaply collect only
the young).  Not taken.

**(e) NaN-boxing**: not taken.  value.rs:231–249 is CRuby's flonum: every double whose exponent
is in the middle range is immediate, which covers the Floats programs compute with; the others
are heap objects (24 bytes under (c), 13 instructions to allocate in line).  NaN-boxing would
make every double immediate at the price of the Fixnum: 63-bit tagged integers add and compare
directly on the tagged word (`add; jo`, value.rs:181), a NaN-boxed integer is 32 bits
(JavaScriptCore) or needs unboxing and re-boxing around each operation and overflows to Bignum
far sooner, and every pointer use needs a tag check against a range instead of 3 low bits.
Optcarrot is all Integer.  Where Floats are hot, stage 5 (d) of docs/jit.md unboxes them in JIT
code, which beats any boxing scheme.  (From knowledge and the reading of value.rs; not
measured.)

**(c)** is the recommendation.  The rest of this memo is its design.

How the others do it (from knowledge, except where a file is cited):

* **CRuby**: a reference is an address; `RBasic` is 16 bytes (flags with the shape id in the
  upper 32 bits, class pointer); objects are allocated in slots of 12 sizes from 32 to 1,024
  bytes (gc/default/default.c:267–269) so that ivars, small Arrays and Strings are embedded;
  non-moving mark and sweep, generational with write barriers, optional compaction.  YJIT's
  ivar read is a shape guard and one load when embedded, two when not
  (yjit/src/codegen.rs:3020–3038); an Array read tests the embed flag and selects the pointer
  (codegen.rs:7347–7361).  ZJIT allocates embedded Arrays in line (zjit/src/codegen.rs:2364,
  2408).
* **V8**: tagged pointers; every object starts with its map (type, layout and prototype in
  one word, so one compare guards all three); properties in line, elements in a separate
  backing store reached by one pointer; a semispace nursery with bump allocation in line in JIT
  code, a mark-compact old space, barriers on stores.
* **JavaScriptCore**: NaN-boxed values; an 8-byte cell header (structure id, type, flags),
  properties in line and a "butterfly" pointer for the rest and the indexed elements;
  non-moving, generational by sticky mark bits, conservative stack scan.
* **LuaJIT**: NaN-tagged values; non-moving incremental mark and sweep; no fast allocator but
  allocation sinking (escape analysis) in the JIT.
* **TruffleRuby**: Java objects under the JVM's moving, generational collectors (bump
  allocation in thread-local buffers); a shape per object, fields in line with an extension
  array; Array storage strategies; partial escape analysis.
* **ASTrust** (`~/ruby/astrust/docs/gc_moving.md` 1): direct pointers, precise moving
  collection with the same rooting rule; the fixed-size slot moves, payloads stay Rust-owned
  (so dead objects still need `finalize`).  **koruby_precise** (ASTro `copy`): Cheney over raw
  memory with payloads in the heap, large ones on a non-moving list: the closest to (c).

The fastest allocators are all bump pointers over a moving young space (V8, the JVMs); the
tightest field access is a header compare and a load at a fixed offset (all of them).  (c) is
that, with one space instead of two until numbers ask for two (4.6).

## 3. Machine code per operation

The code a JIT would emit, written by hand and counted (`ops.S`, `ops.out`: 100M turns each,
the loop's own 2 instructions subtracted, both runs equal).  Each figure includes one load of
each operand from its VM register and one store of the result (docs/jit.md 3.1); "loads"
counts the others (heap and `Vm`), "chain" the longest sequence of loads that depend on each
other.

| operation | today's source | (a) today | (b) | (c) recommended |
|---|---|---|---|---|
| `@x` of self (shape guard) | vm.rs:3916–3926 | 9 instr; loads: heap base, shape, `Vec` pointer, slot (chain 3) | 8; base, shape, slot (chain 2) | **5**; shape, slot (chain 1) |
| `@x = v` of self | vm.rs:3941–3952 | 9 | — | **5** (8 with a card-marking barrier) |
| `a[i]`, nothing known: heap test, class, Fixnum, bounds | vm.rs:3873–3889 | 17; base, class, length, pointer, element | — | **15**; class, length, pointer, element |
| `a[i]`, Array and Fixnum known (a loop body after hoisting) | | 11 (chain 3) | 11 | **7** (chain 2) |
| class guard of a heap receiver (a send) | vm.rs:4091–4095 | 8; base, class | 8 | **7**; class |
| a local one scope out | vm.rs:3891–3898 | 10; base, parent, `Vec` pointer, variable | — | **4**; parent, variable |
| allocate an object of 3 slots | vm.rs:906–911, heap.rs:266–273 | a call (660–740 measured for an Array or a String) | a call | **13 in line**: bump, limit check, 2 header stores, 3 slots, result |
| Fixnum `+`, `<`; flonum arithmetic | vm.rs:3741–3749 | no heap | the same | the same |
| `a << x` | vm.rs:4318–4332 | a call (about 100, vm.rs:4316) | a call | length and capacity test, one store, length update: about 10 in line; growth is a call |
| String byte (`getbyte`) | builtin | base, class, `Vec` pointer, length, byte | — | class, pointer, length, byte (as `a[i]`; not counted separately) |

The sequences, for the two that matter most:

```
; @x of self                (a) today                          (c)
mov rax, [rbx]              ; self                             mov rax, [rbx]
mov rcx, [r12 + OBJS_PTR]   ; heap base                        cmp dword [rax + 4], SHAPE
shr rax, 24                                                    jne  miss
imul rax, rax, 120                                             mov rdx, [rax + 16 + 8*slot]
cmp dword [rcx + rax + 116], SHAPE                             mov [rbx + 8*d], rdx
jne  miss
mov rdx, [rcx + rax + IVARS_PTR]
mov rdx, [rdx + 8*slot]
mov [rbx + 8*d], rdx

; a[i], a and i known       (a) today                          (c)
mov rax, [rbx + 8*a]                                           mov rax, [rbx + 8*a]
mov rcx, [rbx + 8*i]                                           mov rcx, [rbx + 8*i]   ; tagged
mov rdx, [r12 + OBJS_PTR]                                      cmp rcx, [rax + 24]    ; length, tagged
shr rax, 24                                                    jae  slow
imul rax, rax, 120                                             mov rsi, [rax + 16]
sar rcx, 1                                                     mov rax, [rsi + 4*rcx - 4]
cmp rcx, [rdx + rax + LEN]                                     mov [rbx + 8*d], rax
jae  slow
mov rsi, [rdx + rax + PTR]
mov rax, [rsi + 8*rcx]
mov [rbx + 8*d], rax
```

The Array's length is kept as a tagged Fixnum: a tagged index compares against it directly
(a negative index is a large unsigned number and goes to the slow path), `length` is one load,
and the element address is `ptr + 4 * tagged - 4`, so the index is never untagged.

In a region without calls the JIT shares guards: under (a) the heap base as well; under (c)
there is nothing left to share but the shape and class compares themselves.

**What it is worth on Optcarrot** (an estimate by multiplication, not a measurement):
338.7M ivar accesses × 4 + 44.3M Array reads × 2 to 4 + 9.7M outer locals × 6 + 78.1M class
guards × 1 = about 1.6G instructions, 7 % of stage 4's gate of 24G and 9 % of ZJIT's 17.3G
(docs/jit.md 6).  Each also loses two loads from a dependent chain, which instruction counts
understate (section 7).

## 4. The design of (c)

### 4.1 Values and objects

**`Value`** stays one word, `repr(transparent)`:

* Fixnum (low bit 1), flonum (low bits 10), nil / true / false / undef, Symbol, class: as today
  (value.rs:142–176).  Classes stay outside the heap (`Vm::classes`), as immediates.
* a reference: **the object's address**, 8-byte aligned, so low 3 bits 000 and not 0 (`false`
  is 0).  `is_object` is `v & 7 == 0 && v != 0` (two fused test-and-branch pairs in machine
  code; counted in section 3).  Every other value has low bits 1, 10 or 100.  `EXC` (0x44,
  docs/jit.md 3.4) stays free.  Moving `false` off 0 would make it one test and costs one
  instruction in every truthiness test instead: H1b measures both and keeps the better.

**The header**, 16 bytes, `repr(C)`:

```
+0   class: u32        ClassId
+4   shape: u32        bit 31 FROZEN (as today, shape.rs:20), bit 30 EXT (slots out of line)
+8   kind: u8          Plain, Array, String, Env, Float, Range, Proc, ... (today's Body variants)
+9   flags: u8         FORWARDED, EXTERNAL (owns a Rust payload), LARGE (payload on the large list), room for OLD / REMEMBERED
+10  words: u16        the object's size in 8-byte words (what the collector copies)
+12  identity: u32     0 until `object_id` / an identity hash / `inspect` asks (5.4)
+16  slots ...
```

`class` and `shape` share the first word: a class guard is `cmp dword [o], C`, a shape guard
`cmp dword [o + 4], S`, both at once is one 8-byte compare.  While an object is being moved,
its first word holds the new address and `FORWARDED` is set.

**A plain object** (`Body::Plain`) is the header and `cap` slots, ivar `i` at `16 + 8*i`.
`cap` comes from the class: `Class::slots_hint`, the largest ivar count the class's instances
have reached (CRuby's `max_iv_count`), at least 3 (40 bytes, CRuby's classic object size;
today 120 plus the `Vec`).  Unused slots are nil.  When an object needs more slots than it has
(the first instances of a class; `instance_variable_set` later), its slots move to an
out-of-line block in the same heap, the pointer goes to `+16`, and the shape gets the `EXT`
bit: an inline cache holds the shape *with* the bit, so one cached (shape, index) pair always
means one fixed sequence (in line: one load; `EXT`: two).  **The collector puts an `EXT`
object back in line when it copies it** (it knows the size then, and every reference is being
rewritten anyway), clears the bit and raises the class's hint.  Optcarrot's CPU and PPU are
the first and only instances of their classes with dozens of ivars: they are `EXT` until the
first collection; an object that takes the `EXT` miss path often asks for a collection
(`Heap::request_collection`, heap.rs:283).

Objects of the other kinds have no ivar slots of their own; an ivar set on one (an Array or
String subclass, an Exception) goes to a side table in `Vm` keyed by the identity, traced when
the object is reached as the fiber table is (docs/gc.md "Fibers").  CRuby does the same
(its generic ivar table).  It is the slow path it is today; nothing hot depends on it.
(Decided in 6.4.1: the table is the heap's, keyed by the address, and a bit of the shape word
keeps such objects out of every inline cache.)

### 4.2 Arrays, Strings, environments, the rest

* **Array**: header, `ptr` at +16, `len` at +24 (a tagged Fixnum).  `ptr` points at the
  elements, a block in the same heap with a one-word header (kind, capacity) so that the heap
  can be walked object by object.  A new Array gets its block right behind it in the same
  bump (`[a, b, c]`: 64 bytes in all; today 144 charged).  Access is always through `ptr`: no
  "embedded?" test (CRuby's costs a flag test and a `cmov`).  Growth allocates a new block
  (bump, doubled) and leaves the old one to the collector, which copies the object and its
  block together again.
* **String**: the same with bytes (`ptr`, `len`, capacity in the block's header).
* **Environment**: header, `parent` at +16, the variables in line from +24 (the count is known
  to the compiler).  An outer local is one load per hop and one for the variable.
* **Float, Range, Proc, Method, Binding, Fiber**: their fields in line (today's `ProcData`
  etc. are plain `Copy` data; they become `repr(C)` structs).
* **Hash, Bignum, Regexp, MatchData, Exception**: the header and one word, the pointer of
  today's Rust payload (`Box<RHash>` ...), flagged `EXTERNAL`.  The heap keeps a list of them;
  after a collection it drops the payloads of those that were not copied.  That is the only
  per-dead-object work left, and it is proportional to these kinds, not to all objects.
  Moving `RHash`'s tables into the heap is a later step with its own measurement.
* **Large payloads** (an element or byte block of 4 KiB or more, ASTro's limit, to be tuned):
  allocated outside the semispaces on a non-moving list, marked when their object is copied,
  freed after the collection otherwise.  Only the 32-byte object moves.  Optcarrot's big
  tables are of this kind.

### 4.3 Allocation

`Vm` (so JIT code at fixed offsets from `r12`) holds `top` and `limit`.  An allocation is
`p = top; top += size; if top > limit: slow path`.  The limit is the collection threshold, not
the end of the mapping: each semispace reserves address space generously (ASTro reserves
64 GiB per semispace; pages are committed as they are touched).

* The slow path is today's `Vm::alloc` (vm.rs:906): collect if due, then allocate.  **A
  collection happens only there**: every allocation is a GC point exactly as now.
* **Growing a payload is not a GC point**, as `Vec::push` is not today (docs/gc.md "When it collects":
  growth is only charged; ASTrust's gc_moving.md 2.1): it bumps past the limit if it must and only
  makes the next allocation collect, as `Heap::charge` does (heap.rs:277).  So the 56
  `with_array` and 9 `with_string` call sites keep their contract.
* Today `Vm::alloc` takes a finished Rust `Object` and treats it as a root while it collects
  (`forward_fields`, heap.rs:392).  The hot constructors change shape: collect first, then
  write the object from values that are already roots (`NewArray` copies from the registers;
  a String literal from its bytes).  `new_array(Vec<Value>)` stays for cold builtins (the
  `Vec` is the pending root, as now).
* Between an allocation and the next GC point the object must be complete (every slot a
  `Value`), because the collector walks to-space and `sclass_gc` walks the copied objects.

`bump.rs` models this as a runtime function with a Cheney collector: gcchurn's pattern costs
**36.0 instructions per Array** with its 106 collections included (today 661.7), binary_trees'
80.3 per node for build, walk and 15 collections (the heap's share today is small there; the
5,260 per node are `Class#new`).

### 4.4 The collector

Cheney's algorithm as now, with the same interface to the rest of the VM:
`Heap::start`, `Collector::forward(&mut Value)` for each root, `drain`, `reached`, `finish`
(heap.rs:315–421).  So `collect_heap`'s list of roots (vm.rs:930–981), `Ctx::forward_roots`
(vm.rs:501), `Fibers::trace` and `trace_weak` keep their structure.  What changes inside:

* `forward` copies `words * 8` bytes to to-space's bump pointer (and the object's payload
  block behind it, fixing `ptr`; an `EXT` object is laid out in line), stores the new address
  in the old header, returns the address;
* the scan walks to-space by `words` and visits slots by `kind` (today's `each_value_mut`,
  heap.rs:158–190);
* from-space is not visited at the end: no `drop` of 120-byte entries (heap.rs:327).  Only the
  `EXTERNAL` list and the large-payload list are swept;
* `Collector::copied()` (sclass_gc.rs:148) becomes a walk of to-space from a saved position;
  `Heap::find_of_class` (heap.rs:308) a walk of the active space;
* the threshold policy stays (`max(4 MiB, live × 2)`, heap.rs:195–197, 334), counted in bytes
  bumped plus what `EXTERNAL` payloads charge.

### 4.5 What the interpreter's fast paths become

* `class_of` of a heap object: one load (today: shift, bounds check, multiply, load;
  vm.rs:987–999, 4091).
* ivar get / set hit: tag test, shape compare, load or store.  "The shape has no such ivar"
  (today the index `u32::MAX` and a bounds check, vm.rs:3922) and `EXT` become variants the
  miss path writes into the op (the ops are `Cell`s, docs/ivar.md 2).
* `opt_aref` / `opt_aset` / `opt_ltlt`: class compare, then the sequences of section 3.
  The invariant "class Array exactly implies an Array body" is enforced by the heap
  (`kind` is set with the class at allocation), so the second test goes.
* `GetLocal` / `SetLocal`: loads at fixed offsets.

### 4.6 Generations: not now

A semispace copies every live byte at each collection; with the threshold at twice the live
size that is at most half a byte copied per byte allocated, whatever the heap size, and
nothing per heap store.  A nursery with an old space copies less when the live set is large
and most allocations die young, and costs a barrier on every heap store: a card mark is 3
instructions (ivar set 8 against 5, `ops.out`), on 60.8M ivar sets and 14.4M Array stores in
Optcarrot, which collects 4 times.  So: build (c) with one space; keep the flag bits (OLD,
REMEMBERED) and make every heap store go through one function in `heap/` and one emitter in
the JIT, so that a barrier is one change; decide after stage 4 on the collector's share in
`gen_gc.rb`, `gc_wb.rb`, `gcchurn.rb`, `binary_trees.rb` (rubyharness `bench/`) and Optcarrot
with a large `-f`.

## 5. How the rest of the VM is affected

### 5.1 The JIT's invariant: re-reading is still enough

docs/jit.md 3.1: before every call every live value is in its VM register slot, and after the
call it is read from the slot again.  Under direct pointers this is still sufficient, for
these reasons:

1. The collector rewrites exactly the root slots (`regs[..sp]`, the context's roots, the
   blocks: vm.rs:940–947).  With handles the rewritten word was a new index; now it is the new
   address.  Code that re-reads the slot gets a valid reference either way.
2. Collections happen only inside calls (the allocation slow path, helpers, callees).  Between
   two calls nothing moves, so an address in a machine register is good until the next call:
   the same window in which a handle was good.
3. What must be dead across a call shrinks: under handles it was the heap base, the object
   address and the `Vec` pointer; now it is the payload pointer (`[a + 16]`) and slot
   addresses.  The LIR rule "a heap-derived value is not live across a call" (docs/jit.md 4.2)
   covers them unchanged; a `Value` in a register is covered by the home rule itself.
4. Allocation in line is not a GC point on its fast path; its slow path is a call like any
   other, so the values live across it are in their slots.  The new object's address is a
   `Value` in a register until it is stored to its slot, and the object is complete before the
   next call (4.3).
5. Nothing is keyed by an address across a collection: inline caches hold classes and shapes,
   identity hashes come from the header's identity (5.4), constants that are heap objects are
   read from a root (docs/jit.md 4.3), and generated code contains no reference.

No stack maps, no pinning, no read barrier.  What direct pointers add is the *consequence* of
breaking the rule: section 5.5.

### 5.2 Rust code

The rule of docs/gc.md is unchanged: a heap value in a Rust local is stale after a GC point.
Access goes through `Heap` methods whose borrows the compiler checks as today: `heap.slots(v)
-> &[Value]`, `heap.array(v) -> Option<&[Value]>`, `heap.with_array(v, |a: &mut ArrayBuf|
...)`: a reference into the heap borrows the heap, and an allocation needs `&mut Vm`, so no
slice survives a GC point.  A stale `Value` (it is `Copy`) is what the compiler cannot see:
today and tomorrow alike.

**Is the `with_array` / `with_string` closure API enough to hide the layout?**  Its shape is
(the borrow is scoped, growth is charged), its parameter type is not: the closures get
`&mut Vec<Value>` / `&mut Vec<u8>` (vm.rs:4831, 4841), and a block in the GC heap cannot be a
`Vec`.  They get `&mut ArrayBuf` / `&mut StrBuf` instead: types of our own that deref to a
slice (so reads, `sort`, `reverse`, iteration compile as they are) and have the `Vec` methods
the closures use (`push` in 19 of them, `truncate`, `remove`, `insert`, `pop`, `extend`,
`drain`, `retain`, `split_off`, `clear`, `extend_from_slice`).  What leaks besides
(`grep` in `crates/garuby/src`):

| leak | sites | where |
|---|---:|---|
| lines with `Body::` outside heap.rs | 148 | builtins.rs 33, vm.rs 31, regexp_stub.rs 16, hash.rs 15, array.rs 12, binding.rs 10, method.rs 10, 9 more files |
| `heap.get(..)` / `get_mut` (then `.class`, `.shape`, `.id`, `.ivars`, `.body`) | 73 | vm.rs 42, builtins.rs 16, binding.rs 8, hash.rs 4, proc.rs 3 |
| `.ivars` outside heap.rs (some are a class's own) | 28 | vm.rs 12, builtins.rs 8, shape.rs 6 |
| `array_mut` (`&mut Vec` without the closure) | 10 | builtins.rs 4, vm.rs 3, method.rs 2, binding.rs 1 |
| `vm.array(v) -> Option<&Vec<Value>>` | 122 | read-only: `&[Value]` is source compatible but for `Vec`-only calls |
| `string_bytes(v) -> Option<&[u8]>` | 152 | already a slice: no change |

Step H0 (section 6) removes these while the heap is still today's, so that the switch itself
touches the heap and the interpreter and not 16 other files.

### 5.3 Fibers and singleton classes

* **Fibers** (fiber.rs, docs/gc.md "Fibers"): unchanged.  A suspended fiber's roots are its
  context's registers, roots and blocks; its native stack holds no heap value
  (docs/frames.md 8.3), which is what makes direct pointers safe there too.  `Body::Fiber(u32)`
  stays an index into the table.  `Collector::reached` reads `FORWARDED` in the old header.
* **Singleton classes** (sclass_gc.rs): classes are not heap objects and class values are
  immediates, so `Collector::forward`'s marking (heap.rs:396–401) is unchanged; "the objects
  copied since the last pass" is a to-space walk (4.4).

### 5.4 `object_id` and identity hashes

Today `Object::id` is a `u64` given to every object at allocation (heap.rs:267) and read by
`object_id` (builtins.rs:526), identity hashes (hash.rs:237, 358), `inspect`
(builtins.rs:4202, proc.rs:125, binding.rs:255) and comparisons (proc.rs:118,
builtins.rs:4459).  It stays in the header so that an identity hash is one load and survives
moving, but as 32 bits assigned from a counter the first time it is asked for (0: none yet).
Most objects are never asked.  2^32 objects *given an identity* in one process is the limit;
past it the VM stops with a message.  The alternative is a 24-byte header with 64 bits (8
bytes more on every object); question 4.

### 5.5 The stale-reference check

Today a reference carries the GC count and a debug or `gc_check` build panics in `Heap::get`
on an old one (heap.rs:293–298) and on an old root (heap.rs:408–410); a release build reads
whatever object has that index now, which is wrong but memory-safe.  With direct pointers a
stale reference in a release build reads memory that may hold another object or the middle of
one: the rooting rule becomes a memory-safety rule.  The check that replaces the GC count, in
debug builds and with `gc_check`:

* to-space of each collection is a **fresh range of addresses**, taken upward from one large
  reservation, never reused; the range just left is made `PROT_NONE` and its pages are given
  back.  (Ranges are adjacent, so the unmapped part is one mapping.)  ASTro's
  `ASTRO_GC_PURGE` is the same idea with two planes;
* any use of a stale reference, **in Rust or in JIT code**, faults at once; a `SIGSEGV`
  handler in `heap/` prints "a stale reference 0x... of collection N (now M): not rooted
  across a GC?" from the address alone (a fault in a fiber stack's guard page is told apart by
  its range, fiber_os.rs) and aborts;
* the collector asserts that every root it is given lies in from-space (a range compare),
  which is today's "a stale root" assertion.

With `GARUBY_GC_STRESS=1` every allocation retires a range, so a value kept across any
allocation faults at its next use.  This is stronger than today's for JIT code, whose in-line
heap reads no GC count could check (docs/jit.md 4.1, last paragraph).  What neither catches: a
stale value that is only compared or stored, never followed.  Release builds do not check.

### 5.6 `unsafe`

All in `crates/garuby/src/heap/` (`#[allow(unsafe_code)]` there, `deny` everywhere else, each
entry in docs/unsafe.md in its form).  Estimate, about 60 keywords:

| module | operations | why not safe Rust | safe alternative and its price |
|---|---|---|---|
| `heap/mem.rs` | `mmap` / `mprotect` / `madvise` / `munmap` of the spaces; `sigaction` for the checking handler (about 10) | FFI; raw memory | `Vec<u64>` as a space: no fresh ranges, no `PROT_NONE` (the stale-reference check is lost), a reallocation moves the heap under JIT code |
| `heap/object.rs` | reading and writing headers and slots through a reference; making `&[Value]` / `&mut [Value]` / `&[u8]` of a block (about 30, behind a dozen small functions) | a `Value` is an address the compiler knows nothing about | (a) or (b): handles into a `Vec`.  Measured in section 3: 4 instructions and 2 loads per ivar access, the allocation cost of section 1 |
| `heap/gc.rs` | copying an object (`copy_nonoverlapping`), forwarding, the to-space walk (about 10) | the same | the same |
| `heap/object.rs` | `Box::into_raw` / `from_raw` of `EXTERNAL` payloads (about 5) | ownership passes through raw memory | payloads in a side `Vec` indexed from the object: one more load per Hash operation |

The accessors are safe functions with a precondition the compiler does not check: *the
reference is current* (it was read from a root, or made, after the last GC point).  Only
`heap/` can make a reference, and the kind is checked before a body is read as an Array or a
String (as the `match` on `Body` does now), so staleness is the one hole, and 5.5 is its
test.  docs/unsafe.md states it as fiber_os.rs's rule 1 is stated (2.1 there).

JIT code's entry J5 (the probe of `Vec`'s field order, docs/jit.md 4.6) is not needed any
more: the layouts are `repr(C)` and their offsets are `offset_of!`.

## 6. Migration

Each step merges on its own.  All steps: warnings 0, `cargo test`, `make test` against CRuby
master (PASS lines not fewer), `make test STRESS=1`, `ruby tools/check_todo.rb` = 0, the
`unsafe` count equal to docs/unsafe.md.  Instruction counts (`instructions:u`, this machine,
min of 3, per benchmark) against the base of the step; today's are:

| bench | today (19e90ed) |
|---|---:|
| fib | 10,095.7M |
| tak | 33,153.7M |
| loop | 5,717.7M |
| gcd | 7,041.5M |
| Optcarrot -f 180 (checksum 59662) | 47,806.5M |
| gcchurn.rb (the allocation-heavy one: 8M small Arrays) | 8,647.6M |
| binary_trees.rb (2.1M objects that survive a while) | 11,032.2M |

(the first five from docs/jit.md 1.1, the last two from `today.out`.)

| step | what | files | gate | who, when |
|---|---|---|---|---|
| **H0 the API** | Section 5.2's table to zero while the heap stays today's: accessors on `Heap` / `Vm` for class, shape, identity, slots and each body kind; `ArrayBuf` / `StrBuf` (wrappers of `Vec` for now) in the closures; typed constructors instead of `Vm::alloc(Object::new(..))`; `Object` and `Body` private to heap.rs | heap.rs (the accessors), the helper part of vm.rs (4798–4900) and its `Body::` sites outside `run_body` / `send_op` / `invoke`, builtins.rs, array.rs, hash.rs, strings.rs, regexp_stub.rs, method.rs, binding.rs, proc.rs, float.rs, bignum.rs, structs.rs, random.rs, stdio.rs, require.rs, env.rs, fiber.rs, sclass_gc.rs.  Not: `run_body`, the call path, compile.rs, code.rs, `jit/` | the seven benches within ±0.3 %; `grep -c 'Body::'` only in heap.rs | does not touch the interpreter core or the JIT: **in parallel with stages 0–3**.  H0a (the accessor API and vm.rs's helpers) is design; H0b (the builtin files, one by one, checked by the tests) is mechanical |
| **H1a the new heap, not wired in** | `heap/` as a module beside heap.rs: spaces, header, the kinds of 4.1–4.2, bump allocation, Cheney, `EXT` and putting back in line, the `EXTERNAL` and large lists, the checking mode of 5.5; unit tests for each, and a test that drives it with `bump.rs`'s two workloads.  The module is `heap2/` while heap.rs exists (a file and a directory cannot both be `heap`); H1b renames it `heap/` | new files `crates/garuby/src/heap2/*.rs`, one line of lib.rs, docs/unsafe.md | `cargo test -p garuby --lib heap2::`; the churn workload at most 60 instructions per Array (model: 36.0); the tests also under Miri with the spaces from `std::alloc` | new files only: **in parallel with anything** |
| **H1b the switch** | `Value`'s reference is an address; heap.rs goes, `heap/` behind H0's API; objects, environments, Floats, Ranges, Procs in line; Arrays and Strings keep a Rust `Vec` for now as `EXTERNAL` payloads; the interpreter's heap ops (4.5); roots and weak tables on the new collector; the identity; the checking mode on in debug builds; docs/gc.md rewritten | value.rs, heap.rs -> `heap/`, vm.rs (`alloc`, `collect`, `class_of`, the ivar / aref / local ops of `run_body`, `opt_ltlt`, `opt_aset`, `send_op`'s class load, `get_ivar_miss`, `set_ivar_miss`), shape.rs, code.rs (the ivar op variants), sclass_gc.rs, fiber.rs, hash.rs (identity hash), tests/run.rs; `jit/layout.rs` and the JIT's class-guard emitter | fib, tak, gcd, loop not above +0.3 % (expected −0.5 to −1.5 %: `class_of` in `send_op`); Optcarrot not above today's (expected −4 to −6 %); ivar.rb and binary_trees.rb not up; all tests in checking mode, STRESS included, and in the JIT's test modes | the interpreter core: **the one core slot, between JIT stage 3 and stage 4** |
| **H2 payloads in the heap** | Array elements and String bytes as heap blocks (`ArrayBuf` / `StrBuf` become views of them), allocation behind the object, the large list, `NewArray` / `NewString` from registers and literals without a `Vec` | `heap/`, vm.rs (`NewArray`, `NewString`, `SplatArray`, `opt_ltlt`, `opt_aset`), array.rs and strings.rs only where a `Vec` was built to be handed over | gcchurn at most 4.5G (now 8.65G; expected about 4.0G: 3.35G without the allocation + 8M × about 80); `str_alloc.rb` (the trial's `bench/`) at most 3.0G (now 7.14G); Optcarrot, array_access.rb, aryidx.rb not up | core slot, **before stage 4's Array work**; stage 4 may start with OSR, ivars, locals and constants beside it only if the lead accepts two tasks on vm.rs |
| **stage 4** (docs/jit.md 6) | as planned, on the new layout: ivar get / set, `Array#[]` / `[]=` / `<<`, locals, and **allocation in line** (`NewArray`, plain objects with the class's slot hint) | `jit/` | docs/jit.md's gates, with Optcarrot's tightened to what stage 4 measures | after H2 |
| **H3 generations?** | the decision of 4.6, on numbers | — | the collector's share per benchmark, on sp4 | after stage 4 |

**Where it fits.**  The heap switch should land **between stage 3 and stage 4**, with H0 and
H1a done in parallel before it:

* stages 0–2 do not read the heap from machine code (Fixnum guards, `Interp`, the frame);
* stage 3 reads one thing: the class of a heap receiver.  It should emit it through one
  function over `jit/layout.rs`, and leave `attr_reader` / `attr_writer` in line (an ivar
  access) to stage 4.  H1b then changes one emitter;
* stage 4 is all heap access.  Written on today's layout it would need the `objs_ptr` mirror,
  `#[repr(u8)]` on `Body`, the `Vec` probe (docs/jit.md 4.1 items 3–5, 4.6 J5) and then be
  rewritten.  **Stage 4 should assume this memo's layout and nothing else**: offsets from
  `offset_of!` on `repr(C)` types, `top` / `limit` in `Vm`, tagged Array lengths, the shape
  with its `FROZEN` and `EXT` bits as the whole guard for an ivar access;
* putting H1b before stage 2 or 3 instead would delay the first JIT numbers (gcd, fib) by the
  largest step of this plan for no gain: fib and tak do not touch the heap beyond `self`'s
  class.  Putting it after stage 4 means writing stage 4 twice.

### 6.1 H1a as built (heap1-newheap, 2026-12-22)

`crates/garuby/src/heap2/`: `value.rs` (the module's own one-word value until H1b: the
immediates of value.rs bit for bit, a reference = an address), `mem.rs` (spaces, the fault
handler), `object.rs` (layout, allocation, accessors), `gc.rs` (the collector), `tests.rs`.
What was decided where the sections above were open, and what differs from them:

* **Layout in one place**: `Header`, `Indexed` (Array and String: `ptr`, `len`), `EnvHead` are
  `repr(C)` in object.rs; every offset is an `offset_of!` constant (`OFF_CLASS` ...,
  `INDEXED_PTR`, `INDEXED_LEN`, `ENV_PARENT`, `ENV_VARS`, `HEAP_TOP`, `HEAP_LIMIT`), the
  identity's width is the type `Identity`, and the flags `OLD` / `REMEMBERED` are reserved.
  `top` and `limit` are the first two fields of `Heap` (`repr(C)`), which `Vm` embeds.
* **Blocks** (4.2): the one-word header is `mark: u32 = 0xffff_ffff` (where an object has its
  class, so a walk of a space tells blocks from objects), kind, flags, `words: u16`.  A large
  block has `words` 0 and its capacity in the word before.  An empty Array still has a block
  (`[]` is 40 bytes), so `ptr` and the capacity are read one way.  The flag on the object is
  `LARGE` (4.1 said `EMBEDDED`, the opposite sense).  A block of slots (`EXT`) is always in
  the space.  (Since heap4-a the mark is where an object has its shape and the fields are in another
  order: 6.7.)
* **Limits** from `words: u16`: 65,533 slots per plain object (more instance variables is a
  panic; today there is no limit), 65,532 variables per environment.
* **`EXT`** (4.1): the collector lays the object out with the block's capacity (the heap does
  not know the shape's count) and reports (class, slots) through `Heap::take_slot_hints`; the
  class table is `Vm`'s.  (Since heap3-design it reports (class, shape): 6.4.2.)
* **In-line kinds** (Float, Range, Proc, Method, Binding, Fiber): the collector traces the
  first `Kind::inline_values()` words as values (0, 2, 3, 1, 3, 0) and copies the rest as raw
  data.  H1b's `repr(C)` structs put their `Value`s first.
* **`EXTERNAL`**: `trait External { const KIND; fn trace; fn bytes }`, one payload type per
  kind and heap, checked by `TypeId` (two loads and compares per access; H1b can drop the
  check once the payload types are named in `heap/`).
* **Allocation** (4.3): the constructors never collect.  `Vm::alloc` asks `Heap::due(bytes)`
  and collects first if so.  Under GC stress `limit` is the space's base, so every allocation
  takes the slow path, which counts.  What Rust payloads and large blocks charge lowers `limit`.
* **Checking mode** (5.5) is a choice at `Heap::new` (`Backing::FreshRanges`, the default of
  debug and `gc_check` builds; `Semispaces` otherwise; `Alloc`, two halves from `std::alloc`,
  under Miri).  One reservation of 1 TiB of address space, `MAP_NORESERVE`; using it up is a
  panic.  The handler (`install_fault_handler`, called only by the tests so far) names the
  collection for the last 63 ranges and says "before N" for older ones; a fault outside the
  heap's retired ranges goes back to the handler installed before (std's stack overflow
  check), and it runs with `SA_ONSTACK`, so a fiber's guard page behaves as without it.
  Where the memory cannot fault (`Semispaces`, `Alloc`), debug builds assert the range in the
  accessors instead.
* **`unsafe`**: 19 keywords (docs/unsafe.md 4), against the estimate of 60: five raw
  functions (`rd`, `wr`, `slice`, `slice_mut`, `copy_words`) carry all heap access.

Measured (`instructions:u`, the release test binary's `perf_churn` / `perf_trees` with
`HEAP2_N`, the count at n minus the count at 0, 3 runs equal to 4 digits):

| workload | model (bump.rs) | `heap2` | |
|---|---:|---:|---|
| churn, 8M Arrays of 3 | 36.0 per Array, 106 collections | **39.0**, 122 collections | gate 60.  An Array is 64 bytes (the model's 56 have no block header) |
| trees, 64 × depth 14 | 80.3 per node, 15 collections | **132.5**, 19 collections | no gate.  A node is 40 bytes (3 slots; the model's 2).  Of the 132.5 (shares of one `perf record`): the test's `new_node` 55 and `check` 22 go through the checked accessors (`slots_mut` re-reads the tag, the kind and the `EXT` bit of the object just made), its `make_tree` 38, the collector 14 |

Not done in H1a: Miri (not installed here), a fault in a fiber's guard page with the handler
installed, time, the side table for instance variables of non-plain objects (4.1; `Vm`'s),
`ArrayBuf` / `StrBuf` (H0 / H2; the heap has `array_push`, `array_extend`, `array_truncate`,
`array_pop`, `array_reserve`, `array_dup` and the String ones).

### 6.2 H0a as built (heap2-api, 2026-12-22)

The API of H0 on today's heap (`Vec<Object>`), and vm.rs's helpers on it.  The builtin files
still read `Body` (H0b, the table below); `run_body`, the call path and `slow_op` are H1b's.

**Readers and writers** (`impl Heap`, heap.rs "The accessors"; names as `heap2/object.rs`).
A result that borrows borrows the heap, so none outlives an allocation (`&mut Vm`).  `v` must
be an object unless the result is an `Option` (then an immediate is `None`).

| what | accessors |
|---|---|
| header | `class(v)`, `set_class(v, c)`, `shape(v)` (with the `FROZEN` bit), `set_shape(v, s)`, `identity(v) -> u64`, `kind(v) -> heap::Kind`, `is_a(v, kind) -> bool` (false for an immediate) |
| slots (instance variables) | `slots(v) -> &[Value]`, `slots_mut(v)`, `push_slot(v, x)` (charges the growth), `remove_slot(v, i)`, `copy_slots(from, to)` (`dup`: the shape without `FROZEN`, and the slots).  By name: `Shapes::get(&heap, v, name)`, `set(&mut heap, v, name, x)`, `remove(..)`, or `Vm::get_ivar` / `set_ivar_unchecked` / `remove_ivar` |
| Array | `array(v) -> Option<&[Value]>`, `array_mut(v) -> Option<&mut [Value]>` (the length stays), `with_array(v, \|a: &mut ArrayBuf\| ..)` (charges the growth) |
| String | `string(v) -> Option<&[u8]>` (= `Vm::string_bytes`), `string_mut(v)`, `with_string(v, \|b: &mut StrBuf\| ..)` |
| environment | `env_parent(e)`, `set_env_parent(e, p)`, `env_vars(e) -> &[Value]`, `env_vars_mut(e)` |
| in-line kinds | `float(v) -> Option<f64>`, `range(v) -> Option<(Value, Value, bool)>`, `fiber(v) -> Option<u32>`, `proc(v) -> Option<&ProcData>`, `proc_mut(v)`, `method(v) -> Option<&MethodData>`, `binding(v) -> Option<&BindingData>`, `binding_mut(v)` |
| Rust payloads | `external::<T>(v) -> Option<&T>`, `external_mut::<T>(v)`; `T: heap::External` is `RHash`, `BigInt`, `RegexpData`, `MatchDataData`, `ExceptionData` |

**`ArrayBuf` / `StrBuf`** are `heap::Buf<Value>` / `Buf<u8>`: a private `Vec` today (`Body::Array(ArrayBuf)`,
`Body::String(StrBuf)`; no `unsafe`), `Deref` / `DerefMut` to a slice, and `capacity`,
`reserve`, `push`, `pop`, `insert`, `remove`, `truncate`, `clear`, `retain`, `split_off`,
`drain`, `splice`, `dedup_by`, `extend`, `extend_from_slice`, `resize`, and for the whole
contents `set(vec)` (was `*a = vec`) and `take() -> Vec` (was `std::mem::take(a)`).  There is
no way to get the `Vec` itself.

**Constructors** (`impl Vm`, vm.rs "The typed constructors").  Each is an allocation: it may
collect, and the values handed to it are roots of that collection (as `Vm::alloc(Object)` did
with the pending object).  `new_object(class)`, `new_string(bytes)`, `new_string_of(class,
bytes)`, `new_array(elems)`, `new_array_of(class, elems)`, `new_float_object(d)` (`new_float`
chooses flonum or this), `new_range(class, b, e, excl)` (frozen), `new_env(parent, n)`,
`new_proc(data)` (class Proc; `heap.set_class` after it for a subclass), `new_method(class,
data)`, `new_binding(class, data)`, `new_fiber(class, i)`, `new_external(class, payload)` (a
Bignum is frozen from the start: `External::FROZEN`), `new_exception(class, data, ivars)` (the
instance variables are set before the allocation, so their values are roots; an object made
first and given heap values afterwards would need them rooted across the allocation).  The
objects themselves are made in heap.rs (`Object::plain` ... `Object::fiber`,
`External::object`), so vm.rs's constructors name no `Body`.

**What H0b replaces** in the builtin files (lines that name the variant or the field, after H0a, `grep -c`; those of `dup_with` and `alloc_body` are counted in their kind's row too):

| pattern | where (lines) | becomes |
|---|---|---|
| `Some(Body::Range(b, e, x)) = vm.heap_body(v)` and `matches!(vm.heap_body(v), Some(Body::Range(..)))` | array.rs 9, builtins.rs 7, hash.rs 4, random.rs 1 | `vm.heap.range(v)` (the tuple is by value: no `*b`, no `&Body::`), `vm.heap.is_a(v, Kind::Range)` |
| `Some(Body::Regexp(r)) = vm.heap_body(v)`, `Body::MatchData`, `Body::Hash`, `Body::Bignum` | regexp_stub.rs 10, hash.rs 4, builtins.rs 3, array.rs 1, bignum.rs 1 | `vm.heap.external::<RegexpData>(v)` (and `MatchDataData`, `RHash`, `BigInt`), `external_mut`, `is_a`.  `Vm::hash` / `hash_mut` / `bignum` stay as the named readers, written with these |
| `Body::Exception(d)` of `vm.heap.get(v).body` / `get_mut` | builtins.rs 12 | `vm.heap.external::<ExceptionData>(v)` / `external_mut`; the test is `is_a(v, Kind::Exception)` |
| `Body::Method(d)`, `Body::Proc(_)`, `Body::Binding(d)`, `Body::Fiber(i)`, `Body::Float(d)` | method.rs 5, binding.rs 4, builtins.rs 3, proc.rs 1, fiber.rs 1, float.rs 1 | `vm.heap.method(v)`, `proc(v)` / `proc_mut(v)` (`Vm::proc_data` copies), `binding(v)` / `binding_mut(v)`, `fiber(v)`, `float(v)` |
| `Body::Env { vars, .. }` / `{ parent, .. }` | binding.rs 2 | `vm.heap.env_vars_mut(e)[i] = v`, `vm.heap.env_parent(e)` |
| `Body::String(bytes) => bytes[i] = b` | builtins.rs 1 (3042) | `vm.heap.string_mut(v)` |
| `Body::Array(v)` then `push` | builtins.rs 1 (3796) | `vm.with_array` |
| `vm.heap.get(v).id` | builtins.rs 3, binding.rs 1, hash.rs 2, proc.rs 2 | `vm.heap.identity(v)` |
| `vm.heap.get(v).class`, `get_mut(v).class = c` | builtins.rs 3, hash.rs 1 | `vm.heap.class(v)`, `set_class(v, c)` |
| `vm.array_mut(a)[0] = s` / `.push(s)` (`Vm::array_mut` gives the `ArrayBuf` without the charge; it goes with H0b) | method.rs 2, binding.rs 1 / builtins.rs 4 | `vm.heap.array_mut(a).unwrap()[0] = s` / `vm.with_array(a, \|a\| a.push(s))` |
| `dup_with` (builtins.rs 482–495): a `Body` copied by `match`, then `copy.shape` / `copy.ivars` | builtins.rs | `match vm.heap.kind(r)`, the typed constructor of the kind from what the reader gives (`string(r).to_vec()`, `range(r)`, `*proc(r)`, `*binding(r)`, the `ExceptionData` rebuilt), then `vm.heap.copy_slots(vm.recv(&a), copy)` (the receiver read again after the allocation) |
| `subclass_dup` (builtins.rs 3973–3981) | builtins.rs | `class(copy)`, `set_class(copy, class)`, `copy_slots(r, copy)` |
| `alloc_body(vm, c) -> Option<Body>` and its three `vm.alloc(Object::new(c, body))` (`Class#new`, `allocate`, the exception at 3851) | builtins.rs | it returns `Option<heap::Kind>`; one function makes the empty object of a kind: `new_object(c)`, `new_string_of(c, Vec::new())`, `new_array_of(c, Vec::new())`, `new_external(c, RHash::default())`, `new_exception(c, data, &[])` |
| `Object::new` in shape.rs's test | shape.rs 1 | `Object::plain` |

After that `Vm::heap_body`, `Vm::array_mut`, `Heap::array_buf` go, and what is left of
`Body` / `heap.get` outside heap.rs is H1b's: vm.rs's `call_site` (3 lines), `run_body` (9),
`send_op*` (4), `slow_op` (9: `NewEnv`, the Proc of a block, `SplatArray`'s Range, `NewRange`,
the cached ivar transition, `opt_ltlt`) and `opt_aset` (2), with `Vm::alloc(Object)` /
`collect(pending: &mut Object)` and the collector's callers (`Collector::copied() ->
&[Object]` in sclass_gc.rs, which reads an object through `Object::class()` and
`Object::class_refs()`, and fiber.rs's trace).  `.ivars` outside heap.rs is then only a
class's own (`Class::ivars`).

**H0b as built** (heap2-builtins, 2026-12-22): the table above, file by file.  `grep -c
'Body::'` and `heap.get` / `get_mut` are 0 in every file but heap.rs and vm.rs; vm.rs has 27
lines left, all H1b's (`call_site`, `run_body`, `send_op*`, `slow_op`, `opt_aset`, and the
definition of `Vm::heap_body`, now private, for `slow_op`'s `SplatArray` of a Range).
`Vm::array_mut` is gone, `Heap::array_buf` is private; `Body` stays `pub` (vm.rs uses it).
No accessor was added.  `alloc_body` is `alloc_kind -> Option<heap::Kind>` and `new_of_kind`
(out of line; `Class#new` makes a plain object in line: binary_trees 15,022,301,062 with all
kinds in line); `dup_with` and `subclass_dup` end in `copy_slots`, from the receiver read again
after the allocation.  Instruction counts (min of 3, this machine):

| bench | H0a | H0b | |
|---|---:|---:|---:|
| `p 1` | 17,592,465 | 17,593,907 | +1442 |
| fib | 10,095,715,191 | 10,095,717,600 | +0.000 % |
| tak | 33,153,839,676 | 33,153,842,516 | +0.000 % |
| loop | 5,717,766,271 | 5,717,769,028 | +0.000 % |
| gcd | 7,041,558,084 | 7,041,559,919 | +0.000 % |
| binary_trees | 14,908,660,764 | 14,949,746,506 | +0.276 % |
| alloc_small | 27,606,941,581 | 27,655,024,117 | +0.174 % |
| optcarrot | 47,845,524,437 | 47,847,002,443 | +0.003 % |

binary_trees' +41M is in `alloc_kind` (perf record: 3,860M against `alloc_body`'s 3,819M): its
hot loop, the `subclass_of` walk over the classes without instances, is the same source
compiled differently (not looked at further); the per-class allocation record of section 7
removes the walk.

Decided in H0a, and what H1b has to know:

* `identity` takes `&self` (today's id is assigned at allocation).  `heap2`'s takes `&mut
  self` (assigned at the first call); its callers `Vm::identity_hash(&self)` (hash.rs) and
  `oid(vm: &Vm)` (builtins.rs) are `&self`: H1b assigns through a `Cell` or changes them.
  (Decided in 6.4.4: `&self`; `heap2`'s is changed.)
* `slots` works for every kind today (every `Object` has `ivars`); `heap2`'s is for plain
  objects, the rest go to the side table of 4.1, which should sit behind the same accessors.
* `push_slot` / `remove_slot` are not in `heap2` (it has `grow_slots` and nil-filled slots):
  with it they are `grow_slots` + a store at the shape's count, and a move of the tail.
* `Shapes::set` returns the object's number of slots when it added one (0 otherwise), and
  `Vm::set_ivar_unchecked` records it in `Class::slots_hint` through `Vm::note_slots(class,
  slots)`: the place `Heap::take_slot_hints` will report to.  Only this uncached path records
  (the cached transition in `slow_op` is not touched), and nothing reads the hint yet.
* A shape id is below `shape::SHAPE_EXT` (bit 30; shape.rs's assert).
* `Vm::array(v)` is `Option<&[Value]>`.  The eight `.clone()` / `.cloned()` of its result in
  the interpreter (`enter_block`, `enter_values_block`, `yield_splat`, `slow_op`'s
  `SplatArray` and `ConcatArray`, `splat_to_a`, `to_ary`-like helpers) became `.to_vec()`:
  the only edits inside what H0 leaves alone.
* The simple constructor calls of the builtin files (32 `vm.alloc(Object::new(c,
  Body::K(..)))`) were rewritten in H0a by a script, so that the new constructors are used
  (no dead code); `binding.rs`'s `new_binding` reads its data before the allocation instead of
  changing the body of a plain object after it.

Instruction counts (`instructions:u`, min of 3, this machine; base 8f2e6bb):

| bench | before | H0a | |
|---|---:|---:|---:|
| `p 1` | 17,593,767 | 17,592,465 | -1302 |
| fib | 10,095,714,281 | 10,095,715,191 | +0.000 % |
| tak | 33,153,835,964 | 33,153,839,676 | +0.000 % |
| loop | 5,717,765,426 | 5,717,766,271 | +0.000 % |
| gcd | 7,041,557,799 | 7,041,558,084 | +0.000 % |
| binary_trees | 14,908,664,790 | 14,908,660,764 | -0.000 % |
| alloc_small | 27,598,995,845 | 27,606,941,581 | +0.029 % |
| optcarrot | 47,819,197,062 | 47,845,524,437 | +0.055 % |

With two agents at a time: the off-core slot does stage 1, then H0 and H1a; the core slot
does stage 0, 2, 3, then H1b, H2, then stage 4.  If stage 0 ends before stage 1, H0a fits in
the core slot's gap.

### 6.3 The checks' groundwork (heap3-checks, 2026-12-22)

Still not wired in; `heap2/config.rs` and the tests only.

* **`Config::from_env() -> Result<Config, String>`** reads the names of heap.rs:
  `GARUBY_GC_STRESS=N` (0: off) and `GARUBY_GC_THRESHOLD_MIN=BYTES` (more than 0), and two new
  ones, `GARUBY_GC_BACKING=semispaces|fresh-ranges|alloc` and `GARUBY_GC_RESERVE=BYTES`;
  unset is `Config::default()`'s.  It calls `Config::from_vars(get)`, which the tests drive
  from a table (no test sets the process's environment).  **Unlike heap.rs**, a value that does
  not parse (`x`, `-1`, empty, ` 1`, `4M`, not UTF-8) and a threshold of 0 are an `Err` naming
  the variable; heap.rs takes the default for them (for `GARUBY_GC_STRESS`, 0).
* **`stress_banner(&Config) -> Option<String>`** and **`stats_line(&Heap, classes, class_slots)
  -> String`** are heap.rs's banner and main.rs's `GARUBY_GC_STATS=1` line word for word
  (tests/run.rs reads numbers out of the latter; the STRESS gate's collection count is read
  from it by hand, the Makefile does not).
* **`init_checks(&Config) -> bool`** installs the fault handler when the backing is
  `FreshRanges` (not under Miri), and says whether it did; a second call does nothing more.
  **H1b calls it in main.rs's `main`, right after `Config::from_env()` (an `Err` is printed and
  exits 1) and before the interpreter's thread is spawned, then prints `stress_banner` unless
  `GARUBY_GC_QUIET` is set**, and hands the `Config` to `Vm::new`.  std installs its own SIGSEGV
  handler before `main`, so ours chains to it (`other_faults_stay`).
* **Miri** (nightly 2026-12-21, `cargo +nightly miri test -p garuby --lib heap2::` on a copy of
  d72c6c5, 4 GiB and 50 minutes allowed): 18 passed, 4 ignored (the two fault children, the
  two perf tests), **no Undefined Behavior**, 729 s.  Under Miri every space is `Alloc`
  (`Space::new`), so the tests loop over that backing only, and `sized(normal, miri)` makes
  four tests smaller, each still past the threshold it tests: payloads 600 elements and 1,000
  pieces (1,200 and 2,000; both still past 4 KiB, so large blocks), workloads' churn 20,000
  Arrays and 2 trees (200,000 and 8), the threshold test 1,000 Strings (4,000).  The two fault
  tests return at once under Miri (no child processes, no `mmap`).  Miri time per test (alone,
  with the filter's overhead): payloads_under_stress 366 s, workloads_under_stress 161 s (not
  shrunk), workloads about 95 s, payloads 34 s, threshold 28 s, the rest 2 to 13 s.
* **Provenance**: an `EXTERNAL` object's word is the `Box`'s pointer (written and read as
  `*mut u8`; `copy_words` copies it with its provenance), and the large list, `raw_alloc` /
  `raw_free` and `Space` carry pointers, so the payload accessors and the frees cast no
  integer.  Miri's integer-to-pointer warnings: 10 places before, 6 after: `rd`, `wr`, `slice`,
  `slice_mut` and `copy_words` (2), where the address is a `Value`.  Making those strict needs a
  base pointer at every access (docs/unsafe.md 4.3); `-Zmiri-strict-provenance` stops at the
  first `wr`.  churn: 39.0 instructions per Array before and after.

### 6.4 What was still open before the switch (heap3-design, 2026-12-22)

Decisions, each after reading what the code does today.  Line numbers are of 17e5e3a for
heap.rs, vm.rs, shape.rs, builtins.rs, hash.rs, `jit/`, and of this branch for `heap2/` (its
object.rs moved by three lines).  Code that came with this section: `Heap::identity(&self)`,
the collector's hints as (class, shape), `Shapes::len`; everything else here is design for
H1b (6.5).  "Read" means read, not run.

#### 6.4.1 Instance variables of objects that are not plain

**Today** (read):

* every `Object` has `shape` and `ivars: Vec<Value>` whatever its body (heap.rs:305, 310), and
  `Heap::slots` / `slots_mut` / `push_slot` / `remove_slot` / `copy_slots` (heap.rs:542–565)
  do not look at the kind.  `Shapes::get` / `set` / `remove` (shape.rs:86–119) are written on
  them, so an ivar of a String, an Array or an exception is stored exactly as one of a plain
  object;
* the names are the shape's (`instance_variables`: `Shapes::names(heap.shape(v))`,
  vm.rs:2506), frozen is bit 31 of the shape (`freeze`: vm.rs:2533), `dup` and the copy of a
  subclass instance end in `copy_slots` (builtins.rs:515, 4013), `remove_instance_variable`
  is `Shapes::remove` (vm.rs:2627);
* `Vm::new_exception(class, data, ivars)` sets the ivars in the `Object` before it is
  allocated (`Shapes::set_new`, vm.rs:4941–4947), so that their values are roots of that
  allocation;
* **the fast paths compare the shape and nothing else**: `run_body`'s three ivar ops
  (vm.rs:4003–4037), `send_op_other`'s `attr_reader` (vm.rs:4227–4230), the cached transition
  (vm.rs:4697–4703), `jit_step` (jit/rt.rs:128, 136).  Shapes are one tree for all classes
  (`ROOT` is 0 for every new object), so a String and a plain object can have the same shape
  and take the same hit.  Today both read `o.ivars`, so that is right.

**In `heap2` as built** (read): `slots` is `expect(v, Kind::Plain)` (object.rs:661), so it
panics for the other kinds, and their constructors write shape `ROOT` (object.rs:506, 518,
547, 585).  With the in-line fast paths of 4.5 that is not only incomplete but wrong: a cached
`ROOT -> S` ivar set would hit on an Array and store over its `ptr` at +16.  No test shows it
(nothing runs ivar ops on `heap2`).

**Decided:**

1. **The shape id and `FROZEN` stay in the header for every kind.**  `shape(v)`,
   `set_shape`, `freeze`, `frozen?`, `instance_variables` and `Shapes::index` need no table.
2. **A third bit of the shape word, `SHAPE_SIDE = 1 << 29`: "the slots are not at +16".**
   Every object that is not `Kind::Plain` has it from its allocation on (the constructors set
   it; `set_shape` keeps it as it keeps `EXT`), with or without ivars.  **No inline cache ever
   holds a shape with `SHAPE_SIDE`** (`get_ivar_miss`, `set_ivar_miss`, `fill_attr_cache` and
   the JIT's profile do not fill for one), as no set cache holds a frozen shape (shape.rs:18–19).
   The one shape compare of a fast path then rejects every non-plain object, in the
   interpreter and in JIT code, at no cost.  A shape id is below `1 << 29` (shape.rs:67's
   assert; `Shapes::index` / `names` / `len` mask the three bits).
3. **The values are in a table of the heap, `Heap::side: FxMap<usize, Vec<Value>>`, keyed by
   the object's address**, one `Vec` per object that has ivars (most have no entry).  In the
   heap and not in `Vm` (4.1 said `Vm`): the accessors that must hide it are `Heap`'s
   (`Shapes::set(&mut heap, ..)` has no `Vm`), and the collector must see it inside `drain`.
   By address and not by identity (4.1 said identity): the collector decides whether an
   entry lives by the `FORWARDED` flag of its object, for which it needs the address anyway;
   the table is rebuilt at every collection in any case (dead entries go); and an ivar should
   not spend one of the 2^32 identities.
4. **The collector** treats an entry as part of its object (an ephemeron: the values live if
   the object does, and the entry is no root).  `Heap::start` hands the table to the
   `Collector`; **`Collector::drain`, after its scan of to-space, forwards the values of every
   entry not yet traced whose object is `FORWARDED`, and scans again if there was one**; so
   `drain` returns only when the entries of everything reached are traced, and the callers'
   own loops (`Fibers::trace`, fiber.rs:120; `trace_weak`, sclass_gc.rs:142–) stay as they
   are.  `finish` keeps the traced entries under the new addresses and drops the others.
   With an empty table this is one test per `drain`; nothing is added to `copy` (a flag test
   there would be on the path of every object: the churn gate of 6.1).  The cost is
   entries × `drain` rounds, the same order as the `externals` list.  The alternative, a
   header flag tested in `copy`, makes it entries reached × 1 and costs every copied object a
   test: take it only if a program with many such objects shows up in a profile.
5. **Behind H0's accessors**, which keep their names (shape.rs and vm.rs do not change for
   this):

   | accessor | plain | others (`SHAPE_SIDE`) |
   |---|---|---|
   | `slots(v) -> &[Value]` | the slots in line or in the `EXT` block; **as many as the capacity**, the unused ones nil (today: as many as the shape's count) | the entry's `Vec`, or `&[]` |
   | `slots_mut(v)` | the same | the entry's, or `&mut []` (no entry is made) |
   | `push_slot(v, x)` becomes **`push_slot(v, i, x)`**: `i` is the slot of the name just added (`Shapes::set` has it: the new shape's `len - 1`) | `grow_slots(v, i + 1)` if `i` is past the capacity, then the store.  The heap does not know the count, hence `i` | makes the entry if there is none; `debug_assert!(i == vec.len())`; `push`, the growth charged as today |
   | `remove_slot(v, i)` becomes **`remove_slot(v, i, n)`** (`n`: the count before, `Shapes::remove` has `names.len()`) | the slots `i + 1..n` move down, slot `n - 1` becomes nil | `Vec::remove`; an entry that becomes empty goes |
   | `copy_slots(from, to)` (`dup`; both of one kind, read at builtins.rs:486–515, 4006–4013) | `grow_slots(to, n)` for `from`'s capacity `n`, the words copied; `to`'s shape is `from`'s without `FROZEN`, **with `to`'s own `EXT`** | the `Vec` cloned into `to`'s entry (none if `from` has none), the shape as on the left **with `SHAPE_SIDE`** |

   `Shapes::get` reads `slots(o)[i]` with `i` below the shape's count, which both columns
   satisfy.  The only reader of `slots(v).len()` is `copy_slots` itself (grep `.slots(`: 1 use
   outside heap.rs, shape.rs:86).
6. **`freeze`** is the header's bit and does not touch the entry; the interpreter's hidden
   ivars of a frozen object (`set_ivar_unchecked`, vm.rs:2585) go through `push_slot` as now.
   A Float or Bignum object is frozen from its allocation and never gets an entry.
   **`instance_variables`** reads the header only.  **`remove_instance_variable`**: 5.
   **`new_exception(class, data, ivars)`** allocates first (the collection, if one is due,
   has `ivars`' values among its pending roots: 6.5.3 (2)) and then sets them with
   `Shapes::set`, which is not a GC point (`push_slot` only charges); `Shapes::set_new` goes
   with `Object`.
7. Nothing of this is in JIT code: an ivar access of a non-plain object always leaves the
   compare for the miss path, which is a call.

Not decided here, and not needed for the switch: giving String or Array subclasses with
ivars in-line slots.  Not measured: how many such objects the test suite or
Optcarrot makes (exceptions with ivars are the expected common case; a guess).

#### 6.4.2 Where the slot hints go

**Today** (read): `Class::slots_hint` (vm.rs:403) is written by `Vm::note_slots`
(vm.rs:4951) from the uncached ivar set only (`set_ivar_unchecked`, vm.rs:2588–2591) and read
by nothing.  `Class::alloc: Option<Option<HeapKind>>` (vm.rs:407, master 3cdda9b) is read by
`Class#new` through `class_alloc_kind` (builtins.rs:976–981, 992–999), which then calls
`vm.new_object(c)` for a plain object.

**What the collector reported was a capacity, not a count** (read): `grow_slots` doubles
(`cap.max(n * 2)`, object.rs:681), `copy_ext` lays the object out with the block's capacity
and pushed that number.  Fed to `note_slots`, which keeps the maximum, a class whose first
instance got a 4th ivar would give every later instance 6 slots, and one with 7 ivars 12.
**Changed in this branch**: the hint is `(ClassId, shape id)` (gc.rs:137,
`Heap::take_slot_hints -> Vec<(ClassId, u32)>`, object.rs:691), and `Shapes::len(shape)`
(shape.rs) gives the exact count.  The object itself is still laid out with the block's
capacity (the collector has no shape table); only the hint is exact.

**Decided** (H1b wires it):

* **`Vm::collect` (vm.rs:988, the cold wrapper), right after `collect_heap` returns:**
  `for (c, s) in self.heap.take_slot_hints() { self.note_slots(c, self.shapes.len(s)) }`.
  Not inside `collect_heap`: that function's register allocation was worth 0.49 % of GC
  stress (its comment, vm.rs:999–1001).  With no `EXT` object copied the `Vec` is empty and
  `take` allocates nothing.
* **The mutator reports too, exactly, where it costs nothing**: the branch that moves an
  object's slots out of line or adds to one that is `EXT` (`push_slot`'s `grow_slots` case
  and the cached transition of `other_op`, vm.rs:4697) calls `note_slots(class, i + 1)`.
  The second instance of a class then already has the room; the collector's report is the
  backstop for paths that do not (JIT code that adds a slot in line, stage 4).  The uncached
  path's `note_slots` (vm.rs:2590) stays.
* **`Class#new` reads the hint where it reads the kind**: `class_alloc_kind` becomes
  `class_alloc(vm, c) -> Option<(HeapKind, u32)>`, one `&vm.classes[c]` giving `alloc` and
  `slots_hint`, and the plain case calls `vm.new_object_with(c, hint)` (= `heap.new_object(c,
  ROOT, hint)` after the `due` test; `new_object` clamps to `MIN_SLOTS..=MAX_SLOTS`).
  `Vm::new_object(c)` (8 other call sites, grep) reads the hint itself.  `reset_alloc`
  (vm.rs:2618) does not reset the hint: it is a size, not a kind.
* A hint is never lowered.  A class whose instances stopped having an ivar keeps the room
  (CRuby's `max_iv_count` is the same).  Subclasses do not inherit it (their own first
  instance is `EXT` once).
* JIT code that allocates a plain object in line (stage 4) bakes the hint of compile time
  in; a later, larger hint only means its objects go `EXT` as the first instances did.

#### 6.4.3 One `Value`

The two types (read: value.rs:9–11, 129–141, 142–175, 254–272; heap2/value.rs):

| | `crate::value::Value` | `heap2::Value` |
|---|---|---|
| type | `#[repr(transparent)] struct Value(u64)`, `Debug` derived | the same, `Hash` too, `Debug` by hand (`ref:0x..`) |
| Fixnum, flonum, nil / true / false / undef, Symbol (`0x0c`), class (`0x2c`) | — | **the same bits** (`from_immediate` copies the word) |
| a reference | `(index << 24) \| (GC count << 8) \| 0x1c` | the object's address: low 3 bits 0, not 0 |
| the test | `is_object`: `v & 0xff == 0x1c` (one compare) | `is_ref`: `v & 7 == 0 && v != 0` (two) |
| making and opening one | `Value::object(index, epoch)`, `object_parts()`: `pub`, used by heap.rs only (grep: no other user) | `from_addr`, `addr`: `pub(super)` |
| `kind()` | `Kind::Object(u32)`, the index (the payload is read nowhere but `literal_inspect`, value.rs:284; 20 lines match `Kind::Object(_)`: vm.rs 12, builtins.rs 5, value.rs 2, random.rs 1) | none |
| lengths | — | `from_len` / `as_len` (a tagged count, `pub(super)`) |
| from machine code | `from_raw(bits)`, `pub(crate)` (jit/rt.rs:30, 188) | — |
| the rest (`fix_*`, `flonum`, `truthy`, `literal_inspect` ...) | all of it | `fixnum`, `from_i32`, `as_fixnum`, `as_class`, `truthy`, `raw` |

**Decided: `crate::value::Value` is the one that stays** (the whole crate uses it and all the
arithmetic is there), **with `heap2`'s reference**.  In two steps, the first of which does not
touch the interpreter:

1. *Before the switch, off the core* (commit A of 6.5.2): value.rs gets `is_ref`, and
   `pub(crate)` `from_addr`, `addr`, `from_len`, `as_len`; `heap2/value.rs` goes and `heap2`
   uses `crate::value::Value`.  While heap.rs is still the heap no `Vm` holds an address, and
   `heap2`'s tests hold no handle: the two encodings never meet (`kind()` would reach its
   `unreachable!` for an address, and `heap2` does not call it).  `Debug` stays derived
   (`Value(140..)`; `heap2`'s panic messages print `{:#x}` of `raw()` themselves).
   Gate: `cargo test -p garuby --lib heap2::`, the churn figure of 6.1 (39.0), nothing else
   can move.
2. *In the switch* (commit C): `is_object` becomes `is_ref`'s test; `Value::object`,
   `object_parts`, `TAG_OBJECT` go with heap.rs; `Kind::Object(u32)` becomes `Kind::Object`,
   and `kind()` tests the reference first (`class_of` of an object, each send: as today's
   comment at value.rs:263 asks).

"Only the heap makes a reference" was a visibility rule in `heap2` (`pub(super)`).  It cannot
be one any more: value.rs is outside `heap/` (`pub(in crate::heap)` needs an ancestor), and
`from_raw` already makes a `Value` of any word for machine code.  It becomes a rule of
docs/unsafe.md 4.1 with a grep as its check: `from_addr` only in `heap/`, `from_raw` only in
`jit/`.

**What depends on the representation in the JIT** (grep in `crates/garuby/src/jit` and
`crates/jissan/src` at 17e5e3a, stage 2; **stage 3 will add to this, so H1b greps again**):

| place | what | at the switch |
|---|---|---|
| jit/lower.rs:242–245 | a truth value made as `flag * TRUE` (`false` is 0, `true` 0x14) | nothing, **unless `false` moves off 0** (4.1's measurement), which breaks it |
| jit/lower.rs:280, 282 | truthiness as `v & !NIL`, nil as a compare with 4 | the same |
| jit/build.rs:136, 271, 281 | the Fixnum tag of a constant (`b & 1`) | nothing |
| jit/build.rs:150, 225, 256 | `Insn::Lit(d, v) if !v.is_object()`: a literal that is a heap object is never a constant of the code | nothing: `is_object` changes under it.  It is what keeps references out of generated code (5.1, 5) |
| jit/rt.rs:30, 185, 188 | words to and from machine code (`from_raw`, `raw`) | nothing |
| jit/rt.rs:94–103, 113–114, 128, 136 | `jit_step`: copies of `run_body`'s `GetLocal`, `SetLocal`, `OptAref` and ivar hits, on `Body` and `heap.get` (3 + 5 lines) | rewritten with `run_body`'s (6.5.1) |
| jit/rt.rs:219 | `is_object` and `class_of` in the profile | nothing |
| jit/mod.rs:23, 27 | `EXC` = 0x44 and `CONT` = 0x54, words that are no `Value` | still none: low bits 100, not a reference and not an immediate in use |
| `crates/jissan` | nothing (no tag, no constant of `Value`; grep) | nothing |

No machine code reads the heap yet.  Stage 3's class guard and everything of stage 4 use
`heap2`'s `OFF_*` constants (docs/jit.md 6, section 6 above).

#### 6.4.4 `identity` takes `&self`

**Today** (read): `Heap::identity(&self) -> u64` (heap.rs:513) reads the id given at
allocation (heap.rs:458).  Its ten callers: `hash.rs:231` (`&mut self`), `hash.rs:352`
`identity_hash(&self)` (called at 357, 404 and at 903 **inside an iterator over the entries of
a Hash**, a borrow of the heap), `builtins.rs:545` (`object_id`), `builtins.rs:4234`
`addr_to_s(vm: &Vm)`, `builtins.rs:4491` `oid(vm: &Vm)` (the recursion guards, 4495 and
4515), `binding.rs:252` `inspect(vm: &Vm)` (4 callers), `proc.rs:118` (a closure over `&vm`,
twice) and `proc.rs:125`.  Six of the ten have only `&Vm`.

**Decided: `&self`, and the identity is in the header** (5.4, question 4 of section 8), given
at the first call.  `heap2` had `&mut self`; **this branch changes it** (object.rs:636): the
counter is a `Cell<Identity>`, and the store into the header is a `wr` like any other.  Why
this is sound where a write through `&Heap` usually is not:

* the word written (header +12..16) is in the heap's raw memory, not in the `Heap` struct, and
  **no slice an accessor hands out covers a header**: slots, variables and in-line fields
  start at +16, elements and bytes are a block's payload (read: `slots_at`, `env_vars`,
  `inline_at`, `array`, `string` in object.rs).  Headers are read by value (`rd`).  So a
  `&[Value]` or `&[u8]` borrowed from the heap never aliases the write.  The test
  `plain_objects_slots_and_ext` calls `identity` twice through `&Heap` with `slots(o)` alive
  (Miri would see an overlap; it was not run on this change: 6.6, question 5);
* `Heap` was `!Sync` and `!Send` already (6.5.5), so the `Cell` takes nothing away.

Against `&mut self`: six callers and their callers change signature, and hash.rs:903 would
have to copy the keys out first, for a memoized value that is logically a read.  Against a
side table (identity outside the object): a hash lookup per identity hash (4 instructions and
1 load in the header), and it would have to be rekeyed at every collection.

`Heap::identity` returns `Identity` (`u32`); the callers that want `u64` widen (`as u64`), and
the values printed and hashed are `8 * id` and `mix(id)` as today.  The numbers change (today
every object counts, tomorrow only those asked), so a test that prints an `object_id` or a
`#<Foo:0x...>` differs from before, as it already differs from CRuby's.

#### 6.4.5 Allocation in JIT code: the fast path is one compare

The requirement (docs/jit-survey.md C2 and item 10): JIT code allocates by bumping, in line;
only when the bump fails does it leave, by a side exit to the interpreter at the allocating
op, which allocates and collects by its own rules.  The fast path is not a GC point.  That
needs: (1) `top + size > limit` is the whole decision; (2) everything that makes a
collection due does so by lowering `limit`; (3) `top` and `limit` at fixed offsets from the
`Vm` pointer.

**It holds in `heap2` as built.  Read, not run from JIT code** (there is none that allocates):

| | where | |
|---|---|---|
| the fast path | `Heap::bump`, object.rs:434–441: `p = top; if p + bytes > limit { slow }; top = p + bytes` | one compare; no counter, no flag |
| the threshold | `finish`, object.rs:934–935: `soft_limit = min(top + max(2 × live, threshold_min), space.end())`, `limit = soft_limit` | `limit` never passes the end of the mapping, so in-line code cannot run off it |
| GC stress | `Heap::new`, object.rs:381, and `finish`, object.rs:935: `limit` = the space's base | **every** allocation fails the compare, also with `GARUBY_GC_STRESS=N` for N > 1; the slow path counts (`bump_slow`, object.rs:448) and `due_slow` (object.rs:416) says whether this one collects |
| charges (a Rust payload's growth, a large block, a new `EXTERNAL` object) | `Heap::charge`, object.rs:419–423: `limit` and `soft_limit` go down by the bytes (saturating); callers object.rs:475, 583, and the `Vm`'s (`with_array` ..., hash.rs:431, vm.rs:1105, 2604) | |
| `GC.start` | `request_collection`, object.rs:426–429: both limits 0 | |
| the decision | `Heap::due(bytes)`, object.rs:412: the same compare, then `due_slow` | without stress, "the compare fails" and "a collection is due" are the same thing |
| the offsets | `Heap` is `repr(C)` with `top`, `limit` first (object.rs:345–351); `HEAP_TOP` = 0, `HEAP_LIMIT` = 8 are `offset_of!` (object.rs:78–79) and asserted (tests.rs:118) | from the `Vm` pointer (a pinned register, jissan tossan.rs:5): `offset_of!(Vm, heap) + HEAP_TOP`, as `Vm::jit_redefined` does for `redefined` (jit/rt.rs:240) |

The invariant `limit <= soft_limit <= space.end()` holds at each of the four places that
write them (object.rs:378–381, 421–422, 427–428, 934–935).  There is no fifth state: the
stress count and the statistics are kept on the slow path or derived from `top` (`stats`,
object.rs:405), and whether singleton classes are swept is decided inside the collection
(vm.rs:1005).

**Nothing in `heap2`'s layout has to change.**  What H1b and stage 4 must keep:

* `Vm` holds the `Heap` by value (not boxed), and `Vm::alloc` stays "`due`? collect; then the
  constructor" (4.3).  JIT code's failed compare exits *before* bumping; the interpreter then
  runs the op from its start.
* The in-line sequence writes the whole object (header and every slot, nil), since a
  semispace is reused without clearing; sizes are `Heap::object_bytes` / `array_bytes`
  (`const fn`, object.rs:482–484); a size that can reach `LARGE_BYTES` is not allocated in
  line.  `Vm` gets a `jit_heap() -> (usize, usize)` beside `jit_redefined` when stage 4 needs
  it (not added now: `Vm::heap` is still heap.rs's).
* Under GC stress JIT code leaves at every allocation.  That is the wanted test (the
  interpreter collects, the range is retired, 5.5), but the exit must not count toward the
  exit limit of docs/jit.md (C10), or stress runs would throw the code away: an exit reason
  of its own.
* The in-line path does not count allocations (`allocs_since_gc` is the slow path's), so
  `GARUBY_GC_STRESS=N` stays exact only because stress disables the in-line path.

Not measured: the instruction count of the in-line sequence against section 3's 13 (no
emitter exists).

### 6.5 H1b: the brief

For the team that does the switch (after JIT stage 3; one worker on the core, fable).  Read
sections 4, 5, 6.1–6.4, docs/gc.md, docs/unsafe.md 4 first.  **Grep again before starting**:
the lines below are of 17e5e3a, and stage 3 will have moved vm.rs and added to `jit/`.

#### 6.5.1 What is left to replace

`Body::` outside heap.rs: vm.rs 11 lines, jit/rt.rs 3.  `heap.get` / `get_mut`: vm.rs 18
lines, jit/rt.rs 5.  (`grep -n 'Body::\|heap\.get'`.)  **compile.rs's 4 lines are
`EnsureBody::Clause` / `EnsureBody::Errinfo` (compile.rs:3374, 3375, 3395, 3422), another
type: nothing to do.**

| vm.rs | in | does | becomes |
|---|---|---|---|
| 3668 | `send_symbol` | the elements of the splatted Array of `send(*a)` | `self.heap.array(arr)` (`None`: `return false`) |
| 3689, 4273 | `send_symbol`, `send_op_full` | the receiver's class: `heap.get(r).class` if an object, else `class_of` | `heap.class(r)`: one load at `OFF_CLASS` |
| 3737 | `splat_args` | copies an Array's elements to the registers, no GC point between | `heap.array(arr).expect(..)` |
| 3964–3965 | `run_body` `OptAref` | class Array, body Array, index, element | `heap.class(x) == ARRAY` then `ptr` / `len` (4.5; with H1b's `Vec` payload: the `EXTERNAL` word, then the `Vec`).  "Class Array exactly implies kind Array" is the heap's (4.5) |
| 3979–3980, 3988–3989 | `run_body` `GetLocal`, `SetLocal` | variable `p & 0xff_ffff` of the environment `p >> 24` hops out | a load / store at `ENV_VARS + 8 * i` after `env_in` (itself loads at `ENV_PARENT`) |
| 4006, 4017, 4032 | `run_body` ivar get, get-and-branch, set | shape compare, then `ivars.get(index)` (no such ivar: index `u32::MAX`, a bounds check) / `ivars[index] = x` | shape compare, a load / store at `OFF_SLOTS + 8 * index`.  "No such ivar" and `EXT` are variants the miss path writes into the op (4.5; code.rs gets the variants).  A shape with `SHAPE_SIDE` is never cached (6.4.1) |
| 4179 | `send_op` | the receiver's class for the cache | `heap.class(r)`; expected −0.5 to −1.5 % on fib / tak (section 7) |
| 4227 | `send_op_other` | `attr_reader`: shape compare, `ivars.get(slot)` | as the ivar get; `fill_attr_cache` (4344: `heap.get(r).shape`) does not fill for `SHAPE_SIDE` or `EXT` (or caches the `EXT` variant) |
| 4412–4413 | `opt_ltlt` | Array, not frozen: `Vec::push`, the growth charged | `heap.class`, `heap.shape`, then `with_array(r, \|a\| a.push(x))` (H2: `array_push`) |
| 4482 | `other_op` `NewEnv` | `alloc(Object::new(ENV, Body::Env { .. }))` | `self.new_env(parent, size)`; `parent` is read from its register **after** the `due` test (6.5.3) |
| 4490 | `other_op` `NewLambda` | `alloc(Object::new(PROC, Body::Proc(data)))` | `self.new_proc(data)` |
| 4656–4657 | `other_op` `SplatArray` | is `x` a Range with a Fixnum or nil begin (`heap_body`) | `self.heap.range(x)`; `Vm::heap_body` (4985) goes |
| 4689 | `other_op` `NewRange` | `alloc(Object::new_frozen(RANGE, Body::Range(..)))` | `self.new_range(RANGE, b, e, excl)` |
| 4697–4698 | `other_op`, the cached ivar transition | shape compare, `ivars.push`, the new shape, the growth charged | `push_slot(s, index, x)` (index: the cache gets it, or `shapes.len(c.next) - 1`), `set_shape`; `note_slots` when it went `EXT` (6.4.2) |
| 4840–4841 | `opt_aset` | Array, not frozen, index in range: the store | `heap.class`, `heap.shape`, `heap.array_mut(r)` |
| 978–982, 988, 1002 | `alloc`, `collect`, `collect_heap` | `alloc(Object)`: collect if due with the object as a root, then `place` | 6.5.3 (2) |
| 4900–4947 | the typed constructors | `self.alloc(Object::kind(..))` | each: `due(bytes)`? collect with what it was handed as pending roots; then `heap.new_*` |
| 31 | the `use` | `Body`, `Object` | gone |

jit/rt.rs 94–103, 113–114, 128, 136 (`jit_step`): the same as `run_body`'s `GetLocal`,
`SetLocal`, `OptAref`, ivar get and set.

Outside vm.rs: sclass_gc.rs:68, 122, 148–151 (`Collector::copied() -> &[Object]`,
`Object::class_refs()`, `pending: &Object`): `Collector::each_copied(pos, ..)` and
`Collector::class(v)` exist in `heap2`; **a reader of the class references of a copied Proc,
Binding, Method or exception (`ClassRefs`) does not, and has to be added** (`Collector`-side,
for to-space objects).  fiber.rs:120–182 (`forward`, `reached`, `drain`): the names exist.
shape.rs:6, 102 (`Object`, `set_new`): go (6.4.1, 6).  main.rs:118, 129–132 and vm.rs:704,
797–798 (`Heap::new()`, the statistics line, `heap_len`): 6.5.4.  tests/run.rs: it reads the
statistics line, whose words `stats_line` keeps.

#### 6.5.2 The commits

The encoding of a reference cannot change in halves (section 7), so one commit is large; the
others are cut so that it is as small as it can be.  After every commit: warnings 0, `cargo
test`, the `CAT=` of what was touched; `make test` whole after A–B together, after C, and at
the end.

| | commit | touches | can fail |
|---|---|---|---|
| A | **`heap2` complete, still not wired**: one `Value` (6.4.3, 1); the side table, `SHAPE_SIDE`, `push_slot(v, i, x)`, `remove_slot(v, i, n)`, `copy_slots` (6.4.1); `Collector` readers of class references; `ProcData` / `BindingData` / `MethodData` as `repr(C)` in-line objects with their `Value`s first (6.1) and typed readers; the `External` impls for `RHash`, `BigInt`, `RegexpData`, `MatchDataData`, `ExceptionData`; **Arrays and Strings as question 1 of 6.6 is answered** (section 6's plan: a `Vec` payload until H2, which `heap2` as built has no kind for; or `heap2`'s blocks at once, with `Buf<T>` as a view of a block) | `heap2/`, value.rs (additions only) | `cargo test -p garuby --lib heap2::`, Miri on it, churn 39.0 |
| B | **the interpreter's last direct reads become accessor calls on today's heap**: the table of 6.5.1 with heap.rs's accessors (`heap.class(r)`, `heap.array`, `env_vars`, `slots`, `new_env` ...), `push_slot` / `remove_slot` with their new arguments, `identity` widened at the callers, pending roots as a trait (6.5.3 (2)) while `Object` still implements it; `Body` and `Object` private to heap.rs | vm.rs (`run_body`, `send_op*`, `other_op`, `opt_*`), jit/rt.rs, shape.rs, sclass_gc.rs | **instruction counts: fib / tak / loop / gcd / Optcarrot within ±0.3 %** (the accessors must inline to what was written by hand; if they do not, this is where it shows, on a heap that is still safe Rust) |
| C | **the switch**: `Vm::heap` is `heap2::Heap`; `Value`'s reference is an address (6.4.3, 2); `Vm::alloc` / `collect` / the constructors on `due(bytes)`; `collect_heap`'s roots on the new `Collector`; `take_slot_hints` and `Class#new`'s hint (6.4.2); `Config::from_env` and `init_checks` in main.rs (6.5.4); heap.rs deleted | value.rs, vm.rs, builtins.rs (`class_alloc`), main.rs, sclass_gc.rs, fiber.rs, tests | everything; the gates of 6.5.6 in full |
| D | **the fast paths by offset** (4.5): ivar hit as shape compare + load at `OFF_SLOTS`, the op variants for "no such ivar" and `EXT`, `GetLocal` / `SetLocal` at `ENV_VARS`, `class_of` as one load, the same in `jit_step` and the JIT's class guard (`jit/layout.rs`) | vm.rs, code.rs, `jit/` | the counts that are expected to drop (section 7) |
| E | **rename `heap2` to `heap`**: `git mv`, the paths, `lib.rs`'s `#[allow(unsafe_code)] pub mod heap;`, docs (this file's title stays), docs/unsafe.md's section 4 heading, `GARUBY_*` names unchanged | paths only | `cargo test`; `grep -rn heap2 crates docs` only in history sections |
| F | docs/gc.md rewritten for the new heap; docs/unsafe.md; todo / done | docs | `ruby tools/check_todo.rb` |

B before C is the point: after B, C changes one field's type, value.rs, the allocation and
collection entry points and main.rs, and no op of `run_body`.  If B cannot hold ±0.3 %
through the accessors, the ops keep `heap.get` in B and are rewritten in C straight to D's
form (then C and D are one commit, and its numbers are compared with section 7's
expectations instead of ±0.3 %).

Whether `false` moves off 0 (4.1) is measured after D, as a commit of its own that can be
dropped (it touches jit/lower.rs:242–245).

#### 6.5.3 The rooting rule after the switch

The rule of docs/gc.md does not change in words: no heap value in a Rust local across a GC
point.  What changes is what breaking it does, and three places where the code's shape must
change with it:

1. **A stale `Value` that is followed faults** in checking builds (debug and `gc_check`:
   `FreshRanges`, 5.5) instead of panicking in `Heap::get`, and in a release build reads other
   memory instead of another object.  Under `GARUBY_GC_STRESS=1` every allocation retires
   the range, so the first use after any allocation faults.  The fault aborts without a Rust
   backtrace (todo: preparation (7)); find the place with rdbg / gdb, or with
   `GARUBY_GC_BACKING=semispaces` in a debug build, where the accessors assert the range and
   panic with one.  Not caught by either: a stale value that is only compared, stored or
   hashed.
2. **The pending object becomes pending roots.**  Today a constructor builds an `Object` and
   `alloc` forwards its fields if it collects (vm.rs:978–982, `forward_fields`).  With
   `heap2` nothing can be built before the memory exists, and the constructors never collect
   (4.3).  So `Vm::alloc` becomes: `if self.heap.due(bytes) { self.collect(&mut pending) }`,
   then the constructor reads its values **from `pending` after the collection**.  `pending`
   is what the caller was handed: a `Vec<Value>` (`new_array`), `ProcData`'s three values, a
   Range's two, a payload (`T::trace`), `new_exception`'s `ivars`; as a small trait (`forward
   each value`, and for `trace_weak`, sclass_gc.rs:128, its class references).  A constructor
   that reads registers (`NewEnv`, `NewArray` from registers in H2) reads them after the
   `due` test and needs no pending root.
3. **A `Value` equal before a collection is not equal after it by bits** (the address
   changed).  Today the same holds (the GC count is in the handle), so no Rust table keyed by
   a `Value` across a collection exists (5.1, 5; the constant caches are dropped at a
   collection, vm.rs:992–996).  Keep it so: key by identity.

What does not change: slices borrow the heap and cannot cross an allocation (the compiler
checks); `Fibers`' and `Ctx`'s roots; "a builtin re-reads `vm.recv(&a)` after an allocation".

#### 6.5.4 Start-up

In main.rs's `main`, before the interpreter's thread is spawned (main.rs:138): `let cfg =
match Config::from_env() { Ok(c) => c, Err(e) => { eprintln!("{e}"); exit(1) } };
init_checks(&cfg);` then the stress banner unless `GARUBY_GC_QUIET` is set (6.3).  `cfg` is
`Copy` plain data and moves into the closure; `Vm::new(st, out, cfg)` (main.rs:118) makes the
`Heap` there, on the interpreter's thread.  `Heap::new` no longer reads the environment
(heap.rs:433–441 did).  `GARUBY_GC_STATS=1`'s line (main.rs:129–132) is `stats_line(&vm.heap,
..)`.  **A value that does not parse is now an error** (6.3): `GARUBY_GC_STRESS=x` exits 1
where it ran without stress; the Makefile's `STRESS=1` (Makefile:13) and tests/run.rs (47, 52, 67, 177, 190) pass
numbers; nothing else was checked.  Unit tests that make a `Vm` or a `Heap` use
`Config::default()` and do not call `init_checks` (a fault is then a plain SIGSEGV).

#### 6.5.5 Dangers

* **Threads.**  `heap2::Heap` is `!Send` and `!Sync`: `Space::ptr: *mut u8` (mem.rs:112),
  `larges: Vec<*mut u8>` (object.rs:366), now also the `Cell`; and a `FreshRanges` space is
  registered in a thread-local list that the fault handler reads on the faulting thread
  (mem.rs:98–101).  **That costs nothing today, by reading**: the only `Vm::new` is
  main.rs:118, inside the closure that main.rs:138 spawns, so the `Vm` is made, used and
  dropped on that one thread; the only other threads are prism's parse (prism.rs:145–146, no
  `Vm`) and the test runner's pipe readers (tests/run.rs:16); and `Vm` is `!Send` already
  (`out: Box<dyn Write>`, vm.rs:665; `Ctx::regs_base: *const Value`, vm.rs:504).  What must
  stay true: the `Heap` is created on the thread that uses it (so `Config`, not a `Heap`,
  crosses into the closure), and nobody adds `unsafe impl Send`.  Not checked by a compile
  test.
* **Fibers.**  A fiber's native stack is switched on the same OS thread (fiber_os.rs:46–51
  keeps its own thread-locals), so the thread-local list and the handler see the same heap
  from every fiber.  The handler runs with `SA_ONSTACK`; std gives the spawned thread an
  alternate stack; the handler was tested in a child process's test thread
  (`stale_reference_faults`, tests.rs:565).  **Not tested:
  a stale reference followed while running on a fiber's stack, and a fiber's guard-page fault
  with the handler installed** (todo: preparation (8)).  A suspended fiber holds no heap value
  on its native stack (docs/frames.md 8.3); under direct pointers a violation of that is a
  stale address in a callee-saved register or a spill slot, which only GC stress with fibers
  in the test finds.
* **JIT code** reads the heap with no accessor: a stale register is the same fault, with a
  program counter in the code cache.  The handler does not say so (it prints the address
  only).
* **`EXT` and `SHAPE_SIDE` in every shape compare.**  Any code that compares `heap.shape(v)`
  with a cached or computed shape id must know the three bits (`FROZEN`, `EXT`, `SIDE`):
  grep `shape ==` and `.shape(` in vm.rs and `jit/` in commit C.
* **`slots(v).len()` is a capacity** for plain objects (6.4.1, 5): anything that takes it for
  the number of ivars is wrong; use `Shapes::len`.
* **`words: u16`**: 65,533 ivars per object, 65,532 variables per environment are panics
  (6.1); today there is no limit.  A test of the harness may reach neither; not checked.
* **The checking mode's address space** (1 TiB, one range per collection) under the whole
  STRESS run, and the time of `mprotect` + `madvise` per collection: not measured (todo:
  preparation (6)).  If a STRESS run of the harness dies with "the checking heap used up",
  raise `GARUBY_GC_RESERVE`.
* **A panic inside a collection** (an assert of the collector) leaves the heap half moved; it
  must abort, not unwind into `rescue`-like recovery.  Read: garuby does not catch panics
  (grep `catch_unwind`: only in `heap2`'s tests), JIT helpers abort on one (todo, 05ffc62).

#### 6.5.6 Gates

On top of section 6's per-step list (warnings 0, `cargo test`, `make test` against CRuby
master with PASS not fewer, `ruby tools/check_todo.rb` 0, the `unsafe` count equal to
docs/unsafe.md):

* `make test STRESS=1`, with the collection count checked first (`GARUBY_GC_STATS=1`), in a
  **`gc_check` release build** (`FreshRanges` + the handler) and in a plain release build
  (`Semispaces`); `JIT=1` and `JIT=1 STRESS=1` likewise.  PASS not fewer than the base's,
  taken again with the binary before B.
* `cargo test` in a debug build (checking mode by default) whole.
* Miri: `cargo +nightly miri test -p garuby --lib heap::` after commit A and after E (6.3's
  command; about 12 minutes).
* Instruction counts (`instructions:u`, min of 3, this machine), **per benchmark, base =
  the commit before B**: fib, tak, loop, gcd **within ±0.3 % after B and not above +0.3 %
  after C and D** (expected lower: section 7); **binary_trees and alloc_small must go down**
  (they allocate; if they do not, look before going on); Optcarrot `-f 180` not above the
  base, checksum 59662; `p 1` within +0.1M.  With `--jit`: the same benches not above their
  base.
* fib's instructions per call before and after (the call path is touched).
* Time: the lead measures on sp4 after D (section 7), not the team.

#### 6.5.7 docs/unsafe.md

To add or change, each as an entry of section 4 there:

* 4.1's first rule ("only `heap2` makes a reference") becomes the grep rule of 6.4.3; rule 5
  (threads) gets 6.5.5's reading;
* a new entry for reading an in-line object as `&ProcData` / `&BindingData` / `&MethodData`
  (a cast of an address to a `repr(C)` struct; the alternative, copying the words out, costs
  a copy per `proc` / `binding` access; or `EXTERNAL`, an allocation per Proc);
* a new entry if D reads slots or elements without the accessors' checks (an unchecked
  `rd` in `run_body`): where, and that the shape or class compare before it is the check;
* the write through `&self` of `identity` (6.4.4) under #13;
* JIT entries when the class guard and stage 4 read the heap from machine code (no Rust
  `unsafe` keyword, but the same precondition: rule 4);
* the count: 88 `unsafe` matches at 17e5e3a (`grep -rn unsafe crates/*/src | wc -l`; this
  branch does not change it), re-counted at every commit.

### 6.6 Questions for the lead / user (heap3-design)

(Answered by the lead, 2026-12-22: (1) blocks at once, (2) stop, (3) keep both, (4) yes; (5)
was run with commit A.  6.7.)

1. **Does H1b keep the Rust `Vec` of an Array and a String (section 6's plan: H1b, then H2),
   or go to `heap2`'s in-heap blocks in the same switch?**  What happened: section 6 says
   H1b keeps them "as `EXTERNAL` payloads", but H1a built Arrays and Strings as header + `ptr`
   + `len` with a block (6.1), and has no kind for a `Vec`-backed one: `external_index` covers
   Hash to Exception only (object.rs:186–189) and the collector sends `Kind::Array` /
   `Kind::String` to `copy_indexed` (gc.rs:97).  *Keep the `Vec`*: two temporary external
   kinds in `heap2` (about 30 lines, removed by H2), every Array and String on the `externals`
   list (walked at each collection, their `Vec` freed one by one: gcchurn and alloc_small gain
   little until H2), `Buf<T>` stays a `Vec` wrapper, and the switch is measured with only the
   object layout changed.  *Blocks at once*: no temporary kind, `Buf<T>` is rewritten as a
   view (`&mut Heap` and the object: its 17 methods on `array_reserve` / `slice_mut`, about
   200 lines, testable in `heap2` before the switch, in commit A), the gains of H2 arrive with
   H1b, and a regression is harder to attribute; H2 shrinks to `NewArray` / `NewString`
   without a `Vec` and the large-block limit.  Recommended: blocks at once, built and tested
   in commit A, because the temporary kinds are code written to be deleted and the
   allocation gate ("binary_trees and alloc_small go down") otherwise waits for H2.  Until
   answered: nothing is built; 6.5.1's `OptAref` row and commit A name both.
2. **May an environment variable of the heap that does not parse stop garuby (exit 1), as
   `Config::from_env` does, instead of being ignored as today?**  Stop: a mistyped
   `GARUBY_GC_STRESS` cannot silently run without stress (the STRESS gate depends on it).
   Ignore: nothing that sets these by hand today changes behaviour.  Recommended: stop; the
   known callers pass numbers.  Until answered: 6.5.4 as written (stop).
3. **Should the collector's hints stay, now that the mutator reports the exact count at the
   overflow (6.4.2)?**  Keep both: one more `Vec` and five lines, and JIT code that adds a
   slot in line needs no report of its own.  Mutator only: less code, and stage 4 must
   remember to report.  Recommended: keep both.  Until answered: both.
4. **Is it acceptable that `object_id` and `#<Foo:0x...>` numbers change with the switch
   (identities are given when first asked, 6.4.4)?**  Yes: nothing to do; tests that print
   them already differ from CRuby.  No: every object needs its number at allocation (4 bytes
   written per object, and the 2^32 limit counts all objects, not the asked ones).
   Recommended: yes.  Until answered: yes.
5. **Miri on the `identity(&self)` change**: it was not run here (12 minutes, nightly).  Run
   it with commit A's Miri gate, or now?  Recommended: with the next Miri run of `heap2`
   (the lead's or H1b's commit A); the change is three lines and the test that would show an
   overlap is in the normal suite.

### 6.7 Commit A as built (heap4-a, 2026-12-22)

`heap2/` is complete for the switch and still not wired in: only its unit tests use it, and
nothing outside `heap2/` changed but value.rs (six methods added).  The lead's answers to 6.6:
(1) **Arrays and Strings go to `heap2`'s blocks in the same switch** (no `Vec`-backed kind;
`Buf<T>` is a view of a block), (2) a `GARUBY_GC_*` value that does not parse stops garuby,
(3) the collector's hints and the mutator's report both stay, (4) `object_id` numbers may
change, (5) Miri ran on all of it here (below).

**Files**: `buf.rs` (new: `ArrayBuf` / `StrBuf`), `data.rs` (new: `ProcData`, `BindingData`,
`MethodData`, `ClassRefs`, the `External` impls), `object.rs`, `gc.rs`, `mem.rs`, `config.rs`,
`tests.rs`.  `heap2/value.rs` is gone.

**Decided while building:**

* **One `Value`** (6.4.3, 1).  value.rs has `is_ref` (`pub`), and `pub(crate)` `from_addr`,
  `addr`, `from_len`, `as_len`, `as_class`.  `heap2` uses `crate::value::Value`; its messages
  print `{:#x}` of `raw()`.  A handle of heap.rs is never `is_ref` (its low bits are 100) and
  an address is never `is_object` (tested).
* **Side table** (6.4.1) as designed: `SHAPE_SIDE` (bit 29) is set by `Heap::header` for every
  kind but Plain, `set_shape` and `copy_slots` keep `SHAPE_EXT | SHAPE_SIDE` as the object has
  them, `Heap::side: FxMap<usize, Vec<Value>>`, and `Collector::drain` traces the entries of
  the objects copied so far and scans again until there is none (so an entry that only another
  entry's value reaches is traced, and a caller's own loop needs nothing).
  **`push_slot(v, i, x) -> bool`**: true when a plain object's slots are out of line after it;
  the caller then calls `Vm::note_slots(class, i + 1)` (6.4.2: the heap cannot reach the class
  table).  **`remove_slot(v, i, n) -> Value`**.  `slots` / `slots_mut` of an object that is
  not plain and has no entry are empty slices (no entry is made by reading).
  `Heap::side_objects()` counts the entries (tests).
* **In-line objects** (data.rs): `ProcData`, `BindingData`, `MethodData` are `repr(C)` with the
  `Value`s first, **heap.rs's field names and types, in another order**; a `const` block per
  type asserts that the `Value` fields are words 0.. and as many as `Kind::inline_values`.
  They are *copies* of heap.rs's structs (commit A does not touch heap.rs): **C deletes
  heap.rs's and changes the `use`s; no struct literal changes** (fields are named).
  `Heap::new_proc(class, &data)` / `new_method` / `new_binding` (`new_inline_of::<T>`),
  `proc` / `proc_mut` / `method` / `binding` / `binding_mut` (`inline_of::<T>`) return
  `&T` / `&mut T` into the object (unsafe 20, 21).  The trait `Inline` is sealed and has one
  type per kind, and the untyped `new_inline` / `inline_values` / `inline_raw` are not public
  any more: an object of `T::KIND` is always a `T`.  `Heap::new_fiber(class, index)`,
  `fiber(v) -> Option<u32>`.
* **`External`** has `const FROZEN: bool = false` (heap.rs's; `BigInt` is `true`:
  `new_external` writes `SHAPE_FROZEN`).  Implemented in data.rs for `RHash`, `BigInt`,
  `RegexpData`, `MatchDataData` and `crate::heap::ExceptionData`, with heap.rs's
  `each_value_mut` and `object_bytes` (the heap adds `size_of::<T>()` itself).  Every payload
  is a `Box<T>` (today a Bignum and an exception are in the `Object`).  The `TypeId` check per
  access is still there (the tests make payload types of their own).
* **Class references** (6.5.1): `Collector::class_refs(v) -> ClassRefs<'_>` for an object in
  to-space (`Proc`, `Binding`, `Method`, `Exception`, `None`), beside `class(v)` and
  `each_copied(pos, f)`.  `Marker::object(marks, &Object)` in sclass_gc.rs becomes
  `(c.class(v), c.class_refs(v))`.
* **A block's header** changed (6.1 had the mark where an object has its class): it is now
  `words: u16, kind: u8, flags: u8, mark: u32`, the mark (all ones) **where an object has its
  shape** (no shape is all ones: `SHAPE_EXT` is only a plain object's bit, `SHAPE_SIDE` only
  another's), and `flags` always has `BLOCK` (bit 7).  So the word is a 32-bit immediate
  sign-extended and one instruction writes it.  Why: `SHAPE_SIDE` made the first header word of
  an Array a 64-bit immediate (two instructions), churn went from 39.0 to 40.0 per Array; with
  this it is 39.0 again.  JIT code that allocates an Array in line (stage 4) writes the same
  word.

**Arrays and Strings: `Buf<'h, T>`** (buf.rs; `ArrayBuf<'h>` = `Buf<'h, Value>`, `StrBuf<'h>` =
`Buf<'h, u8>`; `T` is sealed to those two).

* It is `(&'h mut Heap, the object's address)`.  `Heap::with_array(v, |a: &mut ArrayBuf| ..)`
  and `with_string` make one; heap.rs's signatures `impl FnOnce(&mut ArrayBuf) -> R` compile
  as they are (the lifetime is elided), and the closure cannot reach the `Vm` or the heap, as
  today.  `v` must be an Array / a String (a panic otherwise, as today's `unreachable!`).
* The methods are heap.rs's, name for name: `Deref` / `DerefMut` to the slice of `len`
  elements, `IntoIterator` for `&` and `&mut`, `Extend<T>` and `Extend<&T>`, `capacity`,
  `reserve(additional)`, `push`, `pop`, `insert`, `remove`, `truncate`, `clear`, `retain`,
  `split_off`, `drain`, `splice`, `take`, `set`, `dedup_by`, `extend_from_slice`, `resize`.
  **Differences**: `drain(r)` returns a `std::vec::IntoIter<T>` of the removed elements (they
  leave at the call, not when the result is dropped; the two callers `collect` it, array.rs);
  there is no `Default`, `From<Vec<T>>`, `Clone`, `Debug` (those were for `Body`).
* **No embedding** (4.2): the elements are always in a block and `ptr` is always read; a new
  object has its block right behind it (an empty one too), and the collector puts it there
  again.  **Growth** (`Heap::grow`) takes a new block of `max(need, 2 × capacity, 4)` words,
  copies the words in use and leaves the old block to the collector.  It is **not a GC
  point**: it bumps, past the limit if it must (`bump_slow`, which panics only at the end of
  the mapping), and the next `due` is true; under stress it counts as an allocation.  So a
  `with_array` closure may push any number of elements, and what it pushed is current when
  it returns (`buf_growth_and_collections`: the collection count does not move inside).
* **Large** (`LARGE_BYTES`, 4 KiB of payload or more): the block is outside the spaces, on
  the large list, charged to the threshold, marked when its object is copied and freed
  otherwise; an Array that grows past the limit moves to one, and the block it left (large or
  not) goes at the next collection.  `Heap::array_bytes(cap)` / `string_bytes(len)`, the
  argument of `due`, are what is *bumped*: 32 bytes for a large one (otherwise each large
  allocation would collect first).
* **Shrinking**: the length only.  The collector copies the words in use and keeps the block's
  capacity; a large block stays large (todo).
* **Frozen** is the shape word's bit and not the heap's business here: `with_array` does not
  look at it, the callers do, as today (tested: a frozen String through its view).

**The checks for C's STRESS gates** (item 7 of the brief; all selectable in a release build):

| | how | what a stale reference does |
|---|---|---|
| every collection moves every object | always (a copying collector; `Semispaces` trades halves, `FreshRanges` takes a new range); with `GARUBY_GC_STRESS=1` at every allocation (`every_collection_moves_and_poisons`) | — |
| the space left faults | `GARUBY_GC_BACKING=fresh-ranges` (the default of debug and `gc_check` builds), and `init_checks` for the message | SIGSEGV at the use; with the handler "a stale reference 0x.. of collection N", abort (`stale_reference_faults` runs in the release test binary too) |
| the space left is poisoned | **`GARUBY_GC_POISON=1`** (new: `Config::poison`; ignored with `fresh-ranges`) | reads `POISON` (`0xdead_dead_dead_dea4`): no kind (`array` .. are `None`, `kind` panics "a stale reference"), a class id no table has, and as a `Value` neither a reference nor an immediate (`Value::kind` panics).  Best effort: `slots` is empty and `identity` a number |
| range asserts in the accessors | compiled in (`CHECK`: debug or `gc_check`), where the memory cannot fault | a panic "a stale reference", with a backtrace |

For the plain release build of 6.5.6: `GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges`
checks exactly; `GARUBY_GC_POISON=1` is for when the address space or the `mprotect` per
collection is the problem (6.5.5).

**heap.rs's public face against `heap2`** (item 6 of the brief: every `pub` item of heap.rs and
every `heap.` call outside it, `grep` at d9919d5):

| heap.rs | `heap2` | at the switch |
|---|---|---|
| `Heap::new()` (reads the environment) | `Heap::new(Config)`, `Config::from_env` | 6.5.4 |
| `class`, `set_class`, `shape`, `set_shape`, `kind`, `is_a` | the same | `shape` has three bits now; `Kind` has three more variants (`Elems`, `Bytes`, `Slots`: blocks, never an object's) |
| `identity -> u64` | `identity -> Identity` (`u32`) | the callers widen (6.4.4) |
| `slots`, `slots_mut`, `copy_slots` | the same, for every kind | a plain object's are as many as its capacity |
| `push_slot(v, x)`, `remove_slot(v, i)` | `push_slot(v, i, x) -> bool`, `remove_slot(v, i, n)` | shape.rs has `i` and `n` (6.4.1) |
| `array`, `array_mut`, `with_array`, `string`, `string_mut`, `with_string` | the same | `ArrayBuf` / `StrBuf` have a lifetime |
| `env_parent`, `set_env_parent`, `env_vars`, `env_vars_mut` | the same | |
| `float`, `range`, `fiber`, `proc`, `proc_mut`, `method`, `binding`, `binding_mut` | the same | the three `*Data` types are `heap2`'s |
| `external::<T>`, `external_mut::<T>` | the same | |
| `find_of_class`, `len`, `is_empty` | the same (`len` walks the space) | |
| `charge`, `stats`, `stressed`, `request_collection` | the same | |
| `due()` | `due(bytes)` with `Heap::object_bytes(cap)`, `array_bytes(n)`, `string_bytes(n)`, `env_bytes(n)`, `inline_bytes::<T>()`, `FLOAT_BYTES`, `RANGE_BYTES`, `FIBER_BYTES`, `EXTERNAL_BYTES` | 6.5.3 (2) |
| `place(Object)`, `Object::plain` .. `Object::fiber`, `External::object` | `new_object(class, shape, cap)`, `new_string(class, &bytes)`, `new_array(class, &elems)`, `new_float(class, d)`, `new_range`, `new_env(class, parent, n)`, `new_proc(class, &data)`, `new_method`, `new_binding`, `new_fiber`, `new_external(class, Box<T>)`; `array_dup`, `string_dup` | none of them collects |
| `get`, `get_mut`, `Body`, `Object` | none | commit B removes the uses |
| `start`, `finish`, `Collector::{forward, drain, reached, class_marks}` | the same | |
| `Collector::copied() -> &[Object]`, `Object::class()`, `class_refs()` | `Collector::each_copied(pos, f)`, `class(v)`, `class_refs(v)` | sclass_gc.rs |
| `Collector::forward_fields(&mut Object)` | none | pending roots (below) |
| `GcStats`, `Kind`, `External`, `ClassRefs`, `ArrayBuf`, `StrBuf`, `Buf`, `ProcData`, `BindingData`, `MethodData` | the same names | |
| `Place`, `Jump`, `ExceptionData` | none: data.rs uses `crate::heap::`'s | below |

**Left for B and C** (not in A, because they touch what A may not):

1. `Place`, `Jump`, `ExceptionData` are still defined in heap.rs: C moves the three
   definitions to `heap/data.rs` as they are (not layout dependent) and fixes two `use`s in
   `heap2` (data.rs, gc.rs) and `heap2/tests.rs`.
2. The pending roots of an allocation (6.5.3 (2)): the trait and `Vm::alloc` / `collect` on
   `due(bytes)`; `Vm`'s typed constructors on the `new_*` above (`new_exception`: allocate,
   then `Shapes::set`, 6.4.1 (6)).
3. shape.rs: `Shapes::index`, `next`, `names`, `len` must mask `SHAPE_SIDE` too, and the assert
   becomes "a shape id is below `SHAPE_SIDE`" (today below `SHAPE_EXT`); `Shapes::set` /
   `remove` pass `i` and `n`; `set_new` goes.
4. The callers of `push_slot` act on its result (`note_slots`); `Vm::collect` drains
   `take_slot_hints` (6.4.2).
5. main.rs: `Config::from_env`, `init_checks`, the banner, `stats_line` (6.5.4); the Makefile
   and tests/run.rs if a STRESS run should poison.
6. Optional, with numbers: dropping the `TypeId` check of `external::<T>` now that the five
   payload types are named in data.rs (two loads and compares per Hash access).

**What C's worker should know:**

* Every non-plain object's shape has `SHAPE_SIDE` from its allocation: `heap.shape(v) == S`
  with a cached `S` is false for them, which is the point, and code that *computes* with a
  shape must mask `SHAPE_FROZEN | SHAPE_EXT | SHAPE_SIDE` (6.5.5).
* `heap2`'s constructors take a slice or a reference and copy it into the object: build the
  data from registers / pending roots **after** the `due` test and the collection.
* A `&ProcData` from `heap.proc(v)` borrows the heap as heap.rs's did; `*heap.proc(v)?` copies
  it out (`Vm::proc_data`).
* `Heap` is `repr(C)` with `top`, `limit` first, as before; its other fields moved.
* The tests' own rooting mistakes while this was written were caught by the range assert
  ("a stale reference", "a stale root") at once, under stress 1: that is the mode to develop
  C in (`cargo test` in a debug build is `FreshRanges`: a fault without a backtrace;
  `GARUBY_GC_BACKING=semispaces` gives the panic, 6.5.3 (1)).

**Measured** (`instructions:u`, the release test binary, `HEAP2_N`, count at n minus count
at 0, 3 runs each, all equal to the digits shown):

| workload | before (d9919d5) | after | |
|---|---:|---:|---|
| churn, 8M Arrays of 3 | 39.00 per Array | **39.00** | gate: not worse.  40.00 between the side table and the block header's change |
| trees, 64 × depth 14 | 132.53 per node | 136.29 | no gate.  +3.8: the test's `check` and `new_node` call `slots`, which can now reach the side table, so the heap is a live argument there (one more saved register and a move per call); the collector's path is the same.  The interpreter's ivar ops will not go through `slots` (commit D) |

**Tests**: `cargo test -p garuby --lib heap2::`: 27 passed, 4 ignored (the two fault
children, the two perf drivers), debug and release.  New: `side_table`,
`side_table_in_a_weak_pass`, `slots_by_index_of_a_plain_object`, `method_binding_fiber`,
`the_vm_payloads_and_class_refs`, `buf_methods_as_a_vec` and `buf_methods_under_stress`
(every method of `Buf<Value>` and `Buf<u8>` against the same call on a `Vec`, 4,000 steps
with collections in between, past the large limit and back), `buf_growth_and_collections`,
`every_collection_moves_and_poisons`.  Not tested: `External` of `RegexpData` and
`MatchDataData` with a payload (their fields are private to regexp_stub.rs; the impls are
two lines each).

**Miri** (nightly 2026-12-21, `cargo +nightly miri test -p garuby --lib heap2::` on a copy of
de94146, 4 GiB and 55 minutes allowed): **27 passed, 0 failed, 4 ignored, no Undefined
Behavior**, 1,429 s (load average 20 to 45 meanwhile; 6.3's 18 tests took 729 s).  It covers
`identity(&self)` (6.6, question 5).  Integer-to-pointer warnings at 8 places: the 6 of 6.3
and `inline_ref` / `inline_mut`.  Under Miri `buf_methods_*` run 600 steps for Arrays and 150
for Strings (past the large limit and back by step 506 and 76), and
`buf_growth_and_collections` 280 rounds with a collection every 16 allocations.  The run
before (f675044) had one failure, of the test and not of the heap: `method_binding_fiber`
compared the stored function pointer with the function taken again, and Miri gives a function
another address each time it is made a pointer; the test now compares with the pointer it
stored.  The log: `~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/heap-4/heap4-a-miri.txt`.

### 6.8 Commit B as built (heap4-b, 2026-12-22): first round

Today's heap behind the accessors; no change of behavior.  **Done**: items 1, 2 and 4 of the
worker's brief (the replacement, the pending roots, the counts).  **Not done: item 3, the
checklist for C** (every place in `jit/` and in the VM's Rust tables that holds a reference
or assumes its bits, with what a moving heap of addresses needs there); what was seen on the
way is at the end and is not that list.

**The grep** (`grep -rn 'Body::\|heap\.get\|heap_body\|Object::'` in `crates/garuby/src`
outside heap.rs and `heap2/`, without `EnsureBody`): 65 lines at d763843 (vm.rs 46, jit/rt.rs
17, shape.rs 2) → **0**.  No op kept `heap.get`.  `Object` (now in a private module of
heap.rs) and `Body` cannot be named in another file; `Vm::alloc`, `Vm::heap_body`,
`Shapes::set_new`, `Collector::copied` and `forward_fields` are gone.

**heap.rs's face after B, against `heap2`** (what C still has to change at a call):

| heap.rs | `heap2` | C |
|---|---|---|
| `push_slot(v, i, x) -> bool` (always false), `remove_slot(v, i, n)`, `array_push(v, x)` | the same | nothing; the two callers of `push_slot` call `note_slots` on true already |
| `Identity = u64` | `u32` | nothing: the callers widen it (`as u64` at 7 places, `as i128` in builtins.rs:548) |
| `Collector::each_copied(from, f) -> Pos`, `class(v)`, `class_refs(v)` | the same | nothing (sclass_gc.rs uses only these) |
| **`push_slot_to(v, i, x, shape) -> bool`** | none | add it to `heap2` (`push_slot` then `set_shape`), or write the two calls in `other_op`'s `SetInstanceVariable`; D rewrites that op anyway |
| `due()` | `due(bytes)` | each typed constructor of vm.rs |
| `new_object(class)` | `new_object(class, shape, cap)` | `Vm::new_object` (the hint, 6.4.2) |
| `new_string(class, Vec<u8>)`, `new_array(class, Vec<Value>)` | `(class, &[..])` | `&bytes`, `&elems` |
| `new_proc(class, ProcData)`, `new_method`, `new_binding` | `(class, &data)` | `&data` |
| `new_external::<T>(class, T)` | `(class, Box<T>)` | `Box::new(payload)` |
| `new_float`, `new_range`, `new_env(class, parent, n)`, `new_fiber` | the same | nothing |
| `heap::Pending` (below) | none | move the trait and its impls to `heap/` (they name no `Object`); `External` loses its `Pending + InBody` supertraits (`heap2`'s has `trace`), so `Vm::new_external` asks for `T: External + Pending` or `Pending` is implemented once for `T: External` |

**Pending roots** (6.5.3 (2)).  `heap::Pending` is `trace(&mut self, f: &mut dyn FnMut(&mut
Value))` (the signature of `heap2`'s `External::trace`) and `class_refs(&self) ->
ClassRefs<'_>` (`None` by default).  Implemented for `()`, `Value`, `[Value; N]`,
`Vec<Value>`, a pair, `ProcData`, `BindingData`, `MethodData` and the five payloads.  A typed
constructor of vm.rs is now

    if self.heap.due() { self.collect(class, &mut pending); }
    self.heap.new_*(class, pending..)

`Vm::collect(class, &mut dyn Pending)` and `collect_heap` forward `pending.trace(..)` where
they forwarded the object's fields, and `trace_weak` marks `class` and
`pending.class_refs()` as it marked the pending object's.  What each hands over: nothing
(`new_object`, `new_string_of`, `new_float_object`, `new_fiber`), the elements
(`new_array_of`), `[b, e]` (`new_range`), the parent (`new_env`), the data (`new_proc`,
`new_method`, `new_binding`, `new_external`), and `(data, the ivars' values)` for
`new_exception`, which sets the instance variables with `Shapes::set` **after** the
allocation (6.4.1 (6); no GC point between, and the hint is not recorded, as before).
`NewEnv` and `NewLambda` call `new_env` / `new_proc`; they still hand the parent / the data
over instead of reading registers after the `due` test (6.5.3's last sentence): that is C's
choice, the result is the same.

**What the accessors cost, and what was done for it** (the gate is ±0.3 % a benchmark; a
difference of one instruction on a hit path is visible):

* The cached ivar transition (`other_op`'s `SetInstanceVariable`): `set_shape` and `push_slot`
  as two calls reload the object between them, about 13 instructions a transition (binary_trees
  +0.87 %, 82M over its 6.2M transitions; with the old lines put back the count was the
  base's).  Hence `push_slot_to`, and `IvarCache::index` (the slot of
  the name in `next`, which `push_slot` wants and `heap2` needs; filled by `set_ivar_miss`,
  which had it).
* `push_slot` is `inline(always)` (out of line: binary_trees +1.2 %).
* `opt_ltlt` / `jit_ltlt`: `heap.array(r).is_some()` then `array_push` (`jit_ltlt` is 81
  instructions long as before; with `with_array` and a closure 92, with `is_a(r,
  Kind::Array)` 91: it goes through `kind`'s whole match).
* `jit_attr_get` / `jit_attr_set` read `class`, `shape` (and `slots` in the reader) into
  locals before the cache's tests.  Written in the order of the tests, the compiler keeps the
  table's base and the scaled index apart and adds them once more on the hit path (39 → 40
  and 41 → 42 instructions; nbody `--jit` +0.94 %, which makes about 30M `attr` calls a run by
  `perf record`'s share of the two helpers).
* **Left as it is**: `jit_aref`'s hit path is 37 instructions, was 36 (the same extra `add`;
  four ways of writing the two reads gave 37).  `jit_getlocal` / `jit_setlocal` are 2
  shorter (44 → 42, 45 → 43), `jit_size` half as long (331 → 156 instructions in all: one
  shared `Vm::size_of_kind`, by class then kind).
* Allocation is cheaper since the second commit (alloc_small −1.2 %, binary_trees −0.6 %).
  Taken to be the `Object` that is no longer built by the caller and moved through `alloc`;
  the code generated was not looked at.

**Instruction counts** (`instructions:u`, min of 3, this machine; before = d763843 built in
a scratch copy, after = 17f422c, which is a3fb9e8 merged with master b1a94bc; the raw output:
`~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/heap-4/heap4-b-bench.txt`):

| bench | before | after | | `--jit` before | after | |
|---|---:|---:|---:|---:|---:|---:|
| fib | 10,095,802,599 | 10,095,802,418 | -0.000 % | 1,228,532,369 | 1,228,530,335 | -0.000 % |
| tak | 33,153,825,516 | 33,153,826,772 | +0.000 % | 4,459,632,019 | 4,459,634,421 | +0.000 % |
| loop | 5,717,758,111 | 5,717,757,894 | -0.000 % | 5,718,441,324 | 5,718,441,450 | +0.000 % |
| gcd | 7,041,545,994 | 7,041,546,190 | +0.000 % | 2,204,547,485 | 2,204,547,929 | +0.000 % |
| optcarrot | 47,818,170,532 | 47,860,541,017 | +0.089 % | 32,004,878,145 | 32,042,530,418 | +0.118 % |
| nbody | 14,982,668,795 | 14,988,868,632 | +0.041 % | 5,554,585,733 | 5,559,631,936 | +0.091 % |
| mandelbrot | 6,915,973,202 | 6,915,556,287 | -0.006 % | 1,827,017,316 | 1,826,601,167 | -0.023 % |
| binary_trees | 9,403,491,114 | 9,346,672,228 | -0.604 % | 8,377,475,053 | 8,320,658,946 | -0.678 % |
| alloc_small | 20,057,048,232 | 19,817,227,892 | -1.196 % | 19,869,775,634 | 19,615,437,349 | -1.280 % |
| blocks | 3,690,619,195 | 3,689,584,734 | -0.028 % | 2,741,886,065 | 2,728,825,619 | -0.476 % |
| yield | 5,817,772,507 | 5,817,652,557 | -0.002 % | 1,822,484,706 | 1,822,358,596 | -0.007 % |
| `p 1` | 17,658,586 | 17,658,474 | -112 | 18,352,407 | 18,353,176 | +769 |
| fib, a call | 337.50 | 337.50 | | 40.50 | 40.50 | |

fib, a call: (fib(30) − fib(20)) / 2,670,646 calls.  Outside ±0.3 % are only numbers that
went down: binary_trees and alloc_small (above), and blocks with `--jit` (taken to be
`jit_getlocal` / `jit_setlocal`, 2 instructions shorter each; not measured apart).

**Seen on the way, for item 3** (not complete, not checked line by line):

* Machine code tests only the bits of immediates (Fixnum bit 0, flonum `(v - 2) & 3`, nil /
  false by `v & !NIL`; jit/lower.rs) and asks `enter::jit_class` for a class; build.rs makes a
  constant only of a literal that is not a reference (`Insn::Lit(d, v) if !v.is_object()`,
  build.rs:208, 270, 388): **those three `is_object` become `is_ref`** in C.
* jit/rt.rs's helpers test `is_object()` before every accessor (8 places, and `jit_learn`'s at
  rt.rs:1016): the same rename.
* `Layout::b_self` / `b_env` are offsets into `Ctx::blocks` (`BlockRef`), which the collector
  forwards; machine code reads them again after a call.
* The Rust tables that hold a `Value` and are forwarded today: `Ctx::forward_roots`
  (vm.rs:617: `regs[..sp]`, `roots`, `errinfo`, `last_match`, `blocks`), `collect_heap`
  (class constants, globals, `bmethods`, class ivars / cvars, `main`, the pending roots),
  `Fibers` (`xfer`, each fiber's `obj`, `block` and context).  Dropped at a collection: the
  constant caches when one holds an object (`const_cache_objects`).
* To check in C, not looked at here: `RubyError::obj` / `extra` / `jump.value` and
  `Vm::jit_err` (an exception in flight is a Rust value), `Vm::scratch`, `Ctx::walking`
  (identities, not references), `RHash`'s `default` / `default_proc`, the send caches
  (`Cache`, `SendCache`: whether a `Method` in them can hold a reference), `jit.exits` /
  `exit_moves` / `Desc` / the cells.

### 6.9 Commit C: the checklist (heap4-c, 2026-12-22)

Every place that holds a reference in Rust across a GC point, or assumes the bits of one, at
1867449 (grep `Value` in struct fields, statics and thread-locals of `crates/garuby/src` and
`crates/jissan/src`; `is_object`; `.raw()`; `identity(`).  One line each: **forwarded** (the
collector rewrites it), **dropped** (thrown away at a collection), **none** (holds no
reference), **window** (a Rust value that no GC point may cross; what keeps that true), or
**changed** in C.  The heap moves every live object at every collection, so a place that is
in none of these classes is a bug that a release build does not show; the dynamic check is
6.5.3 (1) (`GARUBY_GC_STRESS=1` with `GARUBY_GC_BACKING=fresh-ranges`).

**Roots and tables of the VM**

| place | | |
|---|---|---|
| `Ctx::regs[..sp]`, `roots`, `errinfo`, `last_match`, `blocks[].self_v` / `.env` (`BlockRef`) | forwarded | the running context in `collect_heap`, the others in `Ctx::forward_roots` (from `Fibers::trace` / `trace_weak`) |
| `Ctx::regs[sp..]` | none | not roots; an op writes a register before it reads it, and `sp` covers the frame |
| `Ctx::regs_base: *const Value`, `frames_base` | none | addresses of the `Vec`s (not of the heap), which machine code holds |
| `Ctx::walking` (`inspect` / `==` / `hash` recursion guards) | none | identities (`Heap::identity`) and raw bits of immediates, not references (builtins.rs `oid`) |
| `Frame` (base, pc, dst, blk, home, flags ..) | none | indices and serials |
| `Vm::main`, `globals`, `bmethods` | forwarded | `collect_heap`; `bmethods` of a class being swept are weak (sclass_gc.rs) |
| `Class::constants` (`ConstTable::map`), `ivars`, `cvars` | forwarded | `collect_heap`; weak for a singleton class being swept |
| `Class::slots_hint`, `alloc`, `Vm::methods` (`Method`), `visibility`, `crefs` .. | none | `Method::Proc` is an index into `bmethods`; no variant holds a `Value` |
| `Vm::caches` (`Cache`), `send_cache` (`SendCache`) | none | class, serial, `Method` |
| `Vm::ivcs` (`IvarCache`) | none | shapes and indices.  A shape may carry `SHAPE_EXT` (the object's bits are compared as they are; the collector clears `EXT`, which is a miss) |
| `Vm::const_caches` (`ConstCache::value`) | dropped | `const_cache_objects` → `const_changed()` in `Vm::collect` |
| `Vm::scratch` | window | filled and emptied inside one op (`other_op`'s splat), no allocation between; holds stale words afterwards that nothing reads (`clear` before use) |
| `Vm::jit_err`, `RubyError::obj` / `extra` / `jump.value` | window | an exception in flight is a Rust value from the raise to `unwind`'s handler or `exception_value`; nothing allocates while it passes (`fill_backtrace` makes Rust data).  A builtin that catches an `Err`, allocates and passes it on must root `exception_obj()` (the same rule as before; the stress run is the check) |
| `Fibers::xfer`, `Fiber::obj`, `Fiber::block`, each fiber's `Ctx` | forwarded | `Fibers::trace`; a suspended fiber's native stack holds no reference (docs/frames.md 8.3) |
| `RHash::entries` (key, value), `default`, `default_proc` | forwarded | `RHash::each_value_mut` (`External::trace`); the stored hash is of the identity or the contents, never of the address |
| `ExceptionData::jump.value` | forwarded | `External::trace` |
| `ProcData`, `BindingData`, `MethodData` (`self_v`, `env`, `outer` / `blk`, `recv`) | forwarded | the first words of the in-line object (`Kind::inline_values`) |
| instance variables of objects that are not plain (`Heap::side`) | forwarded | `Collector::trace_side`, rekeyed by the new address in `finish` |
| symbols (`intern`), `Shapes`, `CompileState`, `eval_cache`, `Code` (`Op::Lit`'s `V`) | none | the compiler has no heap: a literal is an immediate (a String or Float literal is an op that allocates) |
| thread-locals and statics (vm.rs `NAMING`, `CONST_SERIAL`; regexp_stub.rs `STEPS`, `CACHE`; require.rs; builtins.rs `REPORT_ON_EXCEPTION`; fiber_os.rs) | none | no `Value` |
| `Rng`, `MathState`, `StringScope`, `attr_locs`, `const_places` | none | no `Value` |
| array.rs `Plain { path, out }` (`flatten_plain`) | window | takes `&Vm`: cannot allocate |

**Keyed by a `Value`, compared or hashed**

| place | | |
|---|---|---|
| a `HashMap` / `HashSet` keyed by `Value` | none | there is none (grep) |
| `v == w` of two references | — | identity, of two current references (as before: the old handle held the GC count) |
| `key_hash`, `identity_hash` (hash.rs), `proc.rs` `key`, `oid` (builtins.rs) | — | `Heap::identity` for a reference, `raw()` only after `!is_object()` |
| `object_id` (builtins.rs) | changed | `8 * identity`; the numbers differ from before (objects get one when asked) |
| `raw()` in hash.rs (keyword names) | none | Symbols |

**The bits of a reference**

| place | | |
|---|---|---|
| `Value::is_object`, `kind()`, `Kind::Object(u32)`, `Value::object`, `object_parts`, `TAG_OBJECT` | changed | `is_object` is `is_ref`'s test; `Kind::Object` has no payload and is tested right after Fixnum; the constructors are gone (`from_addr`, in `heap/` only) |
| `is_object()` callers (vm.rs 17, jit/rt.rs 9, builtins.rs 5, hash.rs 3, jit/build.rs 3, array.rs 2, float.rs 1, proc.rs 1) | — | all mean "a heap object": nothing to change |
| `EXC` 0x44, `CONT` 0x54, `UNDEF` 0x34 and the other immediates | none | low bits 100, 1 or 10: never a reference; `false` stays 0 |
| `POISON` | none | low bits 100: `kind()` reaches its `unreachable!` |

**JIT**

| place | | |
|---|---|---|
| machine code's constants (`Kassan::Const`, build.rs's three `Insn::Lit(d, v) if !v.is_object()`) | none | a literal that is a reference is never a constant (and no `Lit` is one: above) |
| machine registers and the native frame across a call | window | docs/jit.md 3.1: every live value is in its VM register before a call and read again after (5.1); `saved` words at a side exit are copied to registers with no allocation between (`jit_exit`, `exit_buf`) |
| `Jit::exits`, `exit_moves`, `entries`, `Desc`, `Layout`, `Cells`, `Recv` (the profile), patch points | none | pcs, register numbers, classes, shapes, offsets into `Ctx` (`b_self` / `b_env` are `BlockRef` fields, which are forwarded and read again) |
| the helpers of jit/rt.rs and jit/enter.rs (`jit_aref`, `jit_getlocal`, `jit_attr_get` ..) | window | they take words from machine code (`Value::from_raw`), read through the accessors and return before any allocation, or call into the VM's ops, which follow the VM's rule |
| jit/lower.rs truthiness (`v & !NIL`), `flag * TRUE`, Fixnum / flonum tags | none | immediates only |
| `crates/jissan` | none | no `Value` |

**Changed in C besides the encoding** (each a line of 6.8's table): the constructors on
`due(bytes)`; `Vm::collect` drains `take_slot_hints`; `Shapes` masks `FROZEN | SHAPE_EXT |
SHAPE_SIDE`; `Heap::push_slot_to`; main.rs (`Config::from_env`, `init_checks`, the banner,
`stats_line`); `Place`, `Jump`, `ExceptionData`, `Pending` in `heap2/data.rs`.

jit-3b's merges after 1867449 are checked against this list when they are merged (6.10).

### 6.10 Commit C (and D) as built (heap4-c, 2026-12-22)

Commits, on 1867449 and then merged with master 52390b9 (jit-3b's OSR): the checklist (6.9), **C** the switch, the
rooting fixes that STRESS with fresh ranges found, **D** the fast paths.  E (rename `heap2` → `heap`) and F (the
rewrite of docs/gc.md, design.md) are not done.

**C, what changed.**  `Vm::heap` is `heap2::Heap`; heap.rs is deleted (`Place` / `Jump` / `ExceptionData` and the
`Pending` trait moved to heap2/data.rs).  A reference is the object's address: `Value::is_object` is
`v & 7 == 0 && v != 0`, `Kind::Object` has no payload and is tested right after Fixnum, `TAG_OBJECT` /
`Value::object` / `object_parts` are gone.  shape.rs masks `FROZEN | SHAPE_EXT | SHAPE_SIDE` (`shape::BITS`) out of
a shape word before it indexes the tree.  The typed constructors ask `heap.due(bytes)` first and collect with the
values they were handed as pending roots; `new_external` boxes the payload before the collection, so the payload is
traced as a pending root too.  `Vm::collect` drains `take_slot_hints` into `note_slots` (by the real class, not a
singleton class).  main.rs reads `Config::from_env` before the VM's thread starts (a value that does not parse:
message and exit 1), calls `init_checks`, and prints the STRESS banner unless `GARUBY_GC_QUIET`.  `object_id`s are
the header's identity word (numbers differ from before).

**Slots out of line.**  An object that gets more ivars than it was born with moves its slots to a block
(`SHAPE_EXT`).  Measured on nbody at first: +15 %, because the first instance of a class stayed out of line as long
as no collection ran and every site that saw it and its in-line siblings missed.  Now `Vm::slots_went_out` notes the
class's number of slots (the next instances are born with room) and calls `Heap::request_tidy`, which makes the
next allocation collect unless less than a quarter of the live size was allocated since the last collection (a limit
against one collection per object); the collector puts the slots back in line.  A cache for an object whose slots
are not in line (or that is not plain) carries `SLOW_SLOT` (bit 31; in the 16-bit form of a send cache, the sign
bit) and is served through `Heap::slots` in `other_op` / `ivar_hit_slow`, not in `run_body`.

**D, the fast paths** (4.5).  `Heap::slot` / `set_slot` (ivar hit: compare of the shape word, load at
`OFF_SLOTS + 8 i`), `env_outer` / `env_var` / `set_env_var` (GetLocal / SetLocal), `elems` / `elems_mut` (after
`class == ARRAY`), used by `run_body`, `send_op_other`'s attr hits, and the JIT's helpers in jit/rt.rs.  They test
nothing in a release build and assert in a checking build; what the caller must have compared is docs/unsafe.md
4.1, 7.  No machine code reads the heap in line (stage 4).  Two findings on the way:
- a `#[cold]` call inside `run_body` for the slow hit cost loop +0.87 % (hot variables went to the stack): the slow
  hit is in `other_op`;
- LLVM merged the two tests of `is_object` in `send_op` into six flag instructions; giving each test its own target
  (`send_op_full` / a cold `send_op_false`) keeps four (callgrind: fib −1 instruction per call there).

**Rooting leaks found** (step 3 of the brief).  crates/garuby/tests/rb (its .rb files, 380 at the end) under `GARUBY_GC_STRESS=1
GARUBY_GC_BACKING=fresh-ranges`, interpreter and `GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1`: 0 files fault (the build of
C, and the final tree).  The whole rubyharness under the same (`make test STRESS=1 INTERP="env GARUBY_GC_BACKING=fresh-ranges …"`)
on the build of C: WHOLE_CRASH 31.  All were builtins that kept a reference in a Rust variable across a call into
Ruby.  They are older than the switch: the old heap moved objects too, and in a release build a stale handle read
whichever object had its index after the collection (a wrong answer or a panic of a safe `Vec`, never a fault; only
a checking build compared the GC count, and the whole suite was not run with one).  Commit b9d271f's message says
"the handles of the old heap hid it", which is this:
- random.rs: Array#sample / shuffle / shuffle! kept the receiver and the `random:` object across the object's
  `rand` (`Src::Obj(Value)` is now `Src::Reg(i)` / `Src::Root(i)`, read at each use);
- array.rs: Array#min / max (`ary_best` stored the unrooted `v` as the best after `<=>`, and read `best` after the
  block), `pair_cmp` (Enumerable#minmax; the pair and the block's result across the calls), `nb_cmp` (min(n) / max(n)
  with a block), Range#min / max (the ends across `<=>`);
- float.rs `negative_pow`: the real part across the allocation of the imaginary part;
- vm.rs `check_special_global`: `$0 =` / `$. =` kept the value across `to_str` / `to_int`.
After the fixes the 31 files run to the end under the checking build.  To find the places, a checking build now
panics with the builtin's name when a builtin returns a stale reference (`Vm::invoke`), and `Vm::check_roots` names
the frame and register (or `roots[i]`) that holds one before each collection (the collector only says "a stale
root").  Semispaces cannot catch a reference that is two collections old (its address is in the space in use again):
fresh ranges can.

**Tests added**: heap2/tests.rs `faults_on_a_fiber_stack` (6.5.5): a stale reference followed on a Fiber's stack
dies with the handler's message ("of collection 0 (now 1)"), and running into the stack's guard page dies of
SIGSEGV without that message.

**Instruction counts** (`instructions:u`, min of 3, bench.sh of gates/jit-3; before = master 3d8356d, after = the
tree merged with it, 7484523.  The first merged tree, 7977957 against master 52390b9, had the same counts without
the JIT; both rounds are in gates/heap-4/heap4-c-bench.txt):

| bench | no JIT before | no JIT after | `GARUBY_JIT=1` before | `GARUBY_JIT=1` after |
|---|---:|---:|---:|---:|
| fib | 10,095,809,590 | 9,916,640,710 | 1,228,526,008 | 1,228,516,597 |
| tak | 33,153,833,504 | 32,558,576,385 | 4,459,625,048 | 4,459,620,249 |
| loop | 5,717,764,196 | 5,717,760,389 | 568,743,115 | 568,736,662 |
| gcd | 7,041,552,529 | 7,023,550,150 | 789,415,174 | 789,408,941 |
| optcarrot | 47,853,060,509 | 45,337,649,487 | 29,553,782,838 | 26,483,586,977 |
| nbody | 14,984,875,925 | 14,240,678,236 | 4,981,968,626 | 4,697,135,626 |
| mandelbrot | 6,915,458,070 | 6,911,388,847 | 1,791,047,179 | 1,786,707,919 |
| binary_trees | 9,334,048,106 | 7,135,766,714 | 7,385,385,455 | 5,104,966,239 |
| alloc_small | 19,797,210,097 | 12,068,268,651 | 19,406,155,194 | 11,573,198,968 |
| blocks | 3,689,351,934 | 3,389,118,300 | 2,692,494,373 | 2,346,362,941 |
| yield | 5,817,639,839 | 5,482,081,135 | 1,717,639,380 | 1,322,002,636 |

No bench is above its count before.  alloc_small meets its target (≤ 15G).  **binary_trees misses its target**
(≤ 7G) by 1.9 %: what is left is the call path of `Class#new`, not the heap (callgrind: `send_slow` about 10 %,
`invoke` 9 %, `other_op` 9 %, `class_new` 5 %, `send_kw` 5 %; the collector's `drain` 1.4 %) — docs/todo.md.
`p 1`: 17,664,202 → 17,659,362.  fib per call ((fib(30) − fib(20)) / 2,670,646): 337.5 → 331.5.  Optcarrot's
checksum is 59662.

**unsafe**: `grep -rn unsafe crates/*/src | wc -l` 101 → 102 (a comment line; no new `unsafe` block.  The unchecked
accessors of D are a new rule that callers keep, docs/unsafe.md 4.1, 7).

**Checks run on the first merged tree** (7977957 = master 52390b9 merged; raw output in
`~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/heap-4/heap4-c-*.txt`):

| check | result |
|---|---|
| `cargo build --release`, `cargo test --release` | warnings 0; lib 43 passed / 5 ignored, run.rs 24 passed |
| `cargo test` (debug: fresh ranges by default) | lib 43 passed / 5 ignored, run.rs 24 passed (2,018 s) |
| `make test` | PASS 422,067, FAIL 477,407, CRASH 0, WHOLE_CRASH 0, TIMEOUT 2: the same five numbers as jit-3b's run of its tree on the same day's suite (422,067 / 477,407 / 0 / 0 / 2) |
| `make test STRESS=1` with `GARUBY_GC_BACKING=fresh-ranges` | PASS 417,564, FAIL 476,981, CRASH 0, WHOLE_CRASH 0 (the build of C: 31), TIMEOUT 4 |
| `make test JIT=1 STRESS=1` | PASS 417,594, FAIL 476,974, CRASH 0, WHOLE_CRASH 0, TIMEOUT 2 |
| Miri, `cargo +nightly miri test -p garuby --lib heap2::` | 28 passed, 5 ignored, no undefined behavior (1,033 s) |
| STRESS is on | tests/rb/fiber_builtin.rb: 0 collections without, 21,137 with `GARUBY_GC_STRESS=1` |

Not compared on the same suite: the two STRESS runs (rubyharness grew since the last ones: heap-3's STRESS run had
PASS 415,567 and TIMEOUT 1, jit-3's `JIT=1 STRESS=1` PASS 416,647, WHOLE_CRASH 1 and TIMEOUT 1; that WHOLE_CRASH,
cov_implconv349_1202.rb at random.rs:523, is one of the leaks fixed here).  The TIMEOUTs past the known
bf25_invalid_retry_1218.rb are const_owner_weak_1120.rb, cov_comb304_1201.rb and inspect_addr_order_1206.rb (the first
and the last only with fresh ranges, cov_comb304 also in `JIT=1 STRESS=1`).  Timed alone under STRESS on the loaded
machine (load about 30, a limit of 100 s; master / this tree / this tree with fresh ranges):
const_owner_weak 90 s / 65 s / over the limit (201,921 collections), cov_comb304 over the limit in all three,
inspect_addr_order over / 62 s (200,066 collections) / over.  Fresh ranges cost two system calls per collection.
They are slow under STRESS before and after, not hangs; they are not added to the skip list.

**Checks run on the final tree** (7484523 = master 3d8356d merged, jit3b-builtin and the passes over KASSAN;
`heap2/` is the same as in 7977957): `cargo build --release` warnings 0; `cargo test --release` lib 50 passed / 5
ignored, run.rs 25 passed; `make test` PASS 421,831, FAIL 477,692, CRASH 0, WHOLE_CRASH 0, TIMEOUT 2 (jit-3b's run
of its tree within the hour: 421,797 / 477,677 / 0 / 0 / 2); `make test JIT=1 STRESS=1` PASS 418,026, FAIL 477,430,
CRASH 0, WHOLE_CRASH 0, TIMEOUT 1 (jit-3b's: 416,485 / 476,067 / 0 / 1 / 2); crates/garuby/tests/rb (380 files)
under `GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges`, interpreter and `GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1`: no
file faults or panics.  Not run again on the final tree: the whole `make test STRESS=1` with fresh ranges, `cargo
test` in a debug build, Miri.  `p 1` and fib per call above are of the first merged tree.

**After the last merge** (master 180866e, the passes over KASSAN on by default again; it arrived while the checks
above ran): `cargo build --release` warnings 0, `cargo test --release` lib 50 passed / 5 ignored, run.rs 25 passed,
and crates/garuby/tests/rb under STRESS with fresh ranges (interpreter and JIT) with no fault.  The three `make
test` and the instruction counts were not run again on it (the counts with the JIT change with the passes).

### 6.11 Commits E and F, and the audit of the rooting rule (heap4-e, 2026-12-23)

On 9f6b3d1, merged with master cba87fb (docs only since 9f6b3d1 under `crates/`: none).

**The audit** (the first task, before E): docs/gc.md "The audit of the rule" has the method,
the 7 places fixed, and the lists of what was read and what was not.  New for it:
`GARUBY_GC_STRESS_CALLS=1` (a checking build collects before every call from Rust code:
`Vm::call_kw`, `Vm::invoke_block`; `Config::stress_calls`, constant false in a release build
through `CHECK`), and `tools/gc_audit.rb` (a reading list).  6.10 named the shape "a builtin
reads its argument for the error message after the conversion": 4 of the 7 are that shape.

**E.**  `crates/garuby/src/heap2/` is `crates/garuby/src/heap/`; `crate::heap::`.  This memo
keeps `heap2` for the module in the sections written before (6.1 to 6.10), as docs/unsafe.md's
records do.

**F.**  docs/gc.md: "Fibers" and "Singleton classes" read against the code and noted at their
heads (one stale name, `Moved`); "Validation" has the check at calls.  docs/unsafe.md 1 and 4:
"not wired in" is gone, main.rs's lines are today's.  design.md 7.1 says what was built.

**Checked** (heap4-e's gate; the commands are in section 9):

| what | result |
|---|---|
| `cargo build --release`, `cargo test --release` | no warning; 50 + 25 passed, 0 failed (5 ignored) |
| `cargo test` (debug) | 50 + 25 passed, 0 failed (run.rs 2,139 s) |
| tests/rb (381 files), `GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges`, release | 0 differ; with `GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1`: 0 differ |
| tests/rb (380), the same with `GARUBY_GC_STRESS_CALLS=1`, `gc_check` build, before the fixes | 1 faults (`to_h_block.rb`) |
| rubyharness, the whole of `t/`, `gc_check` build, STRESS + STRESS_CALLS + fresh ranges, after the fixes | CRASH 0, WCRASH 0, TIMEOUT 19 (120 s) |
| Miri, `cargo +nightly miri test -p garuby --lib heap::` (a copy of a4c0fe3) | 28 passed, 5 ignored, no UB reported, 1,033 s |
| `grep -rn unsafe crates/*/src \| wc -l` | 102 before, 102 after |
| Optcarrot `-f 180` | checksum 59662 without the JIT and with `GARUBY_JIT=1` |

Instructions (user), one run each, 9f6b3d1 → a4c0fe3 (the check at calls is `CHECK && ..`,
constant false in a release build):

| bench | no JIT | `GARUBY_JIT=1` |
|---|---|---|
| fib | 9,916,640,132 → 9,916,641,240 | 1,213,603,774 → 1,213,603,499 |
| tak | 32,558,576,886 → 32,558,577,044 | 4,434,830,439 → 4,434,830,755 |
| loop | 5,717,759,881 → 5,717,761,617 | 568,746,115 → 568,747,126 |
| gcd | 7,023,550,178 → 7,023,551,162 | 783,443,695 → 783,444,831 |
| optcarrot | 45,343,688,063 → 45,343,681,118 | 26,478,247,135 → 26,480,577,816 (+0.009 %) |
| nbody | 14,240,678,007 → 14,240,678,788 | 4,659,802,036 → 4,659,686,321 |
| mandelbrot | 6,911,389,109 → 6,911,389,654 | 1,680,145,448 → 1,680,053,522 (−0.005 %) |
| binary_trees | 7,135,767,196 → 7,135,767,108 | 5,105,111,007 → 5,105,106,687 |
| alloc_small | 12,068,265,354 → 12,068,268,678 | 11,561,384,531 → 11,561,404,748 |
| blocks | 3,389,117,835 → 3,389,118,348 | 2,344,430,720 → 2,344,430,692 |
| yield | 5,482,081,367 → 5,482,082,463 | 1,292,092,950 → 1,292,099,242 |

Every difference is below 0.01 %.

Not done here: `make test STRESS=1` of the whole (the manager's), time on sp4.

### 6.12 What machine code reads (jit4-heapread, 2026-12-23)

The JIT's paths in line (docs/jit.md 5.14) read the layout through the constants of
heap/object.rs: `OFF_CLASS`, `OFF_SHAPE`, `OFF_KIND`, `OFF_SLOTS`, `INDEXED_PTR`, `INDEXED_LEN`,
`ENV_PARENT`, `ENV_VARS`, and one new one, `BLOCK_HEAD_BACK` (a block's header is the word
before its payload; its low 16 bits are the block's `words`, 0 for a large block), which `<<`
in line needs for "is there room".  That constant and its assertion (`BLOCK_WORDS == 0`, a
little-endian target) are the only change in `heap/`.  What the code relies on, beyond what
`Heap::slot` / `elems` / `env_var` already ask of their callers (docs/unsafe.md 4.1, 7):
* the frozen bit is bit 31 of the shape word (the byte at `OFF_SHAPE + 3`, bit 7);
* an Array's length word is a Fixnum (it is given as `size`'s value as it is, and compared
  with a tagged index);
* a block of `words` words holds `words - 1` elements; a push in line writes element `len`
  and the length, as `Heap::array_push` does when it does not grow;
* **a collection that puts slots back in line only clears `SHAPE_EXT`** in the shape word
  and keeps the slot numbers: the code for an op whose cache was of an `EXT` shape is made
  for the shape without the bit.
A change of any of these must change jit/lower/heap.rs with it (its tests: tests/rb/jit_heap_*.rb).
A write barrier (4.6) goes into `Lower::heap_store`, the one place that stores a value.

### 6.13 What machine code allocates (jit4-alloc, 2026-12-23)

6.4.5 as built (docs/jit.md 5.15, jit/lower/alloc.rs): `Class#new` of a plain object, an Array
literal of up to 8 elements and a String literal of up to 24 bytes are made by machine code
with `p = [vm + top]; end = p + bytes; if end > [vm + limit] { the interpreter's op }; [vm +
top] = end` and stores of every word.  `Vm::jit_heap` gives the two offsets
(`offset_of!(Vm, heap) + HEAP_TOP` / `HEAP_LIMIT`).  The changes in `heap/` (object.rs):
* `Heap::plain_header(class, cap)` and `Heap::literal_words(string, n)`, `const fn`s that give
  the header's two words (and a literal's block header and capacity); `Heap::header` writes
  what `header_words` gives, so the constructors and the machine code share the expression.
  `BlockHeader::bits` likewise.  `literal_words` is `None` for a block that would be large.
* heap/tests.rs `words_in_line`: the words of objects that `new_object`, `new_array` and
  `new_string` made are those the two functions give.
Unlike 6.4.5's sketch, a failed compare is not a side exit: the op's cold block calls the
interpreter's op and joins (as the reads of 6.12), so GC stress costs no deopt and no exit
count.  The in-line sequence for an object of 3 slots is 4 instructions and 5 stores
(section 3's count was 13: `mov; lea; cmp; ja; mov` and two header words, three nils).
A set that adds an instance variable in line relies on: the `words` field of the header
(bits 16–31 of the second word, read as the 32 bits at `OFF_KIND`) counts the header's two
words and the slots, and a shape without `SHAPE_EXT` / `SHAPE_SIDE` has its variable `i` in
slot `i`.

### 6.14 Strings made in the block (str-1, 2026-12-24)

A builtin that made a String built its bytes in a `Vec` (often after a `String::from_utf8_lossy`
of an operand) and `new_string` copied them.  The copy from block to block is the heap's now
(object.rs), without new `unsafe` (`copy_bytes` is `rd` / `wr`, #12 and #13, and a slice copy past
16 bytes):

* `Heap::new_string_filled(class, n, |f| ..)`: a String of `n` bytes, which the closure gives in
  order as pieces (`Filler::string(v)`, `Filler::bytes(b)`); more or fewer than `n` is a panic, so no
  String with bytes nobody wrote is handed out.  `a + b` (`Vm::new_string_sum`), an interpolation
  (`Vm::concat_strings`).
* `Heap::new_string_part(class, v, start, end)`: `dup`, `[]`, `byteslice`, `+@` / `-@`.
* `Heap::string_append(to, from)`: `<<`.  `from` may be `to`: its block is read after the growth.  The
  growth doubles the capacity (`grow`), and is no GC point.
* `Buf::repeat_front(n)`: `*`, by doubling.

**Rooting**: the constructors of `Vm` take the operands as `pending` of the collection they may run
and go on with the values it rewrote; `concat_strings` reads the registers after it.  An operand's
bytes are never held across an allocation.

**The ops' own String cases**: `opt_plus`, `opt_eq`, `opt_neq` (`Vm::opt_str`) and `opt_ltlt`
(`Vm::append_string`, also in the helper `jit_ltlt`) do two Strings without the send, if the receiver's
class is `String` itself (no subclass, no singleton class), its method is not redefined
(`Vm::redefined`) and, for `<<`, it is not frozen.  Everything else (`to_str`, an Integer, the errors) is
the builtin's, by the send.

**`dup` of a plain String** (`String#dup`: class `String` itself, no instance variables) calls no hook, as
CRuby's `rb_str_dup_m`.  `Kernel#dup` skips `initialize_dup` / `initialize_copy` while both are the builtins
(`Vm::copies_plainly`).

**Lengths** are compared in words (`cap >= LARGE_BYTES / 8`): `cap * 8` of a length near `usize::MAX`
wraps to a small block (the review of str-1; no caller reached it).

Instructions an operation, 864ffd9 -> 8f9bfcf with `--jit` (all of them, with the programs and the other
implementations: `~/ruby/src/trials/2026-12-24-garuby-string-builtins/`): `a + b` 1,285 -> 379, `a.dup` 975 -> 322,
`s << b` 1,214 -> 342, `"k#{i}"` 981 -> 679, `i.to_s` 565 -> 407, `a == b` 545 -> 273, `a[1]` 1009 -> 667;
worse: `s << 65` 978 -> 1,028, `s.size` 82 -> 95.  alloc_small: 9,146,533,663 -> 4,066,153,489.

## 7. What it costs the interpreter, and the risks

Expected instruction counts (estimates; each is a gate above):

| bench | expected after H1b + H2 | from |
|---|---|---|
| fib, tak | −0.5 to −1.5 % | `send_op` reads the receiver's class with one load instead of shift, bounds check, multiply, load (vm.rs:4091); one more test in `is_object` |
| gcd, loop | ±0.3 % | no heap access in the loop |
| Optcarrot | −4 to −6 % | 338.7M ivar hits and 44.3M Array reads lose a bounds check, a multiply and a `Vec` hop each; `Array#<<` no longer charges capacity through a `Vec` |
| gcchurn | about −50 % | 661.7 instructions per Array against a model of 36 plus the op's own work |
| binary_trees, object.rb | a few % | they are `Class#new`'s 3,600 instructions, not the heap's; **todo: a per-class allocation record instead of `alloc_body`'s walks** (it also gives H1b the slot hint) |

Risks:

* **A rooting bug becomes a memory error** in release builds instead of a wrong object.  The
  tests run in checking mode (5.5), which faults at the first use, and GC stress makes every
  allocation retire a range; the JIT's GC-stress modes get the same check for free.  What stays
  uncovered is what the tests do not run.
* **One large merge** (H1b): the encoding of a reference cannot change in halves.  H0 confines
  it to the heap, the interpreter's heap ops and the collector's callers; H1a has the heap
  tested before it is used.  A cargo feature that keeps both heaps was considered and not
  taken: it would put `cfg`s into `run_body` and double every gate.
* **Instruction counts are not time.**  The gain of (c) is mostly loads removed from dependent
  chains, which counts understate; the loss could be anything the model has not seen.  H1b and
  H2 are measured on sp4 by the lead before stage 4 starts.
* **Interior pointers** (`ptr` of an Array whose block is behind it) are the collector's to
  fix; a missed case corrupts quietly.  H1a's tests cover growth, shrink, `dup`, `EXT`, large
  payloads, each under a collection at every allocation.
* **`EXT` objects before their first collection** take the two-load path; a program that
  allocates nothing after setup never collects.  The miss path asks for a collection (4.1);
  whether that is enough is checked on Optcarrot (its CPU and PPU objects) in H1b.
* **Copying large live heaps**: Optcarrot would copy about 38 MB per collection (391,691
  objects at 40–64 bytes plus payloads below the large limit; today 47 MB of 120-byte entries
  move), 4 times.  A benchmark with hundreds of MB live pays more: 4.6.
* **The identity counter** (5.4) is a new limit.
* **Rust's aliasing rules** for slices into raw memory while JIT code writes the same memory:
  the same position as fiber_os.rs #9 (docs/unsafe.md): no Rust reference into the heap is
  alive across a call into generated code, since each borrows `Vm`.

## 8. Questions for the user

1. **Do we take direct pointers with a raw-memory Cheney collector (c)?**  Yes: 4 instructions
   and 2 loads fewer per ivar access in JIT code, allocation 13 instructions in line instead
   of a 660-instruction call, and heap.rs becomes about 60 `unsafe` keywords with stale
   references a memory error in release builds (a fault with a message in checking builds).
   No, handles with inline slots (b): heap.rs stays safe Rust, 1 of the 4 instructions,
   nothing for allocation.  No, keep today's until stage 4 is measured: nothing changes now
   and stage 4 is written twice if we switch later.  Recommendation: (c).  Until answered:
   only H0 (useful under every answer) is started.
2. **Does the switch go between JIT stage 3 and stage 4, with its preparation in parallel
   now?**  Between 3 and 4: fib / tak numbers come first, stage 4 is written once.  Before
   stage 3: the heap is settled earlier and the first JIT numbers wait for it.  After stage 4:
   the earliest Optcarrot JIT number, on a layout we then replace.  Recommendation: between 3
   and 4.  Until answered: H0 and H1a, which fit every order.
3. **Generations and write barriers: later, on numbers?**  Later: no barrier on any store,
   one space, decided after stage 4 with the collector's share per benchmark.  Now: fewer
   bytes copied when the live heap is large, 3 instructions on every heap store, and a second
   space to get right before anything is measured.  Recommendation: later.
4. **Is a 32-bit identity (`object_id`, identity hash) per object acceptable, with a hard stop
   after 2^32 objects have been given one?**  Yes: a 16-byte header.  No: a 24-byte header
   (8 bytes on every object) or a side table (a hash lookup per identity hash).
   Recommendation: 32 bits, assigned only when asked for.

## 9. Checked and not checked

Checked (the command or the place):

* the per-operation counts of section 3: `ops.S`, `ops.sh`, `ops.out` (2 runs, equal);
* today's allocation costs and profiles: `today.sh`, `today.out` (3 runs, spread < 0.001 %);
  Optcarrot's GC statistics, profile and operation counts: `oc.out`, `opcounts.out` (1 run
  each; the counters are a patch on a scratch copy, `patch_counts.rb`);
* the allocator model: `bump.rs`, `bump.out` (3 runs, equal);
* H1a: section 6.1's two figures and `cargo test -p garuby --lib heap2::` (debug and release);
* today's code at the lines cited (read); the leak counts of 5.2 (`grep -c`);
* CRuby's slot sizes, YJIT's ivar and Array sequences, ZJIT's in-line Array allocation: the
  files and lines cited in section 2 (read there, not run);
* ASTrust's direct pointers and Rust-owned payloads: its gc_moving.md section 1.

Since the switch (H1b, 6.7 to 6.11), what of the list below was settled:

* "Nothing here ran garuby on the new layout": it runs on it since heap4-c; the instruction
  counts per bench are in 6.10 (before and after the switch) and 6.11.  The expected figures
  of sections 3, 6 and 7 stay estimates; 6.10 says which were met (binary_trees misses its
  7G by 1.9 %, docs/todo.md);
* the `unsafe` count: 21 keywords in `heap/` (docs/unsafe.md 1; the estimate was about 60);
* `mprotect` per collection under stress: `make test STRESS=1` with fresh ranges ran in the
  gate of heap4-c (6.10), and tests/rb under STRESS with fresh ranges in 6.11;
* the rooting rule in Rust code (5.2): read in part and checked at calls, docs/gc.md "The
  audit of the rule"; the ranges not read are listed there;
* Miri on the module after the rename: 6.11.

Still not checked: time on any machine after the switch (sp4), the interpreter's per-access
cost counted per path, what the JIT's backend emits for the sequences of section 3 (stage O5,
docs/jit-opt.md 5), NaN-boxing, generations, `RHash` tables in the heap, a `false` that is not
0 (4.1), and the items of docs/todo.md under "ヒープと object の配置の作り直し".

Not checked when this memo was written (estimates, or from knowledge):

* every "expected" figure of sections 3 (the 1.6G on Optcarrot), 6 and 7: multiplications of
  measured counts by modelled differences.  Nothing here ran garuby on the new layout;
* the interpreter's own per-access cost today and after (its paths were read, not counted);
* time, on any machine;
* that the hand-written sequences are what the JIT's backend will emit;
* V8, JavaScriptCore, LuaJIT, TruffleRuby and koruby_precise: from knowledge of their design,
  not re-read for this memo;
* NaN-boxing's costs (section 2 (e)): reasoned, not modelled;
* the `unsafe` count, the line counts of section 2's table and the 4 KiB large-payload limit:
  estimates;
* that `mprotect` per collection under GC stress is fast enough for the test suite's checking
  mode (a debug build already runs stress several times slower than release);
* a generational collector, large live heaps, and `RHash` tables in the heap: not designed
  beyond the room left for them.
