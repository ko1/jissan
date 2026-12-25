# GC roots of the arguments of a call: the Hash of `**opts` and its copies, the Array of `*rest`, `...`, a marked Hash,
# `super` without arguments (docs/keywords.md 5 and 6).  Run by the checking build (tools/gate.sh gcmodes).
class Key
  def initialize(s) = @s = s
  def hash = @s.hash
  def eql?(o) = (GC.start; false)
  def inspect = "Key"
end
def f2(k: 0, l: 0, **o) = [k, l, o]
def f3(a = [1], *r, k: "k" * 3, l: 0, m: 0, **o, &b) = [a, r, k, l, m, o, b&.call]
def rest(*r, **o) = [r, o]
def dots(...) = f3(...)
def dots2(x, ...) = [rest(...), dots(x, ...)]
def named(*r, **o, &b) = f3(*r, **o, &b)
def anon(*, **) = f2(**)
def pos(*r) = r
def last(x = nil, h = nil) = h
ruby2_keywords def marked(*r) = f3(*r)
class A; def m(*r, k: 0, **o) = [r, k, o]; end
class B < A; def m(x, *r, k: "d" * 2, l: 3, **o) = super; end
class C < B; def m(...) = [super, super(...)]; end
class V; def to_hash = {k: "v" * 3, "s" => "w" * 3}; def to_a = ["x" * 3, "y" * 3]; def to_proc = -> { "p" * 3 }; end

h = {k: "a" * 3, l: "b" * 3, z: "c" * 3}
i = {}.compare_by_identity
i[:k] = "i" * 3
i[:z] = "j" * 3
d = Hash.new("d" * 3)
d[:l] = "e" * 3
g = h.dup
g[Key.new(:k)] = "g" * 3
g[Key.new(:l)] = "h" * 3
s = ["1" * 3, "2" * 3]
2.times do
  [h, i, d, g, {}].each do |x|
    p f2(**x), f3(*s, **x), rest(*s, **x), dots(*s, **x), dots2(*s, **x), named(*s, **x), anon(*s, **x)
    p marked(*s, **x), pos(*s, **x), last(*s.first(1), **x), B.new.m(*s, **x), C.new.m(*s, **x)
    p f3(*s, *s, **x), f3(*s, **x, &(1; nil)), send(:f3, *s, **x), method(:f3).call(*s, **x)
  end
  p dots(*s, k: "n" * 3, q: "o" * 3), dots2("m" * 3, k: "n" * 3), dots { "b" * 3 }
  p f3(*V.new, **V.new, &V.new), rest(*V.new, **V.new, &(1; nil)), pos(*V.new, "t" * 3), Struct.new(:a, :b).new(*V.new).to_a
  p (send([:pos, "u" * 3], *s) rescue $!.class)
end
