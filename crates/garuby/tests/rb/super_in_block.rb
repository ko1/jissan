# super without arguments in a block passes the method's parameters (their current values)
# and the method's block.
class Base
  def m(a, b = 2, *r, k: 3, &blk) = [a, b, r, k, blk ? blk.call : nil]
  def n(x) = x
end
class Sub < Base
  def m(a, b = 2, *r, k: 3)
    a = :changed
    [1].map { super }.first
  end
  def n(x) = [1].each { |_| return proc { super }.call }
end
p Sub.new.m(1)
p Sub.new.m(1, 5, 6, k: 7) { :given }
p Sub.new.n(9)

# In a block in a block, with keywords only.
class KBase
  def kw(x:, **rest) = [x, rest]
end
class KSub < KBase
  def kw(x:, **rest)
    [[1].map { [2].map { super }.first }.first, x]
  end
end
p KSub.new.kw(x: 1, y: 2)

# A lambda.
class LSub < Base
  def n(x)
    l = -> { super }
    x = 10
    l.call
  end
end
p LSub.new.n(1)
