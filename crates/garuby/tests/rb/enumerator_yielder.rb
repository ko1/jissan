e = Enumerator.new { |y| y << 1 << 2; y.yield 3; y.yield 4, 5; :ret }
p e.to_a
p e.first(2)
p e.map { |x, z| [x, z] }
p e.each_with_index.to_a
p e.size
p Enumerator.new(3) { |y| y << 1 }.size
p e.each { }.class
p e.each.equal?(e)
p e.next, e.peek, e.next, e.next, e.next
begin
  e.next
rescue StopIteration => x
  p x.class
end
e.rewind
p e.next
a = []
y = Enumerator::Yielder.new { |v| a << v }
p((y << 1 << 2).equal?(y), a)
p y.yield(7)
b = y.to_proc
b.call(9)
p a
p Enumerator.new { |yy| [1, 2, 3].each(&yy) }.to_a
fib = Enumerator.new { |yy| a, b = 0, 1; loop { yy << a; a, b = b, a + b } }
p fib.first(10)
p fib.take(3)
p e.each { |v| break v if v == 2 }
begin
  Enumerator::Yielder.new
rescue LocalJumpError => x
  p x.class
end
# external iteration over a generator whose block allocates
g = Enumerator.new { |yy| 200.times { |i| yy << ["s#{i}", [i] * 3, {i => i.to_s}] } }
s = 0
200.times { s += g.next[1].size }
p s
begin
  g.next
rescue StopIteration
  p :done
end
class Gen < Enumerator
  def initialize(n) = super() { |yy| n.times { yy << _1 } }
end
p Gen.new(3).to_a
