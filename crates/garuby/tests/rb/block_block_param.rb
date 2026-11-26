# &b parameters of blocks and lambdas: the block given to the block.
pr = proc { |a, &b| p [a, b ? b.call(a) : nil] }
pr.call(1) { |x| x * 10 }
pr.call(2)
pr.(3) { |x| x + 1 }
pr.call([4, 5]) { |x| x }
l = ->(a, &b) { b&.call(a) }
p l.call(6) { |x| [x] }
p l.(7)
l2 = lambda { |&b| b }
p l2.call
p l2.call { 1 }.call
p l2.call { |x, y| }.arity
[1, 2].each { |x, &b| p [x, b] }
[[1, 2]].each { |x, &b| p x }
def y = yield(1, 2)
y { |*a, &b| p [a, b] }

# The block's own &b is not the block of the method around it.
def m
  [1].each { |x, &b| p [x, b, block_given?, yield] }
end
m { :outer }

# A block passed on with &.
pr2 = proc { |&b| [1, 2].map(&b) }
p pr2.call { |x| x * 3 }
sq = proc { |x| x * x }
p pr2.call(&sq)
p pr2.call(&:to_s)
