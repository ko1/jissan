# Builtins done as instructions (docs/jit-opt.md 10): Math.sqrt, Float#abs / -@ / to_i /
# to_f, Integer#to_f, and == / != of a Fixnum and a Float.  The edges of each, the other
# classes at the same sites, and the methods redefined while the bodies run.
def show(x)
  return "#{x.class}:#{x}" unless x.is_a?(Float)
  x.nan? ? "NaN" : "#{x}(#{1.0 / x > 0 ? "+" : "-"})"
end
def try
  show(yield)
rescue => e
  "#{e.class}: #{e.message}"
end

def sq(x) = Math.sqrt(x)
def sq_of(m, x) = m.sqrt(x)
def ab(x) = x.abs
def ng(x) = -x
def ti(x) = x.to_i
def tf(x) = x.to_f
def itf(n) = n.to_f
def eq(a, b) = [a == b, a != b]
def eq_if(a, b) = a == b ? 1 : 2
def ne_if(a, b) = a != b ? 1 : 2
def eq_one(x) = [x == 1, x != 1, 1 == x, 1 != x]

# Results that stay doubles, and words made of them.
def hyp(a, b) = Math.sqrt(a * a + b * b)
def norm(x, y, z)
  d = Math.sqrt(x * x + y * y + z * z)
  [x / d, y / d, z / d]
end
def sum_sqrt(n)
  s = 0.0
  i = 0
  while i < n
    s += Math.sqrt(i)
    i += 1
  end
  s
end
def sum_sqrt_f(x, n)
  s = 0.0
  i = 0
  while i < n
    s += Math.sqrt(x)
    x += 0.25
    i += 1
  end
  s
end
def newton(x)
  g = x
  i = 0
  while i < 20
    g = (g + x / g) / 2.0
    i += 1
  end
  (g - Math.sqrt(x)).abs < 1.0e-9
end
def chain(x) = -(Math.sqrt(x.abs).to_i.to_f)
def trunc_sum(x, n)
  s = 0
  i = 0
  while i < n
    s += (x * i).to_i
    i += 1
  end
  s
end
def abs_sum(x, n)
  s = 0.0
  i = 0
  while i < n
    s += (x - i).abs + -(x * i)
    i += 1
  end
  s
end
def unused(x)
  Math.sqrt(x)
  x.to_i
  :done
end
def in_loop_exit(x, n)
  a = []
  i = 0
  while i < n
    r = Math.sqrt(x - i)
    a << r if i == n - 1
    i += 1
  end
  a
end
def small(x, n)
  r = 0.0
  i = 0
  while i < n
    r = Math.sqrt(x) * 1.0e-160
    i += 1
  end
  r
end

FLOATS = [2.0, 0.0, -0.0, 0.25, 1.5, -1.5, 1.0e-200, 1.0e300, -1.0e300, 4.611686018427388e18, -4.611686018427388e18, 4.611686018427387e18, 9.3e18, -9.3e18, 1.0e18, -0.75, 2.5e-320, Float::INFINITY, -Float::INFINITY, Float::NAN, Float::MAX, Float::MIN, Float::EPSILON]
INTS = [4, 0, -1, 2, 9007199254740992, 9007199254740993, -9007199254740992, -9007199254740993, 4611686018427387903, -4611686018427387904, 4611686018427387904, 10**30, -(10**30)]

