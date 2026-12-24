# garuby: interrupts (signals, `trap`, Ctrl-C)

int-1, 2026-12-24.  Status: design; what is measured and built is said where it is.

## 1. The idea

The usual path tests nothing it does not test today.  A signal **arms** the VM: it makes the tests
that are there anyway fail.  Whoever fails one goes the slow way, finds the interrupt pending,
**disarms**, runs the handlers and goes on.

| where | the test that is there | what arming does |
|---|---|---|
| interpreter, a loop with an `opt_*` op in its condition | "is the operator redefined" | all bits of a copy of that table are set |
| interpreter, any other loop | none | a new op `check_ints` at the loop's header |
| interpreter, a call or a block | `frames.len() < MAX_FRAMES` | the limit becomes 0 |
| machine code, a native call, room for a clone | `cmp r13, [jit_limit]` | the limit becomes 0 |
| machine code, a loop | none | see 3 |
| Rust loops around a block (`times`, `each`, ...) | none | one test a turn, in Rust |
| `sleep` (the only builtin that waits; there is no IO reading and no `Process.wait`) | | the signal ends the wait |

CRuby checks at `jump` / `branch*` (loops) and at `leave`.  We check at calls instead of returns:
a program sees no difference, since both are "some time soon", and `Process.kill` of the own
process runs the handlers before it returns, in both.

Not checked: Rust loops that run no Ruby code (`sort` without a block, a large Bignum, a Regexp).
They end by themselves, but a Regexp or `2**10_000_000` can take long: section 6.

## 2. Arrival

The C handler runs on the interpreter's thread only (the main thread, which waits in `join`, has the
signals blocked).  So it interrupts the VM between two instructions of the same thread, and no
memory fence or cross-modifying code is involved.  It counts the signal, sets `pending` and arms.
If the VM is changing what arming writes (`busy`), it only sets `pending`, and the VM arms
when it is done.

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
body is left for good, with the frame written back as any exit writes it.  The interpreter does the
handler, at an op that may raise.  So **nothing in machine code ever continues after a handler ran**, but behind a call:
facts about shapes (jit-opt.md 12), doubles without a box, checks moved before the loop, inlined frames need no new rule.
A loop entered again is entered through OSR, which assumes nothing.  In a native call the slow path is the interpreter's
send, which is an effect to every pass already.

A handler that raises: `check_ints` is an instruction that may raise, so in a `begin` it is a `Try` with an edge to the
handler, and what only the `rescue` or `ensure` reads is live there.  In machine code the `Try` stays, with an op that
does nothing, for that edge.

A loop made of an inlined iterator is left at the start of its block, whose frame an exit can make.

## 5. For Thread (the next bundle)

The same arming serves a timer: `pending` is a set of reasons, and "switch" is one of them, done where the handlers are
run.  Needed besides: arming by a timer signal to the interpreter's thread; a switch of `Vm::ec` as Fiber's; every
arming patches every loop, so the cost at 10 to 100 ticks a second is to be measured.

## 6. Not done
