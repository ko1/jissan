def t
  r = yield
  p r
rescue Exception => e
  p [e.class, e.message]
end

s = Set[3, 1, 2, 3]
p s, s.size, s.to_a, s.include?(2), s.member?(9), s === 1
s << 4
t { s.add?(4) }
t { s.add?(5).size }
t { s.delete(5).size }
t { s.delete?(5) }
p Set.new([1, 2]) { |x| x * 3 }, Set.new, Set.new(1..3), [1, 1, 2].to_set, { a: 1 }.to_set, (1..3).to_set
t { Set.new(1) }
a = Set[1, 2, 3, 4]
b = Set[3, 4, 5]
p a | b, a & b, a - b, a ^ b, a | [9, 1], a & [4, 3, 3, 8], a - [1], a ^ [1, 7]
t { a | 1 }
t { a ^ "x" }
p a.subset?(Set[1, 2, 3, 4, 5]), a.superset?(Set[1]), Set[1] < a, a <= a, a > a, a <=> Set[1], a <=> a, a <=> 1
t { a.subset?([1]) }
p a.intersect?(b), a.disjoint?(Set[9]), a == Set[4, 3, 2, 1], a == b, a.eql?(Set[1, 2, 3, 4]), a.hash == Set[4, 3, 2, 1].hash
h = { Set[1, 2] => :x }
p h[Set[2, 1]], [Set[1, 2], Set[2, 1]].uniq.size
p a.map { |x| x * 2 }, a.select(&:even?), a.sort, a.min, a.sum, a.count(&:odd?), a.first, a.first(2)
p Set[1, 2, 3, 4].delete_if(&:even?), Set[1, 2, 3, 4].keep_if(&:even?), Set[1, 2, 3].reject! { |x| x > 5 }, Set[1, 2].select! { |x| x > 1 }
p Set[1, 2].map! { |x| x + 1 }, Set[1, 2].merge([3], Set[4]), Set[1, 2, 3].subtract([1]), Set[1].replace([5, 6]), Set[1].clear
p Set[1, Set[2, Set[3]]].flatten, Set[1, 2].classify(&:odd?), Set[1, 2, 3, 4, 5, 6].divide { |x| x % 3 }.size
p Set[1, 2].inspect, Set[1, 2].to_s, Set[].inspect, Set[1, 2].join("-")
class MySet < Set; end
m = MySet[1, 2]
p m, m.class, (m | [3]).class, m.dup.class, MySet.new([1]).to_a
r = Set[1]
r << r
p r
f = Set[1, 2].freeze
p f.frozen?, f.dup.frozen?, f.clone.frozen?
t { f << 3 }
t { f.delete(1) }
d = Set[1, 2]
c = d.dup
c << 3
p d, c
i = Set.new.compare_by_identity
x = "a"
i << x << "a".dup
p i.size, i.compare_by_identity?, (i | []).compare_by_identity?
p Set[[1], [2]].reset
objs = Array.new(200) { |n| "s#{n}" }
big = Set.new(objs)
GC.start
p big.size, objs.all? { |o| big.include?(o) }, big.to_a.last
p Set[1, 2].each { |x| x }.class, Set[1, 2].each.size