def round(tag)
  puts tag
  40.times { sq(2.0); sq_of(Math, 2.0); ab(-1.5); ng(1.5); ti(1.5); tf(1.5); itf(3); eq(1, 1.0); eq(1.0, 1); eq_if(1, 1.5); ne_if(1.5, 1); eq_one(1.0); hyp(3.0, 4.0); chain(-17.5); unused(4.0) }
  FLOATS.each do |x|
    puts "#{show(x)}: sqrt #{try { sq(x) }}, abs #{try { ab(x) }}, neg #{try { ng(x) }}, to_i #{try { ti(x) }}, to_f #{try { tf(x) }}, chain #{try { chain(x) }}, unused #{try { unused(x) }}"
  end
  INTS.each do |n|
    puts "#{n}: sqrt #{try { sq(n) }}, to_f #{try { itf(n) }}, abs #{try { ab(n) }}, neg #{try { ng(n) }}, to_i #{try { ti(n) }}, to_f #{try { tf(n) }}"
  end
  [Rational(1, 4), "4", nil, :a, [4.0], true, Object.new.tap { |o| def o.to_f = 9.0 }].each do |v|
    puts "#{v.class}: sqrt #{try { sq(v) }}"
  end
  [[1, 1.0], [1.0, 1], [1, 1.5], [0, -0.0], [-0.0, 0], [0.0, -0.0], [Float::NAN, Float::NAN], [1, Float::NAN], [Float::NAN, 1],
   [9007199254740992, 9007199254740992.0], [9007199254740993, 9007199254740992.0], [9007199254740992.0, 9007199254740993], [-9007199254740993, -9007199254740992.0],
   [4611686018427387904, 4611686018427387904.0], [10**30, 1.0e30], [1.0e30, 10**30], [1, 1], [1.5, 1.5], [1.0e300, 1.0e300], [1, nil], [1.5, "a"], [nil, 1.5], [Rational(3, 2), 1.5], [1.5, Rational(3, 2)],
   [Float::INFINITY, 10**400], [3, 3.0000000000000004]].each do |a, b|
    puts "#{a.inspect} #{b.inspect}: #{eq(a, b)} #{eq_if(a, b)} #{ne_if(a, b)}"
  end
  puts [1.0, 1, 1.5, 0.0, 2, Float::NAN, nil, 1r].map { |x| eq_one(x).inspect }.join(" ")
  puts show(hyp(3.0, 4.0)), show(hyp(3, 4)), show(hyp(1.0e200, 1.0e200)), show(hyp(1.0e-170, 0.0)), try { hyp(3, 4.5) }, try { hyp(nil, 1.0) }
  puts norm(1.0, 2.0, 2.0).inspect, norm(3, 4, 0).inspect, norm(0.0, 0.0, 0.0).map { |x| show(x) }.inspect
  puts show(sum_sqrt(50)), show(sum_sqrt(0)), show(sum_sqrt_f(2.0, 50)), try { sum_sqrt_f(-3.0, 50) }, try { sum_sqrt_f(-2.0, 3) }
  puts newton(2.0), newton(1.0e10), newton(0.5)
  puts trunc_sum(1.5, 20), trunc_sum(-2.75, 20), trunc_sum(1.0e18, 6), try { trunc_sum(Float::NAN, 3) }, try { trunc_sum(3, 4) }
  puts show(abs_sum(7.25, 20)), show(abs_sum(0.0, 3)), try { abs_sum(4, 6) }
  puts in_loop_exit(16.0, 8).inspect, try { in_loop_exit(4.0, 8) }, in_loop_exit(1.0e-200, 1).inspect
  puts show(small(4.0, 5)), show(small(1.0e-300, 5))
  puts try { sq_of(Math, 9.0) }, try { sq_of(Other, 9.0) }, try { sq_of(Math, 16) }, try { sq_of(Class.new { def sqrt(x) = x + 1 }.new, 1) }, try { sq_of(2.0, 9.0) }
end

module Other
  def self.sqrt(x) = [:other, x]
end

round "plain"

# The exception is the builtin's, at the line of the call.
def raiser(x)
  y = x + 1.0
  Math.sqrt(y)
end
40.times { raiser(1.0) }
begin
  raiser(-3.0)
rescue Math::DomainError => e
  puts e.message, e.backtrace.size, e.backtrace.map { |l| l.sub(/\A.*:(\d+):in /, '\1 ') }.inspect
end
begin
  ti(Float::NAN)
rescue FloatDomainError => e
  puts e.message, e.backtrace.map { |l| l.sub(/\A.*:(\d+):in /, '\1 ') }.inspect
end
begin
  sq("x")
rescue TypeError => e
  puts e.message, e.backtrace.map { |l| l.sub(/\A.*:(\d+):in /, '\1 ') }.inspect
end

# Float#to_f is its receiver: one object, also when both go round loops as doubles, at an
# exit with the two alive (a Fixnum that overflows), and by an edge.
def tf_same(x, y, n, m)
  s = x
  i = 0
  while i < n
    s = s * y
    i += 1
  end
  u = s.to_f
  j = 0
  while j < m
    u = u * y
    j += 1
  end
  s.equal?(u)
