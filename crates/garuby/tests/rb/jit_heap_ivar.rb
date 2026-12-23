# Instance variables read and written in line by machine code (docs/jit.md 5.14).
class A
  def initialize(n); @a = n; @b = n * 2; end
  def a; @a; end
  def sum; @a + @b; end
  def c; @c; end
  def set_a(x); @a = x; end
  def set_c(x); @c = x; end
  def loop_sum(n)
    i = 0
    s = 0
    while i < n
      s += @a
      @b = s
      i += 1
    end
    s + @b
  end
  # the object moves while the loop runs
  def gc_loop(n)
    i = 0
    s = 0
    while i < n
      @b = [i, i.to_s]
      s += @b[0] + @a + @b[1].size
      i += 1
    end
    @b = s
  end
end
objs = [A.new(1), A.new(2)]
20.times { |i| objs.each { |o| p [o.a, o.sum, o.c] if i > 17 } }
o = A.new(3)
3.times { p o.c }
o.set_c(9)
3.times { p o.c, o.sum }
p o.loop_sum(50), o.gc_loop(300)
# the same class, another shape
class A; def add_d; @d = 1; end; end
o2 = A.new(4)
o2.add_d
o2.set_c(5)
p o2.c, o2.sum, o.c, o2.loop_sum(5)
o2.remove_instance_variable(:@a)
p o2.a, o2.c
begin; o2.sum; rescue => e; p e.class; end
o2.set_a(11)
p o2.a, o2.sum, o2.instance_variables
o.instance_variable_set(:@a, 100)
p o.a, o.sum, o.loop_sum(10)
o.instance_variable_set(:@zzz, 1)
p o.a, o.c, o.instance_variables
# more variables than the object was made with
class Big
  def initialize; @x = 0; end
  def grow; 40.times { |i| instance_variable_set("@v#{i}", i) }; end
  def x; @x; end
  def v39; @v39; end
  def setx(v); @x = v; end
  def setv(v); @v39 = v; end
end
b = Big.new
p b.x, b.v39
b.grow
p b.x, b.v39
b.setx(7); b.setv(:v)
p b.x, b.v39
GC.start
p b.x, b.v39
b.setx(8); b.setv(:w)
p b.x, b.v39
b2 = Big.new
p b2.x, b2.v39
b2.setv(1)
p b2.v39, b.v39
# frozen
f = A.new(5).freeze
p f.a, f.sum, f.c
begin; f.set_a(1); rescue => e; p e.class, e.message.sub(/#<.*/, "#<>"); end
begin; f.set_c(1); rescue => e; p e.class, e.message.sub(/#<.*/, "#<>"); end
p f.a, f.loop_sum(0)
begin; f.loop_sum(3); rescue => e; p e.class; end
g = A.new(6)
p g.set_a(7)
g.freeze
begin; g.set_a(8); rescue => e; p e.class; end
p g.a
# a singleton class
s = A.new(6)
def s.extra; @a + 1; end
p s.a, s.extra, s.sum
s.set_a(7)
p s.a, s.extra
# other classes through a module, a subclass
module M; def ma; @a; end; def mset(x); @a = x; end; end
class B; include M; def initialize; @z = 0; @a = :b; end; end
class C; include M; def initialize; @a = :c; end; end
class D < A; def initialize; super(8); @e = 1; end; end
[B.new, C.new, B.new, C.new].each { |x| p x.ma; x.mset(1); p x.ma }
p D.new.sum, D.new.a
# `self` is no heap object: an Integer, nil, a Symbol, a class; a Bignum and a Float are
class Integer; include M; def iv; @iv; end; end
class NilClass; include M; end
class Symbol; include M; end
class Float; include M; end
p 5.ma, nil.ma, :s.ma, 3.iv, (2**70).iv, (2**70).ma, 1.5.ma, 1e300.ma
class A
  def self.k; @k; end
  def self.k=(x); @k = x; end
end
p A.k
A.k = 3
p A.k, D.k
begin; 5.mset(1); rescue => e; p e.class; end
begin; :s.mset(1); rescue => e; p e.class; end
# a body made for objects meets an Integer, and the other way round
class E; include M; def initialize; @a = :e; end; def m2; @a; end; end
class Integer; def m2; @a; end; end
[E.new, E.new, E.new, 7, nil, E.new, 2**80, :y, E.new].each { |x| p x.ma }
[7, 8, 9, E.new, 10, E.new].each { |x| p x.m2 }
# a block reads and writes them
class G
  def initialize; @t = 0; @l = []; end
  def run(n); n.times { |i| @t += i; @l << @t if i < 3 }; [@t, @l]; end
  def each2; yield @t; yield @l.size; end
end
x = G.new
p x.run(100)
x.each2 { |v| p v }
# instance_variable_get / defined?
class A; def has; [defined?(@a), defined?(@nope)]; end; end
p A.new(1).has, A.new(1).instance_variable_get(:@b)
