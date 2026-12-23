# Integer#>>, even?, odd?, zero?, -@, ~, succ, pred as instructions; << to an Array whose
# elements are in a large block.
class Num; def initialize(n) = @n = n; def to_int = @n; def coerce(o) = [o, @n]; end
def shr(a, b) = a >> b
def shr3(a) = a >> 3
def shr0(a) = a >> 0
def shr62(a) = a >> 62
def shr63(a) = a >> 63
def shr99(a) = a >> 99
def shrm(a) = a >> -2
def one_shr(b) = 1000 >> b
def two = 100 >> 2
def even(a) = a.even?
def odd(a) = a.odd?
def zero(a) = a.zero?
def neg(a) = -a
def inv(a) = ~a
def succ(a) = a.succ
def pred(a) = a.pred
def cond(a) = a.even? ? "even" : a.zero? ? "zero" : a.odd? ? "odd" : "none"
def mix(a) = (-a >> 1) + (~a & 7) - (a.succ.odd? ? a.pred : 0)
def drop(a, b)
  a >> b
  -a
  a.even?
  1
end
def try
  yield
rescue Exception => e
  "#{e.class}: #{e.message}"
end
INTS = [0, 1, -1, 2, -2, 7, -7, 8, 1000, -1000, 2**31, -2**31, 2**61, -2**61, 2**62 - 1, -2**62, 2**62, -2**62 - 1, 2**64, -2**64, 2**100 + 1]
WIDTHS = [0, 1, 2, 5, 31, 32, 61, 62, 63, 64, 65, 200, -1, -2, -64, 2**62, 2**64]
OTHERS = [1.5, -0.0, nil, "s", :a, Num.new(2), 3r]
ONE = %i[shr3 shr0 shr62 shr63 shr99 shrm one_shr even odd zero neg inv succ pred cond mix]
def table
  INTS.map do |a|
    r = [a]
    WIDTHS.each { |b| r << try { shr(a, b) } }
    ONE.each { |m| r << try { send(m, a) } if m != :one_shr || a.abs < 100 }
    r
  end
end
# Fixnums only first, so that the bodies are made for them
100.times { |i| ONE.each { |m| send(m, m == :one_shr ? i % 20 : i - 50) }; shr(i - 50, i % 9); drop(i, 1); two }
first = table
p two
first.each { |r| p r }
20.times { table == first or raise "changed" }
OTHERS.each { |x| (ONE + []).each { |m| r = try { send(m, x) }; puts "#{m} #{x.class} #{r.is_a?(Float) || r.is_a?(Integer) || r.is_a?(Rational) || r == true || r == false ? r : r.class == String ? r[0, 60] : r.class}" } }
OTHERS.each { |x| puts "shr #{x.class} #{try { shr(100, x) }}" }
p try { drop(1, -2**62) }.class # (which error is up to the memory)
# a loop with a width that changes to one that leaves
def scan(n)
  s = 0
  i = 0
  while i < n
    s += (1 << 40) >> i
    s ^= 1 if (s >> 3).odd?
    i += 1
  end
  s
end
p scan(100), scan(30)
# redefined in the middle
def run(a) = [a >> 1, a.even?, a.odd?, a.zero?, -a, ~a, a.succ, a.pred]
50.times { run(6) }
p run(6)
class Integer
  %i[>> even? odd? zero? -@ ~ succ pred].each { |m| alias_method "old_#{m}", m }
end
class Integer
  def even? = :my_even
  def zero? = :my_zero
end
p run(6)
class Integer
  def >>(n) = [:shr, n]
  def odd? = :my_odd
  def -@ = :my_neg
  def ~ = :my_inv
  def succ = :my_succ
  def pred = :my_pred
end
p run(6), run(2**70)
class Integer
  %i[>> even? odd? zero? -@ ~ succ pred].each { |m| alias_method m, "old_#{m}" }
end
50.times { run(6) }
p run(6)
class Integer
  private def even? = 1
end
p try { run(6) }
class Integer
  public def even? = self & 1 == 0
end

# << past 511 elements
def fill(a, n)
  i = 0
  while i < n
    a << i
    i += 1
  end
  a
end
def push(a, x) = a << x
a = fill([], 5000)
p a.size, a.sum, a[511], a[512], a[-1]
[509, 510, 511, 512, 513, 1023, 1024, 4095].each do |n|
  a = Array.new(n, 1)
  b = Array.new(n) { |i| i }
  20.times { |i| push(a, i); push(b, a) if i == 3 }
  p [n, a.size, a.sum, a.last(3), b.size, b.last.equal?(a)]
end
a = fill([], 3000)
2990.times { a.pop }
fill(a, 700)
p a.size, a.sum
a = fill([], 600)
a.freeze
p try { push(a, 1) }, a.size
class Sub < Array; def <<(x) = super(x * 2); end
p fill(Sub.new(Array.new(600, 0)), 5).last(5)
# what is pushed is moved by collections, the block is not
a = []
2000.times { |i| push(a, "x#{i}") }
p a.size, a[0], a[511], a[512], a[1999], a.uniq.size
class Array
  alias old_push <<
  def <<(x) = old_push(x).old_push(x)
end
p push(Array.new(600, 0), 7).size
