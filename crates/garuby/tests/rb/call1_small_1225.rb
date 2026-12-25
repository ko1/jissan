# What the review of the keywords found besides (2026-12-25).
def t = (yield rescue [$!.class, $!.message])

p t { "a" =~ 1 }, t { "a" =~ nil }, t { "a" =~ "b" }, t { :a =~ 1 }, t { "ab" =~ /b/ }
class HasMatch; def =~(x) = [:mine, x]; end
p "a" =~ HasMatch.new
p :a.empty?, :"".empty?, :a.id2name

h = { a: 1, b: 2 }
p({ a: 1 } < h, { a: 1 } <= h, h <= h, h < h, h > { a: 1 }, h >= { a: 2 }, h >= {}, {} < {}, { a: 1.0 } <= h, { c: nil } <= h)
n = Float::NAN
p({ a: n } <= { a: n }, t { h < 1 }, t { h >= "x" })
class ToH; def to_hash = { a: 1, b: 2, c: 3 }; end
p h < ToH.new, h > ToH.new

ruby2_keywords def fr(*a) = m(*a)
def m(a, b = 0, **nil) = [a, b]
p t { fr(1, 2, zz: 1) }.first(2), fr(1, zz: 1), t { m(1, zz: 1) }.first(2)

# Symbol's methods do not go by the program's own Symbol#to_s
class Symbol
  alias old_to_s to_s
  def to_s = "mine"
end
p :abc.length, :abc.size, :abc.succ, :abc.upcase, :abc[0], :abc.start_with?("a"), :abc.empty?, "#{:abc}", :abc.casecmp?(:ABC)
class Symbol
  alias to_s old_to_s
end

# objects, with and without a `hash` of their own, as keys
class K; end
class L; attr_reader :v; def initialize(v) = @v = v; def hash = @v.hash; def eql?(o) = o.is_a?(L) && @v == o.v; end
ks = [K.new, K.new]
hk = { ks[0] => 1, ks[1] => 2, L.new(1) => 3 }
300.times do |i|
  raise "wrong" unless hk[ks[0]] == 1 && hk[ks[1]] == 2 && hk[K.new].nil? && hk[L.new(1)] == 3 && hk[L.new(2)].nil?
end
p [ks[0], ks[1], ks[0]].uniq.size, [L.new(1), L.new(1)].uniq.size, ks[0].hash == ks[0].hash
class K; def hash = 7; def eql?(o) = true; end
p({ ks[0] => 1 }[ks[1]], [ks[0], ks[1]].uniq.size)
class K; remove_method :hash; remove_method :eql?; end
p({ ks[0] => 1 }[ks[1]], [ks[0], ks[1]].uniq.size)

# a marked Hash to `**nil`: positional, but with `*rest` keywords
def nk1(a, **nil) = a
def nk2(a, b = 0, **nil) = [a, b]
def nk3(*a, **nil) = a
def nk4(*a, z, **nil) = [a, z]
def nkt = (yield rescue [$!.class, $!.message])
nkm = [Hash.ruby2_keywords_hash({k: 5})]
p nkt { nk1(*nkm) }, nkt { nk2(1, *nkm) }, nkt { nk3(*nkm) }, nkt { nk3(0, *nkm) }, nkt { nk4(*nkm) }, nkt { nk4(1, *nkm) }, nkt { send(:nk3, *nkm) }, nkt { send(:nk1, *nkm) }
