# A multiple assignment and a destructured parameter take the elements of `to_ary` of a non-Array.
class Pair
  def initialize(a, b) = (@a, @b = a, b)
  def to_ary
    puts "to_ary"
    [@a, @b]
  end
end
a, b = Pair.new(1, 2)
p [a, b]
a, (b, c) = 0, Pair.new(3, 4)
p [a, b, c]
x, *y = Pair.new(5, 6)
p [x, y]
def ds((m, n)) = [m, n]
p ds(Pair.new(7, 8))

class NilAry
  def to_ary = nil
end
o = NilAry.new
a, b = o
p [a.equal?(o), b]

class BadAry
  def to_ary = 1
end
begin
  a, b = BadAry.new
rescue TypeError => e
  # (master says "into Array", 4.0.10 "to Array")
  p e.class
end

class NoAry; end
a, b = NoAry.new
p [a.class, b]
a, b = 1
p [a, b]
a, b = nil
p [a, b]

class Raises
  def to_ary = raise(ArgumentError, "no")
end
begin
  a, b = Raises.new
rescue ArgumentError => e
  p e.message
end
# The value of the assignment is the right side itself.
p((a, b = Pair.new(1, 2)).class)
