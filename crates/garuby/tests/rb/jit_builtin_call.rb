# Sends whose cache holds a builtin when the body is made: machine code calls the builtin by
# the cache alone (docs/jit.md 5.12).  Each case runs often enough to be compiled with its
# caches filled at thresholds above 1, then the method is changed under the body.

def hot(n = 40) = n.times.map { |i| yield i }.last

# 1. receivers that are no heap objects: a module, an Integer, a Float, a Symbol, nil, true
def m_sqrt(x) = Math.sqrt(x)
def i_abs(x) = x.abs
def f_floor(x) = x.floor
def s_to_s(x) = x.to_s
def n_to_a(x) = x.to_a
def i_pow(x, y) = x.pow(y)
p hot { |i| m_sqrt(i * i) }, hot { |i| i_abs(-i) }, hot { |i| f_floor(i + 0.5) }, hot { |i| s_to_s(:"s#{i}") }, hot { n_to_a(nil) }, hot { |i| i_pow(i, 2) }
p hot { |i| s_to_s(i.odd?) }, hot { |i| s_to_s(i) }, hot { |i| s_to_s(i * 0.5) }

# 2. heap objects: an Array, a String, a Hash
def a_first(a) = a.first
def a_rot(a) = a.rotate!(1)
def a_fetch(a, i) = a.fetch(i)
def s_up(s) = s.upcase
def h_key(h, k) = h.key?(k)
ary = [1, 2, 3]
p hot { a_first(ary) }, hot { a_rot(ary) }, hot { |i| a_fetch(ary, i % 3) }, hot { |i| s_up("ab#{i}") }, hot { |i| h_key({ 1 => 2 }, i) }

# 3. the receiver's class changes at one site
def poly(x) = x.to_s
vals = [1, 2.5, :s, nil, "str", [1], true, 1 << 70, 1..2, Object]
p hot(60) { |i| poly(vals[i % vals.size]) }
p vals.map { |v| poly(v) }

# 4. the builtin is redefined after the body is made; then removed again
p hot { |i| i_abs(-i) }
class Integer
  alias_method :abs_before, :abs
  def abs = :redefined
end
p i_abs(-3), hot { |i| i_abs(-i) }
class Integer
  alias_method :abs, :abs_before
end
p i_abs(-3), hot { |i| i_abs(-i) }

# 5. prepend, a singleton method, method_missing after undef (garuby has no refinements)
module Loud
  def first = [:loud, super]
end
p hot { a_first(ary) }
Array.prepend(Loud)
p a_first(ary), hot { a_first([7]) }
module Loud
  remove_method :first
end
p a_first(ary)
single = [5, 6]
def single.first = :single
p a_first(single), a_first(ary), a_first(single)
def m_cbrt(x) = Math.cbrt(x)
p hot { |i| m_cbrt(i * i * i) }
def Math.cbrt(x) = [:mine, x]
p m_cbrt(8)
class << Math
  remove_method :cbrt
end
p((m_cbrt(8) rescue [$!.class, $!.message]))
def u_frozen(x) = x.frozen?
p hot { |i| u_frozen(i) }
class Integer
  undef_method :frozen?
  def method_missing(name, *args) = [:missing, name, args]
  def respond_to_missing?(*) = true
end
p u_frozen(3), hot { |i| u_frozen(i) }
class Integer
  remove_method :method_missing, :respond_to_missing?
end
p((u_frozen(3) rescue [$!.class, $!.message]))

# 6. errors of the builtin: the number of arguments, their types, a frozen receiver; the
# message and the line of the backtrace
def bad_argc(a) = a.rotate!(1, 2)
def bad_type(a) = a.fetch(:x)
def bad_index(a) = a.fetch(99)
def bad_sqrt(x) = Math.sqrt(x)
def frozen_rot(a) = a.rotate!(1)
def err
  yield
rescue => e
  [e.class, e.message, e.backtrace.map { |l| l[/:(\d+):in/, 1] }.first(3)]
end
40.times { err { bad_argc(ary) } }
p err { bad_argc(ary) }
40.times { err { bad_type(ary) } }
p err { bad_type(ary) }, err { bad_index(ary) }
40.times { |i| bad_sqrt(i) }
p err { bad_sqrt(-1) }, err { bad_sqrt("x") }, err { bad_sqrt(nil) }
fz = [1, 2].freeze
40.times { frozen_rot([1, 2]) }
p err { frozen_rot(fz) }, fz

# 7. a builtin that calls Ruby (`<=>`, `to_s`, `each`), that raises through it, that allocates
class Cmp
  include Comparable
  attr_reader :v
  def initialize(v) = @v = v
  def <=>(o) = v <=> o.v
  def to_s = "c#{@v}"
  def inspect = "#<Cmp #{@v}>"
end
class Bad < Cmp
  def <=>(o) = raise(ArgumentError, "no order")
end
def a_max(a) = a.max
def a_join(a) = a.join
def a_dup(a) = a.dup
cs = [Cmp.new(2), Cmp.new(5), Cmp.new(3)]
p hot { a_max(cs) }, hot { a_join(cs) }, hot { a_dup(cs) }.size
p err { a_max([Bad.new(1), Bad.new(2)]) }
def churn(n) = (s = []; n.times { |i| s = a_dup([i, s.size, "x" * 10]) }; s)
p churn(300)

# 8. through send / public_send / Method#call / a Symbol's proc; a private builtin
def by_send(x) = x.send(:abs)
def by_public_send(x) = x.public_send(:abs)
def by_method(m, x) = m.call(x)
def priv(x) = x.puts("no")
def fcall_priv = format("%03d", 7)
p hot { |i| by_send(-i) }, hot { |i| by_public_send(-i) }, hot { |i| by_method(Math.method(:sqrt), i * i) }, hot { |i| [-i].map(&:abs) }
p err { priv(1) }, hot { fcall_priv }
40.times { err { priv(1) } }
p err { priv(1) }
def by_public_send_priv(x) = x.public_send(:format, "%d", 1)
p err { by_public_send_priv(1) }

# 9. the value of a builtin in a loop, as an operand, and as a condition
def loop_sum(n)
  s = 0.0
  i = 0
  while i < n
    s += Math.sqrt(i) if i.even?
    i += 1
  end
  s.round(3)
end
p loop_sum(2000)
