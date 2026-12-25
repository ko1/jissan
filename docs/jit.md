# garuby: the JIT compiler (design)

Status (2026-12-24, master c69ed6a): **stages 0 to 4 are built, and stage 5 in part** (section 6
says what of each).  Machine code runs under `--jit`, which is off by default.  Sections 1 to 4
are the design as written on 2026-12-22, with notes where the code went another way; sections
5.1 to 5.16 say, bundle by bundle, what was built, measured and checked.  The optimizer has a
document of its own (docs/jit-opt.md), and so has inlining (docs/jit-inline.md).  For what the
JIT is now in one page: design.md 8 to 11.

Asked for by the user on
2026-12-22 ("JIT 進めましょう。IR は BASSAN で十分だろうか？さらに IR 要る？ … 最高速の Ruby
処理系作りましょう。unsafe は最小限でいきましょう。ただ、要るのもわかるので、躊躇しないでいいです。").
It fills in design.md 8–11 and 15 (backend, low-level IR, calling convention, deopt metadata,
moving GC in JIT code), which were left open.  What was checked and what is assumed is listed in
section 9; the questions for the user are in section 8.

Line numbers are of 1193b78.

Names (user 2026-12-22, design.md 2): the HIR is **KASSAN**, the LIR is **TOSSAN**; below,
KASSAN (HIR) and TOSSAN (LIR) (the type `Kassan`, the module `jissan::tossan`).

## 0. The decisions in short

| question | decision | why (section) |
|---|---|---|
| Is BASSAN enough as the IR? | No, two more levels: **BASSAN (`Func<Insn>`) -> KASSAN (HIR, `bassan::Func<Kassan>`, a second instruction set in the same SSA framework) -> TOSSAN (LIR, machine-level, its own structure) -> x86-64** | 2 |
| Extend `Insn` or a separate KASSAN? | Separate instruction set `Kassan`; BASSAN the *framework* (blocks, block parameters, verifier, liveness) is reused, `Insn` the *program* is not changed | 2.2 |
| Backend | Our own x86-64 assembler and linear-scan allocator (arm64 later behind the same TOSSAN); not Cranelift | 2.4 |
| Where values live | In machine registers between calls; **in their VM register slot (`ec.regs[base + r]`) across every call**.  The VM register frame is the spill area, the GC root set and the deopt state at once | 3.1 |
| GC in JIT code | No stack maps.  The interpreter's rule (no heap value outside the roots across a GC point, docs/gc.md) is the JIT's rule | 4.2 |
| Calls | Native `call` / `ret` between JIT code, a control frame record (`Frame`) per call as today, an exception status in the return value; the interpreter is entered by a nested `run` | 3.3, 4.4 |
| Deopt | Explicit side exits (design.md 9.1): write the live values to their slots, set the frame's pc, let the interpreter finish the frame | 3.5 |
| Invalidation | As built: patch points, for the methods a body calls or puts in line (5.6, docs/jit-opt.md 10) and for redefined operators (5.8).  (The plan was to check every assumption in line until stage 5) | 4.3 |
| Heap layout | Redesigned before the heap reads of stage 4: a reference is the object's address, slots in line, bump allocation (docs/heap2.md; the user's "性能を最優先で").  (The plan was to keep handles through stage 4) | 4.1 |
| First target | fib below ZJIT in instruction count at stage 3 (the model of 1.2 says it is reachable without stack maps or patch points) | 1.2, 6 |

## 1. Where we are

**Now** (sp4, 2026-12-24, garuby ce1fe7c, wall seconds, median of 5; all configurations and the
spread in `~/ruby/src/trials/2026-12-24-garuby-string-builtins/sp4/`, a table with CRuby's interpreter
and monoruby in README.md):

| bench | `--jit` | YJIT | ZJIT |
|---|---:|---:|---:|
| Optcarrot (fps) | 809.7 | 304.6 | 348.8 |
| fib | 0.051 | 0.087 | 0.086 |
| tak | 0.188 | 0.259 | 0.260 |
| loop | 0.032 | 0.540 | 0.531 |
| gcd | 0.112 | 0.252 | 0.268 |
| nbody | 0.063 | 0.218 | 0.200 |
| mandelbrot | 0.020 | 0.241 | 0.264 |
| binary_trees | 0.045 | 0.087 | 0.071 |
| alloc_small | 0.183 | 0.387 | 0.317 |
| blocks | 0.037 | 0.100 | 0.100 |
| yield | 0.013 | 0.055 | 0.046 |
| inline_getter | 0.017 | 0.067 | 0.064 |
| inline_arith | 0.018 | 0.184 | 0.179 |

The rest of this section is where it started from, on 2026-12-22.

### 1.1 Numbers

sp4, time (the lead's run, `~/ruby/src/trials/2026-12-18-garuby-jit-gap-sp4/`, garuby 1193b78,
median of 5): Optcarrot 72.5 fps (CRuby 61.4, YJIT 307.7, ZJIT 323.8); fib 0.500 s (YJIT 0.086,
ZJIT 0.083); tak 1.593 s (0.258, 0.275); gcd 0.437 s (0.253, 0.251); a top-level `while`
0.296 s (0.580, 0.600: the JITs compile nothing there).

This machine, instructions:u, min of 3 (jit-0,
`~/ruby/src/trials/2026-12-22-garuby-jit-call-model/`; CRuby master of 2026-12-21; no time
measured):

| bench | garuby 1193b78 | CRuby | YJIT | ZJIT |
|---|---:|---:|---:|---:|
| fib(35) | 10,095.7M | 10,324.8M | 2,099.9M | 1,996.8M |
| tak | 33,153.7M | 34,642.4M | 6,916.7M | 6,471.3M |
| gcd | 7,041.5M | 13,067.0M | 3,732.7M | 4,553.9M |
| loop (top-level `while`, 50M turns) | 5,717.7M | 11,492.3M | 11,492.5M | 11,492.6M |
| Optcarrot -f 180 | 47,806.5M | 57,601.5M | 17,418.9M | 17,303.1M |
| the process alone (`empty.rb`) | 17.5M | 142.3M | 142.4M | 142.5M |

Per call of fib (29,860,703 calls, the process alone subtracted): garuby 337.5, CRuby 341.0,
YJIT 65.6, ZJIT 62.1 instructions.

### 1.2 A model of the proposed calling convention

To see whether section 3's convention can get below the JITs, the machine code it would give
for fib was written by hand (`fib.S` in the trial above: a register stack, a frame stack, no
interpreter behind it) and counted:

| variant | instructions per call |
|---|---:|
| no frame record, no checks | 23.5 |
| + the callee's 48-byte frame record and the depth check | 39.5 |
| + nil-fill of 6 callee registers | 45.5 |
| + method serial compared at each call, redefinition flag tested at each `opt_*` (no nil-fill) | 46.5 |
| all of them (what stages 2–3 build) | 52.5 |

So the plain version (everything checked in line, a full frame record, nil-fill, no stack
maps, no patch points) is already under YJIT (65.6) and ZJIT (62.1) in instruction count.  The
frame record is the largest part (16), which is where stage 5 looks first.  Passing the
argument in a machine register as well did not pay (+0.5): the value must be in its slot across
the calls anyway.  The model leaves out the frame's `home` serial (about +4, 3.3) and counts
instructions, not time.

## 2. The pipeline

```
Ruby -> prism AST -> BASSAN Func<Insn>  --lower-->  OBASSAN: Code (Op[])   OBVM, the interpreter
                          |
                          | + the lowering map (value -> register, instruction -> pc)
                          | + the inline caches (profile)
                          v
                     KASSAN  bassan::Func<Kassan>  guards, typed operations, snapshots, calls
                          |  (stage 5: type propagation, guard removal, inlining, unboxing)
                          v
                     TOSSAN  machine-level SSA     loads/stores, flags, runtime calls, side exits
                          |  linear-scan register allocation
                          v
                     x86-64 bytes in executable memory
```

### 2.1 The input: BASSAN plus the lowering map

The JIT compiles from `Func<Insn>` (`Unit::funcs`, compile.rs:98, kept today "for `--dump`
only"), not from `Code`: `Code` has lost the SSA form (phi moves, coalesced registers, fused
`opt_*_branch` ops), BASSAN has it.  But JIT code must agree with the interpreter on the frame
(3.1), so it also needs what `lower` (code.rs:500) decided:

* value -> register: `lower` already returns it (the `Vec<u32>`, used only for `env_reg`,
  compile.rs:365) and it is dropped;
* instruction -> pc of the `Op` that does it (for the resume pc of a side exit, the pc stored
  before a call, and the caches that live in the op: the ivar caches, code.rs:140–151);
* which `lit` were folded into `_imm` ops (they have no register and the interpreter does not
  need them).

Stage 0 keeps this map (per function, made by `lower`, or made again by running `lower` when a
function gets hot: to be decided by its memory, stage 0 measures it).

Stage 0: it is kept, made by `lower` in JIT mode only (`code::LowerMap`, one per function in
`Unit::maps`; `Vm::jit_input(func)` gives the BASSAN function and its map).  Memory: 176,788
bytes for Optcarrot and the prelude (868 functions, 18,641 values, 18,228 instructions: 9.7
bytes an instruction), so running `lower` again on demand is not worth its complication.  It has:

* `reg[value]`: the register, or `NO_REG` (a `lit` read only as the literal of `opt_*_imm` ops:
  this is the list of the folded `lit`s; a value nothing defines);
* `inst_pc[n]`: the pc of the op of instruction `n` (numbered in block order, a `Try`'s
  instruction after those of its block: `inst_base[block] + i`), or `NO_PC`: a folded `lit`, a
  `lit nil` that is not emitted because its register is nil from the frame's start (it **has** a
  register: JIT code must nil-fill as the interpreter does, 3.1), or an instruction nothing
  reaches.  `lower`'s later passes move ops (`compact`) and copy them (`copy_tails`); the map
  follows them, and names the original of a copied tail.  A fused `opt_*_branch` op is at its
  comparison's pc, the `Branch` after it is the terminator's;
* `loop_heads`: (block, pc of its `loop_head` op) for each loop header (4.5).

A debug build checks the map against the ops at the end of every `lower` (`check_map`), so
`cargo test`'s JIT modes check it for every function of the test programs.

### 2.2 KASSAN (HIR): `bassan::Func<Kassan>`

bassan is generic over the instruction set (`Func<I: Inst>`, bassan/src/lib.rs:78–90, 140).  The
KASSAN is a second instruction type `Kassan` in the garuby crate, in the same framework: block
parameters, `Term`, `verify`, `Liveness`, `Cfg`, the printer and the builder are reused as they
are, and bassan stays `#![forbid(unsafe_code)]`.

What `Kassan` has that `Insn` cannot express:

