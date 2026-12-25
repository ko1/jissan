# Hash at the edges of its index (docs/hash.md): 8 and 9 entries, deletion, changes from `hash`, `eql?`, a block and a
# default proc, Floats, big Integers, String keys, objects that the GC moves.
def t = (yield rescue [$!.class, $!.message.sub(/0x\h+/, "0x")])

# over 8 and back, by every way out
[7, 8, 9, 10, 16, 17].each do |n|
  mk = -> { (0...n).to_h { |i| [i.odd? ? :"s#{i}" : i, i % 3 == 0 ? nil : i] } }
  h = mk.()
  h[:x] = 1
  h.delete(:x)
  h.delete(0)
  h[0] = :again
  a = mk.().compact
  b = mk.()
  b.compact!
  c = mk.().select { |_, v| v }
  d = mk.()
  d.keep_if { |k, _| k != 4 }
  e = mk.()
  e.delete_if { |k, _| Symbol === k }
  f = mk.().transform_values(&:to_s).transform_keys(&:to_s)
  g = mk.().rehash
  g[:y] = 2
  j = mk.()
  j.clear
  j[:z] = 1
  l = mk.().replace(mk.().except(2, :s3))
  all = [h, a, b, c, d, e, f, g, j, l]
  all.each { |x| raise x.inspect unless x.all? { |k, v| x[k] == v && x.key?(k) } && x.size == x.keys.uniq.size && !x.key?(:no) }
  p all.map(&:size), h.to_a.last, a == b, g.keys.last, l.keys.first(3), h.invert.size, mk.() == mk.(), mk.().hash == mk.().to_a.reverse.to_h.hash
end

# Floats, NaN, big Integers
[0, 12].each do |pad|
  h = (1..pad).to_h { [:"p#{it}", it] }
  nan = Float::NAN
  other = 0.0 / 0.0
  [0.0, -0.0, 1, 1.0, 2**62, 2**64, -(2**64), 2.0**64, nan, 1e-320, 1r, 1i].each_with_index { |k, i| h[k] = i }
  p h.size - pad, h[0.0], h[-0.0], h[0], h[1], h[1.0], h[2**62], h[2**63 * 2], h[-(2**64)], h[2.0**64], h[2**64 + 1], h[nan], h.key?(other), h[1e-320], h[1r], h[1i], h[Rational(2, 2)]
  h[nan] = :n
  p h.size - pad, h.delete(-0.0), h.key?(0.0), h[1.0] == h[1]
end

# String keys: a frozen copy, of the bytes at that time
[0, 12].each do |pad|
  h = (1..pad).to_h { ["p#{it}", it] }
  s = +"key"
  f = "froz".freeze
  h[s] = 1
  h[f] = 2
  s << "!"
  k = h.keys[pad]
  p h["key"], h["key!"], k, k.frozen?, k.equal?(s), h.keys[pad + 1].equal?(f), s
  h["é"] = 3
  h["é".b] = 4
  h["abc".b] = 5
  h[:key] = 6
  p h["é"], h["é".b], h["abc"], h[:key], h["é".encode("UTF-16LE")], h.size - pad
  sub = Class.new(String).new("sub")
  h[sub] = 7
  p h["sub"], h.keys.last.equal?(sub), h.keys.last.frozen?, h.keys.last.class == sub.class
end

# while it is iterated: no new key, a new value and deletions
[4, 8, 9, 20].each do |n|
  h = (1..n).to_h { [it, it] }
  seen = []
  r = t { h.each { |k, v| seen << k; h[k] = v + 1; h.delete(k - 1); h.delete(n) if k == 2; h[:new] = 1 if k == n - 1 } }
  p r, seen.size, h.size, h[n], h[:new]
  h[:new] = 2
  p h.keys.last, h.size, t { h.each { h.rehash } }, t { h.each { h.compare_by_identity } }, t { h.each_key { |k| h.clear } }, h
  h = (1..n).to_h { [it, it] }
  p t { h.each { |k, _| break k if k == 3 } }, (h[:after] = 1), t { h.each { raise "x" } }, (h[:after2] = 1), h.size - n, catch(:q) { h.each { throw :q, 5 } }, (h[:after3] = 1), h.size - n
  p t { h.delete_if { |k, _| raise "y" if k == 3; Integer === k && k < 3 } }, h.size - n, h.keys.first
  p t { h.reject! { |k, _| h[:in] = 1 } }, h.key?(:in)
end

# keys whose `hash` or `eql?` changes the Hash, raises or collects
class Odd
  attr_accessor :n, :on_hash, :on_eql
  def initialize(n, h: nil, e: nil) = (@n, @on_hash, @on_eql = n, h, e)
  def hash = (@on_hash&.call; @n.hash)
  def eql?(o) = (@on_eql&.call(o); Odd === o && @n == o.n)
  def inspect = "O#{@n}"
