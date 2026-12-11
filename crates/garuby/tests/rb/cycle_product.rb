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
