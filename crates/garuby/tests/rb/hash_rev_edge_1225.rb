# by hand: changes from hash / eql? / inspect / == ; positions after the column is closed up
def t = (yield rescue [$!.class, $!.message.sub(/0x\h+/, "0x")])
class K
  attr_accessor :n, :on_hash, :on_eql, :on_ins
  def initialize(n, h: nil, e: nil, i: nil) = (@n, @on_hash, @on_eql, @on_ins = n, h, e, i)
  def hash = (@on_hash&.call; 5)
  def eql?(o) = (@on_eql&.call(o); K === o && @n == o.n)
  def inspect = (@on_ins&.call; "K#{@n}")
end
def big(n = 40) = (h = {}; n.times { h[K.new(_1)] = _1 }; h)

puts "-- 1 eql? false closes the column up: the key is still found"
[12, 20, 40, 60].each do |n|
  h = big(n)
  done = false
  q = K.new(n - 1, e: ->(o) { next if done; done = true; (n - 5).times { |i| h.delete(K.new(i + 1)) }; 200.times { |i| h[i] = i } })
  r = t { h[q] }
  p [n, r, h.size]
  h = big(n); done = false
  t { h[q] = :new }
  p [n, h.size, h.keys.grep(K).map(&:n), h[K.new(n - 1)]]
  h = big(n); done = false
  p [n, t { h.delete(q) }, h.key?(K.new(n - 1))]
end

puts "-- 2 update while the hash of a key changes the other one / self"
o = {}
12.times { |i| o[K.new(i)] = i }
c = 0
o.keys[3].on_hash = -> { c += 1; if c == 1 then 6.times { |i| o.delete(K.new(i)) }; 40.times { |i| o[:"n#{i}"] = i } end }
h = {}
h = {zz: 1}; r = t { h.update(o) }; p((Hash === r ? r.size : r), h.size, o.size)
a = [1]
h = {a => 1, b: 2}
a << 2
p t { h.update(h) }, h.size
h = {a => 1, b: 2}
a << 3
p t { h.merge!(h) { |_, x, y| y } }, h.size

puts "-- 3 inspect / == / eql? / hash change the Hash they walk"
h = big(20)
h.keys[2].on_ins = -> { 15.times { |i| h.delete(K.new(i + 3)) }; 60.times { |i| h[:"i#{i}"] = 1 } }
p t { h.inspect }
h = big(3)
h.keys[0].on_ins = -> { h[:z] = 1 }
p t { h.inspect }
class V; attr_accessor :f; def ==(o) = (@f&.call; true); def hash = (@f&.call; 1); def eql?(o) = (@f&.call; true); end
v = V.new
g = {a: v, b: 1}
v.f = -> { g[:new] = 1 }
p t { g == {a: V.new, b: 1} }, g.size
g = {a: v, b: 1}
p t { g.eql?({a: V.new, b: 1}) }, g.size
g = {a: v, b: 1}
p t { g.hash; :ok }, g.size

puts "-- 4 value? key index of NaN and =="
nan = Float::NAN
h = {a: nan}
p h.value?(nan), h.has_value?(nan), h.key(nan), h.rassoc(nan), h.assoc(:a), {nan => 1}.key?(nan)
w = Object.new
def w.==(o) = (puts "asked"; true)
p({a: w}.value?(1), {a: 1}.value?(w))
class Su < Hash; def each_value = raise("each_value"); def reject! = raise("reject!"); def select! = raise("select!"); def []=(k, v); raise "[]="; end; def key?(k) = raise("key?"); end
s = Su.new
s.store(:a, nil) rescue p $!
s.default = 1
p t { s.value?(nil) }, t { s.has_value?(nil) }, t { s.compact! }, t { s.filter! { true } }, t { s.update({b: 1}) }, t { s.update({b: 2}) { 3 } }, s.to_a
p t { s.merge({c: 1}) }.class, t { s.except(:a) }, t { s.slice(:b) }, t { s.select { true } }, t { s.reject { false } }, t { s.transform_values { 1 } }

puts "-- 5 exceptions while rehash / replace / to_h / compact!"
h = big(12)
h.keys[5].on_hash = -> { raise "no" }
p t { h.rehash }, h.size
h.keys[5]&.on_hash = nil
h = {a: nil}
h.freeze
p t { h.compact! }, t { {}.freeze.compact! }, t { {a: 1}.freeze.compact! }, t { h.select! { true } }
h = {a: nil, b: 1}
p t { h.each { h.compact! } }, h, t { h.each { h.replace({z: 1}) } }, h, t { h.each { h.clear; h[:q] = 1 } }, h

