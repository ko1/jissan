# garuby JIT: inlining methods and blocks (O6)

Inline a small Ruby method at a guarded send. A literal block is a second callee, with
its own logical frame and the lexical environment of the send that supplied it. Keep
the physical JIT entry frame. Make ordinary VM frames when execution leaves the
inlined code, and let the interpreter finish the call chain. For Rust iterators,
compile a guarded loop at the send and give its Rust loop a continuation.

This extends [jit-opt.md 2 and 4.5](jit-opt.md) and [jit.md 3 and 5.6–5.14](jit.md).
The starting point is `ef740f8`. File names below are relative to
`crates/garuby/src/` unless qualified. The bounds and costs are proposals.

Merges 1–3 of section 5 are built (section 7: what is there, and where it differs from
sections 2, 3 and 5), and so are merges 4 and 5 (sections 8 and 9, where they differ from
section 4).

## 1. What exists

| Part | What it records today | What O6 needs |
|---|---|---|
| KASSAN snapshot | `Entry` already has a frame number, but `Snap` has one pc. The builder emits frame 0 from liveness, and the verifier checks slot bounds only for frame 0 (`jit/kassan.rs:134–147,418–447`, `jit/build.rs:629–680`). Lowering rejects any other frame (`jit/lower.rs:782–802`). | An ordered frame chain, with a function, pc and call continuation for each suspended frame. The last frame supplies the next op. |
| Exit | A stub records its saved locations. `ExitInfo` has one pc and `ExitMove` one slot. `jit_exit` takes the base and function from the real top frame, reads every word before writing any slot, then boxes doubles. `EXIT_EXC` has no pc or stores (`jit/mod.rs:60–109,897–918`, `jit/rt.rs:959–1039`). | Separate the physical entry from the logical top. Read sources from the physical body's register window and write destinations for the whole chain. Keep the word-before-box ordering across all frames. |
| Control frames | Native calls advance `rbx` and `r13`. `COMPACT` is one store of a descriptor id and flags into the callee's existing record. `Desc` can derive its base and its caller's call pc. Full records have `ENTRY | NATIVE`; `dst` is unused (`vm.rs:192–257`, `jit/mod.rs:220–234`, `jit/lower.rs:678–751`). | A recipe for records that have never existed, with real return destinations and ownership of any literal block. A logical child returns within the same interpreter run. |
| Synchronization and return | `jit_sync` sets the vector length from `r13`. It calls `jit_fill` for the compact suffix, bottom first. A full top implies full records below. `jit_op` sets `sp` and the op pc for the physical frame on a slow path. `jit_leave` gives the interpreter `CONT` or `EXC`, or finishes a real native callee in a nested `run` (`jit/rt.rs:302–409,1042–1103`). | Sync the physical prefix first. Install missing logical children separately and finish to the physical entry boundary. The old native exception path assumes its frame is on top when it starts unwinding. |
| Invalidation | Each installed patch point is a five-byte nop. Invalidation patches all of a body's points to their own stubs, retires its entry, and retains its code. Method dependencies store receiver class and **sent name**. A table change selects by name or all, and singleton-class reclamation selects by class (`jit/lower.rs:714–730`, `jit/mod.rs:695–702,929–939`, `jit/rt.rs:1201–1254`). | Register the inline send and all cloned assumptions against the installed caller. A patch inside a clone must have the inline chain for that point. |
| OSR | A standalone loop body has an explicit entry block that loads the physical frame's values and jumps to the header. `Leave` resumes the enclosing function and does not count as failure. A guard at the loop's own entry skips that `LoopHead` once. OSR bodies are never native call targets (`jit/osr.rs:183–184,284–335`, `jit/mod.rs:732–788,938`, `jit/rt.rs:989–1005`). | Only the outer frame can enter an installed body. Carry OSR entry and leave information on that frame alone. |
| Native `yield` | The expected block is from the frame that compiled the body. Lowering guards the function and lambda bit, gets `self` and the environment from `Ctx::blocks`, sets up a real callee window and compact record, then calls a cell. `jit_yield` handles another suitable block with a full record or falls back to the op (`jit/lower.rs:320–395`, `jit/rt.rs:688–756,1377–1406`). | The literal's function is known at the send. The dynamic capture and the identities of its defining and receiving frames still have to be recovered on exit. |

## 2. Which sends, and how to splice them

Start with a current send cache resolving to a Ruby `Method::Func`,
simple required positional arguments, exact arity, and a frame at most
`SMALL_FRAME` (16 registers). Reuse the native call's lookup eligibility and receiver
guard (`jit/rt.rs:1298–1339`). Decline a site whose `Jit::recv` has seen multiple
classes or overflowed (`jit/rt.rs:1267–1287`). Section 4 adds literal blocks.
Start with straight-line or branching callees, and decline `Try`, loops, special method
entry flags, splat, keywords, forwarded blocks, and `define_method`. A callee needs
BASSAN and its `LowerMap`, with or without standalone machine code. Keep the existing
send on a rejected site. At an accepted site the receiver or room guard can exit to
the original send before entry. Under a virtual parent that exit resumes the parent
at that send.

Start with 24 BASSAN instructions including terminators per callee, two inline children
on any active path, and at most `min(96, root BASSAN size, MAX_INSTS - root BASSAN size)`
added BASSAN instructions per body. Charge each clone separately, including repeated
sites and iterator templates. Also refuse further clones when the expanded KASSAN
would exceed 256 added instructions including snapshots and edges, or 2,048 added
snapshot entries. Charge before committing the splice. Guard the final sizes and
encodings before installation. These are initial limits for compile time and code
space, informed by ZJIT's separate callee and caller limits ([jit-survey.md 3.1.1
and 3.4.3](jit-survey.md)). Reject a target already on the ancestry path (direct or
mutual recursion). Revisit one repeated function per path only when a remaining
recursive call can run without deoptimizing on every recursive turn and counts
show a benefit. One level of recursion by itself gives no fixed fraction of calls removed.

