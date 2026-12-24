# garuby: interrupts (signals, `trap`, Ctrl-C)

int-1, 2026-12-24.  As built.  Machine code's loops use (a) of section 3; (c2) is on the branch `int1-jump`, not built.

## 1. The idea

The usual path tests nothing it does not test today.  A signal **arms** the VM: it makes tests
that are there anyway fail.  Whoever fails one goes the slow way, finds the interrupt pending,
**disarms**, runs the handlers and goes on (`Vm::check_ints`, signals.rs).

| where | the test that is there | what arming does |
|---|---|---|
| interpreter, a loop in which every turn does arithmetic or a comparison by an `opt_*` op | "is the operator redefined" | the copy of that table that `run` reads (`interrupt::OPS`) becomes all ones |
| interpreter, any other loop | none | the instruction `check_ints` at the start of a turn looks at `pending` |
| interpreter, a call | "is the frame small" (`send_op`) | the size it compares with (`interrupt::SMALL`) becomes 0; a call that is not simple, and the call that an `opt_*` op makes (`call_site`), look at `pending` |
| machine code: a native call, room for a clone | `cmp r13, [jit_limit]` | the limit becomes 0 |
| machine code, a loop | none | section 3 |
| Rust running a frame (`Vm::run`: a block of `times` or `each`, a method that `send`, `Method#call`, `Array#min` or a string's `to_s` calls) | none | `pending` is looked at before the frame starts |
| a builtin's loop that calls the block's machine code at once (`block_yield`), and one around `&:name` | none | `pending` is looked at once a turn |
| `sleep` and backquotes, the builtins that wait (IO is only written, there is no `Process.wait`) | | the signal ends the wait; after the handler it waits on.  A command that an exception leaves runs on; its end is taken at the next backquote |
| `Process.kill` | | a signal to the process itself is dealt with before it returns, as in CRuby |

So every way to run without end passes a check: a cycle in a program has a loop, a call of a method,
or a frame that Rust runs.  tests/run.rs `signals_end_recursions` has 22 ways for a method to call itself; the first version
missed 14 of them (review).  CRuby looks at loops and at returns.  We look at calls, not returns: when
a signal is seen is "soon" in both.

**Not checked**, and CRuby does see a signal there: inside one Regexp match and inside one operation on
a very large Bignum (CRuby looks at them now and then).  Not checked in either: `sort` without a block,
`pack` and the like.  All of them end by themselves; until then the signal waits, and it is not lost.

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
* **While a handler runs** other signals wait, as in CRuby; per fiber, as CRuby's mask is per context.  They also wait while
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

* **Between which statements.**  The interpreter's checks are ops: `check_ints` between two statements, or an
  `opt_*` op before it has read its operands, which are in registers of the frame.  A half-evaluated expression is
  kept as it is across any call.  tests/rb/int_places.rb: in `ensure`, before a `rescue`, in `initialize`, in clones.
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

`~/ruby/src/trials/2026-12-24-garuby-interrupt-check/` has all numbers.  Without `--jit`: nothing for loops and calls; blocks +0.39 %,
binary_trees +0.44 % (what Rust runs, and calls that are not simple: 2 to 3 instructions each).  With `--jit`: two instructions a turn of a
loop, blocks +3.6 %, Optcarrot +0.6 %, fib and tak nothing.  One interrupt, from the arrival until machine code runs again: 9,000 to 108,000
instructions in six programs (a collection at every other one included).  At 100 a second that is at most 11M
instructions a second, below 1 % of what a core does in one (an estimate from counts, not from times).

## 6. For Thread (the next bundle)

The same arming serves a timer: "switch" is one more reason to be pending, done where the handlers are run.  Needed
besides: a timer that signals the interpreter's thread; the switch of `Vm::ec`, as Fiber's; `held` is per context already.
To watch: an inlined iterator goes on in Rust after an exit, so a long `n.times { }` at the top would run
slower after its first switch; an exit that comes back to the loop would be worth it then.

## 7. Tests

* tests/rb/int_places.rb (a signal at each kind of place), int_trap.rb (what `trap`, `Signal`, `Process.kill` return), int_fiber.rb;
  tests/run.rs `signals_from_outside` (SIGINT into a running loop, iterator, recursion, `sleep`).
* **Interrupt stress**, `GARUBY_INT_STRESS=N`: every N-th event a signal arrives, by the function the C handler
  calls.  Events: a turn of a loop, the entry of a body, a block called from Rust.  What takes it is the next real
  check, whichever that is.  Signal 63, for a `trap(63)`; without one it does nothing, or collects.  `GARUBY_JIT_STATS=1` says how many
  were dealt with and how many exits they made: look at it before believing a run.
* jitfuzz modes `int`, `jit-int`, `jit3-int`, `jit1-int`, with a handler that collects, changes method tables and redefines
  an operator for a moment (tools/jitfuzz/int_handler.rb).
