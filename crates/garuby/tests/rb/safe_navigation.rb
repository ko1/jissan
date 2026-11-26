# a&.b: nil if a is nil (the arguments and the block are not evaluated)
class Box
  attr_accessor :v
  def initialize(v) = @v = v
  def add(n) = @v + n
  def each_v = yield(@v)
end

def noisy(x)
  puts "evaluated #{x}"
  x
end

b = Box.new(1)
n = nil
p b&.v
p n&.v
p b&.add(noisy(2))
p n&.add(noisy(3))
p b&.each_v { |x| x * 10 }
p n&.each_v { |x| raise "not called" }
p false&.to_s
p 0&.succ

# chains: each &. tests the value before it
p b&.v&.succ
p n&.v&.succ

# a&.b = v, a&.b op= v, ||=, &&=
b&.v = 5
p b.v
n&.v = noisy(6)
p(n&.v = 7)
b&.v += 1
p b.v
p(n&.v += noisy(1))
b.v = nil
b&.v ||= 9
p b.v
p(n&.v ||= 1)
b&.v &&= 10
p b.v
p(n&.v &&= 1)

# in a method, with the receiver from a method call
def first_v(boxes) = boxes.first&.v
p first_v([Box.new(:a)])
p first_v([])

# the receiver is evaluated once
def counted
  @count += 1
  Box.new(@count)
end
@count = 0
counted&.v += 100
p @count
