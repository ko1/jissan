# The lone `*x` argument of a send passes an Array without copying it; the callee must
# still see its own copy of the elements.
def rest(*a)
  a << :added
  a
end
def two(x, y) = [x, y]
arr = [1, 2]
p rest(*arr), arr
p two(*arr), arr
p send(:two, *[:two, 3]), [:two, 3]
ops = [[:two, 5, 6], [:rest, 7]]
2.times { ops.each { |op| p send(*op) } }
p ops
def mutate(*a) = a.map!(&:to_s)
b = [1, 2, 3]
p mutate(*b), b
class Sub < Array; end
s = Sub[4, 5]
p rest(*s), s, rest(*s).class
p rest(*nil), rest(*(1..3)), rest(*"str")
h = Hash.new
def kw(**k) = k
p kw(**h)
def blk(*a) = yield(a)
p blk(*arr) { |x| x << 9 }, arr
pr = proc { |*a| a << 0 }
p pr.call(*arr), arr
q = [:to_s]
p 12.public_send(*q), 12.send(*[:+, 1])
c = [3, 1, 2]
p c.push(*c), c
d = [1]
p d.concat(*[d, d]), d
