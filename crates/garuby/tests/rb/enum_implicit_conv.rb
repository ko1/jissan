# Enumerable#take/drop/each_slice/each_cons convert n with to_int; Hash#update/merge convert with to_hash;
# find_index without a block is an Enumerator; Integer#chr (one byte).
class E
  include Enumerable
  def each; yield 1; yield 2; yield 3; yield 4; end
end
class TI; def to_int; 2; end; end
class BadInt; def to_int; "x"; end; end
class TH; def to_hash; { x: 9 }; end; end
class BadH; def to_hash; 1; end; end
e = E.new
p e.drop(TI.new), e.take(TI.new), e.drop(1.9), e.take(1.5)
p e.each_slice(TI.new).to_a, e.each_cons(TI.new).to_a
def t; yield; rescue => x; [x.class, x.message]; end
p t { e.drop(Object.new) }
p t { e.take(nil) }
p t { e.take("x") }
p t { e.drop(BadInt.new) }
p t { e.take(-1) }
p t { e.drop(-1) }
p t { e.each_slice(0) }
p t { e.each_cons(0) }
p t { e.each_slice(TI.new).size }
p({ a: 1 }.merge(TH.new))
h = { a: 1 }
h.update(TH.new, { b: 2 })
p h
p t { { a: 1 }.merge(5) }
p t { { a: 1 }.merge(nil) }
p t { { a: 1 }.merge(BadH.new) }
p e.find_index(3), e.find_index { |x| x > 1 }
p e.find_index.class, e.find_index.each { |x| x == 4 }
p 65.chr, 0.chr, 255.chr.bytes
p t { 256.chr }
p t { (-1).chr }
e = E.new
p e.inject(:+), e.inject(10, :+), e.inject { |a, b| a * b }, e.inject(2) { |a, b| a * b }
p e.reduce(:*), e.reduce(5, :-), e.reduce { |a, b| a - b }, e.reduce(1) { |a, b| a + b }
p [].inject(3) { }, [4].inject { raise }, e.inject("+"), (1..4).reduce(1, :*), e.inject(1, :+) { raise }
