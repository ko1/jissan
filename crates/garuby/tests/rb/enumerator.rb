# Iterators without a block return an Enumerator (the minimum: to_enum's form, next / peek).
e = 0x2000.step(0x2020, 8)
p e.size, e.to_a # (CRuby: an Enumerator::ArithmeticSequence; garuby: an Enumerator)
a = []
e.each { |x| a << x }
p a

# As Optcarrot's add_mappings takes them: an Integer or something with each.
def add(addr) = (addr.is_a?(Integer) ? [addr] : addr).each.map { |x| x + 1 }
p add(5), add(0x8000.step(0x8006, 2))

p 3.times, 3.times.to_a, 3.times.size, 3.times.map { |i| i * i }
p 1.upto(4).to_a, 4.downto(1).to_a, 1.upto(4).size, 4.downto(5).size
p 1.step(10, 4).size, 10.step(1, -3).to_a, 10.step(1, -3).size, 5.step(1).size
p [5, 6, 7].each.to_a, [5, 6].map, [5, 6].each.size, [5, 6, 7].each_index.to_a
p [5, 6].each_with_index.to_a, [5, 6].each_with_index.map { |x, i| x * i }
p [5, 6].each.with_index(1).to_a, [5, 6].map.with_index { |x, i| [x, i] }
p [5, 6].each.with_index(1).map { |x, i| x + i }
p (1..7).each_slice(3).to_a, (1..7).each_slice(3).size, (1..4).each_cons(2).to_a, (1..4).each_cons(2).size
p (1..3).each.to_a, (1..3).map.to_a, (1..6).select.to_a, (1..3).reverse_each.to_a
p [1, 2, 3, 4].select.with_index { |x, i| i.odd? }
p({a: 1, b: 2}.each.to_a, {a: 1, b: 2}.each_key.to_a, {a: 1, b: 2}.each_value.to_a, {a: 1}.each.size)
p({a: 1, b: 2}.select.to_a, {a: 1, b: 2}.map.to_a)
p [1, 2, 3].each.first, [1, 2, 3].each.first(2), [1, 2, 3].each.include?(2), [4, 5].each.find { |x| x > 4 }
p [1, 2].each.each { |x| x }, 2.times.each { }

# break and return through an Enumerator
p [1, 2, 3].each.each { |x| break x * 10 if x == 2 }
def first_big(e) = e.each { |x| return x if x > 1 }
p first_big([1, 2, 3].each)

# to_enum / enum_for
class Tri
  def each3
    yield 1
    yield 2
    yield 3
  end
end
t = Tri.new.to_enum(:each3)
p t.to_a, t.size, Tri.new.enum_for(:each3) { 3 }.size, t.map { |x| x * 2 }

# next / peek / rewind (in a Fiber), loop ends at StopIteration
e = [10, 20, 30].each
p e.next, e.peek, e.next, e.next
begin
  e.next
rescue StopIteration => x
  p x.class, x.message
end
p e.rewind.next
w = [1, 2].each_with_index
p w.next, w.next
r = []
g = 3.times
loop { r << g.next }
p r
p loop { break 7 }
def gen
  yield 1
  yield 2, 3
end
ge = to_enum(:gen)
p ge.next, ge.next, ge.to_a
p [1, 2].zip(1.step), [:a, :b, :c].zip([1].each), [1, 2].zip([3, 4], 5.times)
e = [7, 8].each
e.next
p [1, 2].zip(e), e.next
