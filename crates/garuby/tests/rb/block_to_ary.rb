# A block of several parameters given one value that is not an Array spreads its to_ary.
class Pair
  def initialize(a, b)
    @a = a
    @b = b
  end

  def to_ary
    [@a, @b]
  end
end

class NilAry
  def to_ary = nil
end

class BadAry
  def to_ary = 1
end

class NoAry; end

def y(v) = yield(v)

[Pair.new(1, 2)].each { |a, b| p [a, b] }
y(Pair.new(3, 4)) { |a, b| p [a, b] }
y(Pair.new(3, 4)) { |a| p a.class }
y(Pair.new(3, 4)) { |*a| p a.size }
y(Pair.new(3, 4)) { |a, *r| p [a, r] }
y(Pair.new(5, 6)) { |a, b = :d| p [a, b] }
y(Pair.new(5, [7, 8])) { |a, (b, c)| p [a, b, c] }
y(NilAry.new) { |a, b| p [a.class, b] }
y(NoAry.new) { |a, b| p [a.class, b] }
y(1) { |a, b| p [a, b] }
begin
  y(BadAry.new) { |a, b| p [a, b] }
rescue TypeError => e
  puts "TypeError: #{e.message}"
end

# the slow path of the parameters (post, keywords, &b)
y(Pair.new(9, 10)) { |a, *r, z| p [a, r, z] }
y(Pair.new(9, 10)) { |a, b, k: 1| p [a, b, k] }
y(Pair.new(9, 10)) { |a, b, &blk| p [a, b, blk] }
y(NilAry.new) { |a, b, k: 1| p [a.class, b, k] }

# a Proc and a lambda
p proc { |a, b| [a, b] }.call(Pair.new(11, 12))
begin
  lambda { |a, b| [a, b] }.call(Pair.new(11, 12))
rescue ArgumentError => e
  puts "ArgumentError: #{e.message}"
end

# many calls: the spread values and the block's self survive collections
class Acc
  def initialize = @out = []
  def run
    200.times { |i| y(Pair.new("a#{i}", [i])) { |a, b| @out << a << b } }
    @out
  end
end
out = Acc.new.run
p out.size, out.first(4), out.last
