# Keyword parameters of blocks and lambdas.
def y2 = yield({k: 2})
def y3 = yield(1, {k: 2})
y2 { |k: 0| p [k] }
y2 { |a, k: 0| p [a, k] }
y3 { |a, k: 0| p [a, k] }
pr = proc { |a, k: 0, &b| p [a, k, b ? b.call : nil] }
pr.call(1, k: 3) { :blk }
pr.call(1)
pr.call([5, 6], k: 3)
pr.call([5, 6])
pr.call
l = ->(a, k: 0, &b) { p [a, k, b&.call] }
l.call(1, k: 4) { :lb }
l.(2)
l3 = ->(k:, **r) { p [k, r] }
l3.(k: 1, z: 2)
h = {k: 5}
l3.(**h)
begin; l.call(1, z: 1); rescue ArgumentError => e; p e.message; end
begin; pr.call(1, z: 1); rescue ArgumentError => e; p e.message; end
begin; proc { |k:| k }.call; rescue ArgumentError => e; p e.message; end
begin; l3.call; rescue ArgumentError => e; p e.message; end
[1, 2].each { |x, k: 1, &b| p [x, k, b] }
[[1, 2]].each { |x, y, k: 1| p [x, y, k] }
[[1, {k: 2}]].each { |x, k: 1| p [x, k] }
[[1, 2, 3]].each { |a, k: 1, **kw| p [a, k, kw] }
[[1, 2]].each { |a, b = 5, k: 1| p [a, b, k] }
x = 0
[1, 2].each { |v, by: 10| x += v * by }
p x
def kd(&b) = b.call(1, d: 4)
p(kd { |a, d: (a + 1), e: (d * 2)| [a, d, e] })

# arity
p proc { |x, y:| }.arity
p proc { |x, y: 1| }.arity
p lambda { |x, y: 1| }.arity
p lambda { |x, y:| }.arity
p lambda { |x, **k| }.arity
p proc { |**k| }.arity
p ->(x, y:, z: 1) { }.arity
p ->(a, b, k1:, k2: 2, **r) { }.arity
p proc { |a = 1| }.arity
p proc { |a, b = 1| }.arity
p lambda { |a, b = 1| }.arity
p proc { |a, *r, b| }.arity
p proc { |a, b = 1, c| }.arity
p lambda { |a, b = 1, c| }.arity
p proc { |&b| }.arity
p proc { |x, &b| }.arity
