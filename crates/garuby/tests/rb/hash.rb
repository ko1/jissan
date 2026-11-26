# literals, access, update
h = {a: 1, "b" => 2, 3 => [4]}
p h
p h[:a]
p h["b"]
p h[3]
p h[:zz]
h[:c] = 30
h["b"] = 20
p h
p h.size
p h.keys
p h.values
p h.key?(:a)
p h.key?(:zz)
p h.include?("b")
p h.delete(:a)
p h.delete(:nope)
p h
p h.fetch(:c)
p h.fetch(:zz, 0)
p h.fetch(:zz) { |k| "no #{k}" }
begin
  h.fetch(:zz)
rescue KeyError => e
  p e.message
end
p({})
p({}.empty?)
p({:+ => 1, :"a b" => 2, :a? => 3, :A => 4})
x = 5
p({x:})

# keys: strings are copied, arrays and objects
s = "key"
k = {s => 1}
s << "!"
p k
p k["key"]
arr_key = {[1, 2] => :pair}
p arr_key[[1, 2]]
class Point
  attr_reader :x, :y
  def initialize(x, y)
    @x = x
    @y = y
  end
  def eql?(o)
    o.is_a?(Point) && x == o.x && y == o.y
  end
  def hash
    [x, y].hash
  end
end
ph = {Point.new(1, 2) => "p12"}
p ph[Point.new(1, 2)]
p ph[Point.new(2, 1)]
o = Object.new
oh = {o => 1}
p oh[o]
p oh[Object.new]

# defaults
d = Hash.new(0)
%w[h e l l o].each { |c| d[c] += 1 }
p d
p d["zz"]

# iteration
h = {a: 1, b: 2, c: 3}
h.each { |k, v| p [k, v] }
h.each_pair { |k, v| print k, "=", v, " " }
puts
h.each_key { |k| p k }
h.each_value { |v| p v }
h.each { |pair| p pair }
p h.map { |k, v| "#{k}:#{v}" }
p h.select { |k, v| v.odd? }
p h.reject { |k, v| v.odd? }
p h.filter_map { |k, v| k if v > 1 }
p h.count { |k, v| v > 1 }
p h.sum { |k, v| v }
p h.min_by { |k, v| -v }
p h.sort_by { |k, v| -v }
p h.to_a
p h.find { |k, v| v == 2 }
p h.any? { |k, v| v > 2 }
p h.transform_values { |v| v * 10 }
p h.transform_keys { |k| k.to_s }
p h.invert
p h.key(2)
p h.values_at(:a, :c)
p h.merge({d: 4})
p h.merge({a: 100}) { |key, old, new| old + new }
h2 = h.dup
h2[:z] = 0
p h.size
p h2.size
p h == {a: 1, b: 2, c: 3}
p h == {a: 1, b: 2}
p({a: {b: {c: 42}}}.dig(:a, :b, :c))
h.each_with_index { |pair, i| p [pair, i] }
p h.compact
p({a: nil, b: 1}.compact)

# Enumerable to Hash
p [1, 2, 3, 4].group_by { |x| x.even? }
p %w[a b a c a].tally
p [[1, 2], [3, 4]].to_h
p [1, 2].to_h { |x| [x, x * x] }
p [1, 2, 3].each_with_object({}) { |x, acc| acc[x] = x.to_s }

# keyword arguments
def kw(a, b: 2, c:)
  [a, b, c]
end
p kw(1, c: 3)
p kw(1, b: 5, c: 6)
begin
  kw(1)
rescue ArgumentError => e
  p e.message
end
begin
  kw(1, c: 1, d: 2)
rescue ArgumentError => e
  p e.message
end
def opts(x, **o)
  [x, o]
end
p opts(1)
p opts(1, y: 2, z: 3)
def all_kw(**o) = o
p all_kw(a: 1)
def pos_hash(h)
  h
end
p pos_hash(a: 1)
def mixed(a, b = 2, *r, k: 0, **o)
  [a, b, r, k, o]
end
p mixed(1)
p mixed(1, 2, 3, 4, k: 5, z: 6)
p mixed(1, {k: 9})
def with_block(n, scale: 1)
  yield n * scale
end
p(with_block(3, scale: 10) { |v| v + 1 })
class Config
  attr_reader :name, :level
  def initialize(name:, level: 1)
    @name = name
    @level = level
  end
end
c = Config.new(name: "x", level: 3)
p [c.name, c.level]
p Config.new(name: "y").level
args = {name: "z"}
p Config.new(**args).name

# many hashes, so that the collector runs
big = {}
3000.times { |i| big["k#{i}"] = [i] }
p big.size
p big["k2999"]
p big.sum { |k, v| v[0] }