1. Split site discovery from installation of cells and from discovery based on the
   running frame. Build the callee on demand with `jit_input`, `build::build`, its own
   `Code`, rebased global cache ids and `Jit::profile` (`jit/mod.rs:722–729,810–849`,
   `jit/build.rs:307–365`). Use current caches and an explicit guarded receiver
   class, or no `self` specialization. Discovery for a clone must not read
   `Vm::cur()` as though it were the callee, prime an ivar cache with the caller's
   receiver, or take the running frame's block or OSR seeds. Start with the
   per-function profile. Disable builder loop guard hoisting for clones until it
   carries the full frame state. A merged profile is a hint, never a guard.
2. Keep a frame descriptor per clone, with the parent, original function,
   method owner and original name, lexical `cref`, frame layout, call pc and
   return destination. Identity is the clone path, not a raw pc or a function id.
   Remap SSA ids, block ids, edge arguments, argument pools, snapshots and side
   tables. Make each op origin `(frame, lowered inst)` so a fallback finds its
   own `LowerMap`, `Code`, cache and source line. Use a separate slot namespace:
   a child's base is the parent's base plus the parent's `Code::frame`. SSA homes
   use `base + local_slot` relative to the physical root. Extend the TOSSAN frame
   bound to the largest such window; preserve `NO_REG` for values allowed to lack
   a home. Sibling windows can overlap across disjoint lifetimes. Use the actual
   window size including any hidden outer environment, and reserve scratch outside
   a live window. Represent initial nils and the incoming environment as
   explicit values until a home is needed. Any lowered slot read must have
   its home initialized, even when no frame record exists. Scope `self`,
   the implicit environment, `self_heap`, and
   `RecvGuard::SelfClass` to the clone whose receiver is proved. Today these
   assumptions and the instruction map are body-wide (`jit/kassan.rs:208–235`,
   `jit/lower.rs:957–1009`).
3. Before entering, emit a patch point, receiver and stack guards with the caller's
   pre-send state. Then jump with the evaluated receiver and arguments as entry
   parameters. Copy the normal edges and their block parameters. Callee returns
   jump with the value to the caller's continuation parameter (the original call
   result); only a return from frame 0 returns to native code. The verifier should
   check the logical chain on each edge, including entry and return transitions.
   For protected code, keep its original interpreter handler table and take a
   terminal exit before a `Try` op, with values live on both successors. Never
   splice a handler as a normal edge. A protected send that is itself the root's
   `Try` terminator can stay on today's interpreter path.
4. Capture interpreter liveness before cutting edges or running DCE. For a
   suspended parent collect the values after the send or yield that its normal
   continuation **or handler** can read, and omit the pending result until the
   child returns. Preserve any old value needed on the exceptional path.
   Also capture the VM's implicit reads (`self`, lexical and outer environments,
   and block inputs) even when SSA liveness has no use. The top frame uses
   pre-op liveness. Carry all the entries as snapshot operands through SSA
   renaming and the representation pass. Resume only at real bytecode pcs.
   Keep the same-block, no-intervening-effect rule for a guard and its snapshot.
5. Splice before fold/types/redef/DCE/repr. Collect dependencies from successful
   clones before those passes, including a replaced send whose `Call` no longer
   exists. Rerun CFG/liveness and verify before and after the passes; keep the
   backend verification. Check the frame chain, function/pc pairs, coverage and
   uniqueness of `(frame, slot)`, home bounds, and that reconstruction operands
   dominate the snapshot. Expose every entry and continuation through KASSAN
   edges. `GARUBY_JIT_OPT=0` skips inlining along with the other passes. Add an
   inlining-only switch for comparisons with the other passes still enabled.

## 3. Frames, exits and the running VM

**During the clone.** Keep `rbx` / `r13` on the physical frame. Entering or finishing
a logical child writes no control record or frame serial. Permit operations whose
fast lowering is proven free of allocation, Ruby calls, suspends and frame reads.
Use the existing heap layouts from jit.md 5.14, with a pre-op exit in place of a
generic slow helper. In particular `FloatOrInterp`, `Attr` and the heap fast paths
can have fallbacks even when a successful hit does no allocation (and some hits
write the heap). Lower each failure before its write and take a terminal exit.
Initially allow only opcodes audited this way. Any other helper or real call in a
clone exits **before** the op. The exit helper, and explicitly audited leaf helpers
such as a receiver class check, are the only calls in such a region. This keeps
helpers that read frames on ordinary interpreter paths. It also avoids installing
`COMPACT` records for children that have no native return address.

**Room.** Before entering a logical child, check its real frame count, including
the physical prefix, and the end of its register window. Use the existing small
frame room guarantee with the logical depth added to the physical `r13` index,
or check the actual initialized register length and the same limits as the
ordinary entry path. Wire bodies with inline children into the room-aware entry
path even if they have no remaining `Call`. A guard misses *before* the push it
represents, so the ordinary op decides whether to grow registers or raise
`SystemStackError` (`jit/rt.rs:110–125`, `vm.rs:506–520,998–1002,1026–1035,2387–2415`).
Keep every logical frame in the 10,000-frame accounting. A removed native call
also removes native stack use, so a native-stack-limited fiber can reach a
different depth. The required gate is a bounded, rescuable error with correct
frames and cleanup. Match the existing logical push boundary in modes that hit
the frame limit; do not require CRuby's numerical recursion limit. Keep the native
spill-size limit for callable bodies and retain the normal native-floor checks
on entry into Rust or an interpreter run.

**Exit descriptor and slow path.** Keep a chain per snapshot, or intern identical
chains. It names the physical root, each active child, the post-call pc of
each suspended parent and the pre-op pc of the active frame. A return
destination belongs to the parent and becomes an absolute `ec.regs` index.
Lower register sources and destinations to offsets from the physical root so
the backend can keep the existing stub and saved-place encoding. Keep the
frame chain and exit reason in the VM metadata alongside the moves.

1. The stub saves machine operands and calls the exit helper with the physical
   frame pointer as today. `jit_sync` recovers the native prefix, including a
   compact physical entry. Save the index and flags of that entry separately.
   Check the chain's room invariant. Gather **all** word sources before any
   register writes, including sources already in homes that another move may
   overwrite. This phase must not collect.
