o = Object.new
p(o <=> o, o <=> 1)
class NoCmp
  include Comparable
end
a = NoCmp.new
b = NoCmp.new
p(a == a, a == b, a == 5)
class Eq2
  def initialize(v) = @v = v
  attr_reader :v
  def ==(other) = other.is_a?(Eq2) && v == other.v
end
p(Eq2.new(Array.new(30) { "x" }) <=> Eq2.new(Array.new(30) { "x" }), Eq2.new(1) <=> Eq2.new(2))
