# A frame that machine code called leaves its body (the NoMethodError) and is finished by a
# nested `run`, after a callee above it returned (jitfuzz, seeds 71122 and 81034 of gen.rb
# b184341; docs/done.md).  `run` saved the `sp` of that callee and put it back at its end,
# over registers that the collections in between had not seen as roots.
#   GARUBY_JIT=1 GARUBY_JIT_THRESHOLD=1 GARUBY_GC_STRESS=1
#   actual (before the fix): NoMethodError, then a panic at heap.rs `Collector::copy` (a stale root)
#   expected:                NoMethodError (3 times), :ok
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