2. Initialize the new windows (including unused slots and env slots) to
   valid Ruby words, restore the gathered words, and set each ancestor's
   `pc = call_pc + 1` and the last frame's pc to its next op. Push ordinary
   `Frame`s from outside to inside. A method gets its own fresh serial and
   `IS_HOME`. A block gets its lexical home and dynamic handles as in section 4.
   These children have real `dst`s and neither `ENTRY` nor `NATIVE`. Preserve the
   physical root's existing flags and destination. Initialize any skipped nil
   literals and every slot exposed by `sp`. Do not scan old registers from a
   deeper, already returned activation.
3. Set `sp` to the end of the innermost installed window. Before the first box
   allocation, put every tagged value in the traced slots or blocks. Box each
   double once per value across the chain, copying a shared box from its
   current rooted destination after any collection. Only raw doubles and
   integer metadata can survive outside roots across allocation. This is the
   direct-pointer rule of [heap2.md 5.1](heap2.md) and [gc.md](gc.md).
   The collector walks `regs[..sp]`, temporary roots and block fields
   (`vm.rs:622–631`). Never pass a heap pointer, slice, or derived element address
   across a collecting helper, a Ruby call or a fiber switch. Re-read roots
   after any such call. Machine code and descriptors contain stable ids,
   offsets and immediates; heap constants use the existing rooted lookup.
4. With an interpreter entry, return `CONT` with the chain on top.
   The interpreter reloads from the innermost frame and `leave` writes into
   each parent's `dst` in turn. With a native entry, clear `NATIVE` on the
   **physical entry**, keep its `ENTRY`, and run the interpreter from the
   innermost frame to that boundary. Return the physical entry's value or
   `EXC` to its native caller. Factor that finish path out of `jit_leave`;
   calling it as though the innermost frame were the physical entry would
   return the wrong value. Gate the nested run's native-stack check at the
   physical boundary, including cleanup/unwind of the entire reconstructed
   suffix on failure (today `Vm::run` at `vm.rs:4006–4019` pops one frame).
   Preserve `sp`, `jit_limit`, block ownership and frame length on every return.

For example, if A sends at pc 10 and B sends at pc 20, a failure before C's
op 3 installs pcs 11, 21 and 3. C's result goes to B's destination for
op 20 and B's result goes to A's destination for op 10. A raise from C sees
the send at pc 20 when unwinding B, and the send at pc 10 when unwinding A.

**Exceptions and inspection.** A guard exit resumes before the failing op. An
unsupported raise, send, `binding`, `caller` / `caller_locations` or
`block_given?` runs after reconstruction, with its true receiver, lexical
scope and block context. `unwind` searches the original `pc - 1` handlers and
captures the stack before popping frames (`vm.rs:4322–4425`). Preserve owner
and method name, and each suspended caller's source line. `Binding` takes its
locals from the heap environment of the right frame (`vm.rs:2177–2206`);
`block_given?` observes the method's block, including from a block's lexical
context, and may itself be redefined (`vm.rs:2159–2161,5284–5294`).
If it is later folded, guard lookup of the original builtin in addition to
proving block presence. Root code still uses the existing `EXIT_EXC` path.
Any future helper that returns to a clone must synchronize and root the entire
logical chain before the call, preserve the post-op result or error, and exit
to exception dispatch on error. Replaying that helper's op could repeat effects.

**Patching and OSR.** Register `(installed body, receiver class, sent name)`
for each embedded lookup (also the builtin identity at iterator sites),
plus cloned operator and attr dependencies. Alias lookup keys use the sent
name, while the frame keeps the method's original identity. A redefinition,
remove/undef, visibility or ancestor change, or recycling of a guarded
singleton class must hit these dependencies. Keep a patch point before the
dispatch assumption and at later uses of world assumptions after any
effect that could invalidate them. A callee already entered continues its
original function after deopt. Patching at its head may replay the *send*
only before that call was entered. Patching inside it resumes *inside* it.
Conservatively keep the new patch points through O1 until redundancy is
proved on all paths. Use the existing native cell when a site is left as
a call. Callee code retirement alone need not invalidate a clone of its BASSAN.
An outer OSR body can later inline sends on its explicit CFG. An inlined loop
never gets an installed OSR entry into the middle of a clone. An eventual
interpreter resume may reach the callee's own standalone `LoopHead`; the
skip-once rule is keyed by the outer exit and function, not by pc equality
with an inner frame. Keep ordinary loop `Leave` distinct from a side exit.

**Retiering.** Record exits by installed entry, clone path (parent origin
and target at each edge), failing function/pc and reason. Learn using the
innermost original `Code`, base and global profile/cache ids. Keep profiles
with the original function, but suppress a failing clone at its call path.
At the existing per-exit budget (default 100; retries use larger budgets;
0 disables exit-driven retirement), use new feedback when an assumption
can be improved. Otherwise suppress that inline edge and rebuild the
owning method or OSR body using the normal
retirement path, within `MAX_BODIES`. Give repeated mandatory exits their own
counter so a hot boundary can suppress the clone without looking like a type
miss. Use a smaller test limit to verify recompilation. Give stress and
real failures distinct exit reasons even when they share a snapshot. Skip
learning and blacklisting for stress exits. Count class, room, world,
mandatory and speculative exits separately. A repeated site miss should end
with the ordinary call, preserving other profitable sites. Keep any existing
standalone callee body and keep metadata for suspended activations.

## 4. Blocks and iterators

**Ruby `yield`.** Recognize a `SiteBlock::Literal(func, env)` at an otherwise eligible
send. Extend cache eligibility for this arm without using the no-block native
call flag as proof. Begin with a plain `InvokeBlock` and the
`enter_block_fast` subset of argument binding, excluding implicit
destructuring, splat, keywords, lambda, Proc/Symbol forwarding and block
parameters. Preserve missing-nil and extra-argument rules if that arity is
admitted. Clone the block in the yielder's CFG with block `self` and the capture
from the **lexical sender**, and parameters from the yield; the block's
return joins the yielder's result. An unknown block identity or unsupported
yield uses the existing path. The compiled identity is the literal's
function and creation site. The environment is a run-time value. This step
can admit a yielder's ordinary loop by cloning its back edges and parameters
with the same frame chain. Give any failed specialization inside the loop an
original bytecode pc. Keep standalone OSR entry and loop guard hoisting off
inside the clone.

