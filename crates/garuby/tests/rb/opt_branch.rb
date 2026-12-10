# A comparison whose value only a branch reads (the fused op), its slow paths included.
def b(x, y)
  r = []
  r << (x < y ? 1 : 0) << (x <= y ? 1 : 0) << (x > y ? 1 : 0) << (x >= y ? 1 : 0)
  r << (x == y ? 1 : 0) << (x != y ? 1 : 0)
  r << (x < 8 ? 1 : 0) << (x <= 8 ? 1 : 0) << (x > 8 ? 1 : 0) << (x >= 8 ? 1 : 0)
  r << (x == 8 ? 1 : 0) << (x != 8 ? 1 : 0)
  r
end
p b(3, 8), b(8, 8), b(9, 8), b(2.5, 8), b(8.0, 8.0), b(-(2**60), 2**60)
def loop_to(n)
  i = 0
  i += 1 while i < n
  j = n
  j -= 1 until j <= 0
  [i, j]
end
p loop_to(5), loop_to(0)
def both(x)
  c = x < 3
  [c, (c ? :yes : :no)]
end
p both(1), both(5)
class Foo
  def method_missing(m, *a) = a[0] == 1 ? nil : [m, a]
  def respond_to_missing?(*) = true
end
p b(Foo.new, 1), b(Foo.new, 2)
def raises(x)
  x < 1 ? 1 : 2
rescue NoMethodError => e
  [e.message, e.backtrace[0].sub(%r{.*/}, "")]
end
p raises(nil)
class Integer
  alias old_lt <
  alias old_eq ==
  def <(o) = o == 8 ? nil : :lt
  def ==(o) = o.old_lt(0) ? "neg" : false
end
p b(3, 8), b(3, 5), b(3, -1)
class Integer
  alias < old_lt
  alias == old_eq
end
p b(3, 8), loop_to(3)
class Iv
  def initialize(a, b = nil) = (b ? (@b = b; @a = a) : @a = a)
  def t = @a ? :t : :f
  def u = (@c ? 1 : 2)
end
p [Iv.new(1).t, Iv.new(nil).t, Iv.new(false, 1).t, Iv.new(1, 2).t, Iv.new(1).u]
module Kernel; def mt = @zz ? :t : :f; end
p [1.mt, :s.mt, "s".mt]
