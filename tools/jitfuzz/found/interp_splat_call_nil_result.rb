# The interpreter (no --jit): a method with a required and a rest parameter whose value is
# nil, called with a splat, gives a value of the caller's frame instead of nil.
# jitfuzz seed 820897 (generator 7ff95e0), reduced; master 315f990's binary does the same.
# `garuby --jit --jit-threshold=1` prints what CRuby master prints.
#   actual:   10 / 10 / 3 / nil / 1
#   expected: nil / nil / nil / nil / 1
def f0(a, *r) = nil
def f1(t1)
  t0 = f0(t1, *[10, t1])
  t0
end
p f1(10)
def g0(a, *r)
  nil
end
def g1(t1)
  t0 = g0(t1, *[10, t1])
  t0
end
p g1(10)
x = f0(1, *[2, 3])
p x
def h0(*r) = nil
y = h0(*[7])
p y
def i0(a, *r) = a
p i0(1, *[2, 3])