puts "-- 6 keys changed after"
h = {}
as = Array.new(12) { [_1] }
as.each { h[_1] = _1[0] }
as[3] << 9
p h[[3]], h[[3, 9]], h.delete(as[3]), h.size, h.rehash.size, h[[3, 9]], h.to_a.size
as[5].replace([4])
p h.rehash.size, h[[4]], h.keys.count([4])
h = {}
12.times { h["a" * _1] = _1 }
p h[""], h["a"], h["aaa".encode("UTF-16LE")], h["aaa".b], h["aaa".encode("US-ASCII")]
h = {"é" => 1, "é".b => 2, "\xE9".dup.force_encoding("ISO-8859-1") => 3}
p h.size, h["é"], h["é".b], h["\xE9".dup.force_encoding("ISO-8859-1")], h["\xE9".b]

puts "-- 7 the queue, delete and put again: right at the end"
h = {}
(0..30).each { h[_1] = _1 }
3000.times { |i| h[i + 31] = i; h.shift }
p h.size, h.first, h.to_a.last, h.keys == h.keys.sort
3000.times { |i| x = h.delete(h.keys[i % 31]); h[:a] = x; h.delete(:a); h[i] = x }
p h.size, h[2999], h.keys.uniq.size
h = {first: 1}
200.times { |i| h[i] = i; h.delete(i) if i > 0 }
p h, h.first, h.shift, h.shift, h.shift, h
en = {a: 1, b: 2, c: 3}
e = en.each
p e.next
p t { en[:d] = 1 }, en.size
f = Fiber.new { en.each { |k, _| Fiber.yield k } }
p f.resume, t { en[:e] = 1 }, en.delete(:a), f.resume, f.resume, f.resume.class, t { en[:f] = 1 }

puts "-- 8 WeakMap WeakKeyMap Struct Data Set opts"
wm = ObjectSpace::WeakMap.new
os = Array.new(20) { Object.new }
os.each_with_index { |k, i| wm[k] = os[(i + 1) % 20] }
GC.start
p os.each_with_index.all? { |k, i| wm[k].equal?(os[(i + 1) % 20]) }, wm.size
Pt = Data.define(:x, :y)
p (0..20).to_h { [Pt.new(_1, "s"), _1] }[Pt.new(17, "s")]
def kw(a = 0, k0: 0, **o, &b) = [a, k0, o.size, o.keys.last, o[:k9], o]
o = (0..12).to_h { [:"k#{_1}", _1] }
r = kw(**o)
p r[0, 5], o.size, kw(**o, k9: :nine)[4], kw(o)[0].size
r[5][:zz] = 1
p o.key?(:zz)
def req(k1:, k9:, k11: 0) = [k1, k9, k11]
p t { req(**o) }, t { req(**o.slice(:k1, :k9, :k11)) }, t { req(**o.slice(:k1)) }
def dl(**o) = (o.delete(:k3); o[:k3] = 1; kw(**o))
p dl(**o)[3], o.keys.last
st = Set.new
200.times { |i| st << i; st.delete(i - 5) }
p st.size, st.first, st.to_a, st.add?(199), st.add?(1)
p t { st.each { st << :new } }, t { st.each { |x| st.delete(x) } }, st
st = Set[*1..20]
st.reject! { _1.even? }; st.map! { _1 + 1 }; p st, st | [1], st ^ [2, 3], st.compare_by_identity.include?(2), st.group_by(&:odd?).size

puts "-- 9 Thread.current[], keys"
Thread.current[:a] = 1; Thread.current["b"] = 2
p Thread.current[:a], Thread.current[:b], Thread.current["a"], Thread.current[:nope]
h = Hash.new { |hh, k| hh[k] = k.to_s * 2 }
p (0..12).map { h[_1] }.last, h.size, h[:a], h[3]
h = Hash.new(5); p h[:a], h[1], h.fetch(1, 2), h.dig(1)
class HD < Hash; def default(k = nil) = [:d, k]; end
h = HD.new; h[:x] = nil
3.times { p h[:x], h[:y], h[1] }
class HA < Hash; def [](k) = [:aref, super]; end
h = HA.new; h[:x] = 3
3.times { p h[:x], h[:y] }
