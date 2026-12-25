# The index of a Hash (docs/hash.md): none up to 8 entries, a table above.  Against a list of pairs that does the same,
# with keys of every kind, deleted and added again, around the size where the table is made.
class Same # (all of one hash)
  attr_reader :n
  def initialize(n) = @n = n
  def hash = 7
  def eql?(o) = Same === o && n == o.n
  def inspect = "S#{n}"
end
class Like # (the hash of a Symbol or an Integer, eql? to nothing else)
  def initialize(x) = @x = x
  def hash = @x.hash
  def eql?(o) = equal?(o)
  def inspect = "L#{@x.inspect}"
end
class Model
  attr_reader :pairs
  def initialize = @pairs = []
  def find(k) = @pairs.index { |x, _| x.eql?(k) }
  def []=(k, v)
    (i = find(k)) ? @pairs[i][1] = v : @pairs << [k, v]
  end
  def [](k) = (i = find(k)) && @pairs[i][1]
  def delete(k) = (i = find(k)) && @pairs.delete_at(i)[1]
end
KINDS = {
  sym: (0..30).map { :"k#{it}" }, int: [*-3..20, 2**61, 2**62, 2**63, -2**62], str: (0..25).map { "s#{it}" }, float: [0.0, 1.0, 1.5, 2.0, 1e300, -1.5, Float::INFINITY],
  mixed: [1, 1.0, "1", :"1", nil, true, false, [1], [1.0], {a: 1}, 1..2, 2**64, 1r, 1i, /a/, "é", "\xff".b, [], {}, "", :"", 0, 0.0], same: (0..14).map { Same.new(it) }, like: [:a, Like.new(:a), 5, Like.new(5), Like.new(:a), :b, nil, Like.new(nil), Like.new("s"), "s", 2.5, Like.new(2.5)]
}
def check(h, m, what)
  raise "#{what}: #{h.inspect} #{m.pairs.inspect}" unless h.to_a == m.pairs && h.size == m.pairs.size && h.keys == m.pairs.map(&:first)
end
x = 12345
rnd = ->(n) { x = (x * 1_103_515_245 + 12_345) & 0x7fffffff; (x >> 8) % n }
KINDS.each do |name, keys|
  [3, 7, 8, 9, 10, 17, 33].each do |limit|
    h = {}
    m = Model.new
    ks = keys.first([limit, keys.size].min)
    160.times do |i|
      k = ks[rnd.(ks.size)]
      k = k.dup if String === k || Array === k
      case rnd.(8)
      when 0..3 then h[k] = i; m[k] = i
      when 4, 5 then raise "delete" unless h.delete(k) == m.delete(k)
      when 6 then raise "#{name} #{k.inspect}" unless h[k] == m[k] && h.key?(k) == !m.find(k).nil? && h.fetch(k, :none) == (m.find(k) ? m[k] : :none)
      else
        case rnd.(12)
        when 0 then e = h.shift; f = m.pairs.shift; raise "shift" unless e == f
        when 1 then h = h.dup
        when 2 then h.rehash
        when 3 then h = h.to_a.to_h
        when 4 then h = {}.merge(h)
        when 5 then h = {}.update(h, h)
        when 6 then h.reject! { |_, v| v.even? }; m.pairs.reject! { |_, v| v.even? }
        when 7 then ks.each { |q| raise "all" unless h[q] == m[q] }
        end
      end
      check(h, m, [name, limit, i])
    end
  end
  puts "#{name}: ok"
end

# a queue, and many
q = {}
3000.times { |i| q[i] = i; q.shift if i >= 5 }
p q
h = {}
5000.times { |i| h["n#{i}"] = i }
p h.size, h["n4999"], h["n0"], h["n5000"], 5000.times.all? { |i| h["n#{i}"] == i }
2500.times { |i| h.delete("n#{i * 2}") }
p h.size, h["n0"], h["n1"], h.first, 5000.times.count { |i| h.key?("n#{i}") }
h.clear
h[:a] = 1
p h, h[:b]

