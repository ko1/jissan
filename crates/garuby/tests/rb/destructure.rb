# Nested multiple assignment, targets after *rest, and destructured parameters.

a, (b, c), d = 1, [2, 3], 4
p [a, b, c, d]
a, (b, (c, *d)), e = 1, [2, [3, 4, 5]], 6
p [a, b, c, d, e]
a, (b, c) = 1, 2
p [a, b, c]

*init, last = [1, 2, 3, 4]
p [init, last]
*x, y, z = [1]
p [x, y, z]
f, *m, g = 1, 2
p [f, m, g]
f, *m, g, h = 1, 2, 3, 4, 5, 6
p [f, m, g, h]
*, q = 1, 2, 3
p q
i, (*j, k), l = 0, [1, 2, 3], 4
p [i, j, k, l]
@iv, *$gv, @iw = 7, 8, 9, 10
p [@iv, $gv, @iw]

def m1(a, (b, c), d = 1) = [a, b, c, d]
p m1(1, [2, 3]), m1(1, 2, 3), m1(1, [2, 3, 4], 5)
def m2((a, *b), *r, (c, d)) = [a, b, r, c, d]
p m2([1, 2, 3], 4, 5, [6, 7]), m2(1, 2)
def m3((a, b), c = a) = [a, b, c]
p m3([1, 2]), m3(5)
def m4(x, (y, (z, w))) = [x, y, z, w]
p m4(1, [2, [3, 4]])

p({ a: 1, b: 2 }.each_with_object([]) { |(k, v), acc| acc << [v, k] })
p [[1, [2, 3]], [4, [5, 6]]].map { |a, (b, c)| a + b + c }
p [[[1, 2], 3]].map { |(a, b), c| [a, b, c] }
p [[1, 2], [3, 4]].map { |(a, b)| a * b }
p [[1, 2, 3]].map { |(a, *b)| [a, b] }
p [[1, 2, 3]].map { |(*a, b)| [a, b] }
p proc { |(_, _)| _ }.call([1, 2])
p proc { |(a, b), c| }.arity, lambda { |(a, b), c| }.arity, proc { |(a, b)| }.arity
l = lambda { |(a, (*b, c)), d = 1| [a, b, c, d] }
p l.call([1, [2, 3, 4]]), l.call([1, 5], 6)
p proc { |(a, b), c = (a * 10), *r| [a, b, c, r] }.call([5, 6])
p proc { |(x, y), z = x, *r| [x, y, z, r] }.call([1, 2], nil, 9)
def yl = yield([1, 2], 3)
p(yl { |(a, b), c| [a, b, c] })
p(yl { |(a, b)| [a, b] })
p [[1, 2]].map { |(a, b)| -> { a + b }.call }
def m5((a, b)) = [1].map { a + b }
p m5([3, 4])
