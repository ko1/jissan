# What `super` finds is remembered by the class of self and the method: everything that may change it, while the call is hot.
class A; def m(*a) = [:A, *a]; def n = :An; end
class B < A; def m(*a) = [:B, super]; end
class C < B; def m(*a) = [:C, super(*a)]; end
def hot(o, *a) = (r = nil; 40.times { r = o.m(*a) }; r)
c = C.new
p hot(c, 1), hot(B.new, 1)
module M1; def m(*) = [:M1, super]; end
B.include(M1)
p hot(c, 1)
B.prepend(Module.new { def m(*) = [:P, super] })
p hot(c, 1)
class A; def m(*a) = [:A2, *a]; end
p hot(c, 1)
class B; remove_method :m; end
p hot(c, 1)
class A; undef m; end
p((hot(c, 1) rescue [$!.class, $!.message]))
class A; def m(*a) = [:A3, *a]; end
p hot(c, 1)
s = C.new
def s.m(*a) = [:s, super]
p hot(s, 1), hot(c, 1)
s.extend(Module.new { def m(*) = [:X, super] })
p hot(s, 1)

# one function, several classes and names
module Sh; def m(*a) = [:Sh, self.class, super]; end
class D1; def m(*) = :D1; end
class D2; def m(*) = :D2; end
class E1 < D1; include Sh; end
class E2 < D2; include Sh; end
p 40.times.map { [E1.new.m, E2.new.m] }.uniq
class A; def x = :Ax; def y = :Ay; end
class F < A
  def x = [:F, super]
  alias y x
  body = -> { [:dm, super()] }
  define_method(:n) { [:dm, super()] }
end
p 40.times.map { f = F.new; [f.x, f.y, f.n] }.uniq

# a module that is in the ancestors twice, a method bound to an object without its module
module Tw; def m(*a) = [:Tw, super]; end
class T1; def m(*) = :T1; end
class T1; include Tw; end
class T2 < T1; end
T2.prepend(Tw)
p T2.ancestors.count(Tw), hot(T2.new)
module Un; def n = [:Un, super]; end
p 40.times.map { Un.instance_method(:n).bind_call(C.new) }.uniq

# blocks, instance_exec, method_missing, defined?, visibility
class G < A
  def n = [1].map { [:G, super()] }
  def d = [defined?(super), respond_to?(:zz)]
  def zz = super
  def method_missing(k, *a) = [:mm, k, a]
  def blk = proc { |o| super() }
  def ie(o) = o.instance_exec { super() }
end
class A; def blk = :Ablk; def ie(o = nil) = :Aie; end
g = G.new
p 40.times.map { g.n }.uniq, 40.times.map { g.d }.uniq, 40.times.map { g.zz }.uniq, 40.times.map { g.blk.call(1) }.uniq
p (40.times.map { g.ie(1) rescue $!.class }).uniq, 40.times.map { g.ie(G.new) }.uniq, 40.times.map { [g.n, C.new.m] }.uniq
class A; def d = 1; end
p g.d
class A; undef d; end
p g.d, 40.times.map { g.n }.uniq

# keywords, blocks and `new` through it; classes that come and go
class H; def initialize(a, k: 0, &b) = @v = [a, k, b&.call]; attr_reader :v; end
class I < H; def initialize(a, b = 2, k: 1, &) = super(a, k:, &); end
p 40.times.map { |i| I.new(1, k: 3) { 4 }.v }.uniq
300.times do |i|
  k = Class.new(A) { define_method(:n) { [i, super()] } }
  raise unless k.new.n == [i, :An] && k.new.n == [i, :An]
  o = Object.new
  o.singleton_class.include(Module.new { define_method(:to_s) { [i, super().class] } })
  raise unless o.to_s.is_a?(Array) || o.to_s
end

# refinements
module R; refine(A) { def n = [:R, super] }; end
class J < A; def n = [:J, super]; end
using R
p 40.times.map { [J.new.n, A.new.n] }.uniq
