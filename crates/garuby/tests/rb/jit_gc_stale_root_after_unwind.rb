# jitfuzz finding (class crash, mode jit1-gc): a panic in the GC.  Found 2026-12-23 JST at master
# 8d24686, seeds 71122 and 81034 of gen.rb b184341, reduced (reduce.rb, then by hand).
#
#   GARUBY_JIT_THRESHOLD=1 GARUBY_GC_STRESS=1 GARUBY_GC_QUIET=1 garuby --jit found/jit_gc_stale_root_after_unwind.rb
#   actual:   NoMethodError
#             thread '<unnamed>' panicked at crates/garuby/src/heap.rs:892:32:
#             index out of bounds: the len is 39 but the index is 39          (status 101)
#   expected: NoMethodError
#             NoMethodError
#             NoMethodError
#             :ok
#   (expected is what CRuby master, garuby with GC stress but no --jit, and --jit without GC
#   stress print)
#
# Where: the second call's exception.  `Vm::unwind` -> `exception_value` -> `new_exception` ->
# `alloc` -> `collect_heap` -> `Collector::copy` meets a root whose index is past the old heap:
# a value of an earlier GC epoch (a release build has no `gc_check`: it would say "a stale
# root").  Each of these is needed: the heap Floats (`a % a` is NaN, `7 - a` is -Infinity:
# no flonums), `lim(x + y)` on two of them, the lambda that captures `d` (the frame has an
# environment), the two recursive calls, and the NoMethodError raised in a frame of machine
# code.  Suspect: registers of the native frames the first exception unwound (the temporaries of
# `f4(d - 1, a) + f4(d - 2, a)`, never nil-filled: todo "nil-fill と root map") are scanned as
# roots of a later frame.
def lim(v)
  v.is_a?(Integer)
end
def f4(d, a)
  return (a % a) if d <= 0
  q0 = ->(u) { d }
  t0 = lim(f4(d - 1, a) + f4(d - 2, a))
  (7 - a).zork
end
i = 0
while i < 3
  begin
    f4(3, Float::INFINITY)
  rescue => e
    p e.class
  end
  i += 1
end
p :ok
