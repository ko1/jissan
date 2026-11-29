# Enumerator::Lazy: streaming over an infinite source, allocating blocks, inspect, size
p (1..).lazy.map { |x| x * 2 }.first(3)
p (1..).lazy.select(&:even?).map { |x| x.to_s * 2 }.first(3)
p (1..).lazy.reject(&:odd?).take(3).to_a
p (1..).lazy.take_while { |x| x < 5 }.to_a
p (1..10).lazy.drop(7).to_a, (1..10).lazy.drop_while { |x| x < 9 }.force
p (1..).lazy.filter_map { |x| [x] * 2 if x.even? }.first(2)
p (1..).lazy.flat_map { |x| [x, -x] }.first(5)
p [1, nil, 2, nil].lazy.compact.to_a, [1, 1, 2, 3, 3].lazy.uniq.to_a
p (1..).lazy.with_index.first(2), (1..3).lazy.each_with_index.map { |a, i| a * i }.to_a
p (1..3).lazy.with_index(1) { |x, i| x }.to_a
p (1..3).lazy.zip([4, 5], 7..).to_a
p ["a", "bb", "c"].lazy.grep(/b/).to_a, [1, "a"].lazy.grep_v(Integer).to_a
p (1..3).lazy.eager.class, (1..3).lazy.lazy.class
p (1..3).lazy, (1..3).lazy.map {}.select {}, (1..3).lazy.take(2), (1..3).lazy.with_index(2)
p (1..3).lazy.size, (1..3).lazy.map {}.size, (1..3).lazy.select {}.size, (1..3).lazy.take(2).size
p({ a: 1, b: 2 }.lazy.map { |k, v| v }.to_a)
class Inf
  include Enumerable
  def each
    i = 0
    loop { yield i; i += 1 }
  end
end
p Inf.new.lazy.map { |x| [x] * 3 }.select { |a| a[0].even? }.first(2)
p Inf.new.lazy.take(0).to_a
begin
  (1..3).lazy.map
rescue ArgumentError => e
  p e.message
end
p Enumerator::Lazy.new(1..3) { |y, v| y << v * 3 }.to_a
