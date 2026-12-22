# Float ops as machine code (docs/jit.md 5.3): every way out of them.
def add(a, b) = a + b
def sub(a, b) = a - b
def mul(a, b) = a * b
def div(a, b) = a / b
def cmp(a, b) = [a < b, a <= b, a > b, a >= b, a == b, a != b]
def pick(a, b) = [a < b ? 1 : 0, a <= b ? 1 : 0, a > b ? 1 : 0, a >= b ? 1 : 0, a == b ? 1 : 0, a != b ? 1 : 0]

NAN = 0.0 / 0.0
INF = 1.0 / 0.0
TINY = 2.0**-255 # the double whose bits the flonum 0.0 has
BIG = 2**70
# flonums, 0.0 (a flonum of its own), and Floats that are no flonums
VALS = [1.5, -2.25, 0.0, -0.0, 1e308, -1e308, 1e-300, TINY, -TINY, 2.0**-254, 2.0**256, 2.0**257, 1.7e-77, INF, -INF, NAN]

# the same sites see flonums first, then everything
4.times do
  p add(1.5, 2.25), sub(1.5, 2.25), mul(1.5, 2.25), div(1.5, 2.25), cmp(1.5, 2.25), pick(1.5, 2.25), cmp(2.5, 2.5), pick(2.5, 2.5)
end
VALS.each do |a|
  VALS.each do |b|
    r = [add(a, b), sub(a, b), mul(a, b), div(a, b), cmp(a, b), pick(a, b)]
    p [a, b, r.map { |x| x.is_a?(Float) ? [x, 1.0 / x] : x }]
  end
end

# a result that has no flonum: 1e308 * 10, a tiny one, -0.0, NaN, Infinity; and 0.0, which has
def out(a)
  [a * 10.0, a * 1e-300, a * -0.0, a - a, a / 0.0, 0.0 / (a - a), a * 0.0, (a - a) * (a - a), a + 0.0, 0.0 - a]
end
3.times { p out(1.5).map { |x| [x, 1.0 / x] }, out(1e308).map { |x| [x, 1.0 / x] }, out(-3.0).map { |x| [x, 1.0 / x] } }
def tiny(a, b) = a * b + a * b
p tiny(2.0**-130, 2.0**-125), tiny(2.0**-130, 2.0**-126), tiny(2.0**-128, 2.0**-128), tiny(2.0**128, 2.0**128), tiny(2.0**128, 2.0**127)
p tiny(-(2.0**-130), 2.0**-125), tiny(1.5, 0.0), tiny(-1.5, 0.0)

# the classes change places at a site that was compiled for flonums
def poly(a, b) = [a + b, a - b, a * b, a < b, a >= b]
3.times { p poly(1.5, 2.5) }
class Co
  def coerce(o) = [o, 10.0]
end
[[1, 2], [1.5, 2], [2, 1.5], [BIG, 1.5], [1.5, BIG], [BIG, BIG], [1.5, 2r], [2r, 1.5], [1.5, 1e308], [1e308, 1.5], [1.5, Co.new], [1.5, 2.5]].each do |a, b|
  p poly(a, b)
end
[[1.5, "a"], ["a", 1.5], [1.5, nil], [nil, 1.5], [1.5, [1]]].each do |a, b|
  p poly(a, b)
rescue => e
  p [e.class, e.message]
end
3.times { p poly(1.5, 2.5), poly(3, 4) }

# and at a site that was compiled for Fixnums
def poly2(a, b) = [a + b, a * b, a < b, a == b, a != b]
3.times { p poly2(3, 4) }
3.times { p poly2(1.5, 2.5), poly2(3, 4), poly2(2.5, 2.5), poly2(BIG, 1.5), poly2(NAN, NAN) }

# division by zero
def quo(a, b) = [a / b, b / a]
p quo(1.5, 0.0).to_s, quo(-1.5, 0.0).to_s, quo(0.0, 0.0).to_s, quo(1.5, -0.0).to_s
begin
  quo(1, 0)
rescue ZeroDivisionError => e
  p e.message
end
p quo(1.5, 0).to_s, quo(0, 1.5).to_s

# comparisons of NaN, through values and through branches
def nan(a, b) = [cmp(a, b), pick(a, b), cmp(b, a), pick(b, a)]
p nan(NAN, 1.5), nan(NAN, NAN), nan(INF, 1.5), nan(INF, INF), nan(0.0, -0.0), nan(-0.0, 0.0), nan(TINY, 0.0)

# loops: the guards run before the loop, the classes are those of what it is entered with
def sum(n, step)
  s = 0.0
  i = 0
  while i < n
    s = s + step
    i = i + 1
  end
  s
end
3.times { p sum(10, 0.5), sum(3, 0.0), sum(0, 1.5) }
p sum(10, 1), sum(10, 1e308), sum(3, BIG), sum(4, 2r), sum(4, 2.0**-200), sum(5, 0.25)
begin
  sum(2, nil)
rescue TypeError => e
  p e.message
end
p sum(4, 0.5)

def scale(x, k, n)
  i = 0
  while i < n
    x = x * k
    i = i + 1
  end
  x
