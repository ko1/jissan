def t = (yield rescue [$!.class, $!.message])
class K; attr_accessor :f; def initialize(n, f = nil) = (@n, @f = n, f); attr_reader :n; def hash = (@f&.call(:hash); @n % 4); def eql?(o) = (@f&.call(:eql); K === o && @n == o.n); def inspect = "K#{@n}"; end
[6, 8, 9, 30].each do |n|
  mk = -> { (0...n).to_h { [K.new(_1), _1] } }
  # throw, Fiber switch, exception from hash and eql?
  %i[hash eql].each do |w|
    h = mk.()
    p [n, w, catch(:x) { h[K.new(n - 1, ->(e) { throw :x, :thrown if e == w })] }, catch(:x) { h[K.new(n + 4, ->(e) { throw :x, :thrown if e == w })] = 1 }, h.size]
    p t { h[K.new(n - 1, ->(e) { raise "r" if e == w })] = 5 }, h.size, h[K.new(n - 1)]
    f = Fiber.new { h[K.new(n - 1, ->(e) { Fiber.yield 1 if e == w })] }
    f.resume; 40.times { h[:"f#{_1}"] = 1 }; h.delete(K.new(0)); h.shift; GC.start
    r = f.resume while f.alive? && r != n - 1
    p r, h.size
    f = Fiber.new { h[K.new(n + 9, ->(e) { Fiber.yield 1 if e == w })] = :late; :done }
    f.resume; 5.times { h[:"g#{_1}"] = 1 }; GC.start
    r = f.resume while f.alive?
    p r, h.size, h[K.new(n + 9)], h.keys.last(6)
    h = mk.()
    h[K.new(n + 8, ->(e) { h.clear if e == w })] = 1
    p h.size, h.keys.last
    h = mk.()
    p h.delete(K.new(1, ->(e) { h.clear if e == w })), h.size
    h = mk.()
    h = mk.()
    p t { h[K.new(1, ->(e) { h.replace({z: 1}) if e == w })] = 3; h }
    h = mk.()
  end
end
# all of one hash
class O; def hash = 1; def eql?(o) = equal?(o); end
o = Array.new(1000) { O.new }
h = o.each_with_index.to_h
p h.size, o.each_with_index.all? { |k, i| h[k] == i }, h[O.new]
o.each_with_index { |k, i| h.delete(k) if i.odd? }
p h.size, o.each_with_index.count { |k, i| h[k] == i }
# more than one object with the hash of an immediate, before and after it
class Q; def initialize(v) = @v = v; def hash = @v.hash; def eql?(o) = ($q << [o.class]; true); def ==(o) = true; end
$q = []
[[], (0..20).to_a].each do |pad|
  [1, :a, nil, 1.5, 2**70, "s", [1]].each do |v|
    h = pad.to_h { ["p#{_1}", 0] }
    h[Q.new(v)] = :q
    p h[v], (h[v] = :v; h.size - pad.size), h[Q.new(v)], h.delete(v), h.size - pad.size
  end
end
# freed and moved strings, slices of shared strings as keys
h = {}
long = "abcdefghij" * 50
300.times { |i| h[long[i, 20 + i % 7]] = i }
GC.start
p h.size, h[long[50, 21]], h[long[299, 25]], h.keys.all?(&:frozen?)
# default procs that change the Hash, dig, fetch_values, values_at
h = Hash.new { |s, k| 30.times { |i| s[[k, i]] = i }; s.delete([k, 0]); k }
p h[:a], h.values_at(:b, [:a, 3]), h.size, h.dig([:b, 5]), t { h.fetch(:zz) }
# to_h with a block, each_with_index, group_by, sum over one that shrinks
h = (0..30).to_h { [_1, _1] }
r = []
h.each { |k, v| r << k; h.delete(k + 1); h.delete(k - 1) }
p r, h
h = (0..30).to_h { [_1, _1] }
p h.to_h { |k, v| h.delete(30 - k); [v, k] }.size, h.size
h = (0..30).to_h { [_1, _1] }
p h.select { |k, v| h.delete(k); h[k + 100] = 1; k.odd? }.size, h.size, h.reject { |k, v| h.clear; k > 105 }.size, h.size
h = (0..30).to_h { [_1, _1] }
p t { h.transform_values! { |v| h[:n] = 1; v } }, t { h.transform_keys! { |v| v + 1 } }.size, h.first, t { h.delete_if { |k, v| h.delete(k + 1); k % 3 == 0 } }.size, h.size
p t { h.select! { |k, v| h.clear if k == 7; true } }, h.size
h = (0..12).to_h { [_1, _1] }
p h.min_by { |k, v| -v }, h.sum { |k, v| v }, h.sort_by { |k, v| -v }.first, h.partition { |k, v| v > 3 }.map(&:size), h.find { |k, v| v == 9 }, h.each_slice(5).map(&:size), h.reduce { |a, b| a + b }.size, h.zip([1]).size, h.any? { |k, v| v > 11 }, h.count, h.assoc(9), h.key(9), h.invert[4], h > {1 => 1}, h.flat_map { |k, v| [k] }.size, h.each_entry.to_a.size
s = Set.new((0..40).map { "x#{_1 % 20}" }); s.delete("x3"); s << "x3"
p s.size, s.to_a.last, s.include?("x19"), s == Set.new(s.to_a.reverse), s.hash == Set.new(s.to_a.reverse).hash, (s & ["x1"]).to_a, s.subset?(Set.new(s) << 1), Set[Set[1, 2], Set[2, 1]].size
