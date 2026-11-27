# define_method with a block, a Proc, a Method or an UnboundMethod; define_singleton_method;
# instance_method.
class A
  define_method(:foo) { |x, y = 2| [self.class, x, y] }
  r = define_method(:bar, proc { |a| a })
  p r
  def base(x) = "base#{x}"
  private
  define_method(:priv) { 1 }
  public
  define_method(:ret) { return 5; 6 }
  define_method(:brk) { break 7 }
  define_method(:nxt) { next 8; 9 }
  define_method(:blk) { |&b| b.call(3) }
  define_method(:given) { block_given? }
  define_method(:boom) { raise "x" }
  define_method(:kw) { |a, k: 1| [a, k] }
  define_method("str") { :str }
  define_method(:up, &:upcase)
  define_method(:each_ret) { [1, 2, 3].each { |i| return i * 10 if i == 2 }; 0 }
end
class B < A
  define_method(:base) { |x| super(x) + "!" }
  define_method(:zs) { super }
  define_method(:base2, instance_method(:base))
  define_method(:nested) { [1].map { |i| super(i) rescue $!.class } }
end
a = A.new
p a.foo(1), a.foo(1, 3)
p a.bar([1, 2])
begin; a.bar(1, 2); rescue ArgumentError => e; p e.message; end
begin; a.foo; rescue ArgumentError => e; p e.message; end
p (a.priv rescue $!.class), a.send(:priv)
p a.ret, a.brk, a.nxt, a.blk { |v| v * 2 }, a.given { }, a.each_ret
p a.kw(1, k: 3), a.kw(2), a.str, a.up("abc")
begin; a.boom; rescue => e; p e.message; end
p B.new.base(1), B.new.base2(2)
begin; B.new.zs; rescue RuntimeError => e; p e.message; end
p B.new.nested
p A.instance_method(:foo).arity, A.new.method(:bar).arity, A.instance_method(:base).owner
begin; A.instance_method(:nope); rescue NameError => e; p e.message; end
begin; A.define_method(:z, 1); rescue TypeError => e; p e.message; end
begin; A.define_method(:z); rescue ArgumentError => e; p e.message; end
begin; String.define_method(:z, A.instance_method(:base)); rescue TypeError => e; p e.message; end

o = Object.new
p o.define_singleton_method(:hi) { |n| "hi #{n} #{self == o}" }
p o.hi(2)
A.send(:define_method, :plus, A.instance_method(:foo))
p A.new.plus(9)

# a closure over the locals where it was made
x = 10
A.define_method(:cl) { x += 1 }
p a.cl, a.cl, x

# at the top level with a receiver: public (the top level's default is private)
Object.define_method(:top_dm) { :top }
p 1.top_dm
# main's own define_method: public too
p define_method(:top2) { |v| [:top2, v, self.class] }
p 1.top2(0), top2(1), (Object.new.top2 rescue $!.class)
p self, self.class, inspect

module M
  module_function
  define_method(:mf) { :mf }
end
class UsesM; include M; def call_mf = mf; end
p M.mf, UsesM.new.call_mf, (UsesM.new.mf rescue $!.class)

C = Class.new do
  define_method(:in_new) { :in_new }
end
p C.new.in_new

# the Procs survive collections
procs = (1..50).map { |i| A.define_method(:"m#{i}") { |v| [i, v, "s" * i].size } }
100.times { "garbage" * 10 }
p A.new.m7(1), A.new.m50(2)
