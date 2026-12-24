# The name of a class is given when a constant is set to it, and with it what is in it; in a module without a name it has a name of its address.
# (one named only through its module had `::C1`)
def h(s) = s && s.to_s.gsub(/0x\h+/, "0x")
module Out; end
Out.const_set(:In, Module.new)
class Out::In::C1; $n = name; end
p $n, Out::In::C1.name, Out::In::C1
module Out; module In; class C2; $n = name; end; end; end
p $n
m = Module.new
class m::C3; $n = name; end
p h($n), h(m::C3.name)
m.const_set(:C4, Class.new)
p h(m::C4.name)
m::C3.const_set(:D, Class.new)
p h(m::C3::D.name)
Named = m
p m::C3.name, m::C4.name, m::C3::D.name, m.name
k = Class.new { const_set(:X, Class.new) }
p h(k::X.name), h(k::X.inspect), h(k::X.singleton_class.inspect), h(k::X.new.inspect)
K2 = k
p k::X.name, k::X.singleton_class.inspect, h(k::X.new.inspect)
class Foo; class << self; X = Class.new; class Y; end; end; end
p h(Foo.singleton_class::X.name), h(Foo.singleton_class::Y.name), h(Foo.singleton_class::Y)
S1 = Foo.singleton_class
p S1
m = Module.new
m::A = a = Class.new
B = a
p a.name, m.name
c = Class.new
m::C = c; m::D = c
p h(c.name)
n = Module.new
n::E = c
p h(c.name)
N = n
p h(c.name), h(m.name)
M = m
p h(c.name)
q = Class.new
Q1 = q; Q2 = q
p q.name
s = Struct.new(:a); T = s; p T.name, T.new(1)
r = Class.new(StandardError); p h(r.new.message), h((raise r rescue $!.inspect)); RR = r; p r.new.message
o = Object.new; os = o.singleton_class; os.const_set(:Z, Class.new); p h(os::Z.name)
x = Module.new { module_eval "module Inner; class Deep; end; end" }
p h(x::Inner.name), h(x::Inner::Deep.name); XX = x; p XX::Inner::Deep.name, x::Inner.name, XX::Inner::Deep.singleton_class
d = XX.dup; p h(d.name), d::Inner.name; DD = d; p d.name, d::Inner.name
y = Module.new; y.const_set(:XX2, XX); YY = y; p XX.name
Object.send(:remove_const, :T); p s.name; T3 = s; p s.name
z = Class.new; z.const_set(:Me, z); p h(z.name); ZZ = z; p z.name, z::Me.name
class Module; def nm = name; end
p Module.new.nm, h(Class.new.to_s), h(Class.new.new)
e = Class.new; begin; e.new.foo; rescue => x1; p h(x1.message); end; EE = e; begin; e.foo; rescue => x1; p x1.message; end

class Ivl; end
1000.times { |i| Ivl.const_set("N#{i}", Module.new { const_set(:In, Class.new) }) }
p Ivl::N7::In, Ivl.constants.size, Ivl.constants.all? { |n| Ivl.const_get(n).const_get(:In).name == "Ivl::#{n}::In" }