end
def tf_exit(x, y, n, k)
  s = x
  i = 0
  while i < n
    s = s * y
    i += 1
  end
  u = s.to_f
  j = 0
  while j < 1
    k = k + 1
    j += 1
  end
  s.equal?(u)
end
100.times { tf_same(1.5, 1.01, 3, 3); tf_exit(1.5, 1.01, 3, 3) }
p tf_same(1.0e40, 1.0e40, 1, 0), tf_same(1.5, 1.0, 1, 0), tf_same(1.0e40, 1.0e40, 1, 1)
p tf_exit(1.0e40, 1.0e40, 1, 0), tf_exit(1.0e40, 1.0e40, 1, 2**62 - 1), tf_exit(1.5, 1.0, 1, 2**62 - 1)

# The sign of a zero that only a double op reads.
def inv_sq(x) = 1.0 / Math.sqrt(-x)
def inv_mul(x, y) = 1.0 / Math.sqrt(x * y)
100.times { inv_sq(-4.0); inv_mul(2.0, 2.0) }
p inv_sq(0.0), inv_sq(-4.0), inv_mul(0.0, -1.0), inv_mul(-1.0, 0.0)

# Redefined by the call that makes the argument (the receiver): nothing else stands between
# that call and the builtin.
class << Math; alias_method :late_sqrt, :sqrt; end
class Float; alias_method :late_abs, :abs; end
def arg_of(i, at)
  if i == at
    def Math.sqrt(x) = 1.0
  end
  4.0
end
def sum_sq(at)
  s = 0.0
  i = 0
  while i < 100
    s += Math.sqrt(arg_of(i, at))
    i += 1
  end
  s
end
def recv_of(i, at)
  if i == at
    Float.class_eval { def abs = 7.0 }
  end
  -4.0
end
def sum_abs(at)
  s = 0.0
  i = 0
  while i < 100
    s += recv_of(i, at).abs
    i += 1
  end
  s
end
3.times { sum_sq(-1); sum_abs(-1) }
p sum_sq(60), sum_abs(60), sum_sq(-1), sum_abs(-1)
class << Math; alias_method :sqrt, :late_sqrt; end
class Float; alias_method :abs, :late_abs; end
p sum_sq(-1), sum_abs(-1)

# The sqrt of a double that is -0.0; results that nothing reads still raise.
def sq_neg(x) = Math.sqrt(-x)
def sq_mul(x, y) = Math.sqrt(x * y)
def unused_sq(x)
  Math.sqrt(x)
  :after
end
def unused_ti(x)
  x.to_i
  :after
end
def unused_inf(x)
  y = x * x
  (y * y * y).to_i
  :after
end
def big_ti(x) = (x * x).to_i
40.times { sq_neg(-4.0); sq_mul(2.0, 2.0); unused_sq(4.0); unused_ti(1.5); unused_inf(1.5); big_ti(1.5) }
puts try { sq_neg(0.0) }, try { sq_mul(0.0, -1.0) }, try { sq_mul(-1.0, 0.0) }, try { sq_neg(4.0) }, try { sq_neg(-4.0) }
puts try { unused_sq(-1.0) }, try { unused_sq(4.0) }, try { unused_ti(Float::INFINITY) }, try { unused_ti(1.0e300) }
puts try { unused_inf(1.0e70) }, try { unused_inf(-1.0e70) }, try { unused_inf(2.0) }, try { big_ti(1.0e70) }, try { big_ti(-3.0e9) }, try { big_ti(2147483648.0) }

# include Math: no receiver named Math.
class Inc
  include Math
  def s(x) = sqrt(x)
  def run = (1..40).map { |i| s(i.to_f) }.sum
end
puts show(Inc.new.run), try { Inc.new.s(-1.0) }

# The constant rebound in a scope: another module's method.
module Scope
  Math = Other
  def self.s(x) = Math.sqrt(x)
end
40.times { Scope.s(4.0) }
puts Scope.s(4.0).inspect

