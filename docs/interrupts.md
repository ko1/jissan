# garuby: interrupts (signals, `trap`, Ctrl-C)

int-1, 2026-12-24.  As built.  Machine code's loops use (a) of section 3; (c2) is the tag `unmerged/int1-jump`, not built.

## 1. The idea

The usual path tests nothing it does not test today.  A signal **arms** the VM: it makes tests
that are there anyway fail.  Whoever fails one goes the slow way, finds the interrupt pending,
**disarms**, runs the handlers and goes on (`Vm::check_ints`, signals.rs).

**Where a handler may run is part of the semantics.**  CRuby looks for signals at branches (`jump`, `branchif` and the
like, forwards too) and at returns (`leave`), and inside the builtins that wait.  So a handler never comes between
the reads of an expression that has no call and no branch and its store: `$n += 1` loses no update, `$n == $m` reads two
values of one moment, and in `f($n)` the callee sees the `$n` that it was given.  The places here are chosen for that, and the first
version, which took signals at every slow `opt_*` op and before calls, was wrong (review: 45 to 78 of 200 updates lost).

| place | CRuby's | how it is reached at no cost | what is read and not yet stored there |
|---|---|---|---|
| `check_ints`, at the start of a loop's turn, before `redo` and `retry` | the `jump` back | an op of its own, where `code.rs drop_checks` finds a way round the loop without the next row | nothing: it is between two statements |
| a comparison with its branch in one op (`opt_lt_branch` ...) | the branch after it | the copy of "is the operator redefined" that only these ops read (`interrupt::OPS`) becomes all ones | the comparison's operands.  It compares what was read, as CRuby's, which compares and then looks |
| after a method returned that the interpreter called | `leave` | the frame size that `send_op` compares with (`interrupt::SMALL`) becomes 0; then the call runs in a `run` of its own (`run_pushed`) and the handlers when that returned.  Calls that are not simple, and those of `opt_*` ops (`call_site`), look at `pending` once the frame is pushed | what the caller's expression has read, as in CRuby (`$n + f()` may lose an update in both); the value returned (a root) |
| after a frame that Rust ran returned (`Vm::run`: a block, a method that `send`, `Array#min`, a string's `to_s` calls) | `leave` | `pending` is looked at when the frame is entered | the same |
| `check_ints` at the end of a `rescue` clause, and in Rust code that stopped an exception, a `throw` or a `break` (`catch`, `loop`, `Vm::taken`) | the clause's `leave`; `leave` | an op of its own; `pending` is looked at.  A recursion may return by nothing but exceptions.  While one is on its way no handler runs | the clause's value (a root) |
| after a turn of a builtin's loop that calls the block's machine code at once (`block_yield`), or that sends `&:name` | `leave`, `rb_vm_call0` | `pending` is looked at once a turn | the block's value (a root) |
| machine code: a loop | the `jump` back | section 3; it leaves for `check_ints` | nothing |
| machine code: a native call, room for a clone | `leave` | the limit in `cmp r13, [jit_limit]` becomes 0; the slow way is the interpreter's send, the third row | the same |
| in `Process.kill`, `sleep`, backquotes | the same | they look | their arguments |

Arithmetic does not look, also when it is slow; nor do sends of builtins.
So every way to run without end passes a check: a cycle in a program has a loop, a method that returns, or
a frame that Rust runs.  (Calls nested deeper and deeper end by themselves, at 10,000 frames.)  tests/run.rs `signals_end_recursions` has 41 ways
for a method to call itself; the first version missed 14 of them, the second 4 that return by exceptions and `send(:name)` to an object.

A Regexp match looks every 4,096 failures (docs/regexp.md 3): the matcher stops, the VM copies the text and
runs the handler, and the match goes on.

**Not checked**, and CRuby does see a signal there: inside one operation on
a very large Bignum (CRuby looks at them now and then).  Not checked in either: `sort` without a block,
`pack` and the like.  All of them end by themselves; until then the signal waits, and it is not lost.

**At the start** signals wait until the prelude is loaded (a few ms), and what a signal does by default is made without calling a
method: the program may have a `Hash#key` or an `Array#each` of its own.

## 2. Arrival, and nothing lost

* **One thread.**  The interpreter's thread takes the signals; the main thread, which waits for it, has
  them blocked.  So the C handler (signal_os.rs) runs between two instructions of the VM's own thread.
* **Its stack** is the thread's alternate stack (`SA_ONSTACK`; std makes one for each thread).  So it does not matter
  whose stack is in use, how full it is, or that a Fiber switch is half done: the handler reads no VM state,
  only stores into words that are always valid.
* **Order.**  The handler counts the signal, sets `pending`, arms.  The VM, to disarm, clears `pending`
  *first*, then puts every word back, then looks at `pending` again and arms if it is set.  A
  signal in between undoes some of that or has its own arming undone, and is seen by the last look.  The same
  look follows every store that the VM makes to an armed word otherwise (`set_jit_limit`, `set_ops`).
* **The limit of native calls** has two words: the true one, which only the VM writes, and the one machine code reads,
  which a signal makes 0.  (One word with a copy made by the handler lost the outer limit when a second signal came between two
  instructions of `set_jit_limit`: too large a limit lets machine code write past the registers.  Found by a model that puts up to
  three signals before every step of the code; it finds nothing now.)
* **Redefined, or only armed?**  `Vm::redefined` is the truth and no handler touches it.  `OPS` is a copy, made
  anew from the truth after every change of it and at every disarm; nothing is learnt or written back from it.  So a
  redefinition while a signal is pending goes to the truth, and disarming shows it.  Machine code reads neither:
  its typed ops have patch points (jit.md 5.8), told of real redefinitions only.  That is why a loop of nothing but `opt_*`
  ops needs a check of its own there.
* **While a handler runs** other signals wait, as in CRuby; per fiber, as CRuby's mask is per context.  (A fiber that a handler makes takes that over.)  They also wait while
  a part of the core library is loaded (ext.rb and the others, loaded at first use): the handler would see half of it.

## 3. Machine code: the ways weighed

| | on the usual path, a turn | how it is taken | cost elsewhere |
|---|---|---|---|
| (a) read a flag, branch | `cmp [mem], 0; jne` | side exit | none |
| (b) compare with the call limit | the same two instructions | side exit | a frame near the stacks' end would leave at every turn: no gain over (a) |
| (c1) a patch point (5-byte nop) in the loop | one nop | the nop becomes a jump to the exit | the code is written from the signal handler |
| (c2) the loop's own jump is retargeted | nothing | the displacement of every jump to the header is changed to the exit's stub | the same |
| (d) load from a page that arming makes unreadable | one load (two, if the page's address is not a 32-bit constant) | SIGSEGV; its handler must move the program counter to the exit | a SIGSEGV handler that tells this fault from a real one |
| (e) no check in short loops, or one in N turns | nothing, or a counter (two instructions: no gain) | | only loops of a constant count: how late a signal is would depend on the body |

Writing code from another thread was ruled out: the pages are not executable while they are written
(`CodeMem`), so the interpreter's thread would fault, and x86 asks for a serializing instruction on
the thread that runs the code.  From the handler on the same thread neither arises: the return from a signal
serializes, and the pages are executable again by then.

(c2) needs: every jump to a loop's header is a rel32 (a rel8 today when near); the stub reads the values from where the
header expects them; the list of such jumps can be read from the handler; and `busy` around everything that writes code.

## 4. After it: a side exit, always

The check in a loop is an instruction of KASSAN, `poll @state`, that is a guard: it has no effect, and when it is taken the
body is left for good, with the frame written back as any exit writes it.  The interpreter runs the
handler, at an op that may raise.  So **nothing in machine code goes on after a handler ran** but behind a call:
facts about shapes (jit-opt.md 12), doubles without a box, checks moved before the loop and inlined frames need no new rule.
A loop entered again is entered through OSR, which assumes nothing.  In a native call the slow path is the interpreter's
send, which has an effect for every pass already.

* **Between which statements**: section 1.  tests/rb/int_places.rb: in `ensure`, before a `rescue`, in `initialize`, in clones;
  int_updates.rb: 21 forms of an update or of two reads that a handler writes between.
* **A handler that raises.**  `check_ints` may raise, so in a `begin` it is a `Try` with an edge to the
  handler, and what only the `rescue` or `ensure` reads is live there.  In machine code the `Try` stays, with an op that
  does nothing, for that edge.
* **A builtin's loop** may rely on no Ruby code running between two calls of its block (`Vm::block_call`: the class of the
  block's `self` is compared once).  A handler is such code, so `block_yield` finds what it holds again after one.
* **An inlined iterator** is left between two turns: the exit makes the builtin's frame, and `Vm::jit_iterate` does the
  turns that are left in Rust (calling the block's body).  It does not go back to the inlined loop.
* **Not counted.**  An exit taken while a signal is pending counts against nothing (`Vm::jit_exit`): not for
  the exit limit, the shapes, the clones.  500,000 interrupts in one loop: no body made again, none given up.

## 5. What it costs

`~/ruby/src/trials/2026-12-24-garuby-interrupt-check/` has all numbers.  Without `--jit`: nothing for loops, calls and arithmetic; blocks +0.38 %
(2 to 3 instructions for a frame that Rust runs).  With `--jit`: two instructions a turn of a loop (loop +17.6 %, gcd +11.5 %, yield +6.6 %,
mandelbrot +6.3 %), blocks +3.6 % (the limit is written twice for each call of a block), Optcarrot +0.5 %, fib and tak nothing.
In cycles (sp4, d2c008c, loops by the flag against no check): yield about 9 %, inline_getter 3 %, blocks 1 %, the other ten within 1 %.
One interrupt, from the arrival until machine code runs again: 9,000 to 108,000
instructions in six programs (a collection at every other one included).  At 100 a second that is at most 11M
instructions a second, below 1 % of what a core does in one (an estimate from counts, not from times).

## 6. For Thread

Built: threads.md.  The timer is `interrupt::tick`; the switch is in `Vm::ints_at`, after the handlers.
**Going back to an inlined loop is not worth it**: with a tick every 10 ms (another Thread waits for a pipe) and `--jit`, 5 programs
(`while`, `times` alone and nested, fib(37), `each_slice`) run 65 to 75 M instructions more in all, of which loading io.rb and process.rb
is about 65 M; what is left is below 1 % of each (2026-12-25, trials `2026-12-25-garuby-threads`).
What did cost: a tick in a deep recursion makes the records of all its frames, which was counted as if helpers needed
them often, and the next body wrote each record (fib(37) +29.6 % for good).  Not counted now (`jit_fill`).

What was written before it was built:

The same arming serves a timer: "switch" is one more reason to be pending, done where the handlers are run.  Needed
besides: a timer that signals the interpreter's thread; the switch of `Vm::ec`, as Fiber's; `held` is per context already.
To watch: an inlined iterator goes on in Rust after an exit, so a long `n.times { }` at the top would run
slower after its first switch; an exit that comes back to the loop would be worth it then.

## 7. Tests

* tests/rb/int_places.rb (a signal at each kind of place), int_trap.rb (what `trap`, `Signal`, `Process.kill` return), int_fiber.rb;
  tests/run.rs `signals_from_outside` (SIGINT into a running loop, iterator, recursion, `sleep`).
* **Interrupt stress**, `GARUBY_INT_STRESS=N`: every N-th event a signal arrives, by the function the C handler
  calls.  Events: every place of the table above in the interpreter and in Rust (their words stay armed, so each of them asks, and is
  the place where the signal is taken), and in machine code a turn of a loop and the entry of a body (the next check takes it).
  `GARUBY_INT_STRESS=1000000007` sends none, and still every place goes its slow way: all of tests/rb in that mode is a stage of the gate
  (it found a `super` that lost which occurrence of a module it was in).  (Until 2026-12-24 `check_ints` at the loop's start asked first and took every signal: the lost updates were not seen.)  Signal 63, for a `trap(63)`; without one it does nothing, or collects.  `GARUBY_JIT_STATS=1` says how many
  were dealt with and how many exits they made: look at it before believing a run.
* jitfuzz modes `int`, `jit-int`, `jit3-int`, `jit1-int`, with a handler that collects, changes method tables and redefines
  an operator for a moment (tools/jitfuzz/int_handler.rb).
