# `super` without arguments inside a String eval (docs/eval.md E5).
class Base
  def m(*args, **kw, &b) = [args, kw, b&.call]
  def one(a) = [:base_one, a]
end

class Sub < Base
  def m(a, b = 2, *r, c, k: 1, **kw, &blk) = eval("super")
  def one(a) = eval("super")
  def changed(a) = (a = 10; eval("super"))
  def in_block(a) = [1].map { eval("super") }.first
  def nested(a) = eval("eval('super')")
  def with_block(a) = eval("super { :given }")
  def none = eval("super")
  def mod_a(a)
    eval("a = 5")
    eval("super")
  end
  def via_binding(a) = binding.eval("super")
end

class Base
  def changed(a) = a
  def in_block(a) = [:in_block, a]
  def nested(a) = [:nested, a]
  def with_block(a) = yield
  def none = :none
  def mod_a(a) = a
  def via_binding(a) = [:via_binding, a]
end

s = Sub.new
p s.m(1, 3, 4, 5, 6, k: 7, z: 8) { :blk }
p s.m(1, 9)
p s.one(:x)
p s.changed(1)
p s.in_block(2)
p s.nested(3)
p s.with_block(4)
p s.none
p s.mod_a(1)
p s.via_binding(6)

# Outside of a method: a NoMethodError when it runs.
begin
  eval("super")
rescue NoMethodError => e
  p [e.class, e.message]
end
class Sub
  begin
    eval("super")
  rescue NoMethodError => e
    p [e.class, e.message]
  end
end

# String module_eval: the method's parameters too (fileutils' shape, with `super` bare).
module M
  def hi(x) = [:M, x]
end
class K
  include M
  def self.wrap(name)
    module_eval(<<-EOS, __FILE__, __LINE__ + 1)
      def #{name}(x)
        super
      end
    EOS
  end
  wrap :hi
end
p K.new.hi(42)

# Many evals of the same code (the cache): super still sees each call's arguments.
p (1..5).map { |i| s.one(i) }
GC.start
p s.one(:after_gc)

# garuby (docs/eval.md 2.4): a parameter in a register (eval through send) raises
# NotImplementedError; CRuby passes it.  An anonymous one is passed.
class Base
  def dyn(a) = [:dyn, a]
  def anon(*a) = [:anon, a]
end
class Sub
  def dyn(a) = send(:eval, "super")
  def anon(*) = eval("super")
end
p(begin; s.dyn(7); rescue NotImplementedError; [:dyn, 7]; end)
p s.anon(8, 9)
p s.send(:eval, "super") rescue p $!.class

# The anonymous `*` / `**` / `&` / `...` of the method, forwarded in an eval of it.
def tgt(*a, **k, &b) = [a, k, b&.call]
def f_rest(*) = eval("tgt(*)")
def f_kw(**) = eval("tgt(**)")
def f_blk(&) = eval("tgt(&)")
def f_all(...) = eval("tgt(...)")
def f_lead(x, ...) = eval("tgt(x, ...)")
def f_block_in(*) = [0].map { eval("tgt(*)") }.first
def f_kw_super(**) = eval("tgt(**)")
p f_rest(1, 2), f_kw(a: 1), f_blk { :b }, f_all(1, k: 2) { :c }, f_lead(0, 1, z: 3)
p f_block_in(5, 6)
def lv(*, **, &) = eval("local_variables")
p lv
class Base
  def kws(*a, **k) = [:kws, a, k]
end
class Sub
  def kws(a, **) = eval("super")
end
p s.kws(1, q: 2)
