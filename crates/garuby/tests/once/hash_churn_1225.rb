# Hashes whose entries come and go for long (docs/hash.md): each of these took time by the square of the turns once.
N = 40_000
M = 120_000
h = (0...N).to_h { [it, it] }
M.times { v = h.delete(0); h[0] = v }
p h.size, h.first, h.keys.last
M.times { |i| k = i & 1; v = h.delete(k); h[k] = v }
p h.size, h.first, h.keys.last(2)
M.times { v = h.delete(N - 1); h[N - 1] = v }
M.times { v = h.delete(N / 2); h[N / 2] = v }
x = 7
M.times { x = (x * 1_103_515_245 + 12_345) & 0x7fffffff; k = (x >> 8) % N; v = h.delete(k); h[k] = v }
p h.size, N.times.all? { |i| h[i] == i }
M.times { |i| h[N + i] = i; h.shift }
p h.size, h.first
M.times { |i| h[:"x#{i}"] = i; h.delete(:"x#{i}") }
p h.size, h.first
s = (0...N).to_h { ["k#{it}", it] }
M.times { |i| k = "k#{i % 3}"; v = s.delete(k); s[k] = v }
p s.size, s.keys.last(3)
require "set"
s = Set.new(0...N)
M.times { |i| s.delete(i % 2); s << i % 2 }
p s.size, s.to_a.last(2)
class Same
  attr_reader :n
  def initialize(n) = @n = n
  def hash = 1
  def eql?(o) = n == o.n
end
ks = Array.new(12) { Same.new(it) }
h = ks.to_h { [it, it.n] }
30_000.times { |i| k = ks[i % 3]; v = h.delete(k); h[k] = v }
p h.values, ks.map { h[it] }
i = {}.compare_by_identity
ks = Array.new(N) { "k#{it}" }
ks.each_with_index { |k, j| i[k] = j }
M.times { |j| k = ks[j % 2]; v = i.delete(k); i[k] = v }
p i.size, i.values.last(2)
# the last ones, all but the first ones and all but the middle go
h = (0...N).to_h { [it, it] }
(5...N).each { h.delete(it) }
M.times { h.each { |k, v| v } }
p h
h = (0...N).to_h { [it, it] }
(1...N - 1).each { h.delete(it) }
M.times { h.each { |k, v| v }; h.first }
p h
h = (0...N).to_h { [it, it] }
seen = 0
h.each { |k, _| (1...N - 1).each { h.delete(it) } if k == 0; seen += 1 }
p seen, h, h.key?(N - 1), h[5]
# small ones, and new keys each time: what is deleted must not fill the index
[1, 5, 8, 9, 10, 12, 20, 100, 1000].each do |n|
  h = (0...n).to_h { [it, it] }
  M.times { |i| h[n + i] = i; h.delete(n + i) }
  raise unless h.size == n && h.key?(n - 1) && !h.key?(n + 5)
  M.times { |i| h[n + i] = i; h.shift }
  raise unless h.size == n && h.first[1] == M - n
  a = h.keys
  M.times { |i| j = i % n; h.delete(a[j]); h[a[j] = -i - 1] = i }
  raise unless h.size == n && a.all? { |k| h.key?(k) } && !h.key?(1)
  M.times { |i| h.delete(h.keys.last) if i % 1000 == 0; h[i] = i; h.delete(i) if i.odd?; h.shift if h.size > n }
  raise unless h.size <= n + 1 && h.keys.all? { |k| h[k] }
  print n, " "
end
puts
s = Set.new
M.times { |i| s << i; s.delete(i - 9) }
p s.size, s.to_a.first