# used as a queue and as a cache of the last used ones: the deleted entries go
q = (0...20).to_h { [it, it] }
400.times { |i| q[i + 20] = i + 20; raise unless q.shift == [i, i] && q.first == [i + 1, i + 1] && q.size == 20 && q[i].nil? && q[i + 7] == i + 7 }
p q.keys == (400...420).to_a, q.to_a.last
c = {}
600.times do |i|
  k = :"c#{i * 7 % 23}"
  c[k] = c.delete(k) || i
  c.delete(c.first[0]) if c.size > 12
  raise unless c.keys.last == k && c.keys.uniq.size == c.size && c.size <= 12 && c.keys.all? { |x| c.key?(x) }
end
p c
q = (1..20).to_h { [it, it] }
(1..15).each { q.delete(it) }
seen = []
q.each do |k, _|
  seen << k
  q.delete(17)
  200.times { |z| (q[z + 100] = 1) rescue seen << :error if z == 0 }
end
200.times { q[it + 100] = 1 }
p seen, q.size, q.first, q.keys.first(6)
e = q.each
p e.next, ((q[:new] = 1) rescue $!.class), q.delete(18), e.next, e.next, e.next

# while it is iterated
h = (1..8).to_h { [it, it] }
p((h.each { |k, _| h[k + 100] = 1 } rescue [$!.class, $!.message]), h.size)
h.each { |k, _| h[k] = -k; h.delete(k + 1) if k.odd? }
p h
h = (1..20).to_h { [it, it] }
h.each { |k, _| h.delete(k) if k % 3 == 0 }
p h.size, h[3], h[4]

# compare_by_identity, before and after there is a table
[5, 12].each do |n|
  ks = (0...n).map { "k#{it}" }
  h = ks.to_h { [it, 1] }
  j = h.keys
  h.compare_by_identity
  p h.size, h[ks[0]], h[j[0]], h[j[-1]], h.key?("k1")
  h[ks[0]] = 2
  h[:s] = 3
  h[1.5] = 4
  h[2] = 5
  p h.size, h[ks[0]], h[:s], h[1.5], h[2], h.dup[ks[0]]
end

# a key that changes, a Hash as a key, defaults
a = [1]
h = {a => 1}
(1..9).each { h[it] = it }
a << 2
p h[[1, 2]], h[a], h.rehash[[1, 2]], h[a]
h = {{x: 1} => 1, {x: 1, y: 2} => 2}
p h[{x: 1}], h[{y: 2, x: 1}], h[{x: 1.0}]
h = Hash.new { |s, k| s[k] = k.to_s }
p h[:a], h[1], h
h = Hash.new(9)
p h[:a], h["a"], h
class DefH < Hash; def default(k = nil) = [:d, k]; end
h = DefH.new
h[:a] = 1
p h[:a], h[:b], h[2]
class SetH < Hash; def []=(k, v); super(k, [v]); end; end
h = SetH.new
h[:a] = 1
p h.update({b: 2}), h.merge({c: 3}), h.merge({a: 5}) { |k, o, n| [k, o, n] }
p({a: 1}.update({b: 2}, {a: 3, c: 4}), {a: 1}.merge, {a: 1}.update)
p(({a: 1}.freeze.update({b: 1}) rescue $!.class), ({a: 1}.freeze.update rescue $!.class), ({}.update(1) rescue [$!.class, $!.message]))
h = {a: 1}
p h.update(h), h.merge(h) { |*z| z }

# Hash literals: the last of the same key, in the place of the first
i = 5
p({a: 1, b: 2, "a": i}, {i => 1, 5 => 2}, {"x" => 1, "x" => i}, {**{a: 1}, a: 2, **{b: 1}})
class Hash; def [](k) = [:mine, k]; end
p h[:a], {a: 1}[:a]
