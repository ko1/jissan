# `...` (and `*` / `**` used in blocks), and `super` without arguments passing on *rest
# and the keywords.

def target(*a, **k, &b) = [a, k, b ? b.call : nil]

def f(...) = target(...)
def lead(x, ...) = target(:lead, x, ...)
p f, f(1, 2), f(1, k: 2), f { :blk }, f(3, j: 4) { :b }
p lead(1), lead(1, 2, z: 3) { :c }
def in_block(...) = proc { target(...) }.call
p in_block(1, 2, x: 3)
def in_map(...) = [1].map { target(...) }.first
p in_map(4) { :blk }
def nested(...) = [1].map { [2].map { target(...) } }
p nested(9, y: 8)
def star_in_block(*) = [1].map { target(*) }
def kw_in_block(**) = [1].map { target(**) }
p star_in_block(1, 2), kw_in_block(a: 1)
def safe(x, ...) = x&.push(...)
p safe([0], 1, 2), safe(nil, 1)

class P
  def m(*a, **k, &b) = [a, k, b ? b.call : nil]
  def n(a, b = 2, *c, d, e:, f: 6, **g) = [a, b, c, d, e, f, g]
end
class C < P
  def m(...) = super(...)
end
class D < P
  def m(x, ...) = super
end
class E < P
  def m(a, *r) = super
  def n(a, b = 2, *c, d, e:, f: 6, **g)
    a = :changed
    super
  end
end
class F < P
  def m(**) = super
  def n(a, d, e:) = super
end
p C.new.m(1, k: 2) { :blk }, C.new.m
p D.new.m(1, 2, k: 3) { :d }
p E.new.m(1, 2, 3), E.new.n(1, 9, e: 5), E.new.n(1, 2, 3, 4, e: 5, f: 7, z: 8)
p F.new.m, F.new.m(q: 1), F.new.n(1, 2, e: 3)
