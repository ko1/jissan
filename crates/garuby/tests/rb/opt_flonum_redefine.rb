# opt_* on Floats "works without it": a redefined Float (or Integer) operator is called, also
# from inside a loop that began with the builtin, and the builtin comes back when it goes.
OPS = %i[+ - * / < <= > >= == !=]
def calc(a, b) = [a + b, a - b, a * b, a / b, a < b, a <= b, a > b, a >= b, a == b, a != b]
def branch(a, b) = [a < b ? 1 : 0, a <= b ? 1 : 0, a > b ? 1 : 0, a >= b ? 1 : 0, a == b ? 1 : 0, a != b ? 1 : 0]
def imm(a) = [a + 1, a - 1, a < 1, a <= 1, a > 1, a >= 1, a == 1, a != 1, a < 1 ? 1 : 0, a >= 1 ? 1 : 0]
def all = [calc(1.5, 2.5), branch(1.5, 2.5), calc(1.5, 2), calc(3, 2.5), imm(1.5), calc(3, 2)]
base = all
p base

$log = []
OPS.each do |op|
  [Float, Integer].each do |c|
    c.class_eval do
      alias_method :__old, op
      define_method(op) { |o| $log << [c, op]; :redefined }
    end
    r = all
    c.class_eval do
      alias_method op, :__old
      remove_method :__old
    end
    log = $log.tally
    $log.clear
    p [op, c, r, log]
    back = all
    p [:not_back, op, c, back] unless back == base
  end
end

# in the middle of a loop
def sum(n)
  s = 0.0
  i = 0
  while i < n
    s = s + 0.5
    if i == 5
      Float.class_eval do
        alias_method :__plus, :+
        def +(o) = __plus(o).__plus(100.0)
      end
    end
    i = i + 1
  end
  s
end
p sum(10)
class Float
  alias_method :+, :__plus
  remove_method :__plus
end
p sum(5), 1.5 + 2.5

def count(lim)
  x = 0.0
  n = 0
  while x < lim
    x = x + 1.0
    n += 1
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
p count(2.0), 1.5 < 2.5

# prepend
module Twice
  def *(o) = super(o) + 1000.0
  def >(o) = :twice
end
Float.prepend(Twice)
p 1.5 * 2.5, 1.5 * 2, 3 * 1.5, 1.5 > 0.5, (1.5 > 0.5 ? 1 : 0), 2 > 0.5
module Twice
  remove_method :*
  remove_method :>
end
p 1.5 * 2.5, 1.5 > 0.5

# private
class Float
  alias_method :__div, :/
  private def /(o) = :private_div
end
begin
  p 1.5 / 2.5
rescue NoMethodError => e
  p e.message
end
class Float
  public alias_method :/, :__div
  remove_method :__div
end
p 1.5 / 2.5

# Integer's operator redefined: Float op Integer is still Float's, Integer op Float is not
class Integer
  alias_method :__mul, :*
  def *(o) = :int_mul
end
r = [1.5 * 2, 2 * 1.5, 1.5 * 2.5]
class Integer
  alias_method :*, :__mul
  remove_method :__mul
end
p r, 2 * 1.5

# == redefined is != redefined
class Float
  alias_method :__eq, :==
  def ==(o) = true
end
r = [1.5 != 2.5, (1.5 != 2.5 ? 1 : 0), 1.5 != 2, 1.5 == 2.5]
class Float
  alias_method :==, :__eq
  remove_method :__eq
end
p r, 1.5 != 2.5, 1.5 == 2.5

# method_missing when the operator is gone
class Float
  alias_method :__ge, :>=
  undef_method :>=
  def method_missing(m, *a) = [:mm, m, a]
  def respond_to_missing?(*) = true
end
r = [1.5 >= 2.5, (1.5 >= 2.5 ? 1 : 0), 1.5 >= 1]
class Float
  remove_method :method_missing
  remove_method :respond_to_missing?
  alias_method :>=, :__ge
  remove_method :__ge
end
p r, 1.5 >= 2.5
