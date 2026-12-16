# Numeric generic methods, Float#floor/ceil/truncate/round with digits and half:, to_int indexes, Range#step over objects, String#<< Integer
class N < Numeric
  attr_reader :v
  def initialize(v) = (@v = v)
  def <(o) = @v < (o.is_a?(N) ? o.v : o)
  def >(o) = @v > (o.is_a?(N) ? o.v : o)
  def ==(o) = @v == (o.is_a?(N) ? o.v : o)
  def coerce(o) = [N.new(o), self]
  def -@ = N.new(-@v)
  def +(o) = N.new(@v + (o.is_a?(N) ? o.v : o))
  def -(o) = N.new(@v - (o.is_a?(N) ? o.v : o))
  def *(o) = N.new(@v * (o.is_a?(N) ? o.v : o))
  def /(o) = N.new(@v / (o.is_a?(N) ? o.v : o))
  def floor = N.new(@v.floor)
  def to_i = @v.to_i
  def to_f = @v.to_f
  def to_s = "N(#{@v})"
end
p N.new(7).zero?, N.new(0).zero?, N.new(0).nonzero?, N.new(5).nonzero?.to_s
p N.new(-3).negative?, N.new(3).positive?, N.new(7).integer?, N.new(7).to_int
p N.new(7).div(2).to_s, N.new(7).divmod(2).map(&:to_s), N.new(7).modulo(3).to_s
p N.new(7).fdiv(2), (+N.new(3)).to_s, N.new(1).finite?, N.new(1).infinite?
class Deg < Numeric
  def initialize(f) = (@f = f)
  def to_f = @f
end
p Deg.new(2.7).floor, Deg.new(2.7).ceil, Deg.new(2.4).round, Deg.new(2.7).truncate, Deg.new(-2.7).floor, Deg.new(-2.7).ceil
p Deg.new(3.14159).floor(2), Deg.new(3.14159).ceil(2), Deg.new(3.14159).round(2)
x = 3.14159
p x.floor(2), x.ceil(2), x.truncate(2), (-x).floor(2), (-x).ceil(2), (-x).truncate(2)
p 12345.678.floor(-2), 12345.678.ceil(-2), 12345.678.truncate(-2), 0.5.floor(1), 1e300.floor(5), 1.5.floor(20)
p 2.5.round(half: :even), 2.5.round(half: :down), 2.5.round(half: :up), 2.5.round(half: nil), (2.5.round(half: :x) rescue $!.class)
p 25.0.round(-1, half: :even), 0.125.round(2, half: :even), 0.125.round(2, half: :down), 1.15.round(1), 1e300.round(2)
p 2.2250738585072014e-308.round(308), 2.2250738585072014e-308.round(309)
d = Object.new
def d.to_int = 2
p 3.14159.round(d), 3.14159.floor(d), 3.14159.ceil(d)
class Idx
  def initialize(n) = (@n = n)
  def to_int = @n
end
a = [0, 1, 2]
a[Idx.new(1)] = :x
a[Idx.new(0), Idx.new(2)] = [:r1, :r2]
p a, a[Idx.new(1)], a[Idx.new(0), Idx.new(2)]
b = [1, 2, 3]
b.fill(0, Idx.new(1))
p b
class MyInteger
  def initialize(n) = (@num = n)
  def to_int = @num
  def <=>(n) = @num <=> n.to_int
  def +(n) = MyInteger.new(@num + n.to_int)
end
n = 0
Range.new(MyInteger.new(1), MyInteger.new(9)).step(2) { |v| n += v.to_int }
p n
r = []
("a".."e").step(2) { |v| r << v }
(:a..:e).step(2) { |v| r << v }
p r
s = +"base"
s << 65 << 0x3042
p s, (s << -1 rescue $!), (s << 2**70 rescue $!)
p s.concat(66, 67), s.concat(s, s).size