For replay, one literal recipe belongs to the receiving call, even if it
yields many times. Build the `BlockRef` as `call_site` would
(`vm.rs:162–181,3793–3838`), with the lexical sender's `self`, environment,
`cref`, method, home and outer block, and a fresh handle whose `brk` is itself.
Install it once, when reconstructing the receiver of the block, with
`blk = handle` and `PUSHED` on that receiving Ruby frame. An active block
record has `own = handle`, `blk = br.outer`, `home = br.home`, and the block
function and original method/cref. Set its hidden `Code::nregs` env slot as
`enter_block_fast` does (`vm.rs:3408–3437`). Its base is after the dynamic
yielder's window, which can differ from its lexical parent's window.
Make serials and handles outside-in before a frame reader can observe them.
Take an exit before any operation that may publish the block or its home.
Reuse the existing heap environment with `OuterEnv`, `GetLocal` and
`SetLocal` (including parent links). Writes remain visible to other closures
and to bindings. Scalar replacement of nonescaping environments is O10 and
requires identity-preserving exit recipes ([jit-survey.md 3.4.5](jit-survey.md)).

`next v` is already a block return (`compile.rs:2252–2278`). `break v`
leaves the call receiving the literal, feeding *that send's result*.
Non-local `return v` leaves the method owning the lexical home, potentially
outside the compiled unit. Start by exiting before `Break` and
`NonlocalReturn` so `resolve_break` and `unwind` do the jump, run ensures,
and diagnose dead targets as `LocalJumpError`
(`vm.rs:3768–3784,4387–4425,4815–4821`). Treat `redo` through its original
block control flow or decline the clone. An exit after an earlier captured
store resumes after that store.

**Keep the Rust iterator entry points.** `Array#each` and `Array#map`
(`array.rs:273–318`) and `Integer#times` (`builtins.rs:1310–1330`) are Rust
builtins. They use `block_call` / `block_yield` when a body is available
(`jit/rt.rs:183–278`). Replacing the public methods with Ruby loops was
tried (jit.md 5.13). In that one-run comparison blocks.rb took 4,618.1M
versus 2,692.9M instructions and Optcarrot took 30,197.0M versus 29,563.7M.
The shared `yield` was often polymorphic, and the loop's sends were expensive.
Ruby source also exposes the loop's `+`, `<`, `size`, `[]` and `<<` to
redefinition. A private Ruby iterator with internal primitives could share
the method inliner, but needs new primitive/compiler semantics and a frame
policy for the hidden method. Keeping only a direct Rust-to-block call is
the current fallback, with one call and block setup per turn.

Use small KASSAN loop templates selected by a guarded lookup of the actual
builtin and a literal block. Try Fixnum `times` first, exact-Array `each`
next, then `map` with a rooted output. Build on the same block splice and
use VM primitives for count/length/element/append. `times` tests the signed
limit (zero turns for negatives); unsupported counts use the builtin.
`each` / `map` reload length and element at the current index at the start
of every turn. The block can mutate the receiver; it is never a cached slice
or a fixed trip count. `each` and `times` normally return the receiver.
`map` appends the value of a completed yield, including `next`, in
order. It returns the accumulated Array. No-block, unsupported receiver
or block cases use existing dispatch and Enumerator behavior.

