# The Float cases of opt_plus / minus / mult / div and the comparisons: the values are the
# sends' (flonums, heap Floats, Integers mixed in), with and without the fused branch.
def ops(a, b)
  r = [a + b, a - b, a * b, a / b, a < b, a <= b, a > b, a >= b, a == b, a != b]
  r << (a < b ? :lt : :nlt) << (a <= b ? :le : :nle) << (a > b ? :gt : :ngt) << (a >= b ? :ge : :nge)
  r << (a == b ? :eq : :neq) << (a != b ? :ne : :nne)
  r
end
def imm(a)
  r = [a + 1, a - 1, a < 1, a <= 1, a > 1, a >= 1, a == 1, a != 1]
  r << (a < 1 ? :lt : :nlt) << (a <= 1 ? :le : :nle) << (a > 1 ? :gt : :ngt) << (a >= 1 ? :ge : :nge)
  r << (a == 1 ? :eq : :neq) << (a != 1 ? :ne : :nne)
  r
end
def show(x) = x.is_a?(Float) ? [x, x.to_s, 1.0 / x > 0] : x

nan = Float::NAN
inf = Float::INFINITY
vals = [1.25, 2.5, -2.5, 0.0, -0.0, 1.0, 1e300, 1e-300, 5e-324, 2.0**255, 2.0**256, 2.0**-255, 2.0**-256, inf, -inf, nan,
        3, -3, 0, 1, 2**53, 2**53 + 1, -(2**53) - 1, 2**62 - 1, 2**62, -(2**62), 2**64, -(2**64), 10**400]
vals.each do |a|
  vals.each do |b|
    next if a.is_a?(Integer) && b.is_a?(Integer)
    r = begin
      ops(a, b).map { |x| show(x) }
    rescue ZeroDivisionError, FloatDomainError => e
      [e.class, e.message]
    end
    p [a, b, r]
  end
  p [a, imm(a).map { |x| show(x) }] unless a.is_a?(Integer)
end

# -0.0, the results that are not flonums, and their way back
z = 0.0 * -1.0
p z, 1.0 / z, -0.0 + 0.0, 1.0 / (-0.0 + 0.0), 1.0 / -0.0, 0.0 / 0.0, z == 0.0, z < 0.0, z >= 0.0
big = 1e300 * 10.0
p big, big / 10.0, big * 1e10, big - big, 1e-300 * 1e-10, 1e-300 * 1e-10 * 1e10, 5e-324 + 5e-324, 5e-324 / 2.0
p 3 * 1.25, 1.25 * 3, 3 + 1.25, 1.25 + 3, 3 - 1.25, 1.25 - 3, 3 / 1.25, 1.25 / 3, 1 / 0.0, 1.5 / 0, 0 / 0.0, 0 * -1.5
p 2**62 + 0.5, 0.5 + 2**62, 2**64 * 1.5, 1.5 * 2**64, 2**53 + 1 < 9007199254740992.0, 9007199254740992.0 < 2**53 + 1
p 2**53 + 1 == 9007199254740992.0, 9007199254740992.0 == 2**53 + 1, 2**53 + 1 != 9007199254740992.0, 2**53 + 1 > 9007199254740992.0
p 1 == 1.0, 1.0 == 1, 1 != 1.0, 1.0.eql?(1), 1.0.equal?(1.0), nan == nan, nan != nan

# loops: a sum, a product, a comparison that ends them
s = 0.0
i = 0
while i < 1000
  s = s + i * 0.5
  s = s - 0.25
  i = i + 1
end
p s
x = 1.0
n = 0
while x < 1e300
  x = x * 1.5
  n += 1
end
p x, n
x = 1.0
n = 0
until x * 1.5 > Float::MAX
  x = x * 1e10
  n += 1
end
p x, n
x = 1.0
n = 0
while x > 0.0
  x = x / 1e10
  n += 1
end
p x, n
n = 0
n += 1 while nan < 1.0
n += 1 while nan >= 1.0
n += 1 while 1.0 > nan
n += 1 while 1.0 <= nan
p n

# what a Float does not take, and where
def add(a, b) = a + b
def lt(a, b) = a < b
def br(a, b) = a < b ? 1 : 2
[[1.5, nil], [1.5, "a"], [1.5, [1]], [nil, 1.5], [1, nil]].each do |a, b|
  [:add, :lt, :br].each do |m|
    begin
      p send(m, a, b)
    rescue TypeError, ArgumentError, NoMethodError => e
      p [m, e.class, e.message, e.backtrace[0][/\d+:in.*/]]
    end
  end
end
p((1.5 == nil), (1.5 != nil), (1.5 == "a"), (nil == 1.5))

# coerce
class Wrap
  def initialize(v) = @v = v
  def coerce(o) = [o, @v]
end
w = Wrap.new(2.0)
p 1.5 + w, 1.5 - w, 1.5 * w, 1.5 / w, 1.5 < w, 1.5 <= w, 1.5 > w, 1.5 >= w, (1.5 < w ? 1 : 2)
p 1.5 + 1r, 1.5 * 2r, 1.5 < 2r, 1.5 + Complex(1, 2)
class Eq
  def ==(o) = :called
end
p 1.5 == Eq.new, 1.5 != Eq.new
