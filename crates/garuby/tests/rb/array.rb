# literals, indexing, mutation
a = [1, 2, 3]
p a
p a.size
p a[0]
p a[-1]
p a[5]
p a[1, 2]
p a[1..]
p a[0...2]
a << 4
a.push(5, 6)
p a
p a.pop
p a.shift
a.unshift(0)
p a
a[7] = 9
p a
p a.first
p a.last(2)
p a.include?(3)
p a.index(3)
p a.reverse
p a.compact
p [3, 1, 2].sort
p ["b", "c", "a"].sort
p [3, 1, 2].sort { |x, y| y <=> x }
p [1, [2, [3, [4]]]].flatten
p [1, [2, [3, [4]]]].flatten(1)
p [1, 1, 2, 3, 3].uniq
p [1, 2] + [3]
p [1, 2, 3, 2] - [2]
p [0] * 3
p [1, 2, 3].join("-")
p [1, [2, 3]].join(",")
p [1, 2] == [1, 2]
p [1, 2] == [2, 1]
p [].empty?
p Array.new(3)
p Array.new(2, 0)
p Array.new(3) { |i| i * i }
p [[1, 2], [3, 4]].transpose
p [1, 2, 3].rotate
b = [1, 2, 3]
b.delete(2)
p b
p b.delete_at(0)
p b
p %w[x y z]
p [:a, "b", nil, true, 1]

# Enumerable (prelude)
p [1, 2, 3].map { |x| x * 10 }
p [1, 2, 3, 4].select { |x| x.even? }
p [1, 2, 3, 4].reject { |x| x.even? }
p [1, 2, 3, 4].inject(0) { |s, x| s + x }
p [1, 2, 3, 4].inject { |s, x| s * x }
p [1, 2, 3, 4].inject(:+)
p [1, 2, 3, 4].reduce(10) { |s, x| s + x }
p [1, 2, 3].sum
p [1, 2, 3].sum { |x| x * 2 }
p [3, 1, 2].min
p [3, 1, 2].max
p ["aa", "b", "ccc"].max_by { |s| s.size }
p ["aa", "b", "ccc"].min_by { |s| s.size }
p ["aa", "b", "ccc"].sort_by { |s| -s.size }
p [1, 2, 3, 4].find { |x| x > 2 }
p [1, 2, 3, 4].count { |x| x.odd? }
p [1, 2, 3].count
p [1, 2, 2].count(2)
p [1, 2, 3].any? { |x| x > 2 }
p [1, 2, 3].all? { |x| x > 2 }
p [nil, false].none?
p [1, 2, 3, 4].partition { |x| x.even? }
[10, 20].each_with_index { |x, i| p [x, i] }
p [1, 2, 3].each_with_object([]) { |x, acc| acc << x * 2 }
[1, 2, 3, 4, 5].each_slice(2) { |s| p s }
[1, 2, 3, 4].each_cons(2) { |s| p s }
p [1, 2, 3].zip([4, 5, 6], [7, 8, 9])
p [1, 2, 3].take(2)
p [1, 2, 3].drop(1)
p [1, 2, 3, 1].take_while { |x| x < 3 }
p [[1, 2], [3, 4]].map { |x, y| x + y }
p [1, 2, 3].flat_map { |x| [x, x] }
p [1, 2, nil, 3].filter_map { |x| x && x * 2 }
p [1, 2, 3].minmax
p [1, 2, 3].first(2)

# ranges
r = 1..5
p r
p (1...5)
p r.to_a
p (1...5).to_a
p r.size
p r.include?(3)
p r.include?(6)
p (1...5).include?(5)
p r.sum
p r.map { |x| x * x }
p r.select { |x| x.even? }
p r.first
p r.last
p r.first(2)
p r.min
p r.max
s = 0
(1..10).step(3) { |x| s += x }
p s
(1..3).each { |i| print i }
puts
p ("a".."c").include?("b")
case 7
when 1..5 then p :low
when 6..10 then p :high
end
p [10, 20, 30, 40][1..2]

# multiple assignment, splat, rest
x, y = 1, 2
p [x, y]
x, y = y, x
p [x, y]
first, *rest = [1, 2, 3]
p first
p rest
a, (b, c), d = 1, [2, 3], 4
p [a, b, c, d]
m, n = 5
p [m, n]
def pair
  [7, 8]
end
q, w = pair
p q + w
def total(*nums)
  nums.sum
end
p total
p total(1, 2, 3)
def head_tail(h, *t)
  [h, t]
end
p head_tail(1)
p head_tail(1, 2, 3)
args = [4, 5, 6]
p total(*args)
p total(1, *args, 2)
p [*args, 7]
p [0, *1..3]
def opt_rest(a, b = 2, *c)
  [a, b, c]
end
p opt_rest(1)
p opt_rest(1, 3, 5, 6)
[[1, 2], [3, 4]].each { |k, v| p k * v }
[[1, 2, 3]].each { |k, *v| p v }
class Box
  attr_accessor :val
end
bx = Box.new
bx.val, z = 10, 20
p bx.val
arr = [1, 2]
arr[0], arr[1] = arr[1], arr[0]
p arr

# send
p 5.send(:+, 3)
p [3, 1].send(:sort)
p "abc".public_send(:upcase)

# many arrays, so that the collector runs
big = []
2000.times { |i| big << [i, "s#{i}"] }
p big.size
p big[1999]
p big.map { |pair| pair[0] }.sum