# A method of the name defined elsewhere: nothing changes.
class Elsewhere
  def sqrt(x) = :elsewhere
  def abs = :elsewhere
  def to_f = :elsewhere
end
round "a sqrt elsewhere"

# Integer#to_f redefined: Math.sqrt of an Integer calls it.
class Integer
  alias_method :orig_to_f, :to_f
  def to_f = 16.0
end
puts try { sq(4) }, try { sq(2.0) }, try { itf(3) }, try { hyp(3, 4) }, show(sum_sqrt(5))
class Integer
  alias_method :to_f, :orig_to_f
end
puts try { sq(4) }, try { itf(3) }, show(sum_sqrt(5))
40.times { sq(4); itf(3) }
puts try { sq(4) }, try { itf(3) }

# Float's methods redefined, one by one, and put back.
class Float
  alias_method :orig_abs, :abs
  def abs = :my_abs
end
puts try { ab(-1.5) }, try { chain(-17.5) }, try { abs_sum(7.25, 4) }, try { newton(2.0) }
class Float
  alias_method :abs, :orig_abs
  alias_method :orig_neg, :-@
  def -@ = :my_neg
end
puts try { ab(-1.5) }, try { ng(1.5) }, try { chain(-17.5) }
class Float
  alias_method :-@, :orig_neg
  alias_method :orig_to_i, :to_i
  def to_i = "my_to_i"
end
puts try { ng(1.5) }, try { ti(1.5) }, try { trunc_sum(1.5, 4) }
class Float
  alias_method :to_i, :orig_to_i
  alias_method :orig_to_f, :to_f
  def to_f = :my_to_f
end
puts try { ti(1.5) }, try { tf(1.5) }, try { sq(2.25) }, try { itf(3) }
class Float
  alias_method :to_f, :orig_to_f
end
round "put back"

# A module before Float.
module Pre
  def abs = :pre_abs
  def to_i = :pre_to_i
end
40.times { ab(-2.5); ti(2.5) }
Float.prepend(Pre)
puts try { ab(-2.5) }, try { ti(2.5) }, try { ng(2.5) }
module Pre
  remove_method :abs, :to_i
end
puts try { ab(-2.5) }, try { ti(2.5) }

# == of Integer and of Float redefined.
class Integer
  alias_method :orig_eq, :==
  def ==(o) = :int_eq
end
puts eq(1, 1.0).inspect, eq(1.0, 1).inspect, eq_if(1, 1.5), eq_one(1.0).inspect
class Integer
  alias_method :==, :orig_eq
end
class Float
  alias_method :orig_eq, :==
  def ==(o) = :flo_eq
end
puts eq(1, 1.0).inspect, eq(1.0, 1).inspect, eq_if(1.5, 1), eq_one(1.0).inspect
class Float
  alias_method :==, :orig_eq
  def !=(o) = :flo_ne
end
puts eq(1, 1.0).inspect, eq(1.0, 1).inspect, ne_if(1.5, 1), eq_one(1.0).inspect
class Float
  remove_method :!=
end
puts eq(1, 1.0).inspect, eq(1.0, 1).inspect, ne_if(1.5, 1), eq_one(1.0).inspect

# Math.sqrt redefined while a loop of it runs, and put back.
def redef_loop(n)
  a = []
  i = 0
  while i < n
    a << Math.sqrt(i * 1.0)
    if i == n - 3
      class << Math
        alias_method :orig_sqrt, :sqrt
        def sqrt(x) = -x
      end
    end
    i += 1
  end
  a
end
puts redef_loop(40).last(4).inspect
puts try { sq(4.0) }, try { hyp(3.0, 4.0) }, try { sum_sqrt(4) }
class << Math
  alias_method :sqrt, :orig_sqrt
end
puts try { sq(4.0) }, try { hyp(3.0, 4.0) }, try { sum_sqrt(4) }
40.times { sq(4.0) }
puts try { sq(4.0) }, try { sq(-4.0) }

# The method made private: a call with a receiver is an error.
class Float
  private :abs
end
puts try { ab(-1.5) }
class Float
  public :abs
end
puts try { ab(-1.5) }

# Math's method removed.
class << Math
  remove_method :sqrt
end
puts try { sq(4.0) }, try { hyp(3.0, 4.0) }
