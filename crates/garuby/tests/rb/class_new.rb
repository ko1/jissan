# Class.new / Module.new: no name until a constant gets one; the block runs with the new class
# as self and as where `def` defines, while constants stay those of the scopes around it.
K = Class.new { X = 1; def f = 2; Q = 3 }
p X, Q, K.new.f, K, K.name, K.superclass
module M; Z = 1; end
c = Class.new { include M; p((Z rescue :nameerr)); p self == c }
p c.name, c.new.class == c
D = Class.new(StandardError) { def message = "d!" }
p D.superclass, D.new.message
begin
  raise D
rescue StandardError => e
  p e.class, e.message
end
N = Module.new { def mm = 5 }
class E; include N; end
p E.new.mm, N, N.class
p Class.new { |k| p k.class }.class
anon = Class.new
p anon.name
Named = anon
p anon.name, anon
s = Class.new(K) do
  def f = super * 10
  def self.make = new
end
p s.make.f
p Class.new { break 42 }
v = Class.new do
  private
  def hidden = 1
  public
  def shown = hidden + 1
end
p v.new.shown, (v.new.hidden rescue :private)
w = Class.new { def pub = 1 }
p w.new.pub
def in_method
  Class.new { def x = :x }
end
p in_method.new.x
x = 10
k2 = Class.new { define = x + 1; LOCAL_SEEN = define }
p LOCAL_SEEN
al = Class.new do
  def a = :a
  alias b a
  def c = X
  undef a
  class Inner; end
  module MInner; end
end
p al.new.b, al.new.c, (al.new.a rescue :undef), Inner, MInner
Class.new { private }
def after_private = :pub
p self.after_private
nested = Class.new { Class.new { def deep = 1 }; def outer = 2 }
p nested.new.outer, (nested.new.deep rescue :nodeep)
p((Class.new(1) rescue [$!.class, $!.message]))
p((Class.new(Comparable) rescue [$!.class, $!.message]))
p((Class.new(Class) rescue [$!.class, $!.message]))
p((Module.new(1) rescue $!.class))
