# Multiple assignment to constants, attributes and elements; the order of evaluation.
CA, CB = 1, 2
p CA, CB
CLK_1, CLK_2, CLK_3 = (1..3).map { |i| i * 12 }
p [CLK_1, CLK_2, CLK_3]
NB_1, NB_6 = [1, 6].map do |n|
  n * 2
end
p NB_1, NB_6

module M
  X, Y = :x, :y
  def self.xy; [X, Y]; end
end
p M.xy
X1, (X2, *X3), M::X4 = 1, [2, 3, 4], 5
p X1, X2, X3, M::X4
::Y1, Y2 = 3, 4
p Y1, Y2
*Z1, Z2 = 1, 2, 3
p Z1, Z2

$log = []
def t(x); $log << x; x; end
class O
  attr_reader :log
  def initialize; @log = []; end
  def foo=(v); @log << [:foo=, v]; 99; end
  def []=(*a); @log << [:[]=, *a]; 98; end
end
o = O.new
t(o).foo, t(o)[t(1)], (t(o).foo, t(M)::C), t(M)::D = t(1), t(2), [t(3), t(4)], t(5)
p $log.map { |x| x.equal?(o) ? :o : x }
p o.log
p M::C, M::D

# The value is the right-hand side.
p((o.foo, o[1] = 8, 9))
p((M::E, F = 1))
p M::E, F

# A private setter through self.
class P
  def set; self.v, self.w = 1, 2; [@v, @w]; end
  private
  def v=(x); @v = x; end
  def w=(x); @w = x; end
end
p P.new.set

# Into an element of the array being built.
a = [0, 0, 0]
a[0], a[2] = 7, 8
p a
h = {}
h[:a], h[:b] = 1
p h
