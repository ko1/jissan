# attr_reader / attr_writer sends with the instance variable in line (docs/jit.md 5.14).
class P
  attr_reader :x, :none
  attr_writer :y
  attr_accessor :z
  def initialize(x); @x = x; @y = 0; @z = [x]; end
  def y; @y; end
  def sx; x; end
  def sset(v); self.z = v; end
end
def rx(o); o.x; end
def rn(o); o.none; end
def wy(o, v); o.y = v; end
def rz(o); o.z; end
def wz(o, v); o.z = v; end
def sum(os)
  i = 0
  s = 0
  while i < os.size
    o = os[i]
    o.y = o.x + i
    s += o.x + o.y + o.z.size
    o.z = [i.to_s, s]
    i += 1
  end
  s
end
ps = [P.new(1), P.new(2), P.new(3)]
5.times { p [rx(ps[0]), rn(ps[1]), wy(ps[2], 5), ps[2].y, rz(ps[0]), wz(ps[1], :w), ps[1].z, ps[0].sx, ps[0].sset(4), ps[0].z] }
p sum(ps), sum(ps), ps.map(&:y), ps.map(&:z)
# another shape, another class with the same names
q = P.new(7)
q.instance_variable_set(:@extra, 1)
class Q; attr_accessor :x, :y, :z, :none; def initialize; @z = :qz; @x = :qx; end; end
class R < P; def initialize; super(9); @r = 1; end; end
[q, Q.new, R.new, ps[0], Q.new].each { |o| p [rx(o), rn(o), wy(o, 6), rz(o), wz(o, 8), rz(o), o.y] }
# frozen
f = P.new(5).freeze
p rx(f), rn(f), rz(f)
begin; wy(f, 1); rescue => e; p e.class, e.message.sub(/#<.*/, "#<>"); end
begin; wz(f, 1); rescue => e; p e.class; end
g = P.new(6)
p wy(g, 1)
g.freeze
begin; wy(g, 2); rescue => e; p e.class; end
p g.y
# no object: nil, an Integer, a Struct, a class
S = Struct.new(:x, :y, :z, :none)
class Integer; attr_reader :x; end
class NilClass; attr_reader :x; end
class P; class << self; attr_accessor :x; end; end
P.x = :px
p rx(S.new(1)), rx(5), rx(nil), rx(P), rx(2**70), wy(S.new(1), 2)
begin; rx(:sym); rescue NoMethodError => e; p e.class; end
# a singleton class, a singleton method
s = P.new(10)
def s.x; :single; end
t = P.new(11)
t.singleton_class
p rx(s), rx(t), rx(ps[1]), wy(t, 3), t.y
# the variable removed, added again in another slot
u = P.new(12)
p rx(u)
u.remove_instance_variable(:@x)
p rx(u), rz(u)
u.instance_variable_set(:@x, 13)
p rx(u), rz(u), wz(u, 1), rz(u), rx(u)
# more variables than the object was made with
class Big
  attr_accessor :a, :v30
  def initialize; @a = 1; end
  def grow; 40.times { |i| instance_variable_set("@v#{i}", i) }; end
end
def ra(o); o.a; end
def rv(o); o.v30; end
def wv(o, x); o.v30 = x; end
b = Big.new
p ra(b), rv(b)
b.grow
p ra(b), rv(b), wv(b, :b), rv(b)
GC.start
p ra(b), rv(b), wv(b, :c), rv(b)
p rv(Big.new), wv(Big.new, 1)
# the object moves while the loop runs
def gc_loop(n)
  o = P.new(1)
  i = 0
  while i < n
    o.z = [o.z.size, i.to_s]
    o.y = o.z[0] + o.x
    i += 1
  end
  [o.y, o.z]
end
p gc_loop(300)
# the methods change under the bodies: redefined, removed, private, in a subclass, by a module
def loop_x(o, n, at)
  i = 0
  r = []
  while i < n
    r << o.x
    yield if i == at
    i += 1
  end
  r
end
o = P.new(20)
p loop_x(o, 4, 1) { class P; def x; [:redef, @x]; end; end }
p rx(o), o.sx, rx(R.new)
class P; attr_reader :x; end
p rx(o), loop_x(o, 4, 1) { class R; def x; :in_r; end; end }, rx(R.new), loop_x(R.new, 2, 9) {}
p loop_x(o, 4, 1) { module M; def x; :m; end; end; class P; prepend M; end }
p rx(o), o.sx
module M; remove_method :x; end
p rx(o), loop_x(o, 3, 0) { class P; private :x; end }.size rescue p $!.class
begin; rx(o); rescue NoMethodError => e; p e.class; end
p o.sx
class P; public :x; end
p rx(o), loop_x(o, 3, 0) { class P; remove_method :x; end } rescue p $!.class
begin; rx(o); rescue NoMethodError => e; p e.class; end
class P; attr_reader :x; end
p rx(o)
def loop_w(o, n, at)
  i = 0
  while i < n
    o.y = i
    yield if i == at
    i += 1
  end
  o.y
end
p loop_w(o, 4, 1) { class P; def y=(v); @y = [:redef, v]; end; end }
p wy(o, 1), o.y
class P; attr_writer :y; end
p wy(o, 2), o.y, loop_w(o, 4, 1) { class P; undef_method :y=; end } rescue p $!.class
begin; wy(o, 3); rescue NoMethodError => e; p e.class; end
p o.y
# method_missing and respond_to? are not disturbed
class MM; def method_missing(n, *a); [:mm, n, a]; end; def respond_to_missing?(*) = true; end
p rx(MM.new), wy(MM.new, 1)
