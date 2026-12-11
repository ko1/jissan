p Enumerator::Lazy, Enumerator::Lazy.superclass
p [1, 2, 3].lazy.map { |x| x * 2 }.first(2)
begin; Enumerator::Nope; rescue NameError => e; p e.message; end
def t; yield; rescue ArgumentError; "AE"; end
p t { { a: 1 }.fetch }
p t { { a: 1 }.fetch(:a, 2, 3) }
p({ a: 1 }.fetch(:b, 99))
g = { a: 1, b: 2 }
p g.fetch_values(:a, :x) { |k| "missing:#{k}" }
class TA; def to_ary; [10, 20, 30]; end; end
p [1, 2].zip(TA.new)
out = []
p [1, 2].zip([3, 4]) { |x| out << x }
p out
e = Enumerator.product([1,2],[3,4])
p e, e.class, e.size
p Enumerator.product.to_a, Enumerator.product.size
p Enumerator.product(1..3, [1]).size
p Enumerator.product(1..Float::INFINITY, [1]).size
p Enumerator.product([1,2],[3]).map { |a, b| a + b }
p Enumerator::Product.new([1],[2]).to_a
begin; Enumerator.product([1], foo: 1); rescue => x; p x.class, x.message; end
p Enumerator.product([1,2],[3,4]).first(3)
out = []; Enumerator.product([1,2],[:a,:b]) { |c| out << c }; p out
