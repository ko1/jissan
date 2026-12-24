# Refinements and machine code: refined calls in hot loops, a `using` after the code was made hot, and code
# outside of the refinements that goes on as it was.
class V; attr_reader :v; def initialize(v) = @v = v; def +(o) = V.new(v + o.v); def dbl = v * 2; def call_dbl = dbl; end
module R
  refine V do
    def dbl = super + 1
    def tpl = v * 3
    def +(o) = V.new(v + o.v + 1000)
  end
  refine Integer do
    def add(o) = self + o
    def %(o) = 7
  end
  refine Array do
    def total = sum
  end
end
def outside(n)              # no refinement: Integer#%, V#dbl, V#+ as they are
  s = 0; i = 0; v = V.new(3)
  while i < n
    s += i % 5 + v.dbl + (v + v).v
    i += 1
  end
  s
end
def hot(n) = (i = s = 0; v = V.new(2); while i < n; s += v.dbl; i += 1; end; s)
p outside(100), hot(100)
load File.expand_path("refine_used/inner.rb", __dir__)
p outside(100), hot(100)
$inner.each { |f| p f.call(100) }
p outside(300), hot(300)
using R
def hot2(n)
  i = s = 0; v = V.new(2)
  while i < n
    s += v.dbl + v.tpl + (v + v).v + (i % 5) + i.add(1)
    i += 1
  end
  s
end
p hot2(10), hot2(200), hot(200), outside(200)
def blocks(n) = n.times.sum { |i| [i, 1].total + V.new(i).tpl }
p blocks(100)
def poly(x) = x.dbl
r = []
120.times { |i| r << poly(V.new(i)) }
p r.sum
module R; refine(V) { def dbl = super + 100 }; end     # redefined after the calls
p hot2(200), poly(V.new(1))
class V; def dbl = v * 10; end                          # the method under it too
p hot2(200), poly(V.new(1)), hot(100), outside(100)
def sup(n) = (s = 0; n.times { |i| s += V.new(i).dbl }; s)
p sup(100)
class Integer; def tw = self * 2; end
module R9; refine(Integer) { def tw = super + 1; def *(o) = 5 }; end
def tws(n) = (s = 0; n.times { |i| s += i.tw }; s)
p tws(100)
using R9
def tws2(n) = (s = 0; n.times { |i| s += i.tw; s += i * 3 }; s)
p tws(100), tws2(100)
def syms(n) = (a = nil; n.times { a = [V.new(1), V.new(2)].map(&:tpl) }; a)
p syms(60)
def interp(n) = (a = nil; n.times { |i| a = "#{i}/#{V.new(i).tpl}" }; a)
p interp(60)
class W; def initialize = @a = [1, 2]; def [](i) = @a[i]; def []=(i, x); @a[i] = x; end; end
module RW; refine(W) { def [](i) = super + 1; def []=(i, x); super(i, x * 2); end }; end
using RW
def idx(n) = (w = W.new; n.times { |i| w[0] += 1; w[1] = i }; [w[0], w[1]])
p idx(5), idx(80)[1]