end
3.times { p scale(1.5, 2.0, 10), scale(1.5, 0.5, 10) }
p scale(1.5, 2.0, 300), scale(1.5, 0.5, 300), scale(1.5, 2.0, 2000), scale(-1.5, 0.5, 2000), scale(1, 2, 70), scale(1.5, 2, 10), scale(3, 0.5, 4)
3.times { p scale(1, 3, 5) }
p scale(1.5, 2.0, 3), scale(1, 3, 5)

# a loop entered with Fixnums that turns to flonums, and back
def drift(n)
  x = 0
  i = 0
  while i < n
    x = x + 0.5 if i > 2
    x = x + 1
    i = i + 1
  end
  x
end
3.times { p drift(2), drift(6) }

# mandelbrot's inner loop
def escape(cr, ci, max)
  zr = 0.0
  zi = 0.0
  i = 0
  while i < max
    tr = zr * zr - zi * zi + cr
    zi = 2.0 * zr * zi + ci
    zr = tr
    return i if zr * zr + zi * zi > 4.0
    i = i + 1
  end
  [zr, zi]
end
3.times { p escape(0.25, 0.5, 50), escape(-0.75, 0.1, 50), escape(0.0, 0.0, 5), escape(1.0, 1.0, 5) }
p escape(0, 0, 3), escape(1, 0.5, 9), escape(1e308, 0.0, 3), escape(NAN, 0.0, 3), escape(2.0**-200, 0.0, 3), escape(0.25, 0.5, 50)

# an operator of Float redefined while compiled code that uses it runs, and after it
def acc(n, hook)
  s = 0.5
  i = 0
  while i < n
    hook.call if i == 3
    s = s + 1.5
    i = i + 1
  end
  s
end
3.times { p acc(6, proc {}) }
on = proc do
  Float.class_eval do
    alias_method :__plus, :+
    def +(o) = __plus(o).__plus(100.0)
  end
end
p acc(6, on), acc(2, proc {}), add(1.5, 2.5), tiny(1.5, 2.5), sum(3, 0.5)
class Float
  alias_method :+, :__plus
  remove_method :__plus
end
p acc(6, proc {}), add(1.5, 2.5), tiny(1.5, 2.5), sum(3, 0.5)

# in the middle of a loop of typed ops alone (its guards ran before it)
def count(lim)
  x = 0.0
  n = 0
  while x < lim
    x = x + 1.0
    n = n + 1
    if n == 3
      Float.class_eval do
        alias_method :__lt, :<
        def <(o) = false
      end
    end
  end
  n
end
p count(10.0)
class Float
  alias_method :<, :__lt
  remove_method :__lt
end
3.times { p count(5.0) }

# the comparisons, redefined one by one after their code was made; == is != too
%i[< <= > >= == !=].each do |op|
  Float.class_eval do
    alias_method :__old, op
    define_method(op) { |o| :redefined }
  end
  r = [cmp(1.5, 2.5), pick(1.5, 2.5), cmp(1, 2), nan(NAN, 1.5)]
  Float.class_eval do
    alias_method op, :__old
    remove_method :__old
  end
  p [op, r, cmp(1.5, 2.5), pick(1.5, 2.5)]
end
%i[+ - * /].each do |op|
  Float.class_eval do
    alias_method :__old, op
    define_method(op) { |o| :redefined }
  end
  r = [add(1.5, 2.5), sub(1.5, 2.5), mul(1.5, 2.5), div(1.5, 2.5), add(1, 2), mul(3, 1.5)]
  Float.class_eval do
    alias_method op, :__old
    remove_method :__old
  end
  p [op, r, add(1.5, 2.5), sub(1.5, 2.5), mul(1.5, 2.5), div(1.5, 2.5)]
end

# Integer's operator redefined does not touch the flonum op, and the other way
class Integer
  alias_method :__plus, :+
  def +(o) = :int_plus
end
r = [add(1.5, 2.5), add(1, 2), tiny(1.5, 2.5)]
class Integer
  alias_method :+, :__plus
  remove_method :__plus
end
p r, add(1, 2), sum(2, 0.5)

# a subclass-like receiver: a refinement does not reach a compiled op of another file's caller,
# a prepended module does
module Louder
  def *(o) = super(o) + 1000.0
end
Float.prepend(Louder)
p mul(1.5, 2.5), scale(1.5, 2.0, 2), mul(3, 4)
module Louder
  remove_method :*
end
p mul(1.5, 2.5), scale(1.5, 2.0, 2)

# values kept as doubles across calls and collections
def mix(a, b)
  x = a * b
  y = [x, a].to_s
  z = x + a
  w = "#{z}" + y
  [x - b, z * x, w, x / z]
end
3.times { p mix(1.5, 2.5), mix(0.0, 1.5), mix(-0.0, 1.5), mix(1e200, 1e200) }

# literals on both sides, an Integer literal next to a flonum
def lits(a) = [a + 1.5, 1.5 - a, a * 2.0, 2.0 / a, a < 1.5, 1.5 >= a, a + 1, a * 2, a < 1, 1 + a, 0.0 + a, a == 1.5, a != 1.5, a == 1]
3.times { p lits(1.5), lits(0.0) }
p lits(3), lits(-0.0).to_s, lits(1e308), lits(2r), lits(BIG), lits(NAN).to_s, lits(1.5)