* **guards**: `GuardFixnum v`, `GuardFlonum v`, `GuardHeapClass v, class`, `GuardShape obj,
  shape`, `GuardNotRedefined op, class` (stage 5: `PatchPoint assumption`);
  (as built, 5.3: `FloatArith` / `FloatCmp` take and give tagged flonums, the doubles are the
  lowering's)
* **typed operations** that cannot call Ruby: `FixnumAdd/Sub/Mul/Div/Mod/And/Or/Shl/Shr`
  (overflow is a side exit), `FixnumCmp`, `LoadIvar obj, slot`, `StoreIvar`, `ArrayLen`,
  `ArrayGet`, `ArraySet`, `LoadEnv`, later `FloatAdd` ... on unboxed values with `Box` / `Unbox`;
* **calls with a known target**: `CallFunc func, recv, args` (JIT or interpreter body),
  `CallBuiltin`, and inlined bodies (stage 5);
* **`Interp insn`**: any `Insn` the JIT does not specialize, done by the interpreter's own code
  for that op (3.3).  It makes the first stage complete: every function compiles, most of it as
  runtime calls (design.md 8.1), and each later stage replaces `Interp` by something better;
* **snapshots**: a guard or a call names the interpreter state to rebuild if it leaves:
  (resume pc, the list of (register, value) live there).  The values are the instruction's
  `arg_list` (so bassan's liveness and verifier see them as uses with no change to bassan), the
  registers and the pc are a side table indexed by the instruction.  After inlining a snapshot
  lists several frames (design.md 9).

Why not extend `Insn`: every consumer of `Insn` (the compiler, `lower`, the interpreter,
`keeps_ivars`, `--dump`, docs/bassan.html) would have to know ops that only the JIT creates and
that the interpreter never runs.  `Insn` is the program; `Kassan` is one compilation of it under
assumptions.

Why not BASSAN -> TOSSAN directly (a template JIT): it would reach fib (stage 3), but stage 5
(removing guards a dominating guard already proved, inlining, unboxing) needs a level where
"this value is a Fixnum" and "this state is what a side exit restores" are explicit and where
the code is still Ruby-shaped.  Building that level first and keeping it thin (stage 2
translates 1:1 and runs no optimization pass) avoids rewriting the lowering later.  ZJIT made
the same split (zjit/src/hir.rs -> backend/lir.rs); YJIT, without one, has no place for such
passes.

`Term` as it is suffices for the KASSAN: `Branch` on a value that a `FixnumCmp` defines is fused
by the lowering (the comparison sets the flags, no boolean is made); a `Try`'s handler edge is,
at first, "leave to the interpreter at the handler" (4.4).

### 2.3 TOSSAN (LIR)

A separate, small structure (not `bassan::Func`: its terminators are conditional jumps on
machine conditions, its values have machine classes, some ops have fixed registers):

* values: virtual registers of class `I64` or `F64`; SSA with block parameters;
* ops: `mov`, `load [base + disp]`, `store`, `load_slot r` / `store_slot r` (the VM frame),
  integer and float arithmetic, `add_ovf` etc. with a side-exit target, `cmp` + `jcc` / `setcc`,
  `test`, `call_rt helper, args` (clobbers the caller-saved registers), `call_jit target`,
  `ret`, `side_exit id`, `patch_point id`;
* **homes**: each virtual register that stands for a Ruby value has a home, its VM register
  slot.  The allocator's spill of such a value is a `store_slot` to the home (and nothing if it
  is already there); a raw value (an unboxed integer or double, an address) spills to the native
  frame.  Every `call_*` kills all allocatable registers, so the allocator's own rule ("live
  across a call = in memory") produces the GC rule of 3.1 with no special pass;
* a side exit is data: (resume pc, moves from locations to slots, boxes to make); the emitter
  turns it into an out-of-line stub.

Register allocation: linear scan over the blocks in layout order (as YJIT / ZJIT's backend).
Pinned: `rbx` = the frame's registers (`&regs[base]`), `r12` = `*mut Vm`, `r13` = the frame's
record (`&frames[top]`), `rsp`.  Allocatable: `rax rcx rdx rsi rdi r8 r9`, `xmm0–14`, all
caller-saved; `r10 r11 xmm15` are the emitter's scratch (2.6); `r14 r15 rbp` are kept for later
(raw values that live across calls).

### 2.4 The backend: our own, not Cranelift

| | own x86-64 backend | Cranelift |
|---|---|---|
| side exits / deopt | data we define (2.3) | none built in; possible as explicit blocks, since 3.1 needs no backend support |
| moving GC | nothing needed (3.1) | its stack maps (design.md 10.1) would not be used either |
| patching (patch points, entry unlinking, call-site caches) | the assembler records offsets and leaves room | not offered: code is emitted whole; invalidation would have to be a load and compare at every guard, for ever |
| calling convention | ours (pinned `rbx r12 r13`, frame-relative arguments) | one pinned register (`r15`); the rest would be loads from a context argument |
| compile time | linear scan, one pass per level | several times slower (regalloc2, e-graph mid-end); better code for long unboxed arithmetic |
| arm64 | to be written (a second emitter under the TOSSAN) | free |
| dependencies | none (the workspace has none but `cc` for the build, crates/garuby/Cargo.toml) | cranelift-codegen and about a dozen crates; none is in `~/.cargo/registry` today |
| size to write | ZJIT's are a guide: assembler 1,456 lines, x86-64 backend 3,267, LIR 5,402 (`wc -l` of `~/ruby/src/master/zjit/src/{asm/x86_64/mod.rs,backend/x86_64/mod.rs,backend/lir.rs}`) | glue only |

The comparators (YJIT, ZJIT) are built on backends of this simple kind; what separates a fast
Ruby JIT from them is at the KASSAN level (guards removed, inlining, unboxing, frames elided), not
instruction selection.  Patching is the thing we cannot get from Cranelift and stage 5 needs.
If stage 5 shows register allocation to be the limit (long float kernels), the TOSSAN is the
seam where a better allocator, or Cranelift for selected functions, could be put.

### 2.5 Where the code goes

* `crates/jissan` (new): TOSSAN, the register allocator, the x86-64 assembler, executable memory
  and patching.  It knows nothing of Ruby.  `#![deny(unsafe_code)]` but for `mem.rs` (4.6).
  The assembler writes bytes into a `Vec<u8>`: safe code.
* `crates/garuby/src/jit/`: `kassan.rs` (the `Kassan` set), `build.rs` (BASSAN + caches -> KASSAN),
  `opt.rs` (stage 5), `lower.rs` (KASSAN -> TOSSAN), `rt.rs` (the runtime helpers, safe bodies),
  `enter.rs` (the `unsafe` bridge both ways, 4.6), `layout.rs` (offsets, 4.1).
* bassan: unchanged.

### 2.6 Stage 1 as built (jit-s1, 2026-12-22)

`crates/jissan`: `tossan.rs` (the IR, its printer), `verify.rs`, `live.rs` (block order, liveness),
`regalloc.rs`, `x64/asm.rs`, `x64/emit.rs`, `mem.rs`, `jit.rs`.  No dependency.  Stage 2 builds
a `tossan::Func` and calls `Jit::compile`:

```rust
let mut jit = Jit::new(Jit::DEFAULT_SIZE)?;          // reserves the region, installs the trampoline
let mut f = Func::new("add", 8);                      // 8: the frame's slot limit
let b = f.block();                                    // block 0 is the entry
let (x, y) = (f.homed(0), f.homed(1));                // values whose home is VM register 0 / 1
f.ins_to(b, x, Op::LoadSlot(0));
f.ins_to(b, y, Op::LoadSlot(1));
let leave = f.exit(Exit { helper: jit_exit as usize, arg: pc, stores: vec![] });
f.effect(b, Op::Guard(Test::Bits(true, x.into(), Opnd::Imm(1)), leave));   // leaves if not a Fixnum
f.effect(b, Op::Guard(Test::Bits(true, y.into(), Opnd::Imm(1)), leave));
let t = f.ins(b, Op::Bin(BinOp::Sub, x.into(), Opnd::Imm(1)));
let r = f.ins(b, Op::BinOvf(BinOp::Add, t.into(), y.into(), leave));       // leaves on overflow
let v = f.ins(b, Op::CallRt { helper: rt_log as usize, args: vec![Pin::Vm.into(), r.into()] });
f.term(b, Term::Ret(v.into()));
let code = jit.compile(&f, &Options::default())?;     // verify, allocate, emit, install
let value = unsafe { jit.mem().enter(code.entry, vm, regs, frame) };       // J3
```

What the implementation settled:

* **A body** is entered with `rbx` / `r12` / `r13` set and `rsp` 8 off a multiple of 16, and
  returns in `rax`.  Rust enters through one **trampoline** (`extern "sysv64" fn(vm, regs,
  frame, body) -> u64`: it saves the three registers, sets them and calls the body), so a body
  has no prologue for them and `call_jit` calls a body directly.  A body's own prologue is `sub
  rsp, n` for the native frame (raw values that are in memory, 3.1).
* **Tests, not flags**: a comparison is not an instruction of its own.  `Test` (`Cmp cond, a,
  b` / `Bits a, b` / `FCmp`) is the operand of a branch (`Term::Br`), a guard (`Op::Guard`,
  leaves if the test does not hold) and `Op::Set`; the emitter makes `cmp` / `test` /
  `ucomisd` + `jcc` / `setcc`.  The flags never live across instructions.
* **The ops**: `Mov`, `Fconst`, `Bin` (add sub mul and or xor shl shr sar), `BinOvf` (add sub
  mul with an exit), `Un` (neg not), `Lea`, `Load` / `Store` (`[base + disp]`, 8 / 32 / 64
  bits, a load zero-extends), `LoadSlot` / `StoreSlot`, `Set`, `Guard`, `FBin` (add sub mul
  div), `FSqrt` (docs/jit-opt.md 10), `IntToFloat`, `FloatToInt`, `BitsToFloat`, `FloatToBits`, `CallRt`, `CallJit`,
  `PatchPoint`; terminators `Jmp`, `Br`, `Ret`, `Exit`.  An operand is a value, an immediate or
  a pin (`Pin::Regs` / `Vm` / `Frame`), so helper arguments and addresses name the pinned
  registers directly.
* **Homes** (the rules are in the head of `tossan.rs`): two values with one home are never live
  together, and while a value with home `h` is live, slot `h` is neither loaded nor stored by
  another; the verifier checks both.  Once a value with home `h` exists the slot's content is
  unspecified until a `store_slot h`: **a helper that reads slot `h` needs `store_slot h, v`
  before its call unless `v` is live across the call** (the emitter drops the store when the
  value is in its home already).
* **Where a value is stored**: a value that is ever in memory (live across a call, or no
  register left) is stored **once, where it is defined** (it is SSA: the copy stays good), not
  before each call.  A value defined by `load_slot` of its own home is not stored at all.  After
  a call the values used before the next call are loaded back (so a homed value live across a
  call is always read again from its slot: a helper, or a moving collector, may update the slot,
  as 3.1 wants).  Storing at the definition costs
  a store on paths that reach no call; moving the store to the calls is a later refinement
  (docs/todo.md).
* **Allocation**: positions `2p` (reads) and `2p + 1` (writes; also where an exit's values are
  read, so that they do not share a register with the destination); a value's range is cut at
  the calls it is live across, each piece with a use is a segment that gets a register or
  none; hints join a two-address destination with its left operand, a block parameter with its
  arguments, a call's result with `rax`.  Blocks are laid out in reverse postorder.  Edges get
  parallel moves (arguments to parameters, live values to where the target expects them),
  emitted at the jump, so critical edges need no splitting.
* **`r10`, `r11`, `xmm15` are the emitter's** (operands that are in memory, moves from memory to
  memory, breaking cycles of parallel moves, a shift count on its way to `cl`): the allocator
  has 7 integer and 15 float registers, not the 9 and 16 of the plan.
* **A side exit** is `Exit { helper, arg, stores: [(slot, operand)] }`: the stub stores (as one
  parallel move; a value kept in memory at that very slot costs nothing), calls
  `helper(Pin::Vm, arg)` and returns the helper's result as the body's.  Guards with the same
  exit and the same moves share one stub.  A store may be an `F64` value ("boxes to make",
  3.1; since jito3-float, docs/jit-opt.md 8): the helper finds the double in the saved
  words and makes the Float.
* **`call_jit`** takes the target as a value (an address) and two byte counts by which `rbx` and
  `r13` are advanced for the time of the call.  A direct, patchable `call rel32` is stage 3's.
* **A patch point** is a 5-byte no-op; `Jit::patch` makes it `jmp rel32` to its exit's stub,
  `Jit::unpatch` puts the no-op back, `Jit::patch_jump(at, target)` writes any 5-byte jump.
* **Helpers are called through a pool at the end of each body** (`call [rip + n]`, the
  addresses as 8-byte words after the stubs), not one table for the region: bodies stay
  position-independent and need no relocation.
* **The verifier** (`verify.rs`): one definition per value, definitions dominate uses, classes,
  arity of edges, at most 6 helper arguments, every slot (homes, `load_slot` / `store_slot`,
  exit stores) below the function's `slot_limit` (4.6 obligation 1, statically: slots are
  constants), no `derived` address live across a call (4.6), the two rules of homes.
* **Checked emit** (4.6): `Options::check_mem = Some(helper)` makes the emitter call
  `helper(Pin::Vm, address, width + 256 if a store)` before every `Load` and `Store`, with all
  registers saved around it.  What the helper checks is garuby's (stage 4).

Since then (5.4): integer division (`BinOp::Div` / `Rem`), and an exit's stores are data
(`Code::stubs`), not the stub's code.  (5.3): rotations (`BinOp::Rol` / `Ror`).

Not in stage 1: `[base + index * scale]` addressing, float
arguments and results of helpers, 16-bit loads, compare against memory in one instruction,
arm64.  They are in docs/todo.md.

Tests (`cargo test -p jissan`): every encoding against GNU `as` (6,608 cases;
`tests/as_expected.txt` is made by `tests/gen_as.rb`), 16 tests of TOSSAN built by hand and run,
1,200 random programs compared with a reference evaluator of TOSSAN (`tests/support`): result,
every helper call and exit with the frame it saw (the slots of the homed values live across the
call among them), the frame at the end.  The helpers are reached through a wrapper that
overwrites every caller-saved register after the call and traps on a misaligned stack.  As a
check of the tests themselves, 19 one-line wrong edits of the allocator and the emitter (no cut
at calls, no store at the definition, moves in sequence instead of in parallel, an exit's
values read early, no reload, a swapped compare, a misaligned frame ...) were tried one at a
time: each made tests fail (17), hang (1) or trap (1); an edit that only makes worse code
(never taking a register from a longer segment) passed.

## 3. How JIT code runs

### 3.1 The invariant: the VM register frame is home

Restated for stage 2 (docs/jit-survey.md C1) as **two invariants**, the first for ever, the
second per stage:

1. **GC roots are in `ec.regs`.**  At every call that may collect, every live value that may be
   a heap reference is in a slot of the frame.  Nothing else is ever a root.
2. **The snapshot says where a value is.**  A side exit does not assume "every value is in its
   slot": the snapshot it names lists `(frame, slot) <- place`, and the exit puts each value in
   its place.  In stage 2 a place is a KASSAN value (wherever the allocator has it) or a
   constant, and `frame` is always 0; unboxed values, values of inlined frames and frames not
   yet pushed are more kinds of place and more frames, not a new mechanism (jit/kassan.rs
   `Place`, `Entry`).

The text below is the stage-2 reading of both: every value's home is its VM register, so most
places are "already there".

A JIT frame **is** an interpreter frame: the same `Frame` record on `ec.frames`, the same
registers at `ec.regs[base ..]`, each SSA value in the register `lower` gave it.  JIT code may
keep a value in a machine register only between GC points; **before every call (a runtime
helper, a builtin, JIT code, the interpreter) every live value is in its slot, and after the
call it is read from the slot again.**  Consequences:

* **GC** needs nothing new: the roots are `regs[..sp]` (vm.rs:940), a moved object is read
  again through the slot.  This is docs/gc.md's rule for Rust code, applied to machine code.
* **A suspended fiber's native stack holds no heap value** (docs/frames.md 8.3): JIT frames on
  it keep only `rbx r12 r13` and return addresses.  Fibers work unchanged.
* **Deopt** is cheap to describe: the frame is already where the interpreter wants it, but for
  the values still in machine registers.
* **OSR entry** is the same thing backwards: at a loop header every value is in its slot.
* It costs no more than native code would pay: all allocatable registers are caller-saved, so
  a value live across a call would be stored and loaded anyway; here the store goes to the VM
  frame instead of the native frame.

Two registers are always in step with their slots, because the VM reads them at any time: `self`
(register 0) and the environment (`ScopeInfo::env_reg`), as design.md 6.6 requires of `lower`.
Registers that the interpreter expects to start nil (the dropped `lit nil`, design.md 6.6)
are nil-filled at entry as the interpreter does (vm.rs:4106–4110), until root maps (4.2).

Unboxed values (stage 5) never go to a VM slot unboxed: they spill to the native frame, are
not roots, and a side exit boxes them (built for doubles: docs/jit-opt.md 8).  Since
jito3-float's stage 3 machine code also makes the Float of a double itself, where the
interpreter reads a loop's Float: a flonum inline, or `Vm::jit_new_float`, an allocation
in the middle of a body.  Every reference that is live across it is in its register of the
frame, as for any helper that allocates (docs/jit-opt.md 9).

### 3.2 Stacks that do not move

`ec.regs` is a `Vec<Value>` that `grow` reallocates (vm.rs:881) and `ec.frames` a `Vec<Frame>`.
JIT code holds `rbx` and `r13` into them across calls, so both get a **fixed capacity**
(stage 0, safe Rust): `regs` is allocated once with its capacity (`resize` within the capacity
never reallocates), `frames` becomes a boxed array of `MAX_FRAMES + 1` records with a length.
Running out of registers is a SystemStackError, as running out of frames is today
(vm.rs:435).  Each fiber's context gets its own (smaller) fixed stacks; untouched capacity is
not resident.  The callee's frame is then at a compile-time offset from the caller's:
`rbx + 8 * frame`.

Stage 0, as built (vm.rs `Ctx::with_stacks`, `Vm::grow`, docs/frames.md 6):

* both are `Vec`s allocated once with their whole capacity (`Vec::with_capacity`) and never
  grown past it, which is what a boxed array with a length would be; every use of `frames`
  (`last`, `pop`, `truncate`, the slice patterns of `Op::Return`) stays as it was, and the hot
  paths compile to the same code.  `Ctx::regs_base` / `frames_base` are the mirrors of their
  addresses (a `Vec`'s field order is not fixed, 4.1); debug builds assert at every `grow` and
  `push_frame` that the buffers are where they were;
* capacities: `frames` `MAX_FRAMES + 1` records.  `regs`: `reg_limit + REG_MARGIN`, where
  `reg_limit` is 16,777,216 (128 MiB of address space) for the main context and 2,097,152
  (16 MiB, as its native stack) for a fiber's, and `REG_MARGIN = MAX_FRAMES * SMALL_FRAME`
  (160,000).  `Vm::reserve(top)` (every frame of more than `SMALL_FRAME` registers, every
  builtin call) raises SystemStackError when `top > reg_limit`; the frame limit stays 10,000
  for every context.  **Not "10,000 frames of 100 registers" (section 7)**: the first version
  had that (1,000,000) and failed rubyharness's cruby_test_ruby_fixes_1017, `f(*(1..3_000_000))`
  (actual: SystemStackError, expected: 3000000): a splat's elements go to registers, so the
  limit is set by one call's arguments, not by the frames.  A splat of more elements than the
  limit is a SystemStackError now (it grew `regs` before);
* **`regs.len()` still grows lazily** (by `resize` within the capacity, so nothing moves): safe
  Rust has no way to get a zero-page-backed `Vec<Value>` of full length, and writing 9 MB of
  nil at start would be resident memory and startup time for every run.  So the registers
  past `len` are allocated but not yet `Value`s.  **Stage 3 must choose**: (a) in JIT mode
  create each context at full length (resident 135 MB for the main context, 18 MB a fiber:
  too much, unless the limits get a JIT-mode value),
  which keeps "no register check for a small frame" as written below; or (b) JIT code compares
  the callee's top with a mirror of the initialized end and calls a helper that grows (one
  compare a call, no memory).  The interpreter's fast call makes check (b) today (its
  `first_chunk_mut` is a length check).

Checks per call: the frame depth (one compare against the end of `frames`).  The register stack
needs no check for a callee frame of at most `SMALL_FRAME` (16, vm.rs:437) registers if the
capacity leaves `MAX_FRAMES * SMALL_FRAME` slots past the limit that larger frames are checked
against (the interpreter's fast call makes the same split, vm.rs:4098).

### 3.3 Calls

(As built, 5.6: the method is not guarded in line but by a patch point; the receiver's class
is the body's assumption for `self`, a tag test for Integer, else a helper call; the body is
called through a cell (`call [r12 + n]`), which holds a thunk into the interpreter while the
callee has no machine code; the flags have `NATIVE` too; machine code keeps neither the
frame stack's length nor `sp`, the helpers take them from `r13`.)

**JIT -> JIT** (the receiver's class and the method are guarded against the site's inline
cache, 4.5): the caller stores the receiver and the arguments in the callee's registers
(`[rbx + 8*frame + 8*i]`), stores its own pc in its record (for backtraces, `unwind`, root
maps), writes the callee's `Frame` record (`func`, `base`, `pc = 0`, `blk`, `own`, `cref`,
`flags = ENTRY | IS_HOME`, `method`, `home = ++frame_serial`; all but `base` and `home` are
constants of the call site), advances `rbx` and `r13`, and `call`s the callee's body.  This is
the model of 1.2.  `home` could be assigned lazily (it is read only when the frame makes a block,
a Proc or a Binding, or is a `return` target); stage 3 assigns it eagerly (+4 instructions),
stage 5 looks at it with the frame record as a whole.

**JIT -> builtin**: the arguments go to the registers past the frame (as `send_op_other` does,
vm.rs:4161–4169) and a helper calls `Vm::invoke`.  (As built, 5.9: `attr_reader` /
`attr_writer` are done by a helper that checks the site's cache; any other builtin is
`send_op` called directly, `Vm::jit_direct`.)

**JIT -> anything else** (`Interp insn`: a send whose cache missed or is not simple, a block
literal, `super`, a `yield` not yet specialized, every op not yet lowered): the helper
`jit_op(vm, pc)` runs the interpreter's code for the op at `pc` (`slow_op`, vm.rs:4275) on the
frame as it is in memory.  (As built, 5.9: the ops of `run`'s loop have helpers of their
own that take values, and the others call their function without `slow_op`; `Vm::run`
calls the frame's body when it has one, `run_jit`.)  If the op pushed a frame (`Ok(true)`), the helper marks it `ENTRY`
and calls `Vm::run`, as `invoke` does for a call from Rust (vm.rs:2894), and writes the value
to the destination register.  So the first JIT is complete by construction and behaves as the
interpreter for everything it does not specialize: **an `opt_*` whose fast condition fails
calls this path and is the send, with its visibility, `method_missing` and backtrace.**

**Interpreter -> JIT**: no change to `send_op`.  In JIT mode `lower` puts a counting op
`Op::Enter` first in every function (4.5); when the function is compiled the op is rewritten in
place (`Code::ops` are `Cell`s, code.rs:236) to `Op::EnterJit(entry)` (as built: `Op::Enter`
with an operand >= `ENTER_JIT`, 5.2).  The interpreter has
pushed the frame as always; `EnterJit` calls the entry with (`vm`, `&regs[base]`,
`&frames[top]`) and then does what `Op::Return` does with the value.  A loop header gets
`Op::LoopHead`, rewritten to an OSR entry the same way.

`ec.sp` (the end of the roots) is not kept by JIT code: every helper sets it from the frame on
top (`base + code.frame`) when it is entered; helpers are the only GC points.  JIT code stores
`r13` to the context before a helper call (one store), the helper takes the frame count from it.

### 3.4 Returns and exceptions

(As built, 5.6: as below, with the step of `unwind` in `Vm::jit_leave`, reached through the
body's `EXIT_EXC` exit; a frame with a handler goes on in a nested `run`, whose value the
body returns.)

A call returns a `Value` in `rax`, or the word `EXC` (0x44, no `Value` has these bits:
value.rs:142–151) when an exception, a `break` or a non-local `return` is on its way; the
`RubyError` is in the VM (`Vm::jit_err`).  After every call: `cmp rax, EXC; je` (one fused
compare and branch).  The target calls a helper that does one step of `unwind` (vm.rs:4033)
for this frame:

* a handler covers the pc: the exception goes to its register, the frame's pc to the handler,
  and the frame goes on **in the interpreter** (as a side exit, 3.5);
* the frame is the target of the `return` / `break`: the helper pops it and JIT code returns
  the value normally;
* else the frame is popped and `EXC` returned to the native caller.

A frame entered by a native call is flagged `ENTRY`, so `unwind` and `leave` treat it as they
treat a frame entered from Rust today (they stop there and hand over, vm.rs:4003, 4068): the
interpreter needs no new case.

Unwinding by tables instead of the compare after each call is possible later (it removes 1 of
52 instructions a call on fib; not planned).

### 3.5 Side exits

(As built, 5.2 and 5.4: the stub passes its number, `jit_exit` does the stores from the
stub's record and returns `CONT`; no `run` is nested.  5.6: for a frame entered by a native
call the plan below is what happens: `jit_exit` nests `run` and the body returns the frame's
value, so the native caller does not notice.)  The plan was:
A guard that fails jumps to its stub, which stores the snapshot's values that are not in their
slots, and calls `jit_exit(vm, pc)`: it sets the frame's pc, flags the frame `ENTRY` and calls
`Vm::run`.  The interpreter finishes the frame (calling into the interpreter or JIT code as it
goes) and `run` returns its value, or an error; the stub returns that to the native caller as
the JIT frame's own result.  So only the frame that failed leaves JIT code; its callers do not
notice (design.md 11.1, last paragraph).

The resume pc is the op that the failed guard belongs to: the op is done again from the start
by the interpreter, so a guard must come before any effect of its op.

Exits are counted per guard (`GARUBY_JIT_STATS`).  A guard that fails often makes the function
compile again with that op as `Interp` (stage 5: with what the caches say now).

## 4. The hard points

### 4.1 Heap layout: what machine code must read

A reference is `(index << 24) | (gc count << 8) | 0x1c` (value.rs:165) into `Heap::objs:
Vec<Object>` (heap.rs:201).  `Object` is 120 bytes in this build: `ivars: Vec<Value>` at 0,
`body: Body` at 24 (80 bytes), `id` at 104, `class` at 112, `shape` at 116 (measured with
`offset_of!`, the trial's `layout/`; `repr(Rust)`, so the numbers are this build's).

| operation | what the interpreter does | machine code |
|---|---|---|
| Fixnum `+` | vm.rs:3741–3749, value.rs:181 | no heap: `test` tags, `add`, `jo`; the redefinition flag `Vm::redefined[op]` (a load and test, or a patch point) |
| `@x` of self | vm.rs:3916–3926 | `idx = v >> 24`; `o = objs_base + idx * 120`; `cmp [o + 116], shape`; `p = [o + ivars.ptr]`; `[p + 8*slot]`.  Loads: the heap base, the shape, the `Vec`'s pointer, the slot (CRuby: the shape and an embedded slot) |
| `a[i]` (Array) | vm.rs:3873–3889 | the same address; `cmp [o + 112], ARRAY`; the `Vec`'s pointer and length inside `Body::Array`; bounds check; the element |
| a call | vm.rs:4091–4122 | the class: `[o + 112]` (or the tag for an immediate) against the cache's; no other heap read |

What has to be pinned down, and its cost to the interpreter:

1. **`Value` is `#[repr(transparent)]`** over `u64` (a slot is a word).  Free.
2. **The fields of `Object`, `Frame`, `Vm`, `Ctx`**: `offset_of!` gives the offsets of the
   build; no `repr(C)` is needed, nothing changes for the interpreter.
3. **The heap base**: `objs` reallocates on a push and is replaced by a collection.  `Heap`
   keeps a mirror `objs_ptr: *const Object` (one store per allocation and per collection, safe
   code: `Vec::as_ptr`).  JIT code loads it when it needs it and **again after every call**.
4. **`Body`'s variant payload** (`Body::Array(Vec<Value>)`): `#[repr(u8)]` on `Body` fixes the
   tag at 0 and the payload after it.  Expected to keep its 80 bytes (its largest variant is 72
   bytes, so it has a separate tag already); stage 4's gate checks the size and the
   instruction counts.  The invariant "class `Array` exactly implies `Body::Array`" lets JIT
   code test the class only (the interpreter tests both, vm.rs:3879).
5. **The inside of a `Vec<Value>`** (pointer and length): Rust fixes no field order.  Stage 4
   probes it once at start (reads a `Vec` with a known pointer, length and capacity as three
   words and asserts each is found once: one `unsafe`, 4.6).  The alternative is a slot vector
   type of our own with a fixed layout (the `unsafe` moves into heap.rs and every use changes).
6. Optional, cheap: pad `Object` to 128 bytes (a shift instead of a multiply; each object slot +6.7 %).

Is the handle scheme compatible with fast code?  Yes for stages 1–4, at a known price per heap
access: one more load (the base), a multiply, and for ivars and Array elements one more
dependent load than CRuby (the `Vec`'s pointer; CRuby embeds small objects' slots).  Calls,
Fixnum and flonum arithmetic, branches and frames do not touch the heap, and those are where
the gap to the JITs is today (fib, tak, gcd).  Whether the extra loads matter on Optcarrot is
a question for sp4 after stage 4 (`perf annotate` of the JIT code); the options then, from
cheap to large: (a) 128-byte objects; (b) hoisting the object address and the shape guard per
call-free region (stage 5 does it anyway); (c) the first slots of `ivars` inline in `Object`;
(d) direct pointers into a non-moving-table-free heap (`Value` = address, objects in
`mmap`ed semispaces): the end of the safe-Rust collector, a rewrite of heap.rs with `unsafe`
throughout.  (d) is not proposed now; see question 4.

The GC count in the handle is ignored by JIT code (as by the release interpreter, heap.rs:293);
`gc_check` builds keep checking in the helpers.

### 4.2 GC

Every allocation and every call is a GC point and objects move (docs/gc.md).  The answer is
3.1: across a GC point a JIT frame keeps its values in the VM frame, which the collector
already scans and rewrites (`collect_heap`, vm.rs:940; a context that does not run:
`Ctx::forward_roots`, vm.rs:501).  No stack maps, no walk of the native stack, no pinning.
Things that follow:

* generated code contains **no heap reference** (the collector does not patch code).  A
  constant whose value is a heap object is read from a root (the constant cache, 4.3);
* the heap base and anything derived from a reference (an object address, a `Vec` pointer) are
  dead after a call: the TOSSAN marks them as clobbered by calls, so the allocator cannot keep
  them;
* a side exit that must box (stage 5) stores the heap values first, then allocates
  (`Vm::jit_exit_box`: after all the words are in the frame, and each Float is in its
  register before the next is made; docs/jit-opt.md 8);
* **a variable of the program keeps its object** until it is assigned again or its frame ends, as in CRuby (io-2;
  design.md 6.6, 6), also when nothing reads it any more.  Who sees to it in machine code, by where the variable is:
  1. *of the function compiled* (and of a loop's own body): its register, which is lent to no other value.  What is left for
     machine code is a value that never got there (a native call's, a callee's in line): it is stored once, where it is
     made (`stays`, lower.rs), unless it is no reference for sure or nothing in the body collects;
  2. *of a callee in line, at any depth*: it has no frame while the clone runs, and nothing collects then.  A collection
     comes only once its frame is made, by an exit or a `Finish`, from a snapshot; and each snapshot of a clone (and
     `After`, for the frames under it) names what its variables have there, read or not (`held::at_points`), with a
     parameter where two ways bring different values (`held::joined`).  So the roots and what the interpreter goes on with
     are one list;
  3. *where the two meet*, a call that `splice` replaces by its callee: the value goes on to the rest of the caller if
     something reads it, which in a clone a snapshot of 2 does, or if a variable of the function compiled has it (`held`
     of `splice`), which nothing in the KASSAN says.  Until 2026-12-25 only the first: 1 had no value to store.
  Arguments and block parameters are variables of the callee; a value that waits for the operands after it is live.
* **liveness-based root maps** (design.md 7.3, docs/gc.md "Not yet") are an optimization on
  top, for the interpreter as much as for the JIT: with a map (pc -> live registers) per call
  site, frames need no nil-fill (6 of 52.5 instructions in the model; 8 fixed stores in
  `send_op`) and dead values are not kept alive.  It needs the pc of every frame to be exact
  at every GC point (today it is set at calls, vm.rs:4085, and by `set_pc`, vm.rs:4794, where
  a backtrace needs it) and explicit nils for the dropped `lit nil`.  It is stage 5g, with its
  own gate; nothing before it depends on it.

`GARUBY_GC_STRESS=1` with the JIT on is a gate of every stage: a value kept in a machine
register across a helper that allocates is stale at its next use, and a debug build panics
(the GC count check).

### 4.3 Deopt and invalidation

What can change under compiled code, and what guards it:

| event | where in the VM | stages 2–4 (checked in line) | stage 5 |
|---|---|---|---|
| an operator redefined (`Integer#+` ...) | `Vm::redefined`, `update_redefined` (vm.rs:2286) | `test [vm.redefined + op], flag` at each use, as the interpreter (vm.rs:3745 in `binop!`); failing -> `jit_op` (the send) | patch point on (op, class) |
| a method defined, removed, made private, a module included | `methods_changed`: `Vm::serial += 1` (vm.rs:2275, 1622; builtins.rs:123; sclass_gc.rs:237) | `cmp [vm.serial], n` at each call with a cached target, as `send_op` (vm.rs:4095); failing -> `jit_op` (the interpreter's cache refills) | patch point on (class, name); needed before inlining |
| an object gets a singleton class | its `class` field changes | the class guard of the call fails -> `jit_op` | the same |
| a constant set | `CONST_SERIAL` (vm.rs:52) | load the cache entry, compare its serial (vm.rs:4307); failing -> `jit_op` | patch point; an immediate or class value becomes an operand |
| an ivar added or removed, an object frozen | the object's `shape` (shape.rs) | the shape guard at the access; failing -> `jit_op` (the miss path), not an exit | guards merged per region |
| a value of another type than seen | — | a type guard; failing -> **side exit** (3.5) | recompile after repeated exits |
| TracePoint | none in garuby (no match for it in crates/garuby/src) | — | if added: discard all code (docs/ivar.md 2 says the same of ivar forwarding) |
| `binding`, `eval` | read `self` and the environment only (design.md 6.6) | both always in their slots (3.1); environment variables are read from the environment each time | the same |

(As built, 5.6: the second row is a patch point already at stage 3, keyed by the method's
name; the third row also retires the bodies that assume `self` of the old class.)

So until the optimizer exists, **nothing is ever invalidated**: a failed assumption about the
world is re-checked at each use and falls back to the interpreter's own slow path for that one
op; a failed assumption about a value leaves by a side exit.  This is the interpreter's
semantics by construction, at 7 of 52.5 instructions a call in the model.

Stage 5 turns the world-assumptions into **patch points**: the compiler records (assumption ->
code offsets); when the VM breaks an assumption (`methods_changed` gets the class and name it
already has), each offset is overwritten with a jump to a side-exit stub and the function's
`EnterJit` is put back to `Enter`.  Frames that are in that code leave at their next patch
point (after each call: the callee may have broken the assumption).  The global `serial` is too
coarse for this (one `def` anywhere would discard everything), so assumptions are keyed by
(class, method name) and by class hierarchy.

A side exit rebuilds: nothing but the registers (the snapshot's stores) and the frame's pc.
`sp` is derived (3.3), `blocks` are pushed and popped by the same VM code in both modes, the
frame record exists already.  With inlining (stage 5) an exit also pushes the records of the
inlined frames and fills their registers from the snapshot.

### 4.4 Calls, blocks, exceptions, fibers, `binding`

* **Control frame stack** (docs/frames.md): kept exact.  A JIT frame has its record, pushed by
  whoever calls it; its pc is stored before every call out.  So `frame_places` (vm.rs:3977,
  backtraces, `caller`), `super` (`Frame::method`), constants (`cref`), `yield` (`blk`),
  `block_given?`, non-local `return` (`home`) and `MAX_FRAMES` work unchanged.  Eliding the
  record (ZJIT's lazy frames, zjit/src/jit_frame.rs) is stage 5: the model puts it at 16 of 52.5
  instructions.
* **Native stack**: Ruby recursion in JIT code is native recursion, 16–32 bytes a frame (a
  return address and alignment; no callee-saved pushes), so `MAX_FRAMES` frames fit in any
  fiber's 16 MiB (docs/unsafe.md 2).  A nested `run` (a side exit, `jit_op` calling a method)
  is a Rust frame as a builtin calling a block is today, under the same check (vm.rs:3700).
* **Blocks**: a send with a block literal goes through `jit_op` at first (`call_site` pushes
  the `BlockRef`, vm.rs:3487).  `yield` likewise, then (stage 4) specialized as
  `enter_block_fast` (vm.rs:3091): guard the block's function (a new per-site cache), push
  its frame, `call` its JIT body.  Inlining a block into `times` / `each` / `step` (Ruby
  methods of the prelude) is stage 5 and is what makes Optcarrot's `341.step(589, 8) do`
  (ppu.rb:953) a plain loop.
* **Exceptions**: 3.4.  A `Try` region is compiled as ordinary code; its handler is reached
  through the interpreter.  Handlers and `ensure` bodies run interpreted until a profile says
  they are hot (not planned before stage 5).
* **Fibers** (fiber.rs, fiber_os.rs): each has its native stack and its `Ctx`; a switch
  happens inside a helper (`Fiber.yield`, `resume`), where every live value is in its context's
  registers.  `switch_stack` saves the callee-saved registers, so `rbx r13` of the suspended
  fiber's JIT frames are on its stack.  The per-context limits JIT code reads (`frames` end,
  the mirrors of 3.2) are fields of `Vm::ec`, at a fixed offset from `r12`.
  Optcarrot's PPU runs in a fiber and yields from inside blocks (ppu.rb:879–912): JIT frames
  suspended in the middle are the normal case, not a corner.
* **`binding` / `eval`**: locals in registers are not readable by a Binding (`Slot::Reg`,
  design.md 6.6), captured ones are in the environment object, which JIT code reads and writes
  through `GetLocal` / `SetLocal` each time (stage 5 may forward within a call-free region, as
  the compiler forwards ivars).  `Kernel#binding` is a call: everything is in its slot.

### 4.5 When to compile, the unit, the profile

* **Unit**: a function (`FuncId`: a method, a block, a class body, the top level).  Inlining
  (stage 5) is inside the KASSAN of one unit.
* **Counters**, only in code lowered with the JIT on (so `--jit` off costs nothing):
  `Op::Enter(counter)` first in each function, `Op::LoopHead(counter)` at each loop header (a
  block with a back edge; `lower` knows them).  At the threshold (`--jit-threshold`, default
  to be tuned in stage 2; YJIT and ZJIT use 30 calls) the function is compiled, on the spot, in
  the same thread.
  Stage 0: the counter is the op's operand (the VM counts in the op, as it writes the ivar
  caches: no table, and the report reads the ops).  `Enter` is op 0, before the entry block's
  pc.  A loop header is a block that a depth-first walk reaches again while it is on the walk's
  path; its `loop_head` is the block's first op, so it counts the entries of the loop and its
  turns.  In JIT mode `lower` does not look through an empty loop header (`while x`: a block
  that is only its branch), or the back edge would pass its `loop_head` by: **JIT-mode code
  differs from the interpreter's code by more than the counting ops** at such headers (one
  more branch a turn).  Both ops are done in `other_op` (not in `run`); at the threshold they
  call `Vm::hot(osr)` (jit/mod.rs), which is where stage 2 compiles; the default threshold is
  30 for both (`jit::DEFAULT_THRESHOLD`), one switch for calls and loop turns until stage 2
  or 4 tunes them.
* **OSR** is required, not optional: Optcarrot's `CPU#run` is called once per frame and loops
  inside (`begin ... end while`, cpu.rb:926–946), `PPU#main_loop` is called once and never
  returns (`while @run`, ppu.rb:950), and the benchmarks' drivers are top-level `while`s (the
  JITs compile nothing in `loop.rb`: 11,492M instructions each, as the interpreter).  By 3.1
  an OSR entry is a stub that loads the values live at the header from their slots into the
  registers the allocator chose, and jumps to the header's code.
* **Profile the interpreter already has**:
  * per send site, `Cache` (vm.rs:357): the receiver's class, the method, `fast` (a plain call
    of a simple method or builtin), monomorphic, valid while `serial` matches;
  * an `opt_*` site's `Cache` is filled only by its slow path (`site_method`, vm.rs:4701): an
    empty cache means "only the fast case so far (or never run)", a filled one names the class
    that was not a Fixnum / Array;
  * ivar ops: the shape and slot in the op (code.rs:140–151), `Vm::ivcs` for a set that adds a
    slot; `attr_reader` sends: shape and slot in the `Cache` (vm.rs:4137–4144);
  * constants: `Vm::const_caches` (vm.rs:350).
* **Missing** (stage 0 / stage 4 add them, in JIT mode only):
  * the counters above;
  * "was this op ever run" (an empty cache does not tell a cold site from a Fixnum-only one):
    the first versions speculate on the fast case and let the exit counter correct it;
  * `opt_aref` does not record whether it saw an Array or an Integer (both are fast cases,
    vm.rs:3873–3889): compile both tests in the interpreter's order;
  * polymorphism: the cache keeps only the last class; a miss counter per site tells
    megamorphic sites (stage 5; `send(*DISPATCH[@opcode])`, cpu.rb:940, is one and gets a
    lookup in `send_cache`, vm.rs:339, then an indirect call);
  * the function a `yield` site calls (for 4.4).
* `--no-opt` code has `Send :+` instead of `opt_plus`.  The JIT specializes a send whose cache
  holds `Method::Builtin(.., owner, name)` (vm.rs:279) of a known (class, name) the same way, so
  both forms compile to the same code and "`opt_*` is only a faster send" stays true in JIT
  mode.

### 4.6 `unsafe`

The JIT cannot be written without it; it stays in three modules, each
`#[allow(unsafe_code)]` under a crate-level `#![deny(unsafe_code)]`, each entry to be recorded
in docs/unsafe.md in its form when the code lands.  Planned (numbers are estimates):

| # | module | operation | why not safe Rust | safe alternative and its price |
|---|---|---|---|---|
| J1 | `jissan::mem` | `mmap` / `mprotect` / `munmap` of the code region (the declarations and one call each: J1a–J1d in docs/unsafe.md) | FFI; executable memory | none (an interpreter of TOSSAN is not a JIT) |
| J2 | `jissan::mem` | writing code bytes into the region; patching (patch points, entries) | raw memory that is not a Rust object | — |
| J3 | `jissan::mem` (`CodeMem::enter`, an `unsafe fn`; planned for `garuby::jit::enter`, moved because jissan's tests run generated code; garuby calls it from `enter.rs`) | making a function pointer of the trampoline and calling it | code Rust did not compile | — |
| J4 | `garuby::jit::enter` | the helpers generated code calls: `extern "sysv64" fn(*mut Vm, ..)` doing `&mut *vm` | a raw pointer dereference; the Rust frame that entered JIT code still holds its `&mut Vm` (the shape of fiber_os.rs #9: one context runs at a time, and the caller uses nothing it read before the call) | — |
| J5 | `garuby::jit::layout` | the probe of `Vec<Value>`'s field order (stage 4) | reads a `Vec` as three words | a slot vector type of our own with `repr(C)` (the `unsafe` moves into heap.rs and grows), or a mirror pointer next to each `Vec` (8 bytes an object, every Array mutation updates it) |

The helper bodies (`rt.rs`), the KASSAN, the lowering, the allocator and the assembler are safe
code.  The raw-pointer mirrors of 3.2 and 4.1 are made with safe calls (`as_ptr`).
(As built, 5.6: J4 also has the write of the pc through `r13` in `jit_op` (J4e) and the
`set_len` of the frame stack up to the records machine code wrote (J4f): docs/unsafe.md 3.3.)

**What Rust cannot check, in any module**: the generated code itself.  Its obligations are
listed here so that each has a test or an assertion:

1. it stores only into its own frame's registers and the callee's argument slots, below the
   limits checked at the call (3.2), and writes frame records only below the depth check;
2. it reads a heap object only through the index of a value it has just tested to be a
   reference, from the base loaded after the last call (4.1);
3. it keeps no heap value in a machine register or the native stack across a call (3.1);
4. it calls helpers with the System V convention and the stack aligned;
5. the offsets it uses are the build's (`offset_of!`, the probe), never literals.

Checks: (3) by `GARUBY_GC_STRESS` in debug builds (the GC count panics on a stale reference);
(1), (2) by a debug mode of the emitter that adds bounds checks before each store and load
(not made); the TOSSAN verifier rejects a heap-derived value live across a call.

**Exits against the ops** (jit/frames.rs, 2026-12-24 JST; `GARUBY_JIT_CHECK=1`, always in a debug
build, set by every JIT mode of jitfuzz; a failure is a panic).  The registers the interpreter
reads from each pc on are computed from the `Op`s alone (after `compact`, `copy_tails`, fusing),
and compared with the KASSAN that is lowered: a snapshot of an exit or a `Leave` names each
register read from its pc on, in every frame it makes (a frame under an inlined callee: from the
return pc, without the result's register); an op done by the interpreter's code (`Interp` and the
other path of a `Call`, an `Attr`, a flonum op) names those it reads and, in a `Try`, those its
handler reads, with no two values for one register.  The frame of a
builtin iterator has no ops: it names what `Vm::jit_iterate` goes on with, and the frame under one
given a block names the block's environment.  Left out: `self` of a block's frame (from its
`BlockRef`), a
register nothing writes (as the frame was made; an exit gives nil to those of an inlined callee).
It does not see a wrong value in a register that is named, nor what a loop's entry reads: a local
that is only handed from turn to turn is live in SSA and dead in the ops (jitfuzz 1401023).

### 4.7 Code memory and switches

* **Code memory**: one region reserved at start (default 64 MiB of address space,
  `--jit-code-size`), committed as it fills, bump-allocated.  Pages are written while
  read+write and made read+execute before use (`mprotect`; no page is writable and executable
  at once).  Helpers are called through a table in the region (`call [rip + n]`; as built, a
  pool of addresses at the end of each body, 2.6), so the region can be anywhere.
* **Code GC**: stages 2–4 never free (nothing is invalidated, 4.3).  Stage 5: a discarded
  function's code is unlinked (entry op restored, patch points patched) and its bytes are
  reused once no frame on any context's `frames` is in it (each record of a JIT frame names
  its code; the check walks the frame stacks, no native stack walk).  A full region stops
  compiling (the interpreter goes on) and says so in the stats.
* **Switches** (as `--no-opt` / `GARUBY_NO_OPT`, main.rs:9): `--jit` / `GARUBY_JIT=1` (off by
  default: question 6); `--jit-threshold=N` / `GARUBY_JIT_THRESHOLD` (1: compile at the first
  call, for tests); `GARUBY_JIT_STATS=1` (functions compiled, bytes, side exits by reason,
  helper calls by op: the check that a run did use the JIT, as the GC count is for stress);
  `GARUBY_JIT_EXIT_STRESS=N` (every N-th guard execution takes its side exit: the deopt paths'
  equivalent of GC stress); `GARUBY_JIT_EXIT_LIMIT=N` (5.4: an exit taken N times gives its
  body up; 0: never); `GARUBY_JIT_CHECK=1` (4.6: each body's exits checked against the ops); `--jit-dump=kassan,tossan,asm` (asm as hex bytes and offsets; `objdump -D
  -b binary -mi386:x86-64` reads them: no disassembler dependency).
* **Tests both ways**: `tests/run.rs` runs every program of `tests/rb` plain, under GC stress,
  with a small heap and without opt (run.rs:42–56); add JIT (threshold 1), JIT + GC stress,
  JIT + exit stress, JIT + no-opt.  `make test JIT=1` (and `STRESS=1 JIT=1`) for the harness,
  compared with CRuby master as today.
* Stage 0: all of the above exist (jit/mod.rs `Options`; `garuby --help`).  `--jit-threshold`,
  `--jit-code-size` (MiB) and `--jit-dump` do not turn the JIT on by themselves; a wrong value
  ends the process.  `GARUBY_JIT_STATS=1` prints to stderr at the end: the switches, the
  functions and loops that count, were entered and reached the threshold, the sums of the
  counters, the bytes of the maps, and the ten largest counters (`=2`: all); without `--jit`
  it prints `jit: off`.  `--jit-code-size`, `--jit-dump` and `GARUBY_JIT_EXIT_STRESS` are
  parsed and kept (`Vm::jit.opts`) for the stages that use them.  The four test modes are in
  tests/run.rs (`ruby_programs_with_jit*`; `uncaught_exceptions` runs in JIT mode too, so the
  backtraces' lines are checked with the counting ops in the code), `JIT=1` in the Makefile
  sets `GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1`.

## 5. What the interpreter gives up

Stage 0 touches the interpreter's hot paths; its gate is that it costs nothing measurable:

| change | where | expected cost with `--jit` off |
|---|---|---|
| fixed-capacity `regs` and `frames` (3.2) | `Ctx`, `grow`, `push_frame`, `send_op` | none (a bounds check instead of a capacity check); gate: fib / tak / gcd / loop / Optcarrot within ±0.3 % |
| `Value` `repr(transparent)`, mirrors of the stack bases | value.rs, `Ctx` | none |
| the lowering map kept | code.rs, compile.rs | memory: 4 bytes per value and per instruction (measure), or none if made again on demand |
| `Op::Enter` / `Op::LoopHead` / `Op::EnterJit` | code.rs, `slow_op` | none when off (not emitted); when on, one more op per call and per loop turn until compiled |
| `Vm::jit_err`, helper entry points | vm.rs | none |
| stage 4: `objs_ptr` mirror, `#[repr(u8)]` on `Body` | heap.rs | one store per allocation; gate as above |

### 5.1 Stage 0, measured (jit-s0, 2026-12-22)

instructions:u on this machine, 3 runs each (the largest spread of a row is 0.0001 %), `--jit`
off, against master bb5ae7e built the same way:

| bench | master | stage 0, `--jit` off | change | stage 0, `--jit` (nothing compiled) |
|---|---:|---:|---:|---:|
| fib(35) | 10,095,732,546 | 10,095,714,730 | −0.0002 % | 13,440,815,094 |
| tak | 33,153,735,986 | 33,153,838,773 | +0.0003 % | 44,265,894,204 |
| loop | 5,717,665,674 | 5,717,765,867 | +0.0018 % | 11,418,384,313 |
| gcd | 7,041,452,915 | 7,041,556,776 | +0.0015 % | 12,520,558,952 |
| Optcarrot -f 180 (checksum 59662) | 47,806,564,369 | 47,819,200,553 | +0.026 % | 57,009,872,895 |
| `-e 'p 1'` | 17,584,601 | 17,591,357 | +6,756 | 18,255,802 |

(First run of each; all runs are in the report of jit-s0.)  fib per call: unchanged (−18K
instructions over 29.86M calls).  With `--jit` a counting op costs about 112 instructions (fib:
+3,345M over 29.86M calls; loop: +5,701M over 50M turns): it goes through `slow_op`, `opt_op`
and `other_op`.  That is the price of not touching `run` in this stage; stage 2 must not leave
a function counting for ever (todo).  `--dump-code` with `--jit` off is byte-identical to master's
for 393 files (tests/rb, tests/error, Optcarrot's lib, the benches), the prelude included.
The startup count moves by about ±50K with the script's path in both binaries (the same
`p 0`: master 17,542,579 at the trial's path and 17,585,192 as `e.rb`); the difference between
the binaries at one path is +7K to +100K, so the startup gate is read on `-e 'p 1'`.

### 5.2 Stage 2 as built (jit2-light, 2026-12-22)

What differs from the plan above, and what was measured.

* **No `Op::EnterJit`.**  A compiled function's `Op::Enter(n)` has `n >= ENTER_JIT` (1 << 31),
  the rest of the operand being the index in `Jit::entries`; `--dump-code` prints it as
  `enter_jit`.  A new variant of `Op` moved `run`'s code though `run` does not name it: gcd
  without `--jit` 7,041.56M -> 7,083.69M (+0.6 %, one more instruction in
  `opt_neq_imm_branch`).  So BASSAN and the op set are unchanged.
* **A body returns one word**: the frame's value (the frame is still on top; `enter_jit` pops
  it as `leave` does), `CONT` (0x54: the interpreter goes on with the frame on top at its pc)
  or `EXC` (0x44: the error is in `Vm::jit_err`).  A side exit and an exception do **not**
  nest `run`: `enter_jit` returns to the `run` that dispatched the `Enter`, which reloads or
  unwinds.  Only an `Interp`'d op that pushes a frame (a send) runs that frame in a nested
  `run`, as `invoke` does.
* **Snapshots**: `Kassan::Snapshot` is an instruction; guards name it (`@vN`) and share it, one
  per specialized op.  Its record (`Snap`) is the pc to resume at and the places.  Lowered, an
  exit is its moves, `mov r10, id` and a jump to a tail shared by the helper's stubs (jissan);
  the moves are still code, not data (todo).
* **The builder** (jit/build.rs) types `opt_plus minus mult div mod and or lt le gt ge eq neq`
  when the lowered op at that pc is the `opt_*` op: a redefinition guard (a byte of
  `Vm::redefined`), Fixnum guards unless a constant, a typed op's result or a guard in a
  dominating block proves it, then the op.  `+ - *` leave on overflow; `/ %` call a leaf
  helper that answers 0 for "not this path" (jissan has no `idiv`).  A comparison used once by
  its block's branch is fused.  Everything else is `Interp`.
* **`jit_op`** (jit/rt.rs, a child module of `vm`) does the op as `run` does: the ops `run`
  handles in line are repeated there (`jit_step`), the rest goes to `slow_op`.
* **Counting ops end**: at the threshold `Enter` becomes the compiled form, or `Jump` to the
  next op if the compile failed; `LoopHead` becomes the compiled form of the loop alone
  (5.11), or `Jump` if that failed.
* **Checks at each compile**: KASSAN's verifier (2.2's rules and C10: no effect between a
  snapshot and a guard that names it), jissan's, and `lower::check` (every register `jit_op`
  reads is stored before its call; nothing that may be a heap reference is without a home).
* **A size limit**: a function of more than 10,000 BASSAN instructions is not compiled
  (`jit::MAX_INSTS`): jissan's allocator and emitter are quadratic in a function's size (todo).
* **Patch points** (C10): jissan emits a 5-byte nop for `Op::PatchPoint`
  (crates/jissan/src/x64/emit.rs, `self.a.nop5()`); stage 2 emits none.

instructions:u on this machine, the least of 3 runs:

| bench | master 8f2e6bb | stage 2, `--jit` off | stage 0, `--jit` | stage 2, `--jit` |
|---|---:|---:|---:|---:|
| fib(35) | 10,095,714,425 | 10,095,739,832 | 13,440,815,094 | 16,113,777,414 |
| tak | 33,153,838,997 | 33,153,864,068 | 44,265,894,204 | 54,807,492,884 |
| loop | 5,717,766,021 | 5,717,791,249 | 11,418,384,313 | 6,368,411,526 |
| gcd | 7,041,557,662 | 7,041,583,018 | 12,520,558,952 | 3,461,834,276 |
| Optcarrot -f 180 (checksum 59662) | 47,819,213,591 | 47,834,028,720 | 57,009,872,895 | 96,354,599,340 |
| `-e 'p 1'` | 17,591,474 | 17,615,964 | 18,255,802 | 18,280,300 |

* **gcd: 3.46G, the gate (<= 2.5G) is not met.**  Where it goes: the caller's loop, still
  interpreted, is about 1.27G; entering and leaving machine code is about 116 instructions a
  call; a turn of the loop is about 48, half of it the `%` helper with the stores and reloads
  around its call (the estimate of 14 a turn assumed `idiv` in line and no redefinition
  check).  Next: `idiv` in jissan, one flag for "an Integer operator is redefined", Fixnum
  guards through loop parameters, a cheaper entry (todo).
* **fib, tak and Optcarrot are slower under `--jit` than in stage 0**: every op that is not a
  Fixnum op is a call of `jit_op` (stores, call, a check, reloads), and every send from machine
  code nests a `run`.  Stage 3 (calls) and 4 (heap ops) remove both; until then `--jit` is for
  tests.  Nothing is left uncompiled on purpose: the tests should meet every path.
* Without `--jit` nothing moves: the five benches are within +0.03 % of master, `p 1` +24K.

rubyharness, `JOBS=2`, the same binary and the same skip list both ways (`tools/known-hangs.list`
and three files whose CRuby reference needs more than the run's memory cap: todo):

| | PASS | FAIL | CRASH | WCRASH | TIMEOUT | REF_TIMEOUT | REF_BAD |
|---|---:|---:|---:|---:|---:|---:|---:|
| `make test` | 420,558 | 472,070 | 0 | 0 | 1 | 1 | 1 |
| `make test JIT=1` | 420,558 | 472,070 | 0 | 0 | 1 | 1 | 1 |

The lists of failing lines are the same.  `make test JIT=1 STRESS=1` was not run.

### 5.3 Float ops (built: jit3-float, 2026-12-22)

The cost of Float arithmetic is dispatch, not boxing (a Float op is a send to a builtin, about
452 instructions: `~/ruby/src/trials/2026-12-22-garuby-float-alloc-profile/README.md`), and a
Float is mostly a flonum, an immediate (`v & 3 == 2`, value.rs).  So the typed ops take the
form of the Fixnum ones, on the same `opt_plus` / `opt_minus` / `opt_mult` / `opt_div` and the
six comparisons.  Every KASSAN value stays a tagged word with a register; doubles exist in the
lowering only.

**KASSAN** (jit/kassan.rs; `Num` is `Fix` or `Flo`):

* `GuardFlonum { v, state }`: `v & 3 == 2`, else the exit of `state`.  Proved as
  `GuardFixnum` is (a typed op's result, a guard in a dominating block, a loop's parameter
  that `hoist` guards before the loop); a flonum constant needs none.
* `GuardNotRedefined { op, class, state }`: `class` says whose bit of `Vm::redefined[op]` is
  tested (`INTEGER_FLAG`, `FLOAT_FLAG`).  The builder's set of operators known not to be
  redefined has a bit per (op, class).
* `FloatArith { op, dst, a, b, state }` (`Add Sub Mul Div`): leaves by `state` if the result
  has no flonum.  `dst` is a flonum wherever it is read.
* `FloatCmp { op, dst, a, b }`: no exit; fused into the branch like `FixnumCmp` (`ucomisd`;
  NaN compares false, `!=` true; a flonum is never NaN, but the test is jissan's general one).
  `==` and `!=` too (Float's `!=` flag is set when `==` is redefined, as Integer's).
* `FloatOrInterp { op, bop, dst, a, b, inst, uses }`: **the flonum op that does not leave**.
  It is `Interp` (same `inst` and `uses`, it has an effect, it clears what is known about
  redefinition, its result is anything) with the case of two flonums in line.  Used where
  the site is known to see Floats that are not that case now and then (below): one -0.0 in a
  row of mandelbrot would otherwise send the rest of the call to the interpreter.
* Mixed operands (a flonum and a Fixnum) are not typed: such a site is `Interp`
  (docs/todo.md).  `%`, `&`, `|` have no Float form.

**Which form a site gets** (`build.rs` `guess` / `typed_at`, in reverse postorder).  A value is
*sure* to be of a class (a constant, a typed op's result) or *thought* to be (a block
parameter: what the arguments decided so far are, i.e. a loop's parameter is what the loop is
entered with; the result of a `FloatOrInterp`).  By what the profile saw at the site:

| profile | form |
|---|---|
| `SAW_FLONUM` alone | `FloatArith` / `FloatCmp` |
| nothing | Float if an operand is sure to be a flonum, or one is thought to be and none a Fixnum; else Fixnum (as before) |
| `SAW_FIXNUM` alone | Fixnum, unless a body was given up (as before) |
| `SAW_FLOAT`, with `SAW_FLONUM` or both operands thought flonums | `FloatOrInterp` |
| `SAW_FIX_FLO` alone or `SAW_FLO_FIX` alone (since jito3-float, docs/jit-opt.md 9), for `+ - * /` and `< <= > >=`, and for `==` / `!=` (docs/jit-opt.md 10); nothing, with one operand sure of each class | `IntToFloat` of the Fixnum, then `FloatArith` / `FloatCmp` |
| anything else; one operand sure a Fixnum and one sure a flonum | `Interp` |

In a function's last body (`MAX_BODIES`) every Float form is `FloatOrInterp`: no Float op can
make it leave, so a third surprise does not hand the function to the interpreter for good.
A site typed for flonums without the profile having seen them is marked `SAW_FLONUM` when
the body is installed (what a body assumes counts as seen: an exit there teaches nothing).

**Guards before loops** (`hoist`, 5.4) are per class: a header parameter that typed ops read
as a flonum is one on every turn if it is on entry and every back edge passes a flonum (a
constant, a `FloatArith` result, such a parameter, a value from outside); `Pre` runs
`GuardFlonum` / `GuardFixnum` and the redefinition guards of both classes.  A loop where a
value is needed as both is not hoisted, nor is one with a `FloatOrInterp`.

**The lowering** (jit/lower.rs):

* unbox (CRuby's rb_float_flonum_value): the word less its sign bit, rotated right by 3
  (`sar 63; add; ror 3`: the tag 10 less the sign bit is the two low bits of the rotated
  double); the flonum 0.0 (`0x8000_0000_0000_0002`) is compared for and gives the bits 0.
  8 instructions.  A value's double is kept (`Lower::dbl`) for the KASSAN blocks its block
  dominates, so a value is unboxed once on a path, and a `FloatArith`'s result not at all
  (its double is the one that was boxed).  Doubles live in xmm registers, across calls in
  the native frame; they are no roots.  (Since jito3-float an exit can store one: a
  `FloatArith` result that only float ops and snapshots read is not boxed at all and does
  not leave, docs/jit-opt.md 8.)
* box (rb_float_new_inline): the bits rotated left by 3 plus their sign bit must end in 10
  (`rol 3; shr 63; add; lea -2; test 3`); the word of 2^-255 (which is 0.0's) leaves; the
  bits 0 give 0.0's word.  12 instructions on the way through, in two more TOSSAN blocks.
* so a `FloatArith` on values already unboxed is `mulsd` and the box, about 14 instructions,
  3 more with a redefinition guard; an operand from a register adds `GuardFlonum` (3) and
  the unbox (8).
* `FloatOrInterp`: one test for "Float's operator is the builtin and both are flonums"
  (`(redefined[op] & 2) | (a - 2) | (b - 2)` has nothing under 3), the unboxes, the op, the
  box whose failures go to the block that stores the operands and calls `jit_op`, as `Interp`.
  About 40 instructions when it stays in line.
* jissan: `BinOp::Rol` / `Ror` (`rol` / `ror` by an immediate or `cl`).

**The interpreter's side.**  `flo_op` (vm.rs) is the Float case of the four arithmetic ops and
`< <= > >=`, shared by `run` (two flonums, in line), `jit_step` (the same, for `Interp`) and
`Vm::opt_float` (also a flonum with a Fixnum of at most 2^53, on the way to the send).
**`run` does its flonum ops in JIT mode too** (it did not until this stage: 280 instructions
an op instead of 55), and records nothing.  So the profile does not see flonums by itself;
what it needs it gets in three ways:

1. *The guesses above*: constants and what loops are entered with type most local Float code
   in the first body (mandelbrot: one body, no exit).
2. *Learning after an exit* (`Vm::jit_exit_learn`, jit/rt.rs).  A body leaves at an op with
   two flonums where the profile has none (a site typed for Fixnums by default), or before a
   loop (`Pre`: the guards are of the loop's ops): `FLOAT_PROFILE_FLAG` (bit 15 of
   `Vm::redefined`, no class's; `run`'s flonum case tests it with Float's bit in one mask) is
   set for the next `LEARN_OPS` (65,536) Float ops that come to `opt_float`, which records
   `SAW_FLONUM` / `SAW_FLOAT` for them (`Vm::jit_saw`).  The first thing recorded that is new
   to the function that left gives its body up at once (`Jit::learn_for`), and the next body
   is built when the function is entered `threshold` times again, from what the interpreter
   saw meanwhile.  Machine code tests `FLOAT_FLAG` only.
3. *What the send records*: two Fixnums at a site that saw flonums are recorded at the exit
   (`run` would not); a Float that is no flonum (operand or result) goes through `opt_send`,
   which records `SAW_FLOAT` (two flonums whose send ran: the result has none, or the
   operator is redefined; `SAW_FLONUM` only for `==` / `!=`, which have no case in `run`),
   and after an exit at a Float site that too gives the body up at once: the next one has
   `FloatOrInterp` there.

A body given up for the exit limit at a `Pre` (its guards failed and taught the profile
nothing: Fixnums in a loop typed for flonums) gets no guards before loops in the function's
next body (`Jit::no_hoist`): they are at their ops, where an exit sees the operands.

**Numbers** (`perf stat -e instructions:u`, min of 3, the development machine; before =
811300d).  `--jit`: mandelbrot 12,052,581,858 → 1,946,520,655 (one body, no exit; without
`--jit` 6,915,969,447), nbody 21,525,755,962 → 14,900,720,474 (without 14,984,664,308: its
Float ops are in line, the ivar reads and attr sends around them are `Interp` until the
stage's next bundle).  The micro benchmarks of
`~/ruby/src/trials/2026-12-22-garuby-float-alloc-profile/micro` under `GARUBY_JIT=1`, per op
in the interpreter (top level, never compiled): `fadd` 282 → 55, `fgt` 274 → 45, `fgtbr`
316 → 54 (what they are without `--jit`); `iaddf` (a flonum and a Fixnum) 298 → 302.
Without `--jit` the 11 benches are within 0.02 % of before (`run` has no new instruction).
The tests: `tests/rb/jit_float.rb` (results with no flonum, -0.0, NaN, Infinity, 2^-255,
operands that change class, redefinition before, after and in a loop, coerce); nine
one-line wrong edits of the lowering (the 0.0 of the unbox and of the box, the tag tests,
the sign bit, Integer's bit for Float's, `<` as `<=`) each made it differ under `--jit`.

### 5.4 Stage 2, second round (jit2-gate, 2026-12-22)

The gate, and what was left of the user's decisions on docs/jit-survey.md (C4, C8, C10).

**gcd under `--jit`: 3,461.8M -> 2,225.6M (the gate: <= 2,500M).**  A turn of gcd's loop was about
48 instructions and is 15 (`cmp je` in the header; `lea lea mov cqo idiv mov xor cmp jge`, then
`add mov mov jmp`).  The caller's loop (interpreted, about 1.27G) and the way in and out of
machine code (about 116 instructions a call) are as they were: `enter_jit` itself is about 60
instructions, 14 of them the registers it saves, the rest the frame's bounds and the result;
less needs `run` to call the body itself (stage 3).

* **Division in line.**  jissan has `BinOp::Div` / `Rem` (`cqo`, `idiv`).  The fixed registers
  are the allocator's business in one place: a value live across a division may not have
  `rax` or `rdx` (`Target::div_regs`, a mask per value that the scan and the eviction respect),
  the result is hinted to the register the machine leaves it in, and the emitter moves the
  divisor to `r11` if it is an immediate or in one of the two.  The lowering divides 2n by 2m
  (the quotient is n / m, the remainder twice n mod m; 2m is never -1, so only m = 0 must be
  excluded, by a guard, or by nothing in a block that only the arm of `b != 0` enters).
  Ruby rounds down: when the signs differ the result is corrected on a path of its own
  (two more TOSSAN blocks; `Lower::cur` is the block being filled, which is no longer the
  KASSAN block's own).  -2^62 / -1 leaves by the overflow of the retagging.
* **Redefinition guards once.**  The builder keeps the set of operators known not to be
  redefined (a bit per `BinaryOp`): a `GuardNotRedefined` adds one, an `Interp` clears all,
  a block starts with what all its predecessors end with.
* **Guards before a loop** (`build.rs` `hoist`, `Pre`).  A loop whose instructions are all
  typed ops (no `Interp`: nothing in it can redefine an operator, and nothing has an effect)
  and that is entered by jumps only runs, at the end of each entering block: the redefinition
  guards of its operators, and `GuardFixnum` of (a) the entry arguments of the header's
  parameters that typed ops read, if every back edge passes a Fixnum for them (a constant, a
  typed op's result, such a parameter, a value from outside the loop: the largest set that
  holds together), (b) the values from outside that typed ops read.  Inside, those are known.
  The snapshot of these guards is of the frame **after the jump**: it resumes at the
  header's `loop_head` op, and its places put the edge's arguments in the header's
  parameters' registers (the first snapshot whose places are not "each value in its own
  register").  Leaving early is sound because the interpreter redoes the loop from its
  first turn; it is a speculation (a guard may fail for an op that would not have run),
  which the exit limit below bounds.
* **A snapshot only where an op can leave**: a comparison whose guards are all known has none.
* jissan: `add` / `sub` of an immediate into another register is one `lea`.

**Exits are data (C4).**  A stub is `mov r10d, number; jmp tail`.  The tail (one per body and
helper) pushes `r10` (padding) and the seven allocatable integer registers, calls
`helper(vm, number, rsp)` and returns its result as the body's.  jissan reports per stub
where each stored value is when the exit is taken (`Code::stubs`: `Place::Reg(n)` = word n
of the saved registers, `Stack(n)` = word `SAVED_WORDS + n` (the native frame is above them),
`Slot(n)`, `Imm`); a value already in its slot is not listed, and guards with the same exit
and the same places share a stub, as before.  garuby keeps a record per stub (`ExitInfo`,
20 bytes: pc, count, its moves, the native frame's size, its body) and 8 bytes per store
(`ExitMove`: the register, and a place packed in 32 bits; a constant of more than 29 bits is
an index into `Jit::exit_consts`).  `Vm::jit_exit` reads every place, then writes the
registers (the stores are parallel: a value may be in another's register).  The `EXIT_EXC`
exit is a record with no pc.  New `unsafe`: J4d, the saved words as a slice (docs/unsafe.md).
Not there: frames other than 0.  Values in xmm registers and doubles in the native frame
are places since jito3-float (`Place::Xmm`, `StackF64`; `SAVED_WORDS` is 24: the seven
integer registers, a word of padding, xmm0-15; docs/jit-opt.md 8).

**The profile (C8).**  `Jit::profile` is a byte per send site, written by `Vm::opt_send` (the
send of a binary `opt_*` op, i.e. what is left when the op's own case in `run` did not
apply) in JIT mode only: `SAW_FIXNUM` (two Fixnums: an overflow, a zero divisor, a
redefined operator), `SAW_FLONUM` (two flonums), `SAW_FLOAT` (Floats and Fixnums otherwise),
`SAW_OTHER`.  `Vm::opt_float` (5.3) writes `SAW_FLONUM` for the Float ops it does without
the send, and for a Fixnum (|n| <= 2^53) with a flonum `SAW_FIX_FLO` or `SAW_FLO_FIX` (which
operand is the Fixnum; `SAW_FLOAT` before jito3-float's stage 4: the builder reads the two
as `SAW_FLOAT` where it does not type the site, docs/jit-opt.md 9; `jit_profile` writes the two for `==` / `!=`, whose send ran, docs/jit-opt.md 10).  (Since 5.3: two flonums whose send ran are `SAW_FLOAT` but for `==` /
`!=`; `run` does flonum ops itself in JIT mode, unseen; flonum sites are typed.)  Not 0 is the bit "its send ran".  **`run`'s own cases record nothing**, so
that `--jit` off, and the interpreter's fast paths under `--jit`, cost what they did
(`opt_send` tests `jit.opts.on`: 3 instructions on a path of some 450): the profile cannot
tell "Fixnums only" from "never run", and both are typed.  The builder does not type an op
that saw anything but two Fixnums (it is `Interp`: no guard, no exit); in a function one of
whose bodies was given up (below) it types no op whose send ever ran.  Compiled code's
`Interp` ops go through `opt_send` too, so the profile keeps growing after compilation.
The class histogram of send sites is stage 3's.

**Exit limit (C10).**  A body one of whose stubs has been taken `GARUBY_JIT_EXIT_LIMIT`
times (default 100) is given up: its function's `Enter` counts again from 0 and gets a new
body at the threshold, built with the profile as it is then (the op that failed has
usually been through its send meanwhile); the limit doubles for each body, and after the
third (`MAX_BODIES`) the function's `Enter` is a jump for good.  The frames in a body that
is given up go on in it; its code is not freed (no code GC before stage 5 (h)).  Exit
stress turns the limit off (every guard would reach it).
**The counting ops**: `Enter` was already replaced at the threshold (by the compiled form,
or by a jump if there is no body).  A `LoopHead` that reaches the threshold is replaced by a
jump as before, and now the jumps and branches of its function that went to it go to the op
after it: no op is run for it any more (loop.rb under `--jit`: 6,368.4M -> 5,718.4M, without
`--jit` 5,717.8M).  The op stays where it is: the snapshots of `Pre` resume there.

instructions:u on this machine, the least of 3 runs; "before" is this worktree's first build
(master 5c8da68):

| bench | `--jit` off, before | `--jit` off, after | `--jit`, before | `--jit`, after |
|---|---:|---:|---:|---:|
| fib | 10,095,745,680 | 10,095,747,266 | 16,113,783,385 | 16,098,864,855 |
| tak | 33,153,870,181 | 33,153,870,972 | 54,807,499,228 | 54,807,503,780 |
| loop | 5,717,797,285 | 5,717,798,616 | 6,368,417,390 | 5,718,419,356 |
| gcd | 7,041,588,671 | 7,041,589,900 | 3,461,840,365 | 2,225,566,520 |
| Optcarrot `-f 180` | 47,861,865,957 | 47,862,501,326 | 96,382,156,750 | 96,161,205,450 |
| `-e 'p 1'` | 17,622,824 | 17,623,654 | 18,286,783 | 18,287,854 |

fib, tak and Optcarrot under `--jit` are as slow as in 5.2 for the same reason (every op that
is no Fixnum op is a call, every send nests a `run`): stages 3 and 4.

rubyharness, `JOBS=2`: without `--jit` PASS 420,821 / FAIL 473,457 / CRASH 0 /
TIMEOUT 1; `JIT=1` PASS 420,827 / FAIL 473,451 / CRASH 0 / TIMEOUT 1 (the same file both ways,
`t/hand/bf25_invalid_retry_1218.rb`).  Nothing was added to the skip list; the run's memory
limit was 24 GB (the CRuby reference of three files needs 4-8 GB each).

### 5.5 Interpreter ops for stage 3 to know (interp1-attr, 2026-12-22)

- New ops `opt_size` / `opt_length` (one `Op::OptSize`, `code::OPT_LENGTH` in its site operand
  for `opt_length`; `Insn::Size`): `recv.size` /
  `recv.length` with a receiver but self, no arguments and no block.  `run` and `jit_step` have
  an arm for an Array (`(redefined[BOP_SIZE] | redefined[BOP_LENGTH]) & ARRAY_FLAG == 0`);
  String and Hash are in `opt_size` (from `opt_op`).  The builder has no case: they are
  `Interp`.  `to_s` has a redefinition bit too (`BOP_TO_S`, used by the `to_s` op).
- `concat_strings` takes a template literal (the literal parts, `insn::concat_template`) and only
  the `to_s` results as registers: no `new_string` for the literal parts any more.
- attr_writer's inline cache (`send_op_other`): `Cache::args` is the object's shape after the
  set, `nargs` the slot, `fast` the argument's register; hit = same class and serial, same shape
  (not frozen by construction).  The same check inline would be stage 3's `attr_*` in line.

### 5.6 Stage 3, calls: JIT -> JIT (jit3-calls, 2026-12-22)

A send whose inline cache holds a method of required parameters only (`send_op`'s fast call:
`Cache::fast != 0`, `Method::Func`, the callee's frame at most `SMALL_FRAME` registers) is a
native `call` of the callee's machine code.  Every other send (a block, optional or keyword
arguments, a splat, `super`, `method_missing`, a visibility failure, a builtin, `attr_*`) is
`Interp` as before.  What 3.3–3.5 and 4.3 planned differently is said here.

**KASSAN.**  `Call { dst, call, inst, uses = [recv, args..], state }`: "call natively or do the
send": every failed precondition goes to the `jit_op` of the send (`inst`), so the op is the
send whatever happens.  `Kfunc::calls[call]` is the `Callee` (function, owner, name, cref, frame
size, the receiver's class, its cell, the guard), `Kfunc::self_class` the class of `self` the
body assumes.  The builder gets both from `Vm::jit_sites`, which reads the caches when the
function is compiled (a send to `self` that has not run yet, the second `fib` of `fib`, gets
its cache filled as the send would: `send_miss`).  The verifier checks the callee, the argument
count and that a `SelfClass` receiver is register 0.

**The receiver's class** (`RecvGuard`):

| guard | when | code |
|---|---|---|
| `SelfClass` | the receiver is `self` and the cache's class is the class `self` has in the frame being compiled | none: the body is compiled for that class.  `enter_jit_calls` compares `class_of(self)` at the entry from the interpreter (a mismatch: the body is retired and the function's next body assumes no class, `Jit::poly`); a native caller's cell is keyed by the class |
| `Fixnum` | the cache's class is Integer | `test recv, 1` (a Bignum goes to the send) |
| `Class` | else | the helper `jit_class(vm, recv)` and a compare.  Not a heap read in line: the heap's layout changes between stages 3 and 4 (docs/heap2.md); then it is a load and a compare |

**The call** (`lower::call`, `lower::frame_record`; fib's first call, in the order emitted):

| | instructions |
|---|---|
| the patch point (5 bytes of `nop`; below) | 1 |
| the guard (`SelfClass`) | 0 |
| depth and room: `cmp r13, [r12 + ec.jit_limit]; jae slow` | 2 |
| the caller's pc into its record (backtraces, handlers) | 1 |
| the receiver, the argument, nil into the callee's other registers (frame 4: 4 stores) | 4 |
| the record: `base` (load, add, store), `func`, `pc`+`dst`, `blk`+`own`, `cref`, `flags`, `owner`, `mid` (7 stores), `home = ++frame_serial` (4) | 14 |
| `add rbx; add r13; call [r12 + cell]; sub r13; sub rbx` | 5 |
| `cmp rax, EXC; je` and the moves and reloads the allocator makes after a call | 5–7 |

`frame_record` is the one place that writes a record (5.7: the caller's pc and the record are
one store since, 15 instructions less).  The
flags are `ENTRY | IS_HOME | NATIVE`.

**Cells and the thunk** (the callee not compiled, or its body discarded).  A call does not
name a body: it calls through a *cell*, a word in the VM (`Jit::cells`, 1024 of them, at a
fixed offset from `r12`) for a (function, class of `self`) pair.  The cell holds the
function's live body if it may be called natively (below) and takes such a `self`, else the
*thunk*: machine code that calls `Vm::jit_run`, which runs the frame the caller pushed in a
nested `run` (its `Enter` counts, so the callee is compiled when it is hot, and
`Jit::refresh_cells` puts the body in the cell).  So nothing in a caller is patched when a
callee is compiled, given up or retired, and a caller never waits for its callee.  A body is
callable natively if (a) its native frame is at most `MAX_NATIVE_WORDS` (7) words (so that
`MAX_FRAMES` nested calls stay inside a fiber's 1 MiB margin of machine stack), and (b) it is
`native`: made with calls of its own or when a cell for its function existed.  A body made
before anything called its function natively is not: its `jit_op` (`enter::jit_op_top`) takes
the frame from the top of the frame stack and brings nothing up to date (nbody's hot function
is such a body: no instruction more than before).  When a caller gets a cell for such a
function, the callee's body is retired (not counted as given up) and its next one is `native`.

**The frame stack's length and `sp` are not kept by machine code.**  A native call writes the
record and advances `r13`; it does not touch `Vec::len` of `frames` nor `ec.sp`.  Helpers get
`r13` (the stub's code passes it too): `jit_op(vm, pc, frame)` writes the pc through it, does
the ops `run` has in its loop (`jit_step`: registers and heap only, no allocation), and only
before `slow_op` sets the length (`jit_sync`: `Vec::truncate`, or `set_len` up to a record
machine code wrote, docs/unsafe.md J4f) and `sp = base + code.frame`.  `jit_exit` and
`jit_run` do the same.  So the roots are right at every collection (a collection happens
only under `slow_op`, `jit_exit`'s interpreter or the thunk's `run`).  3.3's "one store of
`r13` before a helper call" is not needed: `r13` is an argument.

**Depth and room in one compare.**  `enter_jit_calls` (the entry of a body that calls natively
or assumes a class: `Enter`'s operand has `ENTER_CALLS`, so `enter_jit`'s bounds check sends
it there and other bodies pay nothing) reserves `NATIVE_ROOM` (4096) registers past the frame
and sets `ec.jit_limit` to the address of the last record a native call may be made from:
`min(MAX_FRAMES - 1, n - 1 + room / SMALL_FRAME)` (each native callee has at most
`SMALL_FRAME` registers).  Past it the call is the send, and the interpreter raises
SystemStackError as ever (same message, same depth: tests/rb/jit_calls.rb 9), runs the handlers of a signal
(which makes the limit 0: docs/interrupts.md; the word is `Vm::ints.jit_limit` since), or grows the
registers.  The limit is the context's (a Fiber has its own) and is restored on return.  This
decides todo "stage 3: the length of `regs`": (b), one compare, with the initialized end and
the frame limit folded into one address.

**Returns and leaving (3.4, 3.5).**  A native callee returns a `Value` or `EXC`, never
`CONT`: nothing under it could go on with its frame.  A frame flagged `NATIVE` that leaves its
machine code (`Vm::jit_leave`: a side exit, an op that pushed frames the interpreter must run,
an exception at the `EXIT_EXC` exit) is finished in Rust:

* an exception: one step of `unwind` for the frame (it is `ENTRY`).  A handler of the frame:
  it goes on there; the frame is the target of a `return` / `break`: its value is returned
  normally; else `EXC` with the frame gone;
* then `NATIVE` is cleared and a nested `run` finishes the frame; its value (or `EXC`) is what
  the callee's body returns.  The caller does not notice.

So a side exit of a callee nests one `run` (and its machine stack) per exit that is live;
depth is bounded by `MAX_FRAMES` and by `run`'s own stack check.  Not nesting would need the
caller's frames to leave too (stage 5's deopt of several frames); bundle 4 looks at speed.
`break`, `return` from a block, `throw`, `retry`, `ensure` through native frames are these
steps, one frame each (tests/rb/jit_calls.rb 10, 11).

**Invalidation: patch points, not a serial compare (4.3).**  Before each native call there is
a patch point (5 bytes of `nop`, its exit resumes at the send).  The VM tells the JIT where
`Vm::serial` changes, if any body assumes something (`Jit::has_deps`: `Jit::deps` is not
empty.  It was "a body with native calls exists" until 2026-12-23, and a body with nothing but
`attr_*` methods in line, 5.14, was not told; tests/rb/jit_attr_only.rb).  So **an assumption
about the method tables goes into `Jit::deps`**, and nothing else is needed for it to be told:

| event | hook | bodies made invalid |
|---|---|---|
| a method defined, removed, undefined, its visibility changed (`methods_changed(mid)`) | `jit_methods_changed(Some(mid))` | those with a native call of a method of that **name** (`Jit::deps`: body, class, name) |
| include / prepend / extend (`mix_in`), a class copied, the rest | `jit_methods_changed(None)` | all with native calls |
| an object gets a singleton class | `jit_class_changed` (`Vm::singleton_class`; for a class, `meta_of_singleton`) | those that assume the class it had for `self` and may be running with it as `self`: the function of a frame, in any fiber, whose `self` it is.  Their functions' next bodies assume no class (`Jit::poly`).  A receiver that is not `self` fails its class guard; a `self` of a later entry is compared there |
| singleton classes released (their numbers are reused) | `jit_classes_released` | those that name a dead class (a call's or `self`'s) |

The third row was "none" until 2026-12-23, by the argument that the singleton class has no
method until one is defined, which the first rows see.  They see it by name: with `def go; bar;
def self.baz ...; bar; end` and a `bar` that calls `baz`, `go` depends on `bar` only, and its
second call of `bar` went to the cell of (`bar`, the old class), whose body calls the class's
`baz` (tests/rb/jit_self_singleton.rb).  The other ways weighed: a compare of `self`'s class
before each call (a load and a compare in every call of fib and tak), and one after each op
that may run Ruby code (the same there: every call is such an op).  Finding the frames costs
machine code nothing; it costs a look at every frame of every fiber when an object gets its
singleton class and a body assumes its class (else a pass over `Jit::info`).  A builtin's
loop over a block compares the class once (`BlockCall`, 5.13): `each`, `map`, `times`, `step`
run no Ruby code between two calls of the block, so the block has a frame whenever its
`self` can change; a builtin that runs some must not use `block_call`.

Invalid: the body's patch points become jumps to their exits (`jissan::Jit::patch`), so a
frame in it leaves at its next native call (not before: until then it has called nothing it
assumed); the body is retired (`Enter` counts again, its cells hold the thunk) and not counted
as given up.  After `MAX_REDONE` (8) such bodies a function gets no native calls.  By name and
not by (class, name): coarser than 4.3's plan, finer than the serial (one `def` invalidates
only the callers of that name).  A guard on the serial in line was the other choice: +2
instructions a call, and nothing to build on for stage 5.

**Sends that fill their cache after the body was made** (`Vm::jit_late`, from `send_miss`):
the body is retired (at most `MAX_RELINKED` = 4 times a function) and the next one calls
natively.  Nothing on the path of a send that hits.

**Fibers.**  Checked, not disabled: native frames are on the machine stack of the fiber that
runs them, `jit_limit`, `frames` and `regs` are the context's, and a switch happens inside a
helper (`slow_op`), with every frame's length and `sp` brought up to date first.
tests/rb/jit_calls.rb 13 (yield from a native recursion and resume, two fibers in turn, an
Enumerator, SystemStackError inside a fiber), also under GC stress and exit stress.

**GC.**  Unchanged: roots are `regs[..sp]` and the frame records; machine code holds no heap
reference across a call (the callee's registers are written before the call, nil in those the
callee has not written yet).

**`GARUBY_JIT_PERF_MAP=1`** writes `/tmp/perf-<pid>.map` (`start size name` per body, the
thunk too) for `perf report`.

**TOSSAN.**  New: `Test::CmpMem` (compare with a word in memory), `Op::CallJitMem` (call
through a word in memory); the exit stub's code passes `r13` as a fourth argument.

**Numbers** (instructions:u on this machine, min of 3, `--jit`; before = 9b27224):

| bench | `--jit` before | `--jit` after | no `--jit` before | no `--jit` after |
|---|---|---|---|---|
| fib | 16.10G | 1,796,203,618 | 10,095,798,247 | 10,095,806,650 |
| tak | 54.81G | 6,171,614,935 | 33,153,821,482 | 33,153,830,362 |
| loop | 5,718,432,362 | 5,718,442,451 | 5,717,753,801 | 5,717,763,448 |
| gcd | 2,225,558,748 | 2,216,592,440 | 7,041,541,954 | 7,041,550,814 |
| Optcarrot (checksum 59662) | 96,143,658,303 | 63,171,130,438 | 47,822,291,356 | 47,822,281,387 |
| nbody | 14,900,720,474 | 14,875,267,500 | 14,984,664,308 | 14,984,673,564 |
| mandelbrot | 1,946,520,655 | 1,946,556,168 | 6,915,969,447 | 6,915,979,255 |
| binary_trees | 12,457,761,791 | 9,658,341,453 | 9,409,824,181 | 9,409,829,683 |
| alloc_small | 21,763,610,234 | 21,723,680,461 | 20,049,057,001 | 20,049,083,714 |
| blocks | 6,664,247,495 | 6,506,471,968 | 3,696,654,707 | 3,696,664,515 |
| yield | 9,972,588,359 | 9,722,332,957 | 5,817,758,631 | 5,817,767,264 |

Both gates of the stage are met: fib 1.796G <= 1.80G, tak 6.17G < ZJIT's 6.47G.  loop and
mandelbrot under `--jit` are up by 10K and 36K: the start (`p 1`: 17,644,794 -> 17,654,029
without `--jit`, 18,318,306 -> 18,327,673 with: the cells are in the VM) and, with machine
code, the thunk compiled with the first body.  Nothing in their loops changed.

fib is 29,860,703 calls: 60.2 instructions a call with the start, 59.5 in machine code (a
call that recurses runs 105, a leaf 14).  A call, averaged: the patch point 1, depth and room
2, the caller's pc 1, receiver, argument and nil-fill 4, the record 14 (`base` 3, the
constants 7, `home` 4), `call` / `ret` with the pins and the native frame 8, the `EXC`
compare 2, moves and reloads of the result and of what lives across the call about 4, the
class guard and the counting of `Enter` 0 (a native call enters the body past the
interpreter); the rest (about 23) is fib's own compare, two subtractions and addition with
their redefinition and Fixnum guards.

**Checked.**  tests/rb/jit_calls.rb (15 groups: recursion, redefinition while the caller
runs, `remove_method` / `undef_method`, prepend / include, singleton methods and classes,
visibility, `method_missing`, several receiver classes, SystemStackError's message and depth,
backtrace lines and handler ranges, `break` / `return` / `throw` through native frames,
`binding`, fibers, a callee that leaves its machine code, GC in callees) and
jit_semantics_probe.rb give CRuby master's output without `--jit`, without `opt_*`, and with
`--jit` at threshold 1 and 30, under GC stress, with exit stress 3 and 1, without `opt_*`
(`cargo test`); tests/run.rs `jit_native_calls` (the sites, the cells and the patching in
`GARUBY_JIT_STATS`).  Of 21 one-line breakages of the call's code, the helpers and the hooks
(no patch point, the class guard always true, no `EXC` compare, the caller's pc one less, no
nil-fill, arguments swapped, no limit compare, a wrong name / flags / base / `blk` in the
record, no `home`, the hooks of `methods_changed`, `mix_in` and the class release removed, no
class check at the entry, no `sp` in `jit_op`, the two `jit_op` helpers swapped, no
`truncate` on return) 20 fail jit_calls.rb in at least one mode; one does not: keeping
`NATIVE` in `jit_leave` (no path enters machine code again for a frame that left it, until
OSR).  rubyharness t/hand under `--jit` threshold 1, the binary before against this one, file
by file: 16 of 3209 files differ, by time, random numbers, object addresses, the binary's
name, and one by a register read past the arguments (`"ab".center`, wrong before too: todo).
`make test JIT=1`: PASS 421,911 (without `--jit` in the same run: 421,909).

**Not checked.**  Time (no sp4 run); `make test STRESS=1` with `JIT=1` (only `cargo test`'s
GC-stress mode); `perf report` reading the map (the file was looked at once); more cells
than 1024; a native recursion deep enough to reach a fiber's machine stack margin with
bodies of 7 words (the bound is by arithmetic: 10,000 frames of 64 bytes).

**Not done** (todo): calls of builtins and `attr_*` in line; a send in a `Try` terminator;
the class guard in line (waits for the heap, 4.1); redefinition guards as patch points (3
instructions each, fib has 4 a call: about 5 of the 60); the nil-fill and root maps; `home`
assigned lazily; the 1-store frame (the next commit); more than 1024 cells; a callee with a
large native frame runs through the thunk.

### 5.7 Stage 3: the 1-store frame (jit3-calls, bundle 3, 2026-12-22)

docs/jit-survey.md C6.  A native call wrote the caller's pc and the callee's record: 15
instructions of fib's 59.5 a call (5.6).  It writes one word, unless the callee's frames are
known to need their record.

**What machine code writes.**  `mov qword [r13 + 48 + cref], imm32`: the call site's
descriptor number with bit 31 in `cref`, and (the immediate is sign-extended) all ones in
`flags`, which is `COMPACT`: "this record is what machine code wrote, nothing else of it is
there".  The descriptor (`Jit::descs`, one a call site, the same again when the site is
compiled again) has what was 7 immediate stores and more: the callee's function, `cref` and
method entry, **the caller's frame size** (the callee's `base` is the caller's plus it) and
**the caller's pc at the call** (so the caller's pc is not stored either).

**Who reads a `COMPACT` record: nobody but `jit_fill`.**  The interpreter's `Frame` is
unchanged, and so is every reader of it (backtraces, `unwind`, the collector, `binding`,
fibers, `jit_leave`).  Machine code is the only thing that runs between a native call and the
next helper, and every helper that looks at `frames` goes through `Vm::jit_sync` (5.6: it
brings the length up to date).  There, if the top record is `COMPACT`, `jit_fill` makes real
records of the `COMPACT` ones (they are the top ones, each called natively by the one below):
`func`, `cref`, `method` from the descriptor, `base` from the frame below, `home =
++frame_serial`, flags `ENTRY | IS_HOME | NATIVE`, and the descriptor's pc into the frame
below.  So:

* a callee that returns without entering a helper (fib, tak: all of them) costs one store,
  and gets no frame serial: `home` is lazy without any reader of `home` knowing;
* a record made once stays; the next native call at that depth overwrites its `flags`, so a
  stale record is never taken for a live one (a Proc of the frame before is an orphan:
  tests/rb/jit_calls.rb 11 and 16);
* `jit_op` no longer reads the record for an op of `run`'s loop (`jit_step`: an ivar, a
  constant): machine code passes the function (an immediate) and `rbx`, from which the frame's
  `base` is computed, so a frame whose `Interp` ops are all of that kind never gets a record.
  Only when `jit_step` says no is the record looked at (`enter::record_pc`: the pc is set, or
  the record is `COMPACT` and `jit_fill` makes it first).

**A record made by a helper costs more than one written by machine code** (`jit_fill` alone
is about 35 instructions a frame in binary_trees's profile, against 15.  With every call
`COMPACT`, the first version here: Optcarrot `--jit` 63,170.6M -> 69,868.0M, binary_trees
9,658.3M -> 10,333.5M; without the record for `jit_step` ops still 63,833.7M and 9,877.5M).  So
a call site counts the records `jit_fill` makes from its descriptor (`Jit::fills`), and at
`FILLS` (64) the callee's function is marked (`Jit::full`) and the caller's body is
invalidated (patched, as for a method change, but not counted in `MAX_REDONE`): its next
body writes the whole record and the caller's pc at the sites of marked callees, as 5.6 did
(`Callee::full`, `lower::frame_record`).  Such a site first tests that the caller's own
record is made (`cmp qword [r13 + cref], 0`; `jl` to the slow path, where `jit_op` makes it):
under a whole record every record is made, which is what lets `jit_sync` look at the top one
only.  A call site is in one of the two forms for the life of a body; a site whose callee
needs a record once in a thousand calls stays `COMPACT` for a long time, and is then
written whole (never worse than 5.6, but 14 instructions a call more than it could be:
todo).

**The other choices.**  (a) Change `Frame` itself to (descriptor, base, pc, ...) for the
interpreter's frames too: every reader of `func` / `cref` / `method` in vm.rs would go
through the descriptor (a load more on the interpreter's call and return, which CLAUDE.md
says to keep light) for the same count in machine code.  Not taken, so `--jit`-less runs
execute the same instructions as before (the numbers below).  (b) Every native call
`COMPACT` (the first version here): the numbers above.  (c) Decide from the callee's code
when the caller is compiled: the callee is often not compiled yet, and which of its `Interp`
ops are `jit_step`'s is not something the builder knows; the count at run time needs neither.

No `unsafe` added (93 as before): J4e moved from `enter::jit_op` to `enter::record_pc`, and
J4f now relies on `jit_fill` writing a record before anything reads it (docs/unsafe.md 3.3 6).

**Also.**  A body that is not `native` calls `jit_op_top` with two arguments, not four
(nbody, blocks, yield: an instruction or two less at every `Interp`).  The thunk is compiled
when the first cell is asked for (a program without native calls has none).
`GARUBY_JIT_STATS` has a line "frame records" (call sites, records made by helpers, functions
whose callers write them).  TOSSAN: `Test::CmpMem` with an immediate on the left is one
instruction (`cmp [m], imm`, the condition turned round).

**fib(35), a call** (29,860,703 calls; the whole run's instructions:u / calls): 60.15 ->
46.14, 14.0 less: each call wrote the caller's pc (1) and the record (14), and writes one
word.  (The model of docs/jit-survey.md C6 was 52.5 -> about 39 for a path it counted
without the depth check; with 5.8 the measured figure is 41.14.)

**Numbers** (instructions:u, min of 3; before = 268752e, bundle 2):

| `--jit` | before | after | |
|---|---:|---:|---:|
| fib | 1,796.2M | 1,377.9M | -23.29 % |
| tak | 6,171.6M | 4,806.9M | -22.11 % |
| loop | 5,718.4M | 5,718.4M | -0.00 % |
| gcd | 2,216.6M | 2,216.6M | -0.00 % |
| optcarrot | 63,170.6M | 62,669.8M | -0.79 % |
| nbody | 14,875.3M | 14,818.3M | -0.38 % |
| mandelbrot | 1,946.6M | 1,946.2M | -0.02 % |
| binary_trees | 9,658.3M | 9,652.4M | -0.06 % |
| alloc_small | 21,711.7M | 21,642.1M | -0.32 % |
| blocks | 6,505.8M | 6,478.7M | -0.42 % |
| yield | 9,722.3M | 9,672.2M | -0.52 % |

Without `--jit` the 11 are within 40K instructions of before (the interpreter's `Frame` and
its paths are not changed; fib 10,095,807,324 -> 10,095,801,681, Optcarrot 47,822,289,297 ->
47,822,276,867), and so is `p 1` (17,654,275 -> 17,647,958; `--jit` 18,328,194 -> 18,321,884: the thunk).  loop is not compiled (a loop
of `<main>`): 5,718,442,254 -> 5,718,436,928.

**Checked.**  tests/rb/jit_calls.rb 16 and 17 (new: `caller` and `caller_locations` four
native frames deep with line numbers, `binding` of a native frame and its use after,
Procs made in native frames and called after them, an orphan `return`, a non-local `return`
and a lambda's through native frames, backtraces of `raise` and of a builtin's error,
`Fiber.yield` three native frames deep, `GC.start` under native frames, `throw`, `ensure`;
then the same 300 times each, so that the sites are written whole, and a frame without a
record that calls a callee with one) in the 8 modes of 5.6 against CRuby master.  Each of
these one-line breakages is caught by the tests (run on the tree with 5.8 too): no patch
point at a call; in a whole record the caller's pc one less, the method's name, no `home`,
the base one more; no nil in the callee's other registers; `jit_op` without `sp`; in the
descriptor the caller's pc one less, the frame size one more; in `jit_fill` no serial,
another method name, no pc for the caller, only the top frame made, no `NATIVE`; `jit_sync`
that never calls `jit_fill`; a whole record written over a caller's `COMPACT` one (no test);
another site's descriptor stored; another function passed to `jit_op`.  Not caught: no pc
set after `jit_fill` in `jit_op` (the ops that can raise or call set the pc themselves:
`send_op`, `other_op`, `invoke_block_op`).

**Not checked.**  Time on sp4.  `FILLS` was chosen once (64), not tuned.  A call site that
alternates (its callee needs a record in some phases only).

### 5.8 Redefinition guards as patch points (jit3-calls, 2026-12-22)

`GuardNotRedefined` was a load, a test and a branch (fib: 4 a non-leaf call).  With the
invalidation of 5.6 it is a patch point: a 5-byte nop, patched to a jump to the guard's exit
when the operator is redefined.

* When a body is compiled, the operators its guards name (`Jit::redef_deps`: body,
  operator, Integer's or Float's bit of `Vm::redefined`) must all be not redefined;
  otherwise the body gets the guards as before (they fail, and the exit limit gives it up).
* `methods_changed` and `mix_in` compare `Vm::redefined` before and after
  (`Vm::jit_bops_redefined`, only when some body has such patch points): a bit that came on
  invalidates the bodies that name it (`jit_invalidate`, counted in `MAX_REDONE`).
* Why the patch point is in time: KASSAN's builder puts a guard before a typed op unless
  one dominates it with no `Interp` and no `Call` between (`Build::redef`), and an operator
  can only be redefined inside one of those (or in another body's frame, which returns into
  this one after a `Call`).  So between the redefinition and the next typed op of any frame
  there is a guard, now a patch point, already patched.  A guard hoisted before a loop is
  one for a loop without `Interp` or `Call`: nothing redefines anything while a frame is in it.

fib(35), a call: 46.14 -> 41.14 (4 guards of 3 instructions -> 4 nops, and what the
allocator does with the register that was the load's).

**Numbers** (instructions:u, min of 3; before = 5.7):

| `--jit` | before | after | |
|---|---:|---:|---:|
| fib | 1,377.9M | 1,228.5M | -10.84 % |
| tak | 4,806.9M | 4,459.6M | -7.23 % |
| loop | 5,718.4M | 5,718.4M | +0.00 % |
| gcd | 2,216.6M | 2,204.5M | -0.54 % |
| optcarrot | 62,669.8M | 62,399.6M | -0.43 % |
| nbody | 14,818.3M | 14,699.9M | -0.80 % |
| mandelbrot | 1,946.2M | 1,833.5M | -5.79 % |
| binary_trees | 9,652.4M | 9,633.4M | -0.20 % |
| alloc_small | 21,642.1M | 21,617.4M | -0.11 % |
| blocks | 6,478.7M | 6,464.6M | -0.22 % |
| yield | 9,672.2M | 9,592.3M | -0.83 % |

Without `--jit`: within 40K of 5.7's before (fib 10,095,807,227, Optcarrot 47,822,281,043);
`p 1` 17,653,669 (`--jit` 18,327,439): 5.7K more than 5.7, not looked into (the two hooks are a compare each).

**Checked.**  tests/rb/jit_calls.rb 18 (new: `Integer#-`, `Float#-` and `Integer#+`
redefined by a block called from a native callee while the caller's loop and the frames
between are in bodies with typed ops of it, the definition taken back and the bodies made
again, 12 times over (past `MAX_REDONE`); `Integer.prepend` of a module with `*`) and the
redefinition tests of jit_fixnum.rb / jit_float.rb, in the 8 modes.  Breakages caught: no hook in `methods_changed`; none in `mix_in`; patch
points in a body compiled while the operator is redefined; the patch point left out.

**Since O7 (docs/jit-opt.md 10)** a send of a known builtin (`Math.sqrt`, `Float#abs` / `-@` /
`to_i` / `to_f`, `Integer#to_f`) is a patch point of the same kind: `guard_method dN`, with
(class, name) in `Kfunc::deps` and `Jit::deps`, patched by `Vm::jit_methods_changed` as a
native call's dependency is.  KASSAN's instructions for them: `guard_is`, `num_to_float`,
`float_sqrt` / `float_abs` / `float_neg` / `float_same`, `float_to_int`; TOSSAN's `fsqrt`.
A body that is given up for types it had not seen takes what it assumed back out of the
profile (`Jit::assumed`).

### 5.9 Stage 3: ops and blocks without the generic helper (jit3-builtin, bundles 4 and 5, 2026-12-22)

**The breakdown first** (c5ac4bf, `--jit`, `GARUBY_JIT_STATS` with a counter per `Interp`
site, and `perf` with `GARUBY_JIT_PERF_MAP=1`).  Calls of `jit_op` by op:

| bench | calls of `jit_op` | of which | bodies entered from `run` | nested `run`s for a frame an op pushed |
|---|---:|---|---:|---:|
| Optcarrot (180 frames) | 436.0M | `GetInstanceVariable` 273.0M, `SetInstanceVariable` 59.2M, `OptAref` 50.8M, `OptLtlt` 14.0M, `GetLocal` 9.4M, `Send` 7.9M, `OuterEnv` 6.7M, `GetConstant` 4.3M, `ArrayElement` 3.5M, `InvokeBlock` 2.3M | 12.7M | 5.28M |
| nbody | 57.2M | `Send` 51.0M (all `attr_reader` / `attr_writer`) | — | — |
| blocks | 27.1M | `GetLocal` 12.3M, `OuterEnv` 8.2M, `SetLocal` 4.3M, `InvokeBlock` 2.0M | 8.24M | 2.02M |
| yield | 50.0M | `GetLocal` 20.0M, `SetLocal` 10.0M, `OuterEnv` 10.0M, `InvokeBlock` 9.97M | 10.0M | 9.98M |
| alloc_small | 31.5M | `OptSize` 5.9M, `OptAref` 5.9M, `OptLtlt` 3.9M, `NewString` 3.9M, `NewArray` 3.9M | — | — |
| binary_trees | 18.9M | `SetInstanceVariable` 6.3M, `GetInstanceVariable` 6.3M, `GetConstant` 3.2M, `Send` 3.2M | 3.2M | — |

In Optcarrot `jit_op` was 46 % of the instructions, `jit_op_top` 10 %, `Op::unfused` 11.6 %:
about 97 instructions for an op that takes the interpreter's loop 5 to 15.  So the loss was
not the sends but **the ops `run`'s loop does in line**, each through the generic helper
(store `r13`, `jit_sync`, `unfused`, `jit_step`'s match, the result word), and for blocks
**a nested `run` for each frame** (a `yield` of an empty block: 613 instructions under
`--jit`, 294 interpreted).

**As built**, in the order of effect.

1. **Helpers of their own for the ops of `run`'s loop** (`jit/rt.rs`: `jit_getlocal`,
   `jit_setlocal`, `jit_aref`, `jit_size`, `jit_ltlt`, `jit_getivar_at`, `jit_setivar_at`;
   `lower.rs` `fast_op`).  A helper takes the operands as values (a register load in machine
   code), touches no frame record and no `sp`, and returns the value or `MISS` (= `CONT`,
   0x54: not a Value).  On `MISS` machine code calls the interpreter's function for the op
   (below).  None of them allocates or calls Ruby, so no register is stored for them beyond
   what a helper call needs, and no value is held across a GC point.  `OuterEnv` is a load
   of the frame's slot `nregs`.  The instance variable helpers get the shape and the index
   the op had when the body was made as immediates, and the place of the op
   (`code << 32 | pc`) to read its cell when they do not fit: the interpreter rewrites the
   cell on a miss (with immediates alone Optcarrot took 119.5G: every object of a second
   shape missed for good).  No heap read in machine code: that is stage 4.
   `jit_step` (the copy of `run`'s cases) now calls the same functions, one copy of each
   case; `jit_size` and `jit_ltlt` are copies of `opt_size`'s and `opt_ltlt`'s cases (sharing
   them cost the interpreter 2 to 3 instructions an op, alloc_small +0.13 %).
2. **`attr_reader` / `attr_writer` sends through the cache only** (`jit_attr_get`,
   `jit_attr_set`; `jit_sites` marks the plain sends whose cache holds an `attr_*` method).
   The helper checks the cache as `send_op_other` does (the VM's method serial, the
   receiver's class, the method's kind, the shape) and reads or writes the slot; on `MISS`
   the send is done by `send_op` (which refills the cache, and is the send with its
   visibility, `method_missing` and backtrace).  No patch point is needed: the serial is
   compared at every call.  One `attr_reader` send: 225 -> 75 instructions (interpreter 178).
3. **A frame that Rust code pushed runs in its body** (`Vm::run_jit`, vm.rs `run`).  `run`
   in JIT mode (`Jit::has_bodies`) looks at the frame on top: at pc 0 with `Enter` rewritten
   to a body, it sets `NATIVE` and calls the body, and the value is `run`'s.  So a block a
   builtin calls (`times`, `each`, `map`), a method called by `invoke`, and the frame of
   `invoke_block_op` (`yield`) no longer start the interpreter's loop to find `Enter` in it.
   The body returns a value (the frame is popped here, with its block record if `PUSHED`),
   `EXC` (the error is `run`'s `Err`), or was left (`jit_leave` finished it in a `run` of
   its own: the frame is gone, seen by the length).  `break`, `next` and a non-local
   `return` in the block are what they were: `next` is the body's return, the others are
   `Err(Throw)` through `EXC` and `unwind`.  A `yield` of an empty block: 613 -> 350
   instructions (interpreter 294).  The native stack check of `run` stays (one compare:
   `NO_NATIVE_LIMIT` is `usize::MAX`, not a second test of 0).
4. **An op left to the interpreter calls the function that does it** (`Vm::jit_direct`,
   `DIRECT_*`): `send_op`, `opt_ltlt`, `opt_plain`, `opt_aset`, `opt_size`, `get_constant`,
   `invoke_block_op`, `other_op`, chosen when the body is lowered, without `slow_op` /
   `opt_op` finding it out again.  A binary `opt_*` op left untyped (Fixnum with flonum,
   say) first tries `run`'s two cases (`jit_step_binary`), then `other_op`.
5. **The profile of receivers** (`Vm::jit_saw_class`, called by `send_miss` in JIT mode):
   per send site the first four classes its cache missed for, whether there were more, and
   the misses.  `GARUBY_JIT_STATS` prints the sites by 1 / 2 / 3–4 / more classes
   (Optcarrot: 1025 / 6 / 6 / 0; 1,180 misses at the sites of one class, 4,027 at the
   others), `=2` the 20 sites of several classes with most misses.  Nothing reads it yet.

`GARUBY_JIT_STATS` also prints: the ops done by the interpreter's code by op (`=2`: the 40
sites with most calls), and how bodies were entered (by `run`'s loop / by `run_jit` / frames
that `run` had to run for machine code: an op pushed them, they left their body, the thunk).
Counting costs one helper call per `Interp` and is compiled in only with the stats.

**instructions:u** (`perf stat`, min of 3; before = c5ac4bf):

| bench | `--jit` before | `--jit` after | no `--jit` before | no `--jit` after |
|---|---:|---:|---:|---:|
| fib | 1,228.5M | 1,228,537,457 | 10,095,807,496 | 10,095,809,062 |
| tak | 4,459.6M | 4,459,637,981 | 33,153,830,515 | 33,153,831,278 |
| loop | 5,718,442,188 | 5,718,446,677 | 5,717,763,153 | 5,717,764,072 |
| gcd | 2,204.5M | 2,204,553,489 | 7,041,551,417 | 7,041,549,590 |
| mandelbrot | 1,833.5M | 1,827,029,004 | 6,915,979,261 | 6,915,980,923 |
| Optcarrot (180 frames) | 62,399.6M | 32,218,542,372 | 47,822,278,693 | 47,817,869,316 |
| nbody | 14,699.9M | 5,556,593,855 | 14,984,673,199 | 14,984,673,766 |
| binary_trees | 9,633.4M | 8,380,688,069 | 9,409,819,141 | 9,406,687,203 |
| alloc_small | 21,617.4M | 19,856,386,227 | 20,049,068,735 | 20,049,078,476 |
| blocks | 6,464.6M | 3,333,195,724 | 3,696,664,303 | 3,690,444,977 |
| yield | 9,592.3M | 4,822,845,542 | 5,817,767,936 | 5,817,768,546 |

Every bench of the six that were above the interpreter is now below it (alloc_small by
1.0 %).  fib, loop and gcd under `--jit` are 4K to 9K instructions above the commit before
(since the commit with the profile's hook in `send_miss`; what the instructions are was
not looked into); the interpreter moved by less than 0.01 % except binary_trees (-0.03 %)
and blocks (-0.17 %, since `run` changed for `run_jit`; not looked into).

Per op, micro-benchmarks (2M ops; the loop alone subtracted): an `attr_reader` send
225 -> 75; `String#size` (`opt_size`) 229 -> 95; a `yield` of an empty block 613 -> 350.
One entry by `enter_jit` from `run`'s loop: unchanged (about 60); Optcarrot enters 3.0M
bodies that way (it was 12.7M) and 9.7M through `run_jit`.

After this Optcarrot's ops left to the interpreter's code are 21.6M (436.0M): `Send` 6.6M,
`GetConstant` 4.3M, `ArrayElement` 3.5M, `InvokeBlock` 2.3M, `ToArray` 1.8M, `SplatArray`
1.2M, `OptAset` 0.8M, `OptGtgt` 0.7M.

**Not done, and why.**

- **`enter_jit` in `run` (item 4 of the bundle).**  `run_jit` took the entries that
  mattered without touching `run`'s loop; what still enters through `Op::Enter` in the loop
  (a callee of an interpreted caller) is 3.0M entries in Optcarrot, about 0.5 % of its
  instructions at 60 each.  Making `run` call the body directly there means a change to
  `run_body` (CLAUDE.md: it grows, hot variables go to the stack) for that 0.5 %: left.
- **`jit_step` is still a copy of part of `run`'s loop**, now only for `lit`,
  `argument_missing` and the fused forms the helpers do not take; its cases call the
  helpers' functions.  It cannot go while `other_op` has no case for these ops
  (`unreachable!`: `run` does them before `slow_op`); they become KASSAN instructions in
  stage 4.
- **Builtin methods are still called by `send_op`** (cache hit, `send_op_other`, `invoke`
  of the builtin), now without `slow_op`'s dispatch.  A helper that takes the builtin's
  function from the cache and calls it needs the argument registers past the frame and the
  block handling of `send_op_other`: what it would save was not measured.
- **A native `yield`** (machine code calling the block's body through a cell): the block is
  not a constant of the site; it needs a guard on the block's function (stage 4 with
  inlining of the block into the iterator in stage 5).  `yield` to a block goes
  `invoke_block_op` -> `run_jit` -> the body (350 instructions).
- **Exceptions across native frames (item 3) and sends inside `Try`**: not started.  The
  path is as in 5.6 (`EXC`, `unwind`, `jit_leave`).
- alloc_small: what is left on the interpreter's code is allocation (`NewString`,
  `NewArray`, `ToS`, `ConcatStrings`) and `String#size` misses.
- binary_trees: the `SetInstanceVariable` misses are the shape transitions of `initialize`
  (the op cell holds one shape; the interpreter misses there too).

**Checked.**  tests/rb/jit_ops.rb (expected from CRuby master) and the other `jit_*.rb` in
the modes of tests/run.rs and, new, at thresholds 3 and 30 (bodies made after the caches are
filled: at threshold 1 no cache holds `attr_*` yet), each also with GC stress, exit stress
and `GARUBY_NO_OPT=1`; `jit_op_helpers` reads the stats.  One-line breakages caught by them:
`jit_size` without the String flag of `redefined`; `jit_attr_set` without the shape;
`jit_getivar_at` with `>=` for the shape; `run_jit` popping the block record of a frame that
is not `PUSHED`; `jit_attr_get` without the serial (caught only by the case added for it,
group 11 of jit_ops.rb: a site of one class, the accessor redefined while its cache holds
it.  With several classes at the site the cache was refilled before the redefinition).

**Not checked.**  Times (sp4).  `make test STRESS=1` (the manager's).  A profile of what the
350 instructions of a `yield` are.  Whether sharing `jit_aref` etc. with `run`'s own cases
(they are still written twice: `run_body` and the helpers) can be done without cost to
the interpreter.


### 5.10 Stage 3: native `yield` (jit3b-yield, 2026-12-22)

**Before.**  A `yield` in machine code was the interpreter's op: `jit_do_yield` (about 67
instructions) -> `invoke_block_op` (85) -> `run_jit` (139) -> the body, 350 instructions for
an empty block (the interpreter: 295).  yield.rb with `--jit`: `invoke_block_op` 35 %,
`run_jit` 23.5 %, `jit_do_yield` 18.8 %, `jit_getlocal` 7.2 %, `jit_setlocal` 3.8 %.

**Now.**  A `yield` (`InvokeBlock` without a splat) calls the block's body with `call`, as a
send calls a method's (5.6, 5.7).  Two paths, in `Lower::yield_op`:

* *The block the site expects*: the block of the frame on top when the yielder is compiled
  (`Vm::jit_yield_sites`; a block that `enter_block_fast` takes with this many arguments).
  In line: the depth compare (`jit_limit`); this frame's record is made (`0 <= [r13 +
  cref]`: a `COMPACT` record is a native callee's, which has no block); `h = [r13 + blk]`,
  `h < 0x7fffffff` (a real block: not `NO_BLOCK`, `VALUES_BLOCK`, `TO_PROC`); the block's
  record `Ctx::blocks_base + h * size_of::<BlockRef>()`; its `func` is the expected one and
  it is not a lambda; then `self_v` to the callee's register 0, the arguments, nil to the
  rest, `env` to register `nregs`, one word for the frame record (a descriptor with `block:
  true`), `call` through the cell of `(block function, ANY_CLASS)`, and the `EXC` compare.
  52 instructions for an empty block, the body's included.
* *Another block* (the site is polymorphic, a lambda, a `&:sym`, a block with other
  parameters): the helper `Vm::jit_yield` pushes the full frame as `enter_block_fast` does
  (`ENTRY | NATIVE`) and gives the body's address, which the machine code calls; or 0, and
  the op is the interpreter's as before (a lambda, a `&:sym`, a block without a body, a body
  that assumes another class of `self`).

`Ctx::blocks_base` mirrors where `blocks` is (`Ctx::push_block`, the only push).  It points
into a `Vec` of the VM's, not into the heap: `BlockRef`s do not move in a GC, and the values
in them (`self_v`, `env`) are read at each `yield` and go to VM registers.

**The block's frame.**  The compact record's descriptor says "a block": `Vm::jit_fill` makes
the frame from the frame below (`frames[i - 1].blk` is the block) as `enter_block_fast`
would.  So `break`, `next`, `return`, `redo`, an exception and a backtrace through a block
called natively see the frames the interpreter would have made.

**The block's body.**  It is called from sites that do not check `self`'s class, so a
function that a site expects is compiled without that assumption (`poly`), and a live body
that has it, or that is not a native callee, is retired when a site first expects the
function.  (When the class guard is a load and a compare (heap-4's layout), the site can
check it and the assumption can come back.)  A function that has a `yield` is a native body
entered through `ENTER_CALLS` (it needs `jit_limit`).

**Numbers** (instructions, this machine, least of 3; master d9919d5 -> this).  An empty
block: 350 -> 52 a `yield`.  With `--jit`: yield 4,822,845,191 -> 1,822,483,737; blocks
3,333,779,552 -> 2,742,766,742 (its `inject` is prelude Ruby that yields); Optcarrot
32,218,024,124 -> 32,004,761,494; fib 1,228,537,765 -> 1,228,532,409; tak 4,459,639,181 ->
4,459,632,381; gcd 2,204,552,846 -> 2,204,547,380; mandelbrot 1,827,029,769 ->
1,827,015,739; loop 5,718,447,176 -> 5,718,442,040; nbody 5,556,590,302 -> 5,554,585,728;
binary_trees 8,380,680,952 -> 8,377,479,395; alloc_small 19,860,745,074 -> 19,856,299,286.
Without `--jit` nothing moves by more than 0.04 % (alloc_small 20,049,047,364 ->
20,057,037,723).

**What is left** (the targets were yield <= 1.5G and blocks <= 2.07G: neither is met).

* yield.rb is 182 instructions a turn (callgrind): machine code 98 (the yielder's loop, the
  `yield` sequence of about 35, the block's `acc + i * step` with its guards), `jit_getlocal`
  52 (two calls of 26) and `jit_setlocal` 27.  The captured variables are 43 % of the turn:
  they are heap reads, which wait for heap-4's layout (H1b) before machine code reads them
  in line.  With them at about 3 instructions each the turn is about 110, i.e. 1.1G.
* blocks.rb: `each`, `map`, `times` are Rust builtins that call the block through
  `invoke_block` -> `run` -> `run_jit` -> body: 270 instructions a call for an empty block
  (`invoke_block` 118, `run_jit` 88, the builtin's loop 34, the body 15).  Tried and not
  kept: one function that does both halves (`jit_invoke_block`: the checks, the frame, the
  call) was 262 a call against 258, no better: the cost is not the two dispatches but the
  set-up in Rust (which part of it was not measured further).  Under 100 needs these
  iterators as prelude Ruby that yields (then they take the path above, and stage 5 can
  inline the block), or a leaner entry for blocks.
* A site expects one block.  A second block at the same site goes through the helper (about
  150 instructions).  A site inside a `Try` region takes the same paths, and stores the
  op's registers and those the handler's path reads before the call (`Lower::native_call`,
  the one place that makes a native call; `uses` of a `Try`).  Until 2026-12-23 it did not:
  the handler is the interpreter's, so to jissan a value that only it reads is dead at the
  call, and a constant is in no register at all, so that `rescue` read what the register had
  held before (tests/rb/jit_try_yield.rb).  The other ops of a `Try`: heap reads in line and the
  helpers of 5.9 raise nothing, and their other path is `interp_call`, which stores.

**Stage 5 (block inlining).**  `Kfunc::yield_to` already names the block function a site
expects and the guard that makes it so (`func` and not-lambda on the `BlockRef`); inlining
replaces the `call` after that guard with the block's KASSAN, and the descriptor with
`block: true` is what its snapshots need to rebuild the block's frame on an exit.  The
guard on the block rather than on the callee's caller is what an iterator inlined into its
caller will not need (the block is then a constant).

**Checked.**  tests/rb/jit_yield.rb (21 groups; expected from CRuby master) in the modes of
tests/run.rs, and by hand at thresholds 1, 3 and 30, each plain, with GC stress, exit
stress 3 and `GARUBY_NO_OPT=1`; `jit_native_yield` (tests/run.rs) reads the stats.
One-line breakages (each built, run on jit_yield / jit_calls / jit_ops / data at thresholds
1, 3, 30, plain, exit stress and `GARUBY_NO_OPT=1`, then restored).  Caught, with the file
that caught it first: the `func` guard, the made-record check, the range of the handle, the
`env` store, the `self` store (all jit_yield.rb, most also jit_ops.rb / data.rb); `jit_fill`
with `blk: NO_BLOCK` or `own: NO_BLOCK` for a block's frame (jit_yield.rb, jit_ops.rb);
`takes` without the span (jit_yield.rb); the helper without its class check or its span
check (jit_yield.rb); the not-lambda guard in line and in the helper (only group 19 of
jit_yield.rb, written for them: one function as a proc and as a lambda at one site, told
apart by `return`).  **Not caught by any test**: (1) the nil fill of the callee's other
registers: the compiler makes every local nil in the function itself, so the fill is only
for the collector (no stale value in a register that is a root) (since 2026-12-23
tests/rb/jit_frame_nil.rb does, under GC stress, and the same for a block of more than 8
registers in `block_yield`); (2) the depth compare of the `yield`: every cycle of a recursion through blocks
has a send, whose own compare stops it (group 21), so the `yield`'s is one frame of margin;
(3) `poly` for the block's function, and (4) `Jit::target` giving a class-specific body
to the `ANY_CLASS` cell: each alone is covered by the other (without `poly` the cell stays
the thunk, which is only slower); both at once were not tried.

**Not checked.**  Times (sp4).  `make test` and `make test STRESS=1` (the manager's).
`deep(300)` of blocks under GC stress takes minutes, with and without the JIT and before
this change (the test uses 80).


### 5.11 Stage 4: OSR, a loop's own body (jit3b-osr, 2026-12-23)

A loop whose `loop_head` op reaches the threshold is compiled and the frame that is running
goes on in the machine code, at once: `<main>`, and a method or block that is called once
and loops for long, no longer stay in the interpreter.

**Decision: a body of the loop alone, not an entry into the function's body.**  The input of
`build` is a BASSAN function made from the method's (jit/osr.rs): block 0 is an entry whose
parameters are the values that are in their registers at the header (`self`, what is live
into the header, and one new value for each of the header's parameters; literals that are
not objects are made again in the entry) and which jumps to the header; the blocks of the
natural loop follow unchanged; a block outside the loop that the loop reaches is copied up
to its first instruction that has an op, where the body leaves (`Kassan::Leave`: an exit
that is always taken, to that pc, with the frame as the interpreter expects it there; a
`return` reached through blocks without ops is compiled as one).  Why not one body with a
second entry:

* Every way into the machine code is a KASSAN edge (docs/jit-opt.md 2 asks this of OSR): the
  header's parameters get the entry's values of unknown type, and nothing downstream
  (guards hoisted before the loop, types of block parameters, liveness, the allocator) has
  a second kind of entry to know.  In a natural loop everything live at the header is
  defined outside it, so the entry needs no SSA reconstruction.
* The types are those of the frame that enters: `compile` reads the registers and seeds the
  entry's parameters (Fixnum, flonum or neither), so the guards before the loop are the
  ones this frame passes, also for values the profile has not seen (a loop variable set
  from an argument).  A guard that the frame would fail is not hoisted.
* The body is only code that has run (its caches and profile are filled) and its size is
  the loop's: `<main>` of 2,000 instructions with a loop of 20 compiles 20.
* The cost: a loop in a function that is also compiled as a whole exists twice, and the
  code after a loop runs in the interpreter until the function is entered again (or an
  outer loop gets its own body, which contains the inner one).

**The VM's side.**  `Op::LoopHead(ENTER_JIT + n)` (`loop_head_jit` in `--dump-code`) enters
`Jit::entries[n]` through `count_op` (`other_op`: no arm of `run` was added); `Entry::head`
is the pc of that op.  A loop's body is in no cell and is never called natively (`direct`
is false): it is entered only by its op, in a frame the interpreter runs.  Its guards
before the loop leave at the `loop_head`'s pc; `jit_exit` then puts the frame's pc after
the op, so that the interpreter does one turn before the op enters again.  `Leave` exits
are not counted against the body and teach the profile nothing, nor are those of `Poll`, by which
a loop is left when a signal came (docs/interrupts.md 4).  A loop has up to
`MAX_BODIES` bodies (`Jit::loop_bodies`), as a function; given up or invalidated, its op
counts again from 0, and after the last body it becomes a jump over itself (`loop_off`).
A body retired because a callee got machine code (`jit_late`) or because the frame format
of the function changed (`jit_fill`) is one of `Jit::loops` of the caller's function: it is
invalidated with the function's body and compiled again at the loop's next turn.

**Numbers** (instructions:u, min of 3, d763843 against this branch).  `--jit`: loop
5,718,441,388 to 568,750,120 (114 to 11 a turn), gcd 2,204,547,810 to 789,439,228, fib
1,228,532,573 to 1,228,543,936, tak 4,459,631,881 to 4,459,644,169, mandelbrot
1,827,014,797 to 1,791,686,073, nbody 5,554,585,681 to 5,551,176,752, yield 1,822,484,982
to 1,807,956,673, blocks 2,742,672,946 to 2,737,246,124, optcarrot 32,004,189,769 to
31,255,208,604, binary_trees 8,377,478,781 to 8,348,074,239, alloc_small 19,834,880,119 to
19,821,680,302.  The loops of nbody, mandelbrot, yield and blocks in `<main>` are a few
turns around calls: their time is in the callees, which were compiled before.  Without
`--jit` the 11 benches are within 0.2 % (`run` was not touched); `p 1` 17,656,687 to
17,663,416.

**Tests.**  `tests/rb/jit_osr.rb` (every kind of loop, nesting, exceptions, `break` /
`next` / `redo` / `return`, redefinition of a method and of `Integer#+` / `<` in the loop,
GC, overflow and a change of type, `binding` / `eval`, block / Fiber / Enumerator, `ensure`,
`define_method`, a class body, the same loop entered again) under thresholds 1, 3 and 30,
each plain, GC stress, exit stress and `GARUBY_NO_OPT`; `jit_counters` and
`jit_native_yield` (tests/run.rs) state what a loop's body changes in the statistics, and
`jit_gives_up` that the end of a loop's body is not counted against it.  At threshold 1
`<main>` and every method are compiled whole before their loops count: the loops' bodies
are tested by thresholds 3 and 30.

**Mutations** (one line each, `jit_osr.rb` under the 15 mode lines and four tests of
run.rs).  Caught: no pc past the `loop_head` after a guard of the entry fails (exit stress
does not end); a `Leave` that does not write the frame (wrong values after the loops at
thresholds 3 and 30, `jit_counters`); a `Leave` counted as a side exit (`jit_gives_up`);
the entry's parameters all taken to be Fixnums (`jit_gives_up`: the output stays right, the
body is given up).  Not caught, and slower at most as far as was seen: `jit_late` and
`jit_fill` that do not invalidate the loops' bodies; a retired body that stays its
`loop_head`'s; literals that are objects made again in the entry.  Whether `jit_fill`
without the invalidation can also be wrong was not worked out.

**Not done.**  The code after a loop is the interpreter's until the next entry (no
continuation into the function's body).  `LoopHead` reaches `enter_jit` through `other_op`
(a call more than `Enter`'s arm in `opt_op`; it is once per entry, not per turn).  Times
(sp4).

**A literal that only the code after the loop reads** (2026-12-24 JST, jitfuzz 1300218).  `Leave`'s
snapshot was made with literals as constants at once, so the literals were not among the values it
reads, liveness ended before it, and the other exits of the body did not store them: `k = 7` in
the turn that left, k's register as before the loop.  Now that snapshot reads its whole frame until
liveness is computed, and is turned into places with the others.  tests/rb/jit_loop_leaves_const.rb.

### 5.12 Stage 3: what was left to the interpreter's code without the heap's layout (jit3b-builtin, 2026-12-23)

The bundle of what could be done while machine code reads no heap object in line (heap-4 is
switching the heap: no `Body::`, no `heap.get`, no address kept; a helper may be made thinner).

**The breakdown first** (18635ac, `--jit`; `GARUBY_JIT_STATS=2` for the calls, `perf record -e
instructions:u` for the shares, callgrind for instructions a call).

| bench | ops done by the interpreter's code | Rust-pushed frames run in a body | where the instructions are |
|---|---|---:|---|
| Optcarrot (180 frames, 31.29G) | 21.2M: `Send` 7.27M (`send(*DISPATCH[op])` 1.77M, `send(mode, ...)` / `send(instr)` 1.71M, `rotate!` and `[]=` with 2 indexes 2.68M), `GetConstant` 4.91M, `ArrayElement` 3.54M, `SplatArray` 1.77M, `ToArray` 1.77M, `OptAset` 0.77M, `OptGtgt` 0.69M | 8.0M (3.59M pushed by an op: the `send` of a Symbol) | the helpers that read the heap: `jit_getivar_at` 29 %, `jit_aref` 7 %, `jit_setivar_at` 7 %, `jit_ltlt` 2 %, `jit_getlocal` 1 %; `run_jit` 3.3 %, `send_symbol` 3.1 %, `invoke_block` 2.2 % |
| nbody (5.56G) | 4.2M: `Send` 2.0M and `GetConstant` 2.0M, both of `Math.sqrt(d2)` | 0.2M | `jit_attr_get` 24 %, `jit_attr_set` 12 %; the `Math.sqrt` send about 580 instructions (`send_slow` 190, `send_op_full`, `invoke`, `math::sqrt` 125), its constant 105 |
| blocks (2.72G) | 0.2M | 6.24M (blocks called by `each`, `map`, `times`) | `invoke_block` 24 %, `run_jit` 23 % (about 205 a block call), `jit_getlocal` 14 %, `jit_setlocal` 6 % |
| yield (1.81G) | 0.02M | 0.01M | `jit_getlocal` 26 a call (2 a turn), `jit_setlocal` (5.10) |

(The shares are perf's samples by symbol; callgrind on 40 frames of Optcarrot gives machine
code 22 %, the five heap helpers 35 %, `run_jit` + `invoke_block` + `jit_yield` 13 %.  Its
attribution next to machine code is not exact: machine code has no symbols.)

**As built**, one commit each.

1. **A send whose cache holds a builtin** (`Vm::send_builtin`, `DIRECT_BUILTIN`;
   `Sites::builtins`: the sites whose cache holds a builtin called plainly, `Cache::fast == 1`,
   when the body is made).  `jit_do_send` -> `send_op` took the builtin from the cache only
   for a receiver that is a heap object; a module (`Math.sqrt`), an Integer, a Float, a
   Symbol, nil went `send_op_full` -> `send_slow` -> `call_site`.  `send_builtin` tests the
   cache with `class_of` (the serial, the class, `fast == 1`, a `Method::Builtin`) and calls
   the builtin as `send_op_other` does; else `send_op`, the send whole.  `Math.sqrt(x)`: about
   580 -> 355 instructions (`jit_do_builtin` 118, `invoke` 77, `math::sqrt` 125, `class_of` 34).
2. **`get_constant` by the cache alone** (`Vm::jit_const`): the frame's record (`r13`) and
   the cache's number; the value if the cache holds it for the record's `cref` at this
   `CONST_SERIAL`, else `MISS` and `jit_do_const` as before.  A `COMPACT` record has no
   `cref` (a descriptor's number is there): `MISS`, the op fills it, and after `FILLS` the
   callers write the record whole.  The helper brings `frames`' length up to the record
   first (`jit_len`): a record machine code wrote is past the length until a helper looks
   (the first version looked with `frames.get` and missed for every native callee whose
   callers write its record; fixed in the commit after).  105 -> about 15 a read.
3. **`to_array`, `array_element`, a lone `splat_array`** of an Array (`jit_to_array`,
   `jit_array_element`): `a, b = x` and `f(*x)`.  What is no Array is `MISS` (the op: `to_ary`,
   `to_a`, the errors).
4. **`get_local` / `set_local` without hops** (`jit_getlocal0`, `jit_setlocal0`): 26 -> 23
   in the helper.  The rest is the heap's accessor (the tag, the table's bound, the body's
   kind, the variables' bound).
5. **`opt_aset`** of an Array and an index within it (`jit_aset`: a copy of `opt_aset`'s case,
   as `jit_ltlt`).  Optcarrot's `OptAset` done by the interpreter's code: 770,133 -> 3,064.

No heap layout in machine code, no reference kept: each helper takes values from VM
registers and reads through heap.rs's accessors.  No new `unsafe` (101 lines with the word,
as before).  No BASSAN instruction changed.

**instructions:u** (`perf stat`, least of 3; before = 18635ac):

| bench | `--jit` before | `--jit` after | no `--jit` before | no `--jit` after |
|---|---:|---:|---:|---:|
| fib | 1,228,542,736 | 1,228,542,947 | 10,095,807,818 | 10,095,807,752 |
| tak | 4,459,644,880 | 4,459,645,324 | 33,153,832,765 | 33,153,832,492 |
| loop | 568,751,207 | 568,751,789 | 5,717,763,039 | 5,717,762,720 |
| gcd | 789,447,161 | 789,444,745 | 7,041,552,001 | 7,041,550,809 |
| Optcarrot (180 frames) | 31,291,233,770 | 29,564,469,511 | 47,853,079,374 | 47,853,090,383 |
| nbody | 5,556,100,170 | 4,982,540,370 | 14,984,874,605 | 14,984,874,313 |
| mandelbrot | 1,791,078,708 | 1,791,274,306 | 6,915,456,358 | 6,915,456,996 |
| binary_trees | 8,291,241,501 | 7,385,457,205 | 9,334,047,928 | 9,334,047,251 |
| alloc_small | 19,576,637,847 | 19,404,123,658 | 19,797,257,480 | 19,805,197,845 |
| blocks | 2,724,602,212 | 2,690,816,856 | 3,689,349,922 | 3,689,350,364 |
| yield | 1,807,802,566 | 1,717,683,472 | 5,817,638,276 | 5,817,638,468 |

`p 1`: 17,654,172 -> 17,654,481.  vm.rs is not changed (the interpreter's numbers move by
the layout of the binary: alloc_small +0.04 %, the others under 0.001 %).  Against ZJIT
(docs/jit.md 1.1's run: Optcarrot 17.3G, blocks 2.07G, yield 0.97G, nbody 5.06G): nbody is
below it; the other three are not.

**What the rest of the difference is.**

* Optcarrot (29.56G, ZJIT 17.3G): the helpers that read the heap are about 10G (getivar
  about 17 instructions in the helper for about 3 in line, 400M+ calls in 180 frames; aref,
  setivar, ltlt, getlocal, `attr_*`): stage 4 after heap-4's layout.  Not the heap: frames
  that Rust pushes (8.0M: the `send` of a Symbol 3.5M at about 550 instructions with
  `send_symbol` 190 and `run_jit` 130 to 170; blocks called by builtins 4.4M at about 300),
  about 3G; builtin sends (2.7M at about 250).
* blocks (2.69G, ZJIT 2.07G): 6.24M block calls by `each` / `map` / `times` at about 205
  (1.28G) and `get_local` / `set_local` (0.5G, the heap).
* yield (1.72G, ZJIT 0.97G): 2 `get_local` and 1 `set_local` a turn are about 70 of 173
  instructions (the heap); the rest is the yielder's loop and the block's arithmetic with
  its guards (the optimizer, docs/jit-opt.md).
* nbody (4.98G, ZJIT 5.06G): `jit_attr_get` / `jit_attr_set` are a third (the heap); the
  `Math.sqrt` send is 355 a call.

**Tried and not kept: one function for a block called by a builtin.**  `invoke_block_jit`
(the checks of `enter_block_fast`, the frame, the call of the body as `run_jit`, called first
in `invoke_block` when bodies exist): callgrind on `ary.each { |x| }` gives 184 instructions
in it against 205 for `invoke_block` + `run` + `run_jit`, and blocks.rb was 2,767.7M with it
against 2,722.6M without (`--jit`), 3,720.5M against 3,689.3M without `--jit` (+0.84 %: the
test in `invoke_block`).  The same result as jit3b-yield's `jit_invoke_block`.  By line there
is no one place: the frame record's 12 fields (about 18), the nil fill (12 to 18), bounds
checks of `blocks`, `codes`, `ops`, `entries`, `regs`, `frames` (about 20), two prologues
and epilogues, `Result` through memory.  What would be under 100: the builtin's frame calls
a stub of machine code that does what a native `yield` does (5.10: 35 instructions; the
builtin's frame has the block in `blk` as a yielder's has), with a descriptor for a block
called from a builtin's frame; or the iterators as prelude Ruby (then stage 5 inlines the
block).  Neither is in this bundle.

**Not done, and why.**

* **Sends inside `Try`, exceptions across native frames (item 4).**  Counted first: no
  `rescue` / `ensure` in the ten benches or the prelude, one `ensure` in Optcarrot (nes.rb:95,
  around the frame loop: 180 turns).  No instruction of the benches would move.
* **`enter_jit` (item 5).**  Bodies entered by `run`'s loop: 13,614 in Optcarrot's 180
  frames (3.0M before OSR and `run_jit`; 8.0M go through `run_jit`).  At 60 instructions
  that is under 1M of 29.6G: `run` is not touched.
* **A leaner call of a builtin** (the operands as immediates, the arguments stored by
  machine code at the callee's frame): about 40 of 355 instructions; `invoke` (the builtin's
  frame, 77) and the builtin itself are the interpreter's.
* **The `send` of a Symbol from machine code** (`send(*DISPATCH[op])`): goes `jit_do_send`
  -> `send_op` -> `send_op_other` -> `send_symbol` -> `run` -> `run_jit`.  A direct entry
  would save about 40 of 550.
* **Reading one environment once for several variables** (yield.rb's block reads two and
  writes one of the same environment): a helper per pair would save a call; left for the
  in-line read of stage 4.

**Checked.**  tests/rb/jit_builtin_call.rb (9 groups) and tests/rb/jit_const_array.rb (7
groups), expected from CRuby master, in the modes of tests/run.rs (thresholds 1, 3, 30;
plain, GC stress, exit stress 3, `GARUBY_NO_OPT=1`).  `cargo test --release`: 0 failed, 0
warnings.  jitfuzz seeds 500001 to 501000: `jit` 0, `crash` 0, `timeout` 0 (`interp` 41,
`invalid` 4: not the JIT's).
One-line breakages (one binary with each guard switched off by an environment variable,
not committed; each run on jit_builtin_call / jit_const_array / jit_ops / jit_calls at
thresholds 1, 3, 30, plain, exit stress and `GARUBY_NO_OPT=1`; the binary without a breakage:
0 runs differ).  Caught: `send_builtin` without the class (14 runs differ) or the serial (9);
`jit_const` without `CONST_SERIAL` (25); `jit_aset` without the frozen test, the redefinition
flag or the class (6 each: group 7); `jit_to_array` giving what is no Array (9).  `jit_const`
without the `cref` compare was **not caught at first**: nothing ran one function under two
scopes (a block under `module_eval` keeps its lexical scope).  Group 2b was written for it
(the body of `class << o` and a method defined in it, for objects of two classes: one
function, a scope per object) and catches it at the three thresholds.  **Not caught**:
(1) `jit_const` without the `COMPACT` test: the compare is then of the cache's `cref` with
a descriptor's number, which misses unless the two numbers are equal; it can be wrong (a
function that runs under two scopes, called natively, when its descriptor's number equals
the other scope's), and no test makes the numbers collide.  (2) `send_builtin` without
`fast == 1`: not wrong, only slower: a site in `Sites::builtins` has no block, splat or
keywords whatever its cache holds later, and a cache that holds `send` (`fast == 2`) calls
the builtin `send`, which is the send.

**Not checked.**  Times (sp4).  `make test` and `make test STRESS=1` (the manager's).
Refinements (garuby has no `refine`).  Whether the perf shares of the helpers are exact
(sampled); the calls of `jit_getivar_at` were not counted.


### 5.13 Stage 3: frames that Rust pushes (jit3b-frames, 2026-12-23)

What 5.12 left that does not wait for the heap's layout: a block called by a builtin, and
`send` of a Symbol.  No machine code changed: both are Rust code that calls a body.

**The breakdown first** (49e21bc, `--jit`; a count in `invoke_block` by the builtin's frame and
in `send_symbol` by site, not committed; callgrind for instructions a call).

| bench | blocks called by builtins (all written in Rust) | `send` of a Symbol |
|---|---|---|
| blocks.rb | 6.22M: `Array#each` 4.00M (2.00M of them from the prelude's `inject`), `Array#map` 2.00M, `Integer#times` 0.22M; 218 instructions a call (`invoke_block` 103, `run_jit` 80, the trampoline and the body 14, the wrappers) and 27 for the builtin's loop | none |
| Optcarrot (180 frames) | 4.44M: `Range#each` 2.43M, `Integer#step` 1.73M, `Integer#times` 0.12M, `Array#each` 0.12M, `Array#uniq!` 3K, `Hash#each_value` 1K | 3.57M at 11 sites; none sees one Symbol only (`send(*DISPATCH[op])` 1.77M with 28 Symbols, two sites of 0.86M with 5 and 11, the rest 2 to 4); 532 instructions a send (`jit_do_send` and `jit_done` about 70, `send_op` 70, `send_op_other` 80, `send_symbol` 190, `run_jit` 100, the body) |

**As built**, one commit each.

1. **A builtin's loop calls its block's body at once** (`Vm::block_call`, `Vm::block_yield`,
   `BlockCall`).  `Array#each`, `Array#map`, `Integer#times`, `Range#each` of Fixnums and
   `Integer#step` of Fixnums ask once, when machine code exists, for what is the same at every
   call of their block: `enter_block_fast`'s checks of the block's function (a plain block
   that takes the argument), the function's `enter` op and its body (`run_jit`'s), the
   native stack (`run`'s), `self`'s class and the room and limit of native calls
   (`jit_call_calls`').  A call then tests that the block's function is that one, that its
   `enter` op is the one the answer was made for (a body retired or made again changes the
   op) and that the frame stack is as deep; writes `self`, the argument, nil and the
   environment, pushes the frame as `enter_block_fast` does (`ENTRY | NATIVE`) and calls the
   body through the trampoline.  Anything else is `invoke_block` as before, and the answer
   is made again when bodies were made since (a block gets its body in the middle of a
   loop).  `BlockCall` holds no value of the heap: `self` and the environment are read from
   the block at each call.  218 -> 129 instructions a call.  Without machine code the
   loops are the ones they were (`Array#map` and `Integer#step` test an `Option` a turn).
2. **`send` of a Symbol** (`Vm::send_symbol_body`): a site whose cache holds the builtin
   `send` / `__send__` (`SEND_SYMBOL`) when the body is made is one of `Sites::builtins`,
   and `send_builtin` does for it what `send_symbol` does (a Symbol, `send_lookup` in the
   receiver's class, a simple function given all its arguments, a small frame), then what
   `run` and `run_jit` do (the native stack, the `enter` op, `self`'s class, the room for
   native calls), pushes the frame as `send_symbol` does and calls the body.  Else `send_op`.
   The method is looked up at every send (`send_lookup`'s cache by class and name): a cache
   by site would hold one Symbol, and no site of Optcarrot has one.  532 -> 381 a send.
   (Replaced by a native call from the site: 5.16.)

No heap layout in machine code, no reference kept, no `Body::` and no `heap.get`.  No new
`unsafe` (101 lines with the word, as before: the calls are `enter::call`'s).  No BASSAN
instruction changed.

**Not taken: the iterators as Ruby.**  Measured first with `Array#each`, `Array#map`,
`Integer#times`, `Integer#step` and `Range#each` written in Ruby (`while` and `yield`) in
front of the benches: blocks.rb 4,618.1M against 2,692.9M, Optcarrot 30,197.0M against
29,563.7M (`--jit`, one run each).  Two reasons, both of the JIT as it is: a `yield` site
expects one block, and the `yield` of a shared iterator sees many (blocks.rb: 2.02M of
4.0M went through the helper, about 150 instructions, and 2.0M `yield`s of `inject`'s block
were left to the interpreter); and `size` without a receiver is a send of a builtin (6.0M
of them, about 250 each), not `opt_size`.  And for CRuby's meaning the loop's own `<`, `+`,
`[]`, `size`, `<<` must not be the program's redefinitions (CRuby's `Array#each` reads the
Array by a primitive), which needs ops that are not `opt_*`.  With a `yield` that calls any
block natively (a table from the block's function to its body, read by machine code) and
such ops this is the way to under 60 instructions a turn and to inlining the block (stage
5): docs/todo.md.

**instructions:u** (`perf stat`, least of 3; before = 49e21bc):

| bench | `--jit` before | `--jit` after | no `--jit` before | no `--jit` after |
|---|---:|---:|---:|---:|
| fib | 1,228,542,565 | 1,228,549,924 | 10,095,807,823 | 10,095,814,600 |
| tak | 4,459,645,387 | 4,459,652,070 | 33,153,832,621 | 33,153,839,348 |
| loop | 568,753,711 | 568,759,702 | 5,717,763,034 | 5,717,769,678 |
| gcd | 789,445,307 | 789,448,494 | 7,041,551,394 | 7,041,557,916 |
| Optcarrot (180 frames) | 29,562,709,280 | 28,483,330,109 | 47,853,067,264 | 47,852,149,416 |
| nbody | 4,982,488,725 | 4,986,643,723 | 14,984,873,759 | 14,984,881,267 |
| mandelbrot | 1,791,331,073 | 1,791,127,971 | 6,915,456,867 | 6,915,463,348 |
| binary_trees | 7,385,493,071 | 7,391,788,940 | 9,334,059,803 | 9,334,052,983 |
| alloc_small | 19,384,522,803 | 19,412,028,662 | 19,805,219,435 | 19,797,214,951 |
| blocks | 2,692,562,568 | 2,102,243,359 | 3,689,349,956 | 3,695,896,751 |
| yield | 1,717,684,132 | 1,717,714,628 | 5,817,638,970 | 5,817,644,703 |

`p 1`: 17,663,353 -> 17,670,156.  With `--jit`: blocks -21.9 %, Optcarrot -3.65 %; nbody
+0.08 %, binary_trees +0.09 %, alloc_small +0.14 % (their sends of builtins: `send_builtin`
has one more case after the plain builtin's, and its entry saves more; not looked at
further); the others within 0.01 %.  Without `--jit`: blocks +0.18 % (`Array#map`'s test of
an `Option` a turn and the layout), the others within 0.04 %.  Against ZJIT (1.1's run:
Optcarrot 17.3G, blocks 2.07G, yield 0.97G): blocks is 1.5 % above it (the aim was at or
below), Optcarrot went down by 1.08G where the aim was about 2G.

After master 3f07bce was merged (the optimizer's first passes, docs/jit-opt.md; before =
3f07bce, after = the merge; least of 3): with `--jit` blocks 2,690,007,246 -> 2,101,925,552,
Optcarrot 29,547,269,105 -> 28,467,648,469, fib 1,213,611,581 -> 1,213,618,736, tak
4,434,855,264 -> 4,434,863,413, loop 568,753,810 -> 568,762,121, gcd 783,445,584 ->
783,455,055, mandelbrot 1,684,367,866 -> 1,684,432,032, yield 1,687,716,428 ->
1,687,746,045, nbody 4,944,622,710 -> 4,948,606,880, binary_trees 7,385,518,559 ->
7,391,847,238, alloc_small 19,397,439,597 -> 19,368,373,775; without `--jit` blocks +0.18 %,
the others within 0.04 %; `p 1` 17,665,471 -> 17,672,991.

**What the rest of the difference is.**

* Optcarrot (28.48G, ZJIT 17.3G): the helpers that read the heap, about 10G (5.12: stage 4
  after heap-4's layout).  `send` of a Symbol: 3.57M at 381 (1.36G; of the 381 about 300
  are in `jit_do_builtin` itself: the arguments staged in 16 values and copied about 45,
  `send_lookup` and `Value::kind` 46, the entry's and `jit_direct`'s set-up about 50, the
  checks and the frame).  Blocks called by builtins: 4.3M at about 130 (0.56G).  Builtin
  sends 2.7M at about 250.
* blocks (2.10G, ZJIT 2.07G): 6.2M block calls at about 130 with the builtin's loop (0.8G)
  and `get_local` / `set_local` (0.5G, the heap).
* yield (1.72G, ZJIT 0.97G): not touched (5.12).

**Tried and not kept.**  (1) `invoke_block` calling the body itself when machine code exists
(the third try of 5.10's and 5.12's): 218 -> 209 a call; the per-call checks are the cost.
(2) `send_symbol_body` writing the arguments at the callee's frame without staging them
(`split_at_mut`, a fill and a loop): 381 -> 401.

**Checked.**  tests/rb/jit_builtin_block.rb (14 groups) and tests/rb/jit_send_symbol.rb (13
groups), expected from CRuby master, in the modes of tests/run.rs (thresholds 1, 3, 30;
plain, GC stress, exit stress 3, `GARUBY_NO_OPT=1`).
One-line breakages (one binary with each guard switched off by an environment variable, not
committed; each run on jit_builtin_block / jit_send_symbol / jit_yield / jit_builtin_call /
jit_calls / jit_ops at thresholds 1, 3, 30, plain, exit stress and `GARUBY_NO_OPT=1`: 54
runs; the binary without a breakage: 0 differ).  Caught: `block_yield` without the
environment's store (54) or without the frame stack's truncation after the body (54);
`block_call_at` taking a lambda (9), a block of other parameters (18), a body that assumes
another class of `self` (6); `send_builtin`'s case without the cache's serial (9);
`send_symbol_body` without the callee's `simple` and argument count (9).  **Not caught at
first, tests written**: the cache's class in `send_builtin`'s case (group 13: one site, a
receiver whose class has its own `send` after one that has not: 6 of 9 runs); the class
that the method's body assumes of `self` (group 13: a body made for one class, then sent
to an object of a subclass at a site whose body is already made: 6 of 9); the frame's
`IS_HOME` (group 13: `return` from a block and from a builtin's block in the method: 6 of
9).  **Not caught, cannot be wrong**: `block_yield`'s tests of the block's function and of
the frame stack's depth (nothing changes them while the builtin runs: kept as one compare
each); the argument stored for a block without a parameter (the register is one the
block's code writes before it reads); `send_symbol_body` without the truncation (the next
helper sets the length from `r13`).  **Not caught, could be wrong**: (1) `block_yield`
without the `enter` op's compare: it would call a body that was retired; today a retired
body stays valid for the frames in it and for a new one (its patch points are jumps to
exits), so this is slower only until there is a code GC (stage 5 h), which must keep it.
(2) nil for registers 8 to 15 of a block's large frame: as 5.10's (1), for the collector
only; GC stress on group 13's large block does not show it.  (3) the native stack's
check in `block_call_at` and `send_symbol_body`: the frame stack's limit (10,000 frames)
comes first in every recursion tried (group 11 and group 13 in a Fiber too); a cycle with
more than 3 KiB of native stack a frame would need it.  (4) `BlockCall`'s `jit_limit`: with
the outer limit the room of registers for native calls would be counted from a frame
further down, a few frames too many; no test reaches the registers' end that way.
jitfuzz: seeds 700001 to 701000 (twice: before and after `send_symbol_body` was taken out of line,
the same counts): `jit` 0, `crash` 0; `timeout` 1 (seed 700211, in the mode without
the JIT, and 49e21bc's binary does not end either: the interpreter's, docs/todo.md); `interp`
28, `invalid` 6, `slow` 1 (GC stress).  `cargo test --release`: 0 failed, 0 warnings.
The same seeds after master 3f07bce was merged: `jit` 9, `crash` 0 (seeds 700155, 700470,
700482, 700593, 700638, 700820, 700877, 700891, 700893: a ZeroDivisionError that the modes
with the JIT do not raise; 3f07bce's own binary shows each of the nine, the binary before
the merge none: master's, docs/todo.md).
With master 180866e merged (the passes keep a Fixnum division nothing reads) the nine are
equal again.

**An alias's native call (seed 130061, since cc8b4ae).**  `Jit::deps` had the callee's own
name, which for an alias is not the name the site sends: after `alias_method :f0, :f1` a
body with a native call of `f0` was not patched when `f0` was defined again (or removed,
undefined, made private) and went on calling `f1`.  `Callee::name` is the site's name and
`deps` has it; the frame record keeps the method's own (`__method__`, `super`).  The other
readers of a site's cache from machine code (`send_builtin`, `send_symbol_body`,
`jit_attr_get` / `jit_attr_set`) compare `serial` at each call, and every change of a method
table goes through `methods_changed` or `jit_methods_changed(None)`: `deps` is the only
table by name.  tests/rb/jit_alias_redef.rb (6 groups; 12 of its 14 modes differ before).
jitfuzz with the fix: seeds 130001 to 131000 `jit` 0, `crash` 0, `timeout` 0 (`interp` 29,
`invalid` 5, `slow` 1); 700001 to 701000 `jit` 0, `crash` 0, `timeout` 1 (700211, as
before), `interp` 28, `invalid` 6, `slow` 1.  `--jit` instructions before → after the fix:
fib 1,213.62M → 1,213.62M, tak 4,434.86M → 4,434.86M, loop 568.76M → 568.76M, gcd 783.45M →
783.45M, Optcarrot 28,467.7M → 28,467.9M, nbody 4,948.57M → 4,948.54M, mandelbrot 1,684.48M →
1,684.42M, binary_trees 7,391.84M → 7,391.77M, alloc_small 19,399.8M → 19,394.8M, blocks
2,101.44M → 2,101.92M, yield 1,687.70M → 1,687.69M.

**Under the moving heap (master cba87fb merged; 9f6b3d1 made references addresses).**  Read
again for a value or a slice of the heap kept across a GC point; none found, nothing changed.
`BlockCall` has no value: `block_yield` reads the block's `self` and environment from
`Ctx::blocks` (a root) at each call and writes them and the argument to the callee's
registers before the body runs.  The builtins' loops read the receiver from its register and
the element by index at each turn (`Array#map`'s result is on `Vm::roots`).
`send_symbol_body` copies the arguments (a splat's elements) to a Rust array and from it to
the registers with no allocation between: `send_lookup`, `reserve` and `next_frame` do not
allocate in the heap.  Tests added: jit_builtin_block.rb 15 (GC in the block while the
receiver grows / shrinks), jit_send_symbol.rb 14 (GC in the method).  The three tests of this
section and jit_yield, jit_osr, jit_builtin_call, jit_const_array, at thresholds 1, 3, 30:
plain, GC stress, exit stress 3, `GARUBY_NO_OPT=1`, `GARUBY_GC_BACKING=fresh-ranges` (plain,
with GC stress, with `GARUBY_GC_THRESHOLD_MIN=65536`), `GARUBY_GC_POISON=1` (plain, with GC
stress, with GC and exit stress): 231 runs equal to CRuby's output.  jitfuzz: 130001 to
131000 `jit` 0, `crash` 0, `timeout` 0; 700001 to 701000 `jit` 0, `crash` 0, `timeout` 1
(700211).  Instructions, cba87fb → merged, `--jit`: fib 1,213.60M → 1,213.61M, tak 4,434.83M
→ 4,434.83M, loop 568.75M → 568.75M, gcd 783.44M → 783.45M, Optcarrot 26,482.5M → 25,479.2M,
nbody 4,659.7M → 4,669.7M (+0.21 %), mandelbrot 1,680.14M → 1,680.16M, binary_trees 5,105.1M
→ 5,120.8M (+0.31 %), alloc_small 11,561.4M → 11,571.4M (+0.09 %), blocks 2,344.4M →
1,753.9M, yield 1,292.11M → 1,292.09M; without `--jit` the largest change is blocks 3,389.1M
→ 3,393.7M (+0.13 %).  Not checked: whether a mutant that keeps a stale value is caught by
the new groups; where nbody's and binary_trees' instructions go (`send_builtin`'s added
case is the candidate, not measured).

**Not checked.**  Times (sp4).  `make test` and `make test STRESS=1` (the manager's).  The
other builtins that call blocks (`each_with_index`, `Hash#each`, `select`, `upto`, ...: their
calls are `invoke_block`'s as before).

### 5.14 Stage 4: heap reads and writes in line (jit4-heapread, 2026-12-23)

The helpers that read the heap for one op (`jit_getivar_at`, `jit_setivar_at`, `jit_aref`,
`jit_aset`, `jit_ltlt`, `jit_size`, `jit_getlocal` / `jit_setlocal`, `jit_attr_get` /
`jit_attr_set`, `jit_to_array`, `jit_array_element`) were 40 % of Optcarrot's instructions with
`--jit` (perf, `instructions:u`: `jit_getivar_at` alone 32.9 %).  Their usual cases are now
machine code (jit/lower/heap.rs; `GARUBY_JIT_HEAP=0` turns it off, for bisecting).

**No address in the code.**  With the heap of docs/heap2.md a reference is the object's
address and the collector moves objects, so machine code may hold no address of one.  It
does not need to: what it compares are **numbers that no collection changes** — a class is a
`ClassId` (classes are not heap objects), a shape is a `ShapeId` (an index into `Vm::shapes`),
both 32 bits in the header's first word — and what it loads is at a fixed offset from the
value it was handed.  The alternative, a table of addresses that the collector rewrites (or
patching the code), would be needed only for constants that are heap objects, which this
bundle does not put in line.  A class number can be given to another class once a singleton
class is released: every body that names one depends on it (`Jit::deps`,
`jit_classes_released`), as native calls did; `ClassId::ARRAY` is never released.

**Where the base is valid.**  The object's value is a KASSAN value with a home (docs/jit.md
3.1): after any call it is read from its register again, by jissan's allocator.  An address
*taken from* an object (an Array's `ptr`, an outer environment) is a `derived` TOSSAN value,
which jissan's verifier refuses to see live across a call; a path in line contains no call
(the exit-stress call comes before the first load).

**One place stores.**  `Lower::heap_store` is the only function that writes a value into a
heap object from machine code (instance variables, elements, captured variables); a write
barrier for generations (docs/heap2.md 4.6) goes there.  (The length of an Array is written
next to it in `<<`: not a reference.)

**The shape of an op in line**: tests, then loads and stores; a test that fails goes to the
op's old path (`interp_plain`: the helper, then `jit_op`), in a block marked cold, and the
two paths join.  It is not a side exit: nothing after the join assumes the test held, so a
site that sees two shapes costs the helper and no deopt.  (Guards that later code can rely
on, to drop repeated tests, are for the passes: docs/jit-opt.md O5's second half.)

| op | tests | then |
|---|---|---|
| `get_instance_variable` | `self` is a reference (not tested if the body assumes `self`'s class, below); its shape word is the one of the op's cache | load `[self + 16 + 8 slot]`; nil if the shape has no such variable |
| `set_instance_variable` | the same; the cache is never of a frozen shape (the frozen bit is in the shape word, so a frozen object fails the compare and the interpreter's code raises `FrozenError`) | store |
| `attr_reader` / `attr_writer` send (`Kassan::Attr`) | a patch point (a method of the name changed: `Jit::deps`); the receiver is a reference; its first word (class and shape, one 8-byte compare) is the cache's | load / store (the send's value is the argument) |
| `opt_aref` | a Fixnum receiver: Integer's `[]` not redefined, index a Fixnum 0..62 → the bit.  Else: Array's `[]` not redefined, a reference, class word `ARRAY`, index a Fixnum, `index <u length` (both tagged; a negative index is above every length) | load `[ptr + 8 i]` |
| `opt_aset` | as `opt_aref`'s Array case with `[]=`, and not frozen | store |
| `opt_ltlt` | a Fixnum receiver: `<<` not redefined, count a Fixnum 0..62, nothing lost (shift back and compare).  Else: Array, not frozen, the block has room (`2 * words > length + 1` on the tagged length; a large block has 0 words and goes to the helper) | store the element, the length + 1 |
| `opt_size` (`length`) | Array, not redefined | the length word (it is kept as a Fixnum) |
| `get_local` / `set_local` | none (the compiler laid the environments out) | a load per hop, then the load / the store |
| `to_array`, `array_element` | a reference whose kind byte is Array | itself / the element or nil |

Only an Array has the class number `ARRAY` (a subclass and a singleton class have their
own), so the class word is the test for "its elements are at `ptr`, `len`", as `Heap::elems`
says.  Past the end, a negative index, growth, another class, a redefined method, a frozen
receiver: the helper or the interpreter's send, as before.  `GARUBY_NO_OPT=1` compiles no
`opt_*` op, so none of the Array cases exist then.

**`self` is a reference.**  A body that assumes `self`'s class (`Kfunc::self_class`, checked
at every entry: `jit_call_calls`, `Jit::target`, the block's and the loop's entries) and was
made in a frame whose `self` is a heap object of a class that no immediate has (not Integer,
Float, NilClass, TrueClass, FalseClass, Symbol, Class, Module, nor a class's own class:
`Vm::jit_sites`) does not test `self` before each instance variable (`Kfunc::self_heap`).  A
body with instance variable ops now assumes the class for this alone.  A function that is
used with several classes (`Jit::poly`), and a block's body, test each time (two
compare-and-branch pairs).

A singleton class for `self` while the body runs does not change this: the object is still a
heap object, and each access compares the shape (`Attr`: the class too).

**Caches filled at compile time.**  An instance variable op that has not run when its
function is compiled (a branch not taken in the first calls: 421 of Optcarrot's 1,631 reads
when their bodies were made, 8 of 14 in `render_pixel`) had an empty cache and stayed with
the helper for ever.  `Vm::jit_ivar_caches` fills such a cache as the op's first run would,
for the `self` of the frame being compiled (a set: only if the object has the variable).
Optcarrot 18.52G → 14.24G by this alone (one run each).  A cache of slots out of line (`SHAPE_EXT`: the
first objects of a class, until the next collection puts them in line) is compiled for the
shape without that bit, which is the one the object has from then on.

**jissan** (two changes the paths in line needed):
* regalloc.rs: the piece of a value after a call asks for the register the piece before had
  (it took the first free one).  Then a path without the call and the path with it agree at
  their join, and the join needs no moves (a loop turn with one `@a`: 32 → 29).
* x64/emit.rs `layout`: the code of cold blocks (`BlockData::cold`, and blocks reached only
  from them) is put after the others, so the path in line falls through to the join.  The
  allocation still numbers positions in reverse postorder; only the order of the code
  changes (Optcarrot 18.80G → 18.53G).

**Instruction counts** (`instructions:u`, the minimum of 3, `gates/jit-3b/bench.sh`; before =
master 315f990, after = dc66e20; raw output in the worker's scratch, `bench-base-*.txt` /
`bench-dc66e20-*.txt`.  After the merge of master 903e2e9, against that master's binary, the
branch's 7b799c4 is the same picture: Optcarrot 25,478.1M → 14,067.3M, nbody 4,669.8M →
3,029.4M, blocks 1,753.9M → 1,405.4M, yield 1,292.1M → 751.4M, tak −1.12 %, alloc_small
−1.36 %, binary_trees +0.05 %, the other four and all eleven without the JIT within ±0.01 %):

| bench | no JIT before | no JIT after | `GARUBY_JIT=1` before | `GARUBY_JIT=1` after |
|---|---:|---:|---:|---:|
| fib | 9,916,641,579 | 9,916,636,833 (-0.00 %) | 1,213,608,592 | 1,213,604,350 (-0.00 %) |
| tak | 32,558,575,986 | 32,558,572,055 (-0.00 %) | 4,434,832,664 | 4,385,229,361 (-1.12 %) |
| loop | 5,717,761,024 | 5,717,756,952 (-0.00 %) | 568,747,170 | 568,746,701 (-0.00 %) |
| gcd | 7,023,550,994 | 7,023,546,199 (-0.00 %) | 783,445,751 | 783,448,723 (+0.00 %) |
| optcarrot | 45,336,708,071 | 45,336,658,056 (-0.00 %) | 25,478,755,132 | 14,064,185,868 (-44.80 %) |
| nbody | 14,240,677,201 | 14,240,672,761 (-0.00 %) | 4,669,703,466 | 3,029,412,152 (-35.13 %) |
| mandelbrot | 6,911,389,160 | 6,911,382,734 (-0.00 %) | 1,680,137,488 | 1,680,044,403 (-0.01 %) |
| binary_trees | 7,135,767,380 | 7,135,762,963 (-0.00 %) | 5,120,842,931 | 5,123,161,559 (+0.05 %) |
| alloc_small | 12,068,264,752 | 12,068,262,605 (-0.00 %) | 11,571,400,790 | 11,405,427,202 (-1.43 %) |
| blocks | 3,393,659,027 | 3,393,654,728 (-0.00 %) | 1,753,921,921 | 1,405,352,687 (-19.87 %) |
| yield | 5,482,082,551 | 5,482,077,586 (-0.00 %) | 1,292,100,245 | 751,410,827 (-41.85 %) |

Optcarrot is below ZJIT's 17.3G and yield below its 0.97G (the round's marks).  tak and
alloc_small moved by the allocator's change alone (no heap op in tak).  `p 1`: 17,652,222 →
17,647,392.  A read of an instance variable is 4 instructions in a body that assumes `self`'s
class (`mov r32, [self + 4]; cmp; jne; mov r, [self + 16 + 8 i]`), 8 otherwise; before, the call
of the helper: a loop turn with one `@a` went from 58 instructions to 28.  yield.rb: 129 → 75
instructions a turn (10M turns), all of it machine code (perf: 96 % in the two bodies).

**What is left in Optcarrot** (perf, `instructions:u`, dc66e20; 14.06G): machine code 47 %;
`send_symbol_body` 7.7 % and `jit_do_builtin` 6.5 % (sends of Symbols and builtins: not heap
reads), `block_yield` 3.5 %, `jit_yield` 3.0 %, **`jit_ltlt` 3.0 %** (a push to an Array whose
block is large, 512 elements or more, has no room test in line: the capacity is in another
word), `jit_const` 1.1 % (the constant cache is a `Vec` without a mirror of its base).
`jit_getivar_at` 32.9 % → 0.07 %, `jit_setivar_at` 6.8 % → below 0.05 %, `jit_aref` 6.7 % →
below 0.1 %.  nbody: `jit_attr_get` 19.7 % and `jit_attr_set` 6.3 % → not in the profile.

**Not done** (docs/todo.md): guards that later code relies on (one shape test per object per
region, loads forwarded: the passes), `self` of a block's body untested, a push to a large
block, constants, allocation in line (done: 5.15), a wider compare (`cmp dword [m], imm` would save the
load of the shape: jissan's `CmpMem` is 64-bit only).

**Checked.**  tests/rb/jit_heap_ivar.rb, jit_heap_array.rb, jit_heap_env.rb, jit_heap_int.rb,
jit_heap_attr.rb (expected: CRuby master), by `cargo test --release` in its modes (no JIT,
`--no-opt`, JIT with threshold 1, with GC stress, exit stress 3 and 1, `--no-opt`), and by
hand with thresholds 2, 5 and 30, `GARUBY_JIT_OPT=0`, `GARUBY_JIT_HEAP=0`, GC stress with
`GARUBY_GC_POISON=1`.  All of tests/rb (389 files) with the JIT at threshold 1 under
`GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges GARUBY_GC_POISON=1` (a stale address
faults), and the same with a `gc_check` build and `GARUBY_GC_STRESS_CALLS=1`: 0 differ.
jitfuzz seeds 130001–131000 (generator of 315f990): jit 0, crash 0 (interp 29, invalid 5:
not about the JIT); 130001–130400 again at 7b799c4: jit 0, crash 0.  `--jit-dump=kassan,tossan` read for an `attr` site and the Array ops.

Mutations (each built, the five test files run in 13 mode sets; 30 mutants): 24 are caught —
the shape compare, the object test of `self` and of a receiver (low bits; zero, which is
`false`), Integer excluded from `self_heap`, Array's redefinition byte, the class word,
frozen, the index a Fixnum, the bound (`<u` and off by one), room for a push, a cache of a
shape with its variables beside the object (get, attr), Integer's redefinition, the shift's
count and lost bits, the bit's count, the kind byte, the attr's word (class not compared),
its patch point, its dependency, its object test, a frozen object in `jit_ivar_caches`.
Six are not caught, and need not be:
* `self_heap` without "the value is a reference", and without "not a class's own class":
  each covers the other today (a class is an immediate, and every other class in the list of
  immediates is named); both are kept because the list is the weaker argument.
* a negative literal index not refused when the op is made: it fails the unsigned bound.
* a frozen shape in a set's cache, in the lowering and in `jit_sites` for a writer: no cache
  holds one (the interpreter fills it after the store; `jit_ivar_caches` tests it, caught).
* compiling an `EXT` cache for the shape with the bit: correct (only slots in line are read),
  but the code is unused after the next collection.

**Not checked.**  Times (sp4).  `make test` (the manager's).  arm64 (no emitter).  A
generational barrier (none exists; `heap_store` is where it goes).

### 5.15 Stage 4: allocation in line (jit4-alloc, 2026-12-23)

binary_trees with `--jit` was 5.12G instructions (ZJIT 1.11G) and the collector was not why
(perf, `instructions:u`, 5f2e578: `Collector::drain` 2.2 %, memmove about 1 %).  The send of
`new` was: `jit_do_builtin` 13.5 %, `invoke` 12.8 %, `other_op` 11.6 %, `class_new` 7.8 %,
`send_kw` 7.3 %, `jit_do_other` 7.1 %, `run_jit` 6.9 %, `jit_setivar_at` 4.9 % (the sets of
`initialize`, which add their variable and so missed 5.14's cache), `class_of` 4.1 %,
`jit_const` 3.5 %, `new_object` 3.5 %.  Now the object is made by machine code and
`initialize` is a native call (jit/alloc.rs: what the VM tells the compiler;
jit/lower/alloc.rs: the code; `GARUBY_JIT_HEAP=0` turns all of it off, as 5.14's).

**The bump.**  `p = [vm + top]; end = p + bytes; if end >u [vm + limit] goto slow; [vm + top]
= end`, then a store of every word of the object.  `top` and `limit` are the first two
words of the `Heap`, which the `Vm` holds by value (`HeapInfo::top` / `limit` from
`offset_of!`): the code holds no address.  The compare is the whole of "no collection is
due" (docs/heap2.md 6.4.5); when it fails **nothing was done** and the op is the
interpreter's (a cold block that calls it and joins: not a side exit, so no deopt and no
exit count), which collects by its own rules.

**GC points.**  There is no call between the load of `top` and the last store, so no
collection sees an object half made, and `p` (a `derived` TOSSAN value: jissan refuses one
live across a call) needs no root in that stretch.  Every slot is written (nil): a semispace
is reused without clearing.  For `new` with an `initialize` to call, `p` is stored into the
callee's `self` register and into the send's own register before the call, and read from
that register after it.  **GC stress**: `limit` is the space's base, so every allocation in
line takes the interpreter's op and the count of `GARUBY_GC_STRESS=N` stays exact.  What
tests the path in line is therefore not GC stress but `GARUBY_GC_THRESHOLD_MIN=4096` (a
collection every few kilobytes, between objects made in line) with `GARUBY_GC_POISON=1`
(`cargo test`: `jit_programs_with_frequent_collections`).

**What is written** is what the heap's constructors write: `Heap::plain_header` and
`Heap::literal_words` (`const fn`s of heap/object.rs that `Heap::header` shares), compared
with `new_object` / `new_array` / `new_string` by heap/tests.rs `words_in_line`.  Stores into
a new object go through `Lower::init_store` / `init_word`, not `heap_store`: the object is
the youngest there is and nothing else has seen it, so a generational barrier would not
apply to them.

| op | made in line when | the path in line |
|---|---|---|
| send of `new` (`Kassan::Call` with `Callee::alloc`) | the site's cache is of the builtin `Class#new`; the receiver's likely class C (the class whose own class the cache holds) is no singleton, not `Class` / `Module`, makes plain objects (`class_alloc_kind`), of at most 16 slots; `initialize` is BasicObject's and the site passes nothing, or a method that a native call can enter (5.6: simple parameters, as many as the arguments, a small frame); no block, splat or keywords (the site would not be a `Call`) | a patch point; `receiver == C` (classes are immediates: one compare with a constant); [the native call's depth test]; the bump; two header words; nil in each slot; [arguments and `self` into the callee's registers, the frame's word, `call [cell]`, the exception test] |
| `new_array` of up to 8 elements | always (elements are values the code has) | the bump of object and block as one; 4 words of the object, the block's header, the elements |
| `new_string` of up to 24 bytes, not frozen | always | the same; the bytes as immediates, 8 at a time |
| `set_instance_variable` that adds its variable | the op's transition cache (`Vm::ivcs`) is filled, or, with threshold 1, the transition is predicted from `self`'s shape in the frame that triggers the compile, set by set in op order | `self`'s shape is the cache's; the object's `words` (header) include the slot; store (`heap_store`); the next shape's number into the shape word |

The patch point of `new` is taken back (the body is retired) when a method named `new`
changes for the receiver's class (a redefined `allocate` is not called by `Class#new`, as in
CRuby), when `initialize` changes for C (`Jit::deps`),
or when C's instances get more variables than the bodies give them slots
(`Class::slots_hint` grows: `Jit::alloc_deps`, `Vm::jit_slots_grew`; an object too small is
still correct, since the adding set tests `words`, but every object would then put variables
out of line).  A site that first runs after its function was compiled is seen by
`jit_late`, as 5.9's.

**Backtraces.**  Machine code pushes no frame for `new`, and that is CRuby's backtrace of the
same send: `opt_new` makes the object in the caller's frame.  CRuby master compiles `opt_new`
for a call named `new` without a block or a block argument (also with a splat, keywords, `&.`,
and `...` where it is the method's only parameter); every other way to `Class#new` shows its
frame: `Foo.new { }`, `Foo.new(&b)` (`&nil` too), `send(:new)`, `public_send`, `Method#call`,
`map(&:new)`, an alias, `super`.  Array and Class have a `new` of their own, a frame in every
form.  `Vm::frame_places` leaves the builtin's frame out by the same rule, read from the
caller's send (`Vm::is_opt_new`; `BlockArg::Forward` marks the `...`), with or without the
JIT; a site in line is one named `new`, without a block (`jit_new_site`), so the two agree.
Nothing is recorded when the frame is pushed.  tests/rb/jit_new_backtrace.rb has the forms.

**Doubles** (docs/jit-opt.md 9).  An argument of `new` or an element of a literal may be a value
kept as a double: its word is made (`Lower::words`) before `top` is read, since making a Float
object may collect.  tests/rb/jit_alloc_float.rb.

The receiver test of a native call learned one more form with this (`RecvGuard::Heap`:
a class none of whose values is an immediate is tested by the header's class word instead
of the `jit_class` helper), which is what `node.left.check` needed.

**Instructions.**  `P.new` (no `initialize`, 3 slots), counted in `--jit-dump=asm`: 13 — the
patch point's nop, `cmp recv, C; jne`, `mov p, [vm+top]; lea end, [p+40]; cmp end,
[vm+limit]; ja; mov [vm+top], end`, 5 `mov qword [p+..], imm`.  `N.new(a, b)` with
`initialize(a, b)`: 30 at the site (the 13, `cmp frame, [vm+limit]; jae`, 4 stores of
`self` / arguments / a nil local, the frame's word, the root, `add; add; call; sub; sub`,
`cmp; jne`, the reload) and 20 in `initialize` for two sets that add (each `mov; cmp; jne;
mov; cmp; jb; mov; mov`).  Per turn of a loop (the loop's own instructions and a `jit_const` of 31
included): `P.new` 688 → 75, `N.new(i, i)` 1,462 → 116; `[i, i, i][1]` 277 → 69, `"ab".size`
294 → 106.

**Instruction counts** (the development machine, `perf stat -e instructions:u`, the least of
3; before = 5f2e578, jit4-heapread):

| | no JIT, before | after | `--jit`, before | after |
|---|---|---|---|---|
| fib | 9,916,637,571 | 9,916,613,554 (-0.00 %) | 1,213,604,698 | 1,213,617,922 (+0.00 %) |
| tak | 32,558,573,242 | 32,558,572,516 (-0.00 %) | 4,385,229,196 | 4,385,271,622 (+0.00 %) |
| loop | 5,717,757,387 | 5,717,834,958 (+0.00 %) | 568,746,051 | 568,764,826 (+0.00 %) |
| gcd | 7,023,546,730 | 7,023,540,991 (-0.00 %) | 783,449,001 | 783,484,707 (+0.00 %) |
| optcarrot | 45,336,665,594 | 45,313,618,470 (-0.05 %) | 14,065,768,781 | 14,023,937,381 (-0.30 %) |
| nbody | 14,240,673,755 | 14,240,642,851 (-0.00 %) | 3,029,513,210 | 3,029,322,298 (-0.01 %) |
| mandelbrot | 6,911,385,246 | 6,911,362,942 (-0.00 %) | 1,680,185,664 | 1,680,056,261 (-0.01 %) |
| binary_trees | 7,135,763,061 | 7,135,740,172 (-0.00 %) | 5,123,162,535 | 801,639,538 (-84.35 %) |
| alloc_small | 12,068,263,834 | 11,386,259,155 (-5.65 %) | 11,413,422,510 | 9,172,714,670 (-19.63 %) |
| blocks | 3,393,653,997 | 3,393,652,530 (-0.00 %) | 1,405,352,617 | 1,405,399,700 (+0.00 %) |
| yield | 5,482,077,801 | 5,482,065,577 (-0.00 %) | 751,419,293 | 751,442,649 (+0.00 %) |

binary_trees is below ZJIT's 1.11G.  alloc_small without the JIT moved by `dup` (the hook's
name was interned on each call).  `p 1`: 17,647,863 → 17,669,138 (three more names interned
at start), with `--jit` 18,325,801 → 18,357,850.  Optcarrot's checksum is 59662 both ways.

After the merge of master f68780c (jit-o3's Float stages 1 and 2; the three `Kfunc` literals
conflicted, nothing else), the same script on the merged binary: with `--jit` binary_trees
801,633,801, alloc_small 9,172,816,683, mandelbrot 628,148,669 (master 628,238,358), nbody
2,505,177,475 (master 4,281,945,348; before the merge 3,029,322,298), the other seven within
0.01 % of the column above; without the JIT all eleven within 0.01 % of it.  `p 1`
17,663,440 (master 17,647,264).  The tests of **Checked** below were run again on it
(`cargo test --release`: 53 + 27 passed; tests/rb, 395 files, in the four stress forms;
jitfuzz 130001–130400 with master's generator: jit 0, crash 0, interp 12).

As merged (master 00951a6: Float loop values as doubles, jitfix3's `Lower::native_call`, which
`initialize` is called through; the rule for backtraces above), against master b8a204f, with
`--jit`: binary_trees 5,122,899,255 → 801,320,557, alloc_small 11,405,061,807 → 9,172,431,966,
Optcarrot 14,069,401,423 → 14,030,795,584, blocks +0.03 %, the other seven within 0.02 %.
Without the JIT: alloc_small 12,059,908,748 → 11,385,861,248, binary_trees +0.26 %, nbody
+0.08 %, the other eight within 0.02 %.  jitfuzz 840001–841000 and 850001–851000: jit 0,
crash 0.

**What is left** (perf, `instructions:u`).  binary_trees 0.80G: `jit_const` 12.4 % (31
instructions a constant: the cache is a `Vec` whose base the code does not have),
`Collector::drain` 12.2 % and memmove 4.1 % (the live tree is copied; before this bundle the
collector was 3 % of 5.12G, about as many instructions), the rest machine code.  alloc_small 9.17G
(ZJIT 6.13G): not allocation any more but the String builtins and their sends — `other_op`
6.7 %, `invoke` 6.5 %, `opt_send` 6.4 %, malloc and free 11.8 %, memmove 5.5 %, `send` 4.7 %;
per call `String#+` about 1,300 instructions, `<<` 950, `dup` 1,000, an interpolation 975,
`size` 90 (docs/todo.md).  The collector is not among the first twenty symbols there.

**Not done** (docs/todo.md): Range and Hash literals and interpolation in line; `new` with
optional / rest / keyword / block parameters or a block; classes of other kinds (Struct,
exceptions, String ...); objects of more than 16 slots; a push to a large block; the
constant cache in line; Float objects (jit-o3's).

**Checked.**  tests/rb/jit_new.rb and jit_alloc_lit.rb (expected: CRuby master): `new` with
and without `initialize`, arguments of each kind, wrong counts, `initialize` that raises,
that calls `super`, that is private, that is redefined (also by an included module) while
the frame runs, `new`
redefined (singleton method, `extend`) while the frame runs and just before the send,
`allocate` redefined, a singleton class, `Class.new`, Struct, an exception class,
17 and more variables, recursion to `SystemStackError` (small and large
frames), a frame record needed under one that has none, a constant given another class,
variables added in different orders and to frozen objects, literals of each size, mutated
after.  By `cargo test --release` in its modes (0 warnings, 0 failed), which now include the
`jit_` programs with `GARUBY_GC_THRESHOLD_MIN=4096`, with and without `GARUBY_GC_POISON=1`,
at thresholds 1 and 30; by hand in 20 mode sets (thresholds 1, 2, 3, 5, 30; exit stress 3
and 1; GC stress 1 and 7 with poison; fresh ranges; `GARUBY_JIT_OPT=0`; `GARUBY_JIT_HEAP=0`;
`GARUBY_NO_OPT=1`).  All of tests/rb (394 files) with the JIT at threshold 1: plain; under
`GARUBY_GC_STRESS=1 GARUBY_GC_BACKING=fresh-ranges GARUBY_GC_POISON=1`; with
`GARUBY_GC_THRESHOLD_MIN=4096 GARUBY_GC_BACKING=fresh-ranges`; and with a `gc_check` build
under `GARUBY_GC_STRESS=1 GARUBY_GC_STRESS_CALLS=1` (fresh ranges) and under
`GARUBY_GC_THRESHOLD_MIN=4096`: 0 differ in each.  jitfuzz seeds 130001–130400: jit 0, crash
0 (interp 9, invalid 3, as before this bundle).  `--jit-dump=kassan,tossan,asm` read for
`P.new` and `N.new(a, b)`.

Mutations (each built, the two files run in the 20 mode sets; 48 mutants): 36 are caught —
the receiver compare, the limit compare (inverted, and 8 bytes off), the store of `top`,
each header word, the nil fill (all slots, and the last one: found only **without** poison,
by the collector following what the slot held), `self` into the callee, the depth test, the
test of this frame's record before a whole record is written above it, the root in the
send's register, the exception test, the patch point, nil in the callee's other registers,
the dependency on `initialize`, a singleton class refused, simple parameters, their count, the frame's size (the register stack is
overrun: a panic), each word of a literal (length, `ptr`, block header, header, bytes), a
frozen String literal, the shape compare of an adding set, its room test (dropped, and off
by one), the store of the next shape, shapes with variables beside the object, the class
and object tests of `RecvGuard::Heap`, the hidden `Class#new` frame.
Twelve are not caught; eleven need not be, and one is of dead code:
* `alloc_deps` (the body retired when the class's hint grows) and `jit_late` for a `new`
  site: performance only (an object too small sends its sets to the helper).
* `Class` / `Module` as the class, and a builtin `initialize` that is not BasicObject's:
  `class_alloc_kind` already refuses each (every class with a builtin `initialize` makes
  objects of another kind).  Kept: that is a fact about today's builtins.
* BasicObject's `initialize` with arguments: KASSAN's verifier refuses the call (more
  arguments than the callee has registers), so the function stays the interpreter's and the
  `ArgumentError` is raised.
* the limits of 16 slots and 8 elements: sizes of code, not conditions (a literal that would
  need a large block has no `literal_words`, and its function is then not compiled).
* `jit_ivar_adds` starting from a frozen or out-of-line shape of `self`: the filter at the
  end refuses the same shapes (caught).
* NilClass, Float, and classes' own classes left out of `jit_heap_class`: `must_class`
  tests "a reference" before it loads, so a class with immediate values only loses the
  path in line.  (For `self_heap`, 5.14, the witness `this.is_object()` covers them.)

* **dead code, to remove**: `jit_new_site`'s test that the predicted class's own class is the
  one the site's cache holds, and the second half of `jit_new_class` that it guards (the
  class read from the constant when the cache's class names no class).  Every class gets a
  class of its own when it is made (`Vm::add_meta`; only a singleton class has none until
  asked, and `jit_new_site` refuses those), so the cache of a `new` always names the class
  and the first half answers.  A build without the second half makes the same 120 sites in
  line in jit_new.rb.  (jit_new.rb's `mk_ka` .. `mk_kd`, written to reach it, stay as a test
  of a constant given another class.)  docs/todo.md.

**Not checked.**  Times (sp4).  `make test` (the manager's).  A generational barrier (none
exists: `init_store` is where "no barrier needed" is claimed, `heap_store` where one goes).
Whether a redefined `allocate` should matter (it does not in CRuby; tested the same).

### 5.16 Stage 4: `send` of a Symbol as a native call (jit4-send, 2026-12-23)

Optcarrot sends a Symbol 3.57M times at 11 sites, none of which sees one Symbol only (5.13's
table): a cache by site does not help, and a site whose Symbol is a literal, which could be
compiled as the plain send, is not among them.  5.13 left it as `jit_do_builtin` ->
`send_symbol_body`: the arguments staged, `send_lookup`, the checks of `run` and `run_jit`,
the trampoline.

**As built.**  A site whose inline cache holds the builtin `send` / `__send__` when the body
is made, called without a block or keywords, is one of `Kfunc::sym_sends`.  Machine code
(`Lower::send_sym_op`):

1. tests the limit of native calls (`Ctx::jit_limit`: frames and registers), writes the
   receiver and the arguments after the Symbol to the callee's registers, and calls the
   helper with the Symbol (or the Array of a splat) in a register;
2. the helper (`Vm::jit_send_sym`) tests that the site's cache still holds the builtin for
   the receiver's class at this `Vm::serial`, copies a splat's elements, and looks in
   `Jit::sym_sends`: 256 entries, direct mapped by (class, Symbol), an entry good for one
   serial and one number of arguments.  It fills the registers past the arguments with nil,
   pushes the method's frame as `send_symbol` does (`ENTRY | NATIVE`) and returns what the
   method's cell holds: its body, or the thunk that runs the interpreter;
3. calls that address as a native callee (the value, or `EXC`).

0 from the helper means nothing was done: the op is the interpreter's `send`, as before.  So
are the first send after a change of the world, a name that is no Symbol, a method that a
native call cannot enter (optional or rest parameters, over 16 registers, a builtin,
`attr_*`, `define_method`, none) and `method_missing`.  `public_send` is not `SEND_SYMBOL`
and is not touched.

* **Redefinition.**  Every change of a method table, of an ancestor list or of a visibility
  raises `Vm::serial`; the site's cache and the entry are both compared with it at each send,
  so there is no patch point and no entry in `Jit::deps`.  Releasing a dead singleton class
  raises it too, before its id is used again (group 21).
* **Moving objects.**  An entry is ids and numbers (class, Symbol, function, scope, cell).
  Neither it nor the machine code holds a reference or an address of the heap.  The helper
  does not allocate; the values are in the frame's registers before the call.
* **Exceptions** leave as a native call's: `EXC` takes the op's exit.  In a `begin` the call
  goes through `native_call`, which first stores what the handler reads: to the backend a
  value that only the handler reads is dead at the call, and a constant has no register.
  Without it `k = 11; begin; send(m, n); rescue; return k; end` gave nil (expected: 11)
  from the method's body; the mutations and jitfuzz had not shown it, group 25 does.

No new `unsafe` (102 lines with the word, as before).

**instructions:u.**  A turn of `while i < n; send(*D[i & 1]); i += 1; end` (two Symbols, one
argument; the difference of n = 2M and 1M): 502.0 -> 315.0.  The same loop with `D[i & 1];
a(1)` is 126.0.  Optcarrot (180 frames): the helper gave 3,571,554 methods to call from 51
entries.  Least of 3, before = 4fb8bdb:

| bench | `--jit` before | `--jit` after | no `--jit` before | no `--jit` after |
|---|---:|---:|---:|---:|
| fib | 1,213,615,082 | 1,213,615,348 | 9,916,608,194 | 9,916,607,133 |
| tak | 4,385,271,502 | 4,385,270,270 | 32,558,567,780 | 32,558,565,510 |
| loop | 568,761,881 | 568,760,838 | 5,717,829,121 | 5,717,828,536 |
| gcd | 783,487,835 | 783,487,534 | 7,023,534,898 | 7,023,533,882 |
| optcarrot | 14,024,279,155 | 13,182,056,895 | 45,313,585,507 | 45,312,064,483 |
| nbody | 2,505,270,809 | 2,493,220,981 | 14,240,635,918 | 14,248,635,792 |
| mandelbrot | 628,139,062 | 628,128,078 | 6,911,357,733 | 6,911,251,718 |
| binary_trees | 801,630,256 | 801,641,038 | 7,135,734,393 | 7,113,637,024 |
| alloc_small | 9,172,734,841 | 9,148,729,952 | 11,386,253,722 | 11,372,252,028 |
| blocks | 1,405,406,485 | 1,405,966,451 | 3,393,646,497 | 3,394,305,624 |
| yield | 751,466,825 | 751,454,115 | 5,482,059,172 | 5,482,049,398 |

**Not done.**  Comparing the Symbol with the few that a site saw in machine code, each with
its own cell, was not written or measured: Optcarrot's largest site (1.77M of the sends) has 28.

**Checked.**  tests/rb/jit_send_symbol.rb (25 groups; expected from CRuby master) at
thresholds 1, 3 and 30, each plain, with GC stress (also with poison, with fresh ranges),
`GARUBY_GC_THRESHOLD_MIN=4096`, exit stress 1, 2 and 3, `GARUBY_NO_OPT=1`,
`GARUBY_JIT_HEAP=0`, `GARUBY_JIT_OPT=0`, and without the JIT: 41 runs, 0 differ.
One-line breakages (an environment variable in a build that is not committed; 12 runs each):
all caught but one.

| guard switched off | caught by |
|---|---|
| the site's cache: `SEND_SYMBOL` / the serial / the class / a builtin | group 22 (12 runs) / 22 (11) / 13 (8) / 22 (8) |
| the name is a Symbol | 12 runs (group 20: an Integer with the Symbol's bits) |
| the entry: serial / class / Symbol / number of arguments | 12 / group 23 (6: 600 classes) / 9 / 11 |
| no cell; the nil fill | 12; 3 |
| the caller's pc; the records made before it (`jit_fill`) | 12; 9 |
| the callee: `simple` / number of arguments / frame of at most 16 registers | 10 / 12 / group 24 (3) |
| the limit of native calls; the test of `EXC` | 9; 12 |
| a splat's length; `IS_HOME`; the first argument's store | group 24 (12); 12; 12 |

Not caught, cannot be wrong: a method whose body was made when nothing called it natively is
not retired.  Its cell then holds the thunk, and the interpreter enters the body: slower only.

jitfuzz: 1,000 seeds of the grammar and 600 of the new mix `jit` 0, `crash` 0; 600 focused
programs of `dispatch` (Symbols that change at a site), `yields` and `fibers` and 400 of all
the pieces: `jit` 0, `crash` 0.  A checking build with `GARUBY_GC_STRESS_CALLS` collects in
`jit_send_sym` after the frame is pushed: the test gives the same output.

**Not checked.**  Times (sp4).

The interpreter's part: 80a7320 (registers past the parameters start nil) had put a second fill
in `enter_func`, in line in `invoke` and `send_slow` (binary_trees without the JIT 7,135.7M ->
7,157.8M); `enter_rest` is that branch out of line, with one fill (7,113.6M).

## 6. Stages

Each is one agent task that merges on its own.  Instruction counts are on this machine against
the table of 1.1; "expected" figures are estimates from the model of 1.2 and are the thing each
stage checks.  Times are taken by the lead on sp4 at the stages marked (sp4).  All stages:
warnings 0, `cargo test` and `make test` both with and without the JIT, `unsafe` count equal to
docs/unsafe.md.

| stage | what | gate | risk |
|---|---|---|---|
| **0 runway** (interpreter; no machine code) **done 2026-12-22, 5.1** | 5's first five rows; `--jit` flags that count and report but compile nothing; the test modes | `--jit` off: the five benches within ±0.3 %; `--jit` on: all tests pass, stats show the counters | the call path (CLAUDE.md: measure every change to it) |
| **1 backend** (`crates/jissan`; no Ruby) **done 2026-12-22, 2.6** | TOSSAN, linear scan, x86-64 assembler, code memory, patching; tests that build TOSSAN by hand and run it (arithmetic, loops, calls to Rust, side-exit stubs, a patched jump) and compare encodings with bytes from GNU `as` | `cargo test -p jissan`; J1–J2 in docs/unsafe.md | encoder bugs (hence the byte tests); the allocator at calls and block parameters |
| **2 first light** **built 2026-12-22, 5.2; the gcd gate met in the second round (5.4: 2.23G)** | `Kassan`, the builder (1:1, Fixnum `opt_*` with guards and snapshots, everything else `Interp`), the lowering, `EnterJit`, `jit_op`, `jit_exit`, `EXC`; J3–J4 | gcd <= 2.5G (now 7.04G; YJIT 3.73G, ZJIT 4.55G; expected about 1.5G: 39.1M loop turns at ~14 instructions, the caller's loop still interpreted); every test under JIT threshold 1, + GC stress, + exit stress | the two-way bridge and `ENTRY` frames; nested `run` depth |
| **3 calls** (sp4) **Float ops built 2026-12-22, 5.3 (the stage's first bundle); JIT -> JIT calls built 2026-12-22, 5.6 (the second: both gates met); helpers for single ops, `attr_*` and blocks in their bodies, 5.9 (bundles 4 and 5: Optcarrot 32.2G, below the interpreter); native `yield`, 5.10 (yield 1.82G, blocks 2.74G); builtins by the cache, constants and Array ops by helpers, 5.12 (Optcarrot 29.6G, nbody 4.98G); a builtin's loop and `send` of a Symbol call the body at once, 5.13 (Optcarrot 28.5G, blocks 2.10G)** | (decided, docs/jit-survey.md C6: the 1-store frame is the stage's second commit, measured before and after) JIT -> JIT calls on the send caches (frame record, depth check, class and serial guards), builtins called from JIT code, `attr_reader` / `attr_writer` in line, exceptions through native frames | fib <= 1.80G total, i.e. <= 60 a call (now 10.10G; ZJIT 2.00G, YJIT 2.10G; expected 56.5 a call); tak below ZJIT's 6.47G | `unwind` split across native frames; `break` / `return` through JIT frames |
| **4 heap and loops** (sp4) **done 2026-12-23: OSR, 5.11; ivar get / set, `attr_*`, `Array#[]` / `[]=` / `<<` / `size`, Integer `[]` / `<<`, `GetLocal` / `SetLocal` in line, 5.14 (Optcarrot 14.06G, yield 0.75G); allocation in line, 5.15 (binary_trees 0.80G); `send(sym, ...)` as a native call, 5.16 (Optcarrot 13.17G).  Constants are still read by a helper** | OSR entries; ivar get / set, `Array#[]` / `[]=` / `<<`, Integer `[]`, constants, `GetLocal` / `SetLocal`, `yield` to JIT code, `send(sym, ...)`; J5 | loop <= 0.6G (now 5.72G; the JITs 11.49G; expected about 0.3G: 6 instructions a turn); Optcarrot <= 24G (now 47.8G; YJIT 17.4G, ZJIT 17.3G), checksum 59662 | the layout probe; shape and class invariants; the estimate for Optcarrot is the least sure of all |
| **5 optimizer** (several tasks, each with a gate; order by profile) **in part: (a), (b), (e) and (f) as in 5.4, 5.7, 5.8 and docs/jit-opt.md 7; (d) for Floats, docs/jit-opt.md 8 to 10; (c) designed in docs/jit-inline.md; not begun: (g), (h)** | (a) type propagation and guard removal; (b) patch points and assumptions, serial and redefinition checks gone; (c) inlining of small methods, `attr_*`, blocks into prelude iterators; (d) unboxed Float and Integer; (e) recompilation on exits; (f) frame records elided or compacted; (g) root maps, no nil-fill; (h) code GC | Optcarrot below ZJIT's 17.3G, then by time on sp4; fib below 40 a call | deopt of inlined frames; invalidation while frames are live |
| **6 arm64** | a second emitter under the TOSSAN | the same tests on an arm64 machine | — |

Decided 2026-12-22: C2 of docs/jit-survey.md is outside stage 2.

In parallel: **0 and 1** (different crates, no shared file).  2, 3, 4 are in sequence (the
builder and the lowering are one piece of code, and CLAUDE.md allows one agent on the compiler
and interpreter core).  Inside 5: (g) root maps touch the collector and `lower`, not the JIT,
and can run beside one JIT task; (h) beside any.  None of 0–5 is for a cheap model (the call
path, GC rooting, instruction design: CLAUDE.md), except the encoder tests of stage 1, whose
oracle is `as`.

## 7. Risks

* **Instruction counts are not time.**  The model says 52.5 instructions against 62–66; YJIT's
  fib runs at a high instructions-per-cycle rate.  Store-to-load forwarding through the VM
  frame and the frame record's stores are where time could differ.  Stage 3 is the first sp4
  measurement and decides how early 5 (f) comes.
* **The Optcarrot gate of stage 4 is a guess.**  Nothing in section 1 measures ivar or Array
  code under this design.  If stage 4 lands above 24G, the profile decides between 5 (a)/(c)
  and the heap options of 4.1.
* **Nested `run`** on every JIT -> interpreter transition costs a Rust frame and its setup.  A
  workload that alternates (a hot method calling an `Interp` op in a loop) may be slower than
  the interpreter alone; the stats count helper calls by op so that each stage sees what to
  lower next.
* **Fixed-capacity stacks** change when deep recursion fails: by registers used, not only by
  10,000 frames.  The capacity is chosen so that 10,000 frames of 100 registers fit.
  (Stage 0: the capacity is 16.8M registers, set by splats, 3.2; frames cannot reach it.)
* **Rust layout**: offsets are taken from the build, the `Vec` probe asserts; a compiler
  update cannot silently break them, but it can make the probe fail at start (then: the slot
  vector of 4.6 J5).
* **The generated code is outside every check Rust gives** (4.6).  The mitigations are the
  three stress modes and the checked-emit mode; they cover the paths the tests take.

## 8. Questions for the user

All answered on 2026-12-22 (docs/todo.md, the user's request of that day): 1 our own backend,
2 three levels, 3 native `call` / `ret`, 4 the redesign first, 5 accepted, 6 off by default, 7 arm64
later.  The questions as they were asked:


1. **Backend: do we write our own x86-64 backend, or use Cranelift?**  Own: no dependency, code
   patching, our calling convention, about 5–10K lines, arm64 to be written later.  Cranelift:
   arm64 and a better allocator at once, a dozen crates, no patching, slower compiles.
   Recommendation: our own (2.4).  Until answered: stage 1 is not started; stage 0 does not
   depend on it.
2. **IR: is "BASSAN -> KASSAN (HIR, a second instruction set in `bassan::Func`) -> TOSSAN (LIR) -> machine code"
   the shape you want, rather than BASSAN -> TOSSAN?**  Three levels cost one more translation
   and give the optimizer a place; two levels reach fib sooner and would be rebuilt at
   stage 5.  Recommendation: three, with the KASSAN thin at first (2.2).
3. **Calls: native `call` / `ret` with the interpreter nested on transitions (design.md 11.1),
   or VM continuations (11.2)?**  Native: fastest JIT-to-JIT calls, `perf` and gdb see normal
   frames, Ruby recursion uses the native stack (16–32 bytes a frame), each side exit nests a
   `run`.  Continuations: no nesting, every return an indirect jump, more entry points.
   Recommendation: native (3.3; the model of 1.2 is this).
4. **Heap: keep handles and `Vec<Object>` until stage 4 is measured, or redesign the heap
   (direct pointers, inline slots) first?**  Keeping: stages 1–3 do not touch the heap, the
   collector stays safe Rust, ivar and Array reads cost one or two loads more than CRuby's.
   Redesigning first: the best heap code, and heap.rs becomes `unsafe` throughout before any
   number says it is needed.  Recommendation: keep, decide on sp4 numbers after stage 4 (4.1).
5. **`unsafe`: is the plan of 4.6 acceptable: about 10 operations in three modules, plus
   generated code that only tests and stress modes can check?**  The alternative with less is
   no JIT.  Recommendation: accept, with the three stress modes as gates of every stage.
6. **Default: is the JIT off unless `--jit` until you say otherwise?**  Off: every existing
   number and test stays as it is, the JIT is opt-in.  On after stage 4: the default run gets
   faster, and every bug is everyone's.  Recommendation: off through stage 4, then ask again
   with the sp4 numbers.
7. **arm64: after stage 5 (as planned), or earlier?**  Earlier means the TOSSAN is checked
   against two targets while it is young, and stage 5 is later.  Recommendation: after; sp4
   and sp3 are x86-64.

## 9. Checked and not checked

Checked (the command or the place):

* the instruction counts of 1.1 and 1.2: the scripts and raw output in
  `~/ruby/src/trials/2026-12-22-garuby-jit-call-model/` (3 runs each, spread < 0.01 %);
* `Object`'s size and offsets: the trial's `layout/` (`offset_of!` compiles for these types);
* BASSAN is kept per unit (compile.rs:98); `lower` returns the value -> register table
  (code.rs:500, compile.rs:365); bassan is generic over `Inst` (lib.rs:78);
* the interpreter's fast paths, caches and serials cited in 3 and 4 (read at the lines given);
* `0x44` is no `Value` (value.rs:142–151, 251–270);
* Optcarrot's loops and fiber use (cpu.rb:926–946, ppu.rb:879–953);
* no TracePoint in garuby (`grep -i tracepoint crates/garuby/src`: nothing);
* no Cranelift crate in `~/.cargo/registry/cache`; the workspace's only dependency is `cc`;
* YJIT and ZJIT run on this machine (so executable memory is allowed here).

Not checked (assumptions the stages test):

* that real generated code matches the hand-written model, and that fewer instructions mean
  less time on sp4;
* every "expected" figure of section 6, Optcarrot's most of all;
* that `#[repr(u8)]` on `Body` keeps 80 bytes and the interpreter's counts;
* ~~that fixed-capacity stacks cost the interpreter nothing~~ (stage 0: checked, 5.1);
* that class `Array` always means `Body::Array`, and that `ivars.len()` always equals the
  shape's length (read in shape.rs, not asserted anywhere);
* the lazy `home` serial (every reader of `Frame::home` would have to be found);
* ZJIT's and YJIT's internals beyond the file names and sizes cited (described from knowledge
  of their design, not re-read line by line for this memo);
* arm64, code GC and patching under live frames: designed here only in outline.

## 10. Alternatives not taken

* **Stack maps and values in callee-saved registers or the native frame across calls**
  (Cranelift's way, design.md 10.1): the collector would walk native frames of every fiber
  (`unsafe`, frame layouts, a map per call site), and deopt would need the same maps.  It
  saves nothing while every allocatable register is caller-saved; it becomes interesting only
  with callee-saved registers for boxed values, which 3.1 rules out on purpose.
* **VM continuations instead of native calls** (design.md 11.2): question 3.
* **A template JIT from `Code`** (one snippet per `Op`): the quickest to fib, but it starts
  from the form that has lost SSA, and would be replaced at stage 5.
* **Cranelift**: 2.4, question 1.
* **Extending `Insn`** with guards and typed ops: 2.2.
* **Invalidation by patching from the start**: not needed until something is assumed without
  a check in line (4.3); the model puts the in-line checks at 7 of 52.5 instructions.
* **A background compiler thread**: `Vm` is not `Send`, the heap moves; compiling in the
  running thread is simple and its pauses are measured before anything else is built.
