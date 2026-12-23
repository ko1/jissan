# Arguments past the parameters of a method with *rest sit in registers of its frame;
# the body reads those registers as nil (jitfuzz seed 820897).
def f0(a, *r) = nil
def g0(a, *r)
  x = nil
  x
end
def h0(a, b = 1, *r) = nil
def k0(*r, k: 1) = nil
def m0(a, *r, z)
  x = nil
  y = nil
  [x, y, r, z]
end
def n0(*r, &b)
  x = nil
  [x, b ? b.call : 0]
end
def lim(v) = v
def w0(a, *r) = lim(nil)
class C0
  def initialize(*r)
    x = nil
    @x = x
  end
  attr_reader :x
  def s0(*r) = nil
end
class D0 < C0
  def s0(a, b, c) = super
end
i = 0
while i < 3
  p f0(1, *[10, 2])
  p f0(1, 10, 2)
  p g0(1, *[10, 2, 3])
  p h0(1, *[10, 2, 3])
  p k0(1, *[10, 2, 3])
  p k0(1, *[10, 2, 3], k: 4)
  p m0(1, 2, 3, 4, 5, 6)
  p n0(1, 2, 3, 4) { 7 }
  p w0(1, :a, :b, :c)
  p C0.new(1, 2, 3, 4).x
  p D0.new.s0(1, 2, 3)
  p send(:f0, 1, 2, 3, 4)
  p method(:g0).call(1, 2, 3, 4)
  p [[1, 2, 3, 4]].map { |a, *r| x = nil; x }
  p proc { |a, *r| x = nil; x }.call(1, 2, 3, 4)
  p lambda { |a, *r| x = nil; x }.call(1, 2, 3, 4)
  i += 1
end
