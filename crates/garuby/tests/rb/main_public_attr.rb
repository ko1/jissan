# main's public / private, Module#attr, a Method given to define_method.
def t(n) = (r = begin; yield; rescue Exception => e; [e.class, e.message.gsub(/0x\h+/, "XX")]; end; puts "#{n}: #{r.inspect}".gsub(/0x\h+/, "XX"))
class Foo; def self.now(*a) = [self, a]; def self.kw(a, k: 1) = [a, k]; def self.blk = yield; def inst(x) = [self.class, x]; end
class Bar < Foo; end
class Baz
  define_method(:now, &Foo.method(:now))
  define_method(:kw, &Foo.method(:kw))
  define_method(:blk, &Foo.method(:blk))
  define_method(:inst, &Foo.new.method(:inst))
  define_method(:sym, &:to_s)
  define_method(:sz, &[1, 2].method(:size))
  define_method(:push, &[1, 2].method(:push))
end
t(1) { Baz.new.now(1, 2) }
t(2) { Baz.new.kw(1, k: 3) }
t(3) { Baz.new.blk { 9 } }
t(4) { Baz.new.inst(4) }
t(5) { Baz.new.sz }
t(6) { Baz.new.push(4) }
t(7) { Baz.new.kw }
t(11) { class << self; self; end.send(:define_method, :zq, &Foo.method(:now)); zq(1) }
t(12) { define_singleton_method(:zz, &Foo.method(:now)); zz(5) }
t(13) { Baz.class_exec(&Foo.method(:now)) }
t(14) { Baz.new.instance_exec(1, 2, &Foo.method(:now)) }
t(16) { Class.new { define_method(:foo, &Object.method(:name)) }.new.foo }
t(17) { Class.new { define_method(:foo, Foo.method(:now)) }.new.foo }
t(18) { [3, 4].each_slice(2).map(&Foo.method(:now)) }
t(19) { [[3, 4]].each(&Foo.method(:now)) }
t(20) { Baz.new.sym }
t(21) { Baz.new.sym(1) }
t(22) { o = Object.new; def o.m(&b) = b; o.m(&Foo.method(:now)).class }
t(23) { Struct.new(:a).new(1).each(&method(:p)) }
class Tm < Time; class << self; define_method(:now, &::Time.method(:now)); end; end
t(24) { Tm.now.class }
t(25) { Baz.new.now.then { |x| x[0] } }
t(26) { (1..500).map { Baz.new.now(1)[1][0] }.sum }
# top level
t(:p1) { TOPLEVEL_BINDING.eval("public"); }
public
def pub1 = 1
t(:p2) { 5.pub1 }
private
def pri1 = 1
t(:p3) { 5.pri1 }
public def pub2 = 2
t(:p4) { 5.pub2 }
private :pub2
t(:p5) { 5.pub2 }
public :pub2, :pri1
t(:p6) { [5.pub2, 5.pri1] }
t(:p7) { public }
t(:p8) { public :nope }
t(:p9) { [private(:pub1), private(:pub1, :pub2), private([:pub1])] }
t(:a1) { attr :x }
t(:a2) { self.public }
t(:a3) { send(:public, :pub1) }
t(:a4) { Object.new.send(:public) }
t(:a5) { include Comparable; self.class.include?(Comparable) }
t(:a7) { protected }
t(:a8) { module_function }
class At; attr :a, :b; attr "c"; def initialize; @a = 1; @b = 2; @c = 3; end; end
t(:a9) { o = At.new; [o.a, o.b, o.c, o.respond_to?(:a=)] }
class At2; $r = attr(:a, true); end
t(:a10) { [$r, At2.new.respond_to?(:a=)] }
class At3; $r = attr(:a, false); end
t(:a11) { [$r, At3.new.respond_to?(:a=)] }
t(:a13) { Class.new { attr } }
t(:a14) { [Module.private_method_defined?(:attr), Module.method_defined?(:attr), Module.instance_method(:attr).arity] }
t(:a15) { Class.new { private; attr :q; define_method(:z) { q }; public :z }.new.q }