**An iterator exit is a continuation.** Add a loop cursor to the Rust
iterator used by both the existing entry and the exit driver. Record the
receiver, literal handle, current index, optional rooted output, method
identity, and one of three phases: before selecting/yielding the current
element, inside its block, or with its result ready to commit. After the
append/step, the next snapshot belongs to the next turn. Before the initial
send's guard succeeds, use the original send. Once the iterator is entered,
never replay the send or look it up again. At deopt make the builtin's
`BUILTIN` frame (the builtin method name and the send's line, no Ruby code)
and any logical block frames. Keep the builtin's args and `sp` as for
`invoke` (`vm.rs:3187–3214`). Run an already-started block to one
interpreter `ENTRY` at the block boundary, then give its result to the
cursor; resume later turns in Rust. Otherwise start from the saved phase,
using the existing yield path for later iterations. Initially expand only
sends in the physical frame and keep nested iterator sends ordinary.
A failure to reserve room for another yield exits at the cursor before
that yield and lets the normal
block entry raise if necessary. Check both builtin and block depth, and
use a conservative native-floor check before virtual block entry, falling
back at the cursor near the native limit.

The driver uses the same iterator-frame cleanup and `after_block_call`
as the send (`vm.rs:3841–3844,3939–3946`). On success or a matching
`break`, pop the builtin and feed the value to the Ruby sender's
continuation. Before popping, capture any new error's backtrace with the
builtin visible. Propagate other jumps and exceptions to the sender,
starting at its post-send pc. For a native root the interpreter unwind
then stops at the physical `ENTRY`; for an interpreter root report the
error to its existing dispatch. Never let `run` interpret the builtin
frame or let `unwind` walk it as a Ruby `Code`.

For `map`, allocate the output once, before the first block, via an
allocation-only helper. Sync the physical prefix and spill and root
the caller's live words, receiver and captures. Temporarily expose the
builtin frame and its args during allocation. Root the output before
popping that temporary frame and restoring the root prefix. Reload values
from their homes. Any patch after this helper resumes at the iterator's
saved cursor with its existing output. Use a bounded initial capacity
(for example `min(initial length, 64)`), a guarded no-growth append and
the after-yield continuation for a grow. Keep the yielded value rooted
there until it is appended. The cold driver roots the partial output
and current result across a block, a grow or a suspend, and re-reads
both. Keep auxiliary cursor roots in traced slots for their whole
lifetime, including when the interpreter changes `sp` (use `Ctx::roots`
before entering it if the slots would fall outside the prefix).

## 5. Merge steps and gates

Run the affected existing tests and the checks below for each merge.
Use warning-free release build and `cargo test`, and compare the Ruby
semantics with CRuby master (`~/ruby/install/master/bin/ruby`) and garuby
without inlining. At the end run rubyharness with and without GC stress
and compare the PASS sets. For JIT paths use thresholds 1, 3 and 30,
`GARUBY_JIT_OPT=0`, `GARUBY_NO_OPT=1`, exit stress, GC stress (verify
collections in stats), and combined exit / GC stress with fresh ranges or
poison. Use `tools/jitfuzz` for differential coverage. For a targeted
test, assert in the dump or stats that the relevant site was cloned,
patched, reconstructed or suppressed; matching stdout from a fallback
alone does not exercise that path.

| Merge | Gate | Instruction model, before measurements |
|---|---|---|
| 1. Exit metadata | Send single-frame exits through the new representation, with identical restores, same physical `CONT` / native finish and same counts. Check aliasing moves and `jit_float_exit` with boxing under GC. | The metadata adds 0 instructions to the existing fast path if stubs and guards keep their shape. Check bytes and exit cost separately. |
| 2. Small method clones | Admit leaf arithmetic and branches, plus nested chains of eligible sends. Force an exit two clones deep from an interpreted and a natively called root. Check arguments, branches, multiple returns, caller result slots and root room. Verify side exits and no frame stores on the hit path. | Removing one compact call removes at least its one record store, call and return (3 instructions before replacement costs), plus candidate stack adjustment, nil fills and `EXC` check. Count the new guard and copies from the dump; a net 8 instructions at 1M hits is 8M. |
| 3. Slow boundaries, OSR and retiering | Exit before an opaque op or `Try`, patch from inside a helper in the physical root, exercise the outer OSR route, and suppress a failing clone without retiring its standalone function. | If a success saves `S` instructions and a miss adds `E` over the original, the break-even miss fraction is `S / (S + E)`. With illustrative `S=8`, `E=120`, that is 6.25%; count exits by cause before tuning. |
| 4. Ruby yields | Direct literal only. Exercise both block exits and yielder exits, crossing the lexical and dynamic parents. Validate non-local jumps via interpreter reconstruction and a captured write followed by forced exit. | jit.md 5.10 puts the known block's old yield sequence at about 35 instructions on yield.rb. If 10M turns use an eligible site, removal of that sequence has a 350M gross budget before new guards, data moves and exits. |
| 5. `times`, then `each`, then `map` | Each can merge alone. Force an exit at each implemented phase on a turn after turn zero. Exercise array growth/shrink, `map` append after a resumed block, GC during boxing/output creation, and jumps and errors through the builtin frame. | jit.md 5.13 measured 129 instructions per builtin-to-block call including the block, so use it as a ceiling, not a savings claim. If one direct site saves 20 per turn, 2M eligible Array#each turns in blocks.rb would save 40M before exit costs (another 2M turns came from `inject` and need their own eligibility). For Optcarrot's reported 0.12M `times` turns, the same assumption gives 2.4M before exits. Count `map` output growth and allocation separately. |

Costs and speedups for O6 are unmeasured. For each step compare inlining
on/off with otherwise identical release builds and identical workload
and compilation settings. Check emitted calls, patches, frame stores,
installed bytes, compile time, hit/exit counts and instruction deltas.
Use the affected leaf microbench, yield.rb, blocks.rb and Optcarrot as
eligible. Use fib, tak and a loop with no eligible send as controls
while recursion is disabled. Record repeated per-benchmark results and
spread on the leased benchmark machine for timing. Watch for a win that
only moved the workload to another entry/compilation path.

### Semantic cases to cover

* Nested caller survives a callee guard failure with its own live tagged
  values and pending destination. Test registers moved in a cycle, an
  aliased double in several slots/frames, uninitialized holes, and a
  heap value used only by a suspended caller's handler. Force a GC
  during the first box; check identity and value after the next box.
* Normal return, side exit, raise, no handler, inner/outer rescue and
  ensure, precise `caller_locations` and exception locations, `binding`
  with `eval` of captured locals, `block_given?` with and without a
  lexical block and after redefining the predicate. Check frames across
  an alias and when the call hit a fallback with visibility or missing lookup.
* Callee/operator/attr or iterator redefinition, alias retarget, remove,
  undef, visibility, prepend/include and singleton-class changes. Mutate
  the world after compilation, before another send, including from a
  suspended fiber. An already entered call can finish its original body;
  a later lookup must see the new entry. Use `jit_alias_redef`,
  `jit_calls`, `jit_heap_*` and `jit_osr` as starting points.
* Exact and unsupported method/block arities, missing/extra yield args,
  Proc/symbol/lambda fallback, lexical `self` and captured-variable
  sharing, two yields of one literal, `next`, `break` with a result,
  non-local return through ensure and an escaped Proc with a dead
  target. Test nil, zero/negative counts, Bignum fallback,
  each/map under receiver mutation, Enumerator fallback and a fiber
  suspend in a resumed block while another fiber collects. Extend
  `jit_yield`, `jit_builtin_block` and `jit_heap_env`.
* Low register room, exactly one frame left, mixed native/virtual depth
  and a fiber native-stack boundary. Check error class, handler and stack
  cleanup, then successfully call again in the same context. Stress exits
  at both pre-send and deep pcs. Ordinary loop completion, forced
  exits and patch exits must have their intended counters.

## 6. Alternatives

* Push a full or compact physical child on every inline entry. This adds
  traffic to the leaf cases and inherits a return convention that
  expects a native caller. The descriptor remains useful for calls
  that actually execute a native call. Cold reconstruction uses the
  ordinary interpreter return convention.
* Resume machine code after a VM-observing helper in the first version.
  This requires synchronization of the whole logical stack on every
  such call, value reloads, invalidation checks and a distinct
  post-effect exception continuation. Terminal exits cover those
  semantics with one path and provide counts for deciding which helpers
  merit that machinery.
* Splice the standalone callee's emitted code or turn its OSR entries
  into entrances to a clone. This hides edges from SSA and couples
  validity to the other body's frame, profile and lifetime.
* Replay the send on an inner failure, immediately translate block jumps
  into direct branches, or scalar-replace captures in the first pass.
  Effects before the exit, ensures, jump targets and shared environment
  identity all need their own reconstruction. The regular interpreter
  already implements those semantics.

Checked by reading the source at `ef740f8` and the cited design records.
O6's implementation, runtime semantics and performance remain to be checked.

## 7. Merges 1–3 as built (jit-inline, 2026-12-23)

**Files.**  `jit/inline.rs`: the splice, on KASSAN alone.  `jit/clone.rs` (a submodule of
`vm`): which sends, the inline caches of a callee, the frames an exit pushes, `Finish`, giving
a clone up.  `build.rs`: `Sites::clone` builds a function to be spliced.  `kassan.rs`:
`Snap::frames`, `After`, the new instructions.  `GARUBY_JIT_INLINE=0` turns it off (so does
`GARUBY_JIT_OPT=0`); `--jit-dump=kassan` has the function a third time, "inlined into", with the
clones as a tree and the frames of each snapshot; `GARUBY_JIT_STATS` has the sends inlined, the
exits before one and inside, the callees finished, and why the others were not (`=2`: by callee,
and the ops that finished most).

**What was counted first** (calls of Ruby methods of required parameters, by site, in the
interpreter):

| bench | such calls | in a small callee without a loop or a handler |
|---|---|---|
| Optcarrot, 180 frames | 68,815,021 | `wait_one_clock` 13.2M, `render_pixel` 11.0M (55 ops, too large), `update_address_line` 7.1M, `evaluate_sprites_*` 12.1M, `open_*` 7.2M, `fetch` 3.5M, `fetch_*` 5.7M, others: most of the rest |
| nbody | 200,005 (and 49.0M `attr_*`, in line already) | none that is hot |
| alloc_small | 2,001 | none |
| blocks | 20,001 | none (blocks: section 4) |
| binary_trees | 6,313,311 | all recursive |

The hot callees read and write instance variables, Arrays and Fixnums; several have a branch
that is seldom taken with an op that must have a frame (`Fiber.yield if ...`: 0.04 % of the calls).
So two things were added to the plan: heap ops in a clone, and `Finish`.

**A clone** is built by `build` with the receiver's class for `self`'s.  An instruction that
would be `Interp` is instead

* `Heap { op, uses, state }`: the usual case of an instance variable read or write, `attr_*`,
  `a[i]`, `a[i] = v`, `a << x`, `size` / `length`, `!` of nil / true / false, the destructuring ops, by
  the code of jit.md 5.14, whose other path is the exit by `state`, before anything was stored; or
* `Bail { state }`: everything else.  A clone with one in its first block, or with no way to a
  `return` left, is not made.

Its own calls are spliced first, or there is no clone.  `cut` runs after the builder computed
liveness, so an entry of a snapshot is what the interpreter reads, also past a `Bail`.

**The splice** substitutes the arguments for the parameters, gives the other values the
registers their frame would have (`Kfunc::window`), and puts before the clone `guard_method`
(a patch point, with (class, name sent) in `Jit::deps`), `guard_class` (none for a receiver that is
`self` of a body or of a clone made for its class) and `guard_room`.  A constant argument decides
a branch on it; one of a class the clone's guards refuse stops the splice.  `Kfunc::after` has the
caller's registers that are live after the call.

**`Finish`** (not in the plan; section 6 put it off).  A `Bail` does not leave the body.
Machine code stores the registers of the clone's frames, and `Vm::jit_finish_clone` pushes the
frames, marks the outermost `ENTRY` and runs the interpreter until it returned; its value goes on
in the caller's machine code, an exception takes the path of a native call's.  To the caller it
is a call: live values are in their registers, effects end what the passes know.  So the caller
needs no snapshot, and what a rare branch costs is one callee, not the rest of the caller.
No value of a clone is alive after it, and there is no other GC point in a clone: `guard_class`
of a class that immediates have calls a helper that only looks.  A `Repr::Double` never goes
into a `Finish`.

**Exits.**  `ExitInfo::chain` names the frames (`Jit::chains`, each list once) with a mask of the
registers that no store reaches, which get nil (a double's too, until its Float is made).
`jit_exit` reads all words, pushes the frames, writes, boxes with `sp` at the innermost frame's
end, and leaves as before: `jit_leave` finishes a native frame up to the physical `ENTRY`.  An exit
without a chain does what it did.  One double may be in registers of two frames: one Float is made.

**`guard_room`** is one compare for the deepest clone of the tree; a second one that a first
dominates is removed (frame and limit are the same as long as the body runs).  An exit near the
limit is not counted against the clone.

**Limits.**  A callee of at most 48 BASSAN instructions, 480 for all clones of a body, the small
ones first (a clone saves about the same whatever its size), three deep.  Optcarrot `--jit` with
others (instructions, one version of the code): 48 / 480 13,182M, 30 / 480 13,228M, 40 / 300
13,214M, 48 / 300 13,217M, 48 / 700 13,207M, 64 / 480 13,288M, 64 / 1000 13,339M.  Since
docs/jit-opt.md 12 (one shape test for a clone and its caller) 56 / 800, which takes in `render_pixel` (55): a steady
frame of Optcarrot 48 / 480 32.16M, 56 / 480 31.76M, 56 / 800 30.81M, 64 / 1000 30.78M; the first 60 frames cost 4,711M,
4,716M, 4,785M, 4,797M.  A body whose
native frame gets larger than machine code may call (7 words) is made again without clones
(none in Optcarrot).

**Giving up.**  Exits in clones never count against the function compiled.  At the exit limit
(100, twice that for the next body): an exit before an inlined send marks the site (`SAW_OTHER`)
and the body is made again; one inside a clone makes it again with what the profile learned, and
the second time for the same callee without clones of it (a body made again because the profile
saw a new type counts half).  A `size` or an `a[i]` that left asks its helper in the next body: it
only reads.  A clone that has a `Finish` counts its
entries (`add_mem`, one instruction); once it was finished 100 times and more than once in 16
entries, the callee is not inlined any more.  Suppression is by function and by site, not by
clone path (section 3 wanted the path).

**Also**: `Integer#^` is an instruction (`Known::Xor`, jit-opt.md 10): `scroll_clock_x` has it on one of
34 calls.

**Numbers** (instructions:u on the development machine, min of 3):

| bench | `--jit` before (c69ed6a) | `--jit` after | |
|---|---|---|---|
| fib | 1,213,275,528 | 1,213,296,506 | +0.00 % |
| tak | 4,384,922,835 | 4,384,941,804 | +0.00 % |
| loop | 568,407,005 | 568,422,012 | +0.00 % |
| gcd | 783,131,536 | 783,155,149 | +0.00 % |
| Optcarrot (checksum 59662) | 13,167,929,858 | 12,290,452,272 | −6.66 % |
| nbody | 1,795,622,902 | 1,795,415,706 | −0.01 % |
| mandelbrot | 235,535,710 | 235,544,952 | +0.00 % |
| binary_trees | 801,331,149 | 801,479,179 | +0.02 % |
| alloc_small | 9,138,462,498 | 9,138,537,587 | +0.00 % |
| blocks | 1,405,555,469 | 1,405,570,904 | +0.00 % |
| yield | 751,152,820 | 751,264,435 | +0.01 % |
| inline_getter (new: getters, a predicate, a setter) | 896,159,986 | 493,578,584 | −44.9 % |
| inline_arith (new: two levels, Integer and Float) | 1,561,260,413 | 367,861,720 | −76.4 % |

Only Optcarrot of the eleven has a send that is inlined: 633, and 100 in their callees; its
clones left 463 times and were finished by the interpreter 19,144 times.  In the others no
send is, by what the compiler said of each: fib 2 and tak 4 "recursion"; gcd 1, mandelbrot 1 and
alloc_small 2 "a loop" in the callee; binary_trees 7 "recursion", 4 "Class#new", 1 "an op with no
form in line"; yield 2 of the last; loop, nbody and blocks have no such send (nbody's are
`attr_*`, blocks' take a block).

Without `--jit` every bench is within +0.00 %.  `p 1` is 17,284,706
(17,275,102), with `--jit` 17,969,339 (17,958,759).  Compilation was 4.4 % of Optcarrot's
instructions (2.7 % without inlining; perf, an earlier version of the branch), its machine code
898 KB (817 KB without, on 5e81651).

**Checked.**  tests/rb/jit_inline.rb (20 groups) gives CRuby master's output under 44 combinations of
switches (threshold 1 / 3 / 30 with `GARUBY_JIT_INLINE=0`, `GARUBY_NO_OPT=1`, `GARUBY_JIT_OPT=0`,
`GARUBY_JIT_HEAP=0`, exit stress 1 / 2 / 3 / 7, exit limits 0 and 2, GC stress); tests/run.rs
`jit_inline` checks by the statistics that sends were inlined two deep, left before and inside, were
finished, given up, and that an exit made Float objects.  It and eleven other programs also run
on a checking build with `GARUBY_GC_STRESS_CALLS=1`, with fresh ranges and with poison (216
runs).  jitfuzz: the new shape `small`, 5,021 programs in four runs, and 3,000 programs of the whole
generator, on two versions of the branch: two differences of a JIT mode, both on master too
(`*rest`, fixed there; docs/todo.md, seed 1300218).  Two reviews of 1c3de2b found nothing wrong.

Mutations (one line broken at a time), each found by the test (T) or by `small` (F): the caller's
registers not restored (T, F), another value for `self` (T, F), the caller's pc (T, F), the register
of the result (T, F), nil not written (F), no receiver guard (T), no patch point (T), the
callee's own dependencies dropped (T, F), no room check (T, only with exit stress), the method's
name (T, F), its constant scope (T), `sp` while a Float is made (T, only with GC stress), a double's
register not nil until then (T, only with GC stress and fresh ranges, as nil not written), the pc of a `Finish` (T, F), `ENTRY` on
the wrong frame (T, F), no dependency on `!` (T), no shape compare for `attr_*` (T, F), the inner
frame's result register (F, and the verifier for most).  Leaving out the store of `self` changes no
output because `kassan::verify` refuses the function ("has a frame without self") and it stays
interpreted.  Reading the operands for the profile at the caller's base was not found: it
changes only what the next body guesses.

What the mutations showed: `!` in line had never run (it was compared with the wrong
owner), and the tests of `self`, `sp` and the nil registers did not reach what they were for.

**Not done**: constants in a clone (`GetConstant` is a `Bail`), `>>`, Float ops that saw what is no
flonum, optional parameters, `Class#new`, a call left in a clone, recursion, sends in a `begin`, blocks
(section 4).  Time was not measured (sp4: lead).

## 8. Merge 4 as built: methods that yield (jit-inline2, 2026-12-24)

**What was counted first** (block frames entered in the interpreter, by the block and by who
yields):

| bench | block calls | of these in reach of merges 4 and 5 |
|---|---|---|
| yield | 10,000,000 | all: a small method with a loop, given a literal (merge 4) |
| blocks | 8,220,100 | `Array#each` 2.0M, `Array#map` 2.0M, `Integer#times` 0.2M (merge 5).  `inject` (Ruby, `*args`): 2.0M of its own `each` block and 2.0M `yield`s in that block, which stay calls |
| Optcarrot, 180 frames | 6,682,800 | about 0.4M (`add_mappings`, `poke_2007`, `pack`), nearly all while it starts.  4.5M are `(a..b).map` when it loads (Ruby's `map` over `Range#each`, a block that yields); 1.72M are `0.step(248, 8)` in `main_loop`, whose blocks have 86 and 108 ops and calls that need frames |
| nbody, mandelbrot, binary_trees, alloc_small, fib, tak, loop, gcd | 0 | |

So merge 4 can change yield, merge 5 blocks, and neither Optcarrot.

**The calls.**  A send with a literal block of a method of required parameters is a `Call` with
`BlockUse::Given` (the environment is the last of its `uses`).  It is there only to be inlined:
one that is left is an `Interp` again (`inline::drop_block_calls`), as it was before.  The clone
of the method has two parameters more, the block's `self` and environment, which the splice
gives it from the caller.  In it a `yield` whose arguments `enter_block_fast` would take is a `Call`
with `BlockUse::Yield`, and the block's clone is spliced there; if it cannot be, there is no
clone of the method.  No guard is needed for the block.  Unlike other callees, such a method may
have loops.  `outer_env` is the environment parameter; `block_given?` is a constant under the
patch point of its name; `get_local` / `set_local` are heap ops that never leave.

**The frames** (`FrameKind`).  `Given`: `jit_push_chain` makes the `BlockRef` as `call_site`
does, from the caller's frame and the register the send reads the environment from, so every
snapshot under such a frame stores that register, also when the caller is done with it.
`Block`: the block of the frame under it, as `enter_block_fast` pushes it; `self` and the
environment come from the `BlockRef`.  `jit_exit` writes the registers before it makes the frames.

`break`, `return`, `throw`, `proc`, `binding`, a call that is not inlined: a `Bail`, so the interpreter
finishes the whole method that was given the block (`Finish`), which is `ENTRY`.  `redo` and
`next` are edges.

The `BlockRef` is made before an exit makes a double's Float; its `self` is never one, because the
receiver's class guard reads the word (the verifier checks it).

**Constants** in a block's clone are looked for in the scope of the function that the literal is in,
not of the method that yields: under a `guard_cref` of the frame compiled if that is the function
(docs/jit-opt.md 11), without one in a clone of it, whose frame has the scope of the call's method
(`clone.rs`, `Lexical`).

**Not inlined**: a send in a `begin`, `&b`, a block with a loop or a handler, blocks that
spread an Array.

## 9. Merge 5 as built: `times`, `each`, `map` (jit-inline2, 2026-12-24)

`Integer#times`, `Array#each` and `Array#map` of a literal block, when the site's cache held the
builtin for a Fixnum or an object of class Array exactly.  The receiver of `times` is guarded to
be a Fixnum also when it is `self`: the body assumes `self`'s class, and a Bignum is of class
Integer too.  Only in the function compiled, not in
a clone.  `inline::iterator` makes the KASSAN that a method doing the same would have
(`BlockUse::Iter`): a loop with a `yield`, spliced as section 8's.

    entry:   [out = iter_new recv]
    turn(i): iter_more recv, i  (times: fixnum_lt i, recv) ? body : done
    body:    x = iter_elem recv, i; v = <the block>(x); [iter_push out, v]; turn(iter_next i)
    done:    recv, or out

The length and the element are read at every turn.  None of these ops leaves, so the only exits
are the block's own, and a turn has two phases less than section 4 planned: before the block
and after it there is nothing to go back to.  `iter_new` may collect; it has room for the
elements there are, up to 64.

**An exit** makes a `BUILTIN` frame (`FrameKind::Iter`: the receiver, the turn, the Array of
`map`) and the block's over it.  `Vm::jit_iterate` runs the block's frame to its end, does the
turns that are left as the builtin does (`block_yield`), and drops the frame and the block; its
value goes to the send's register and the caller goes on after the send (`jit_leave_chain`).  A
`Finish` in the block does the same and goes on in machine code.  So an exit costs the rest of
one iterator, at the speed it had before.

**Giving up** is by the block's function, as section 7 has it for callees.  `inject`'s block is
given up this way: it always yields.

**What is written twice, and why it stays.**

* The environment register of the frame that made the block (`splice`, `BlockUse::Given` and
  `Iter`).  The caller may be done with it after the send, so its own liveness does not store it,
  and the `BlockRef` of an exit is made from the register.  Without it `kassan::verify` refuses the
  function, which then stays interpreted: no output changes, so no program shows it.
* The hidden environment slot of the block's frame (`jit_push_chain`).  `outer_env` has run and
  its register is in the snapshot, so most blocks never read the slot again.  `binding` in a block
  with no variables of its own does (`Vm::frame_binding`; both tests).
* `sp` after the block's turn (`jit_iterate`).  `block_yield` and `run` set their own.  Only
  `invoke_block`, taken when the block has no body that may be called, reads it before that, and
  only a checking build collects there.

## 10. Numbers and checks of merges 4 and 5

Instructions:u on the development machine, min of 3, `--jit`; before is master 92ad734:

| bench | before | after | |
|---|---|---|---|
| fib | 1,212,907,296 | 1,212,901,950 | -0.00 % |
| tak | 4,384,528,104 | 4,384,531,719 | +0.00 % |
| loop | 568,028,511 | 568,023,267 | -0.00 % |
| gcd | 782,747,025 | 782,737,834 | -0.00 % |
| optcarrot | 9,803,552,394 | 9,825,878,704 | +0.23 % |
| nbody | 1,702,716,980 | 1,702,738,013 | +0.00 % |
| mandelbrot | 235,191,707 | 235,167,354 | -0.01 % |
| binary_trees | 635,875,033 | 635,877,862 | +0.00 % |
| alloc_small | 9,142,430,856 | 9,142,411,994 | -0.00 % |
| blocks | 1,405,168,868 | 706,560,719 | -49.72 % |
| yield | 750,847,920 | 305,261,130 | -59.34 % |
| inline_getter | 493,033,397 | 493,078,845 | +0.01 % |
| inline_arith | 367,431,502 | 367,506,341 | +0.02 % |

Without `--jit` every bench is within 0.01 %.  Of the iterators alone (one-line programs, 2M turns,
on an earlier version of the branch): `each` 189 to 32 instructions a turn, `map` 223 to 48, `times` 251 to 38 (with
the loop around), `inject` 258 as before.  What is left of blocks is mostly `inject`.

Optcarrot has none of these blocks where it is hot: the machine code is the same 756,080 bytes, and
the difference is there after 60 frames already.  Between frames 180 and 600 a frame costs the same
within the spread (4 runs).  With `GARUBY_JIT_INLINE=0` there was no difference, so it is taken for
time in the inliner; which function was not found.

**Checked.**  tests/rb/jit_inline_block.rb, jit_inline_iter.rb, jit_inline_const.rb and
jit_inline_match.rb give CRuby master's output under 44 combinations of switches with
`GARUBY_JIT_CHECK=1`; the first two, with seven others, also under 21 combinations each of thresholds, GC stress, fresh ranges, poison
and `GARUBY_GC_STRESS_CALLS=1`.  jitfuzz: the new shape `iterate` (blocks given to methods and
iterators), 3,150 programs in four runs, and 2,000 of the whole generator: no difference of a JIT
mode.  Two reviews: one error, `times` of a `self` that is a Bignum.  Merging with the constants of
jit-opt.md 11 would have made another (the scope above); its reproduction came first.

Mutations, 22 of one line each: 13 were found by the two new tests or the fuzzer at once, one by
`jit_inline.rb` and one by `kassan::verify`.  Tests were added for two (`self` and the environment of
a block's frame).  The verifier now checks two more (that `guard_room` is for as many frames as an exit
makes; that a block's `self` is no double, where the test it replaced was not needed).  A left out
entry of a block's frame is found by the tests.  `times` of a `self` that may be a Bignum is stopped by a second
check, and `sp` after a turn (above) shows only in a checking build, by reading: no run did.
