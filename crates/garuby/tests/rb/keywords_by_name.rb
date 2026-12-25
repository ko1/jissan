# Keywords and optional arguments that the code of the call says (docs/keywords.md).
def places(e) = e.backtrace_locations.reject { it.label =~ /#(call|each|new)\z/ }.first(2).map { [it.lineno, it.label] }

def show
  yield
rescue ArgumentError, NameError => e
  puts "#{e.class}: #{e.message.lines.first.chomp} #{places(e)}"
end

def n(a,
      k:,
      j: 1)
  [a, k, j]
end

def nk(a, **nil) = a

# what is wrong first: the number of arguments, then missing, then unknown keywords; no default ran
def order(a, r:, d: (puts "default"; 1)) = [a, r, d]
2.times do
  show { order(1) }
  show { order(r: 1) }
  show { order }
  show { order(1, 2, r: 1, z: 1) }
  show { order(1, r: 1, z: 2) }
  show { order(1, z: 2, y: 3) }
  show { order(1, "s" => 2, r: 1) }
  show { order(1, **{ "s" => 2 }, r: 1) }
  show { nk(1, k: 1) }
  show { nk(1, 2, k: 1) }
  show { nk(k: 1) }
  show { p nk(1, **{}) }
  show { ->(a, k:) { }.call(1) }
  show { ->(a, k:) { }.call(k: 1) }
  show { ->(a, b = 1) { }.call }
  show { proc { |a, k:| }.call(1) }
  show { proc { |a, k: 1| p a, k }.call(1, z: 1) }
  show { p n(1, k: 2), n(1, j: 3, k: 4), n(1, **{ k: 5 }), n(1, k: 6, **{ j: 7 }) }
end

# values are evaluated in the order they are written, defaults in that of the parameters
def ord(a: (print "a "; 1), b:, c: (print "c "; b)) = p(a, b, c)
ord(c: (print "C "; 3), b: (print "B "; 2))
ord(b: 5)
ord(b: (print "B "; 2), a: (print "A "; 3))

# a default sees the parameters that were given, nil for those that were not, never a marker
def see(a = binding.local_variables.map { |v| binding.local_variable_get(v) }, k: 1, l: [k, binding.local_variable_get(:m)], m: 3, **o) = [a, k, l, m, o]
p see, see(k: 5), see(m: 6), see(1, l: 7), see(z: 1)
def ev(a, b = eval("[a, b, k]"), k: eval("[a, b, k]"), l: defined?(m), m: 4) = [a, b, k, l, m]
p ev(1), ev(1, k: 2), ev(1, 2), ev(1, m: 5)
def re(k: (($n += 1) < 3 ? raise("no") : $n)) = k
$n = 0
begin
  p re
rescue RuntimeError
  retry
end
def inner(k: (begin; raise "x"; rescue; k.inspect; ensure; print "e "; end)) = k
p inner, inner(k: 1)

# captured by a block, changed, read by `super` and `binding`
def cap(a: 1, b: 2) = -> { a += 1; [a, b] }
p cap(b: 3).call, cap.call, cap(a: 5).then { |f| [f.call, f.call] }
class S1
  attr_reader :v
  def initialize(a, k: 1, l: [a]) = @v = [a, k, l]
end
class S2 < S1
  def initialize(a, k: 5) = super
end
class S3 < S1
  def initialize(a, k: 6, z: 1)
    k += z
    super(a, k:)
  end
end
class S4 < S1
  def initialize(a, k: 7, **o)
    [1].each { super }
  end
end
class S5 < S1
  def initialize(a, *r, l:, k: 2)
    a = 9
    super(a, k: k, l: l)
  end
end
3.times do
  p S2.new(1).v, S2.new(1, k: 2).v, S3.new(1).v, S3.new(1, z: 10).v, S4.new(1).v, S4.new(1, l: 3).v, S5.new(1, 2, l: 4).v
  show { S2.new(1, l: 1) }
  show { S1.new(k: 1) }
end

# the rest: a Hash of its own each time
def rest(a: 1, **o) = o.tap { |h| h[:mine] = a }
h = { b: 1, "c" => 2 }
p rest, rest, rest(**h), h, rest(b: 1), rest(a: 2, z: 3), rest("s" => 1, a: 3)
p rest.equal?(rest), rest(**h).equal?(h)
def anon(**) = rest(**)
p anon(q: 1), anon

# to a method that takes none by name: a Hash
def pos(h) = h
def opt(a, b = a, *c, d: b) = [a, b, c, d]
def two(a, b = :b) = [a, b]
def all(*a) = a
p pos(a: 1), pos("a": 1, b: 2), pos({ a: 1 }), two(1, k: 2), two(k: 1), all(1, k: 2), all(**{}), two(1, **{})
p opt(1), opt(1, 2), opt(1, 2, 3, d: 4), opt(1, d: 5), opt({ d: 1 })
def post(x, *r, y, a: 1, b:) = [x, r, y, a, b]
p post(1, 2, b: 3), post(1, 2, 3, 4, a: 5, b: 6)
show { post(1, b: 1) }

# one site, methods of several shapes
class A; def m(a, k: 1) = [:a, a, k]; end
class B; def m(a, l = 3, **k) = [:b, a, l, k]; end
class C; def m(*a) = [:c, a]; end
class D; def method_missing(n, *a, k: 0) = [:d, n, a, k]; end
class E; attr_accessor :m; end
class F; define_method(:m) { |a, k: 2| [:f, a, k] }; end
os = [A.new, B.new, C.new, D.new, F.new]
site = ->(o) { o.m(1, k: 2) }
res = Hash.new(0)
200.times { |i| res[site.(os[i % 5])] += 1 }
p res
show { site.(E.new) }
class A; def m(k:, **o) = [:again, k, o]; end
show { site.(os[0]) }
class A; def m(a, j: 1, k: 3) = [:last, a, j, k]; end
p site.(os[0])

# many names
eval "def many(#{(1..30).map { |i| "k#{i}: #{i}" }.join(", ")}) = [#{(1..30).map { |i| "k#{i}" }.join(", ")}].sum"
eval "def call_many(x) = many(#{(1..24).map { |i| "k#{31 - i}: x" }.join(", ")})"
p many, call_many(1), call_many(2)

# optional arguments
def o2(x, y = 2, z = x) = [x, y, z]
def oo(x, y = o2(x), k: y) = [x, y, k]
3.times do |i|
  p o2(i), o2(i, 5), o2(i, 5, 6), oo(i), oo(i, 1), oo(i, k: nil)
  show { o2 }
  show { o2(1, 2, 3, 4) }
end

# operators with more parameters than the operator gives
class V
  def +(x, y = [x], k: 3) = [:+, x, y, k]
  def [](*a, k: 1) = [:[], a, k]
  def []=(i, v, w = 5)
    $set = [i, v, w]
  end
  def <=>(o, k: o) = k
  def !(k: 7) = k
  def size(a = 4) = a
  def ==(o, l = o) = [o, l]
end
v = V.new
3.times do |i|
  v[i] = i + 1
  p v + i, v.+(i, 1), v.+(i, k: 4), v[i], v[i, k: 2], $set, v <=> i, !v, v.size, v.size(i), v == i, (v += i)
  v = V.new
end

# what is in a backtrace: `Class#new` where it has a frame, the caller's place for a method of the core
class N1
  def initialize(k: 1) = puts(caller_locations(0).first(3).map(&:label).inspect)
  class << self; alias make new; end
end
class N2 < N1
  def self.new(k: 2) = super(k: k)
end
2.times do
  N1.new(k: 1)
  N2.new(k: 1)
  N1.make(k: 1)
  N1.new(k: 1, &nil)
  N1.new(k: 1) { }
end
[[-> { [1].each_slice(1, 2) { } }, "each_slice"], [-> { [1].each_with_object }, "each_with_object"]].each do |f, n|
  f.call
rescue ArgumentError => e
  l = e.backtrace_locations[0]
  p e.message, l.lineno, l.label.end_with?(n)
end

# the defaults that are there first
def st(a = [binding.local_variable_get(:k), binding.local_variable_get(:l), binding.local_variable_get(:m), binding.local_variable_get(:n)], k: 2r, l: 3i, m: /x/, n: __LINE__) = a
p st, st(k: 1)

# `super` without arguments gives the required keywords first
class Z1; def m(**k) = k; end
class Z2 < Z1; def m(a: 3, b:, **k) = super; end
class Z3 < Z1; def m(a: 3, b:) = super; end
class Z4 < Z1; def m(a: 3, b:) = eval("super"); end
p Z2.new.m(b: 1, z: 2).to_a, Z3.new.m(b: 1).to_a, Z4.new.m(b: 1).to_a

# `**k`, empty or not: one Array is not spread, but for `|a, b|`
def ya(*a, **k) = yield(*a, **k)
def yb(a, **k) = yield(a, **k)
[{}, { k: 2 }].each do |h|
  p ya([1, 2], **h) { |a, b| [a, b] }, yb([1, 2], **h) { |a, b| [a, b] }, ya([1, 2], **h) { |a| a }, ya([1, 2], **h) { |*a| a }
  p ya([1, 2], **h) { |a, b = 5, *c| [a, b, c] }, ya([1, 2], **h) { |a, k: 1| [a, k] }, ya([1, 2], **h) { |a, b, k: 1| [a, b, k] }, ya([1, 2], **h) { |a, *b, c| [a, b, c] }, ya([1, 2], **h) { |a = 1, b = 2| [a, b] }, ya([1, 2], **h) { |a, **o| [a, o] }, ya(1, 2, **h) { |a, b, c = 3| [a, b, c] }
end

# blocks, procs, `send`, `define_method`, a Fiber
def y1 = yield(k: 1)
def y2 = yield(1, k: 2)
p y1 { |k: 0| k }, y1 { |a| a }, y1 { |a, k: 0| [a, k] }, y2 { |a, k: 0| [a, k] }, y2 { |a, b| [a, b] }, y2 { |a| a }
p [[1, { k: 2 }]].each_with_object([]) { |(a, b), m| m << a << b }
p [{ k: 1 }].map { |k: 5| k }, [{ k: 1 }].map { |h| h }, [[1, { k: 2 }]].map { |a, k: 5| [a, k] }
p method(:n).call(1, k: 2), send(:n, 1, k: 3), S1.public_send(:new, 1, k: 4).v, method(:n).to_proc.call(1, k: 5), :succ.to_proc.call(1)
p instance_exec(1, k: 2) { |a, k:| [a, k] }, Fiber.new { |a, k: 0| [a, k] }.resume(1, k: 3)
p method(:ord).parameters, method(:ord).arity, method(:n).arity, method(:nk).arity, method(:post).arity, ->(k: 1) { }.arity, ->(a, k:) { }.arity
Point = Struct.new(:x, :y, keyword_init: true)
Pos = Struct.new(:x, :y)
p Point.new(x: 1, y: 2), Pos.new(1, y: 2), (Data.define(:a, :b).new(a: 1, b: 2)).to_h
def blk(a, k: 1) = yield(a, k)
p blk(1, k: 2) { |a, k| a + k }, blk(3) { |a, k| break [:brk, a, k] }
