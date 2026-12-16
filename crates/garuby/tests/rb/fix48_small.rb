sc = Class.new { def self.t = :t }
c = Class.new(sc) { singleton_class.prepend(Module.new { def bar = :bar }); extend(Module.new { def quux = :quux }); def self.baz = :baz }
p c.singleton_method(:bar).call, c.singleton_method(:baz).call, c.singleton_method("quux").call
p((c.singleton_method(:t) rescue $!.class))
c2 = Class.new(c)
p((c2.singleton_method(:bar) rescue $!.class), (c2.singleton_method(:baz) rescue $!.class), (c2.singleton_method(:quux) rescue $!.class))
o = Object.new
def o.a = 1
class << o; private def pv = 2; end
p o.singleton_method(:a).call, o.singleton_method(:pv).call
p((o.singleton_method(:b) rescue [$!.class, $!.name]))
p((1.singleton_method(:b) rescue [$!.class, $!.message]))
p((o.singleton_method(:to_s) rescue $!.class))
e = NameError.new("m", :n, receiver: 5); p e.receiver, e.name, e.message
p((NameError.new("m", receiver: 3, foo: 1) rescue $!), (NameError.new("m", :n, 1) rescue $!.class))
p NoMethodError.new("m", :n, receiver: 7).receiver
