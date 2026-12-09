# Instance variables in shapes (docs/ivar.md): inline caches across shapes, order, removal, GC.

class P
  def initialize(order)
    order.each { |n| instance_variable_set(n, n.to_s * 2) }
  end
  def a; @a; end
  def b; @b; end
  def c; @c; end
  def set_a(v); @a = v; end
end

# The same class, ivars set in different orders: one cache site sees several shapes.
objs = [%i[@a @b @c], %i[@c @b @a], %i[@b], [], %i[@a]].map { |o| P.new(o) }
objs.each { |o| p [o.a, o.b, o.c, o.instance_variables] }
objs.each { |o| o.set_a(1) }
objs.each { |o| p [o.a, o.instance_variables] }

# Many ivars, set and read in a loop (the cache hits), a fresh object each time (the cache adds slots).
class Many
  def initialize
    @v0 = 0; @v1 = 1; @v2 = 2; @v3 = 3; @v4 = 4; @v5 = 5; @v6 = 6; @v7 = 7; @v8 = 8; @v9 = 9
    @v10 = 10; @v11 = 11; @v12 = 12; @v13 = 13; @v14 = 14; @v15 = 15; @v16 = 16; @v17 = 17; @v18 = 18; @v19 = 19
    @v20 = 20; @v21 = 21; @v22 = 22; @v23 = 23; @v24 = 24; @v25 = 25; @v26 = 26; @v27 = 27; @v28 = 28; @v29 = 29
  end
  def sum; @v1 + @v5 + @v10 + @v15 + @v20 + @v25 + @v29; end
  def bump; @v29 += 1; @v0 = "s#{@v29}"; end
end
total = 0
200.times { m = Many.new; m.bump; total += m.sum }
m = Many.new
100.times { m.bump }
p m.instance_variable_get(:@v0), m.instance_variables.size, total

# remove_instance_variable: the order of the rest, the cache after it, the error.
class R
  def initialize; @x = 1; @y = 2; @z = 3; end
  def y; @y; end
  def z; @z; end
end
r = R.new
3.times { r.y }
p r.remove_instance_variable(:@y)
p r.instance_variables, r.y, r.z, defined?(r.y)
r.instance_variable_set(:@y, 22)
p r.instance_variables, r.y, r.z
begin
  r.remove_instance_variable(:@nope)
rescue NameError => e
  p e.class, e.message, e.name
end
r2 = R.new
p r2.y, r2.instance_variables

# A subclass: the parent's methods read its objects' ivars, which it adds more of.
class S < R
  def initialize; @s = 0; super; @t = 9; end
  def t; @t; end
end
s = S.new
p s.y, s.z, s.t, s.instance_variables
p [R.new, S.new, R.new].map(&:y)

# Unset ivars read nil; defined?; dup copies them in order.
class U; def g; @g; end; def d; defined?(@g); end; def sg; @g = :g; end; end
u = U.new
p u.g, u.d
u.sg
p u.g, u.d
x = s.dup
p x.instance_variables, x.t

# Values in ivars survive collections (GARUBY_GC_STRESS runs this file too).
class Node
  def initialize(v, nxt); @v = v; @nxt = nxt; @s = "n#{v}"; end
  def v; @v; end
  def nxt; @nxt; end
  def s; @s; end
end
list = nil
300.times { |i| list = Node.new(i, list) }
acc = []
n = list
while n
  acc << n.s if n.v % 50 == 0
  n = n.nxt
end
p acc