end
[2, 8, 9, 30].each do |n|
  h = (1..n).to_h { [Odd.new(it), it] }
  p h[Odd.new(2)], h[Odd.new(n + 1)], h[Odd.new(1, h: -> { GC.start }, e: ->(_) { GC.start })]
  p h[Odd.new(2, h: -> { h[:grown] = 1; 20.times { |i| h[[i]] = i } })], h.size - n
  p t { h[Odd.new(2, h: -> { raise "hash" })] }, t { h[Odd.new(2, h: -> { raise "set" })] = 1 }, h.size - n
  h.keys.each { |k| k.on_eql = ->(_) { raise "eql" } if Odd === k && k.n == 2 }
  p t { h[Odd.new(2)] }, t { h[Odd.new(2)] = 5 }, t { h.delete(Odd.new(2)) }, t { h.fetch(Odd.new(1)) }
  h.keys.each { |k| k.on_eql = nil if Odd === k }
  d = Odd.new(1)
  h.keys.first.on_eql = ->(_) { h.delete(:grown) }
  p h[d], h.key?(:grown), h.size - n
  h.keys.first.on_eql = ->(_) { 30.times { |i| h[:"z#{i}"] = i } }
  p h[d], h.size - n, (h[d] = :set), h[d], h.keys.first
  calls = 0
  c = Odd.new(77, h: -> { calls += 1 })
  h[c] = 1
  p calls
end

# a default proc that adds, and one that raises
h = Hash.new { |s, k| k > 1 ? s[k] = s[k - 1] + s[k - 2] : k }
p h[40], h.size, h.keys.first(3)
h = Hash.new { |s, k| s[k] = {}; raise "d" if k == 5; s[k] }
(0..12).each { |i| t { h[i][:a] = i } }
p h.size, h[5], h[12]
p t { h.each { h[:none] } }

# objects by their identity, while the GC moves them
o = Array.new(40) { Object.new }
h = {}
o.each_with_index { |x, i| h[x] = i }
keep = Array.new(2000) { [it] }
3.times { GC.start; Array.new(3000) { "g" * 40 } }
p o.each_with_index.all? { |x, i| h[x] == i }, h[Object.new], keep.size
i = {}.compare_by_identity
ks = Array.new(12) { "same" + "" }
ks.each_with_index { |k, j| i[k] = j }
3.times { GC.start; Array.new(3000) { [it] } }
p i.size, ks.each_with_index.all? { |k, j| i[k] == j }, i["same"], i.delete(ks[3]), i.size, i[ks[4]], i.rehash.size, i[ks[11]]
m = (1..5).to_h { ["k#{it}", it] }
m.compare_by_identity
9.times { m["n#{it}"] = it }
p m.size, m["k1"], m[m.keys[0]], m[m.keys[13]], m.compare_by_identity.equal?(m), m.dup.compare_by_identity?, m.select { true }.compare_by_identity?, m.to_a.to_h["k1"]

# methods that were missing
h = {a: 1, b: nil, c: 1.0}
p h.compact!, h.compact!, h, h.value?(1), h.has_value?(2), h.value?(1.0), h.to_hash.equal?(h), h.respond_to?(:to_hash)
p h.filter! { |_, v| Integer === v }, h.filter! { true }, h.filter!.class, h.filter!.size, h.filter!.inspect
p t { {a: nil}.freeze.compact! }, t { {a: nil}.freeze.filter! { false } }, h.value?, 0 rescue p $!.message
p %i[compact! filter! to_hash value? has_value?].map { |m| x = Hash.instance_method(m); [x.owner, x.arity, x.parameters] }

# what keeps compare_by_identity and the default
h = (1..5).to_h { ["k#{it}", it] }.compare_by_identity
h.default = 3
{ select: [], filter: [], reject: [], to_h: [], merge: [{}], except: ["k1"], slice: [h.keys[0]], compact: [], transform_values: [], transform_keys: [], invert: [], dup: [], clone: [], partition: [], group_by: [], sort_by: [], min_by: [], rehash: [], find_all: [], to_a: [], any?: [], filter_map: [], each_with_object: [{}] }.each do |m, a|
  r = (h.__send__(m, *a) { |x, y| x } rescue nil)
  r = h.__send__(m, *a) if %i[to_h merge except slice compact invert dup clone].include?(m)
  p [m, r.compare_by_identity?, r.default, r.size] if Hash === r
end

# String keys of a subclass, with a singleton class, frozen
class Su < String; end
a = +"a1"; a.instance_variable_set(:@z, 1)
b = +"b1"; def b.foo = 1
c = Su.new("c1")
d = Su.new("d1").freeze
h = {}
[a, b, c, d].each { h[it] = 1 }
h.keys.zip([a, b, c, d]) { |k, o| p [k, k.equal?(o), k.frozen?, k.class, k.instance_variables, (k.foo rescue 0)] }
l = {c => 1, b => 2}
p l.keys[0].equal?(c), l.keys[1].equal?(b)
h = (1..5).to_h { ["k#{it}", it] }.compare_by_identity
p h["k1"], h.select { true }.compare_by_identity?, h.reject { false }.compare_by_identity?, h.filter_map { it }.size, h.to_h.compare_by_identity?, h.merge({}).compare_by_identity?, h.min_by { 1 }, h.except("k1").compare_by_identity?, h.slice(h.keys[0]).compare_by_identity?, h.compact.compare_by_identity?, h.transform_values { 1 }.compare_by_identity?, h.partition { true }.size, h.invert.compare_by_identity?, h.sort_by { 1 }.size
