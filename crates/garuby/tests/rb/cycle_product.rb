p [1, 2].cycle.first(5)
p [1, 2].cycle(2).to_a
r = []
[1, 2, 3].cycle { |x| r << x; break if r.size == 7 }
p r
p [].cycle { |x| p x }
p [1, 2].cycle(-1) { |x| p x }
p [1, 2].product([3, 4])
p [1, 2].product
p [1, 2].product([3], [4, 5])
p [1, 2].product([])
s = []
p [1, 2].product([7]) { |c| s << c }
p s
p((1..3).cycle.first(4))
p((([1]).product(nil) rescue [$!.class, $!.message]))
a = (0..100).to_a
p((a.product(a, a, a, a, a, a, a, a, a, a) rescue [$!.class, $!.message]))
n = 0
p [1, 2].product([], [3]) { n += 1 }
p n
x = [1, 2, 3]; r = []
x.cycle { |v| r << v; x.clear }
p r
p [1, 2].cycle.inspect, [1, 2].cycle(2).inspect, [1, 2].cycle(3).size, [1, 2].cycle.size, [].cycle.size
p [1, 2].cycle("x").class
p(([1, 2].cycle("x") { } rescue [$!.class, $!.message]))
p (1..Float::INFINITY).lazy.slice_when { _2 % 3 == 0 }.first(2)
