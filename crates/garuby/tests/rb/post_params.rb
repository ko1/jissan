# Required parameters after optional ones or *rest.
def m(a, *r, b) = p([a, r, b])
m(1, 2)
m(1, 2, 3, 4)
def m2(a, b = 2, c) = p([a, b, c])
m2(1, 3)
m2(1, 5, 3)
def m3(a, b = 2, *r, c, d, k: 0) = p([a, b, r, c, d, k])
m3(1, 2, 3)
m3(1, 2, 3, 4, 5, 6, k: 7)
m3(1, 2, 3, {z: 1})
def m4(*, b) = b
p m4(1, 2, 3)
def m5(a = 1, b = 2, c) = p([a, b, c])
m5(9)
m5(8, 9)
begin; m(1); rescue ArgumentError => e; p e.message; end
begin; m2(1, 2, 3, 4); rescue ArgumentError => e; p e.message; end
begin; m3(1, 2); rescue ArgumentError => e; p e.message; end
def s(*a) = m(*a)
s(1, 2, 3)

# Blocks: missing ones are nil, extra ones are dropped, one Array is spread.
proc { |a, *r, b| p [a, r, b] }.call(1)
proc { |a, *r, b| p [a, r, b] }.call(1, 2)
proc { |a, *r, b| p [a, r, b] }.call(1, 2, 3, 4)
proc { |a, b = 9, c| p [a, b, c] }.call(1)
proc { |a, b = 9, c| p [a, b, c] }.call(1, 2)
proc { |a, b = 9, c| p [a, b, c] }.call(1, 2, 3, 4)
proc { |a, b = 9, *r, c, d| p [a, b, r, c, d] }.call(1, 2, 3)
proc { |a, b = 9, *r, c, d| p [a, b, r, c, d] }.call(1, 2, 3, 4, 5, 6)
[[1, 2, 3]].each { |a, *r, b| p [a, r, b] }
[[1, 2, 3], [4]].each { |*r, b| p [r, b] }
def y = yield(1, 2, 3)
y { |a, *, b| p [a, b] }
y { |*, b| p b }
x = 10
y { |a, *r, b| x += b }
p x

# Lambdas check the arguments.
l = ->(a, *r, b) { p [a, r, b] }
l.(1, 2)
l.call(1, 2, 3)
begin; l.(1); rescue ArgumentError => e; p e.message; end
l2 = lambda { |a, b = 5, c| p [a, b, c] }
l2.(1, 2)
begin; l2.(1, 2, 3, 4); rescue ArgumentError => e; p e.message; end
