# Array#&, |, - and union / intersection / difference compare elements with eql?: Bignum, Rational, Complex, Array, Hash, Range, Struct, an object with eql?.
#   [2**70] & [2**70]   actual (garuby 766e19c): []  (and [1r] | [1r] gave 2 elements, [1r] - [1r] gave [1r])
#   expected:           [1180591620717411303424]
# Enumerable#count(obj) / include?(obj) take an identical object as equal (a NaN): [nan].count(nan) actual 0, expected 1.
class E; attr_reader :v; def initialize(v) = @v = v; def hash = @v.hash; def eql?(o) = o.is_a?(E) && @v == o.v; def inspect = "E#{@v}"; end
class EO; attr_reader :v; def initialize(v) = @v = v; def eql?(o) = o.is_a?(EO) && @v == o.v; def inspect = "EO#{@v}"; end
S = Struct.new(:a)
def pairs(i)
  [[2**70 + i, 2**70 + i], [Rational(i, 3), Rational(i, 3)], [Complex(i, 2), Complex(i, 2)], [[i, [2**70]], [i, [2**70]]],
   [S.new(2**70 + i), S.new(2**70 + i)], [E.new(i), E.new(i)], [EO.new(i), EO.new(i)], [{a: i}, {a: i}], [(i..2), (i..2)],
   ["s#{i}", "s#{i}".dup], [0.0, -0.0], [i, i.to_f], [1.5 + i, 1.5 + i]]
end
def one(i)
  pairs(i).map { |x, y|
    a = [x]; b = [y]
    [a & b, a | b, a - b, a.union(b), a.intersection(b), a.difference(b), (a + b).uniq.size, a.include?(y), a.index(y), a.count(y)]
  }
end
nan = Float::NAN
p [nan] & [nan], [nan] | [nan], [nan] - [nan], [nan].count(nan), [nan].include?(nan), [nan].index(nan), (1..3).each_entry.count(1)
r = nil
300.times { |i| r = one(i % 7) }
p r
big = (1..20).map { |i| i.odd? ? 2**70 + i : E.new(i) }
copy = big.map { |x| x.is_a?(E) ? E.new(x.v) : x + 0 }
p big & copy == big, (big | copy).size, big - copy, (big.first(5) & copy.last(5)).size
