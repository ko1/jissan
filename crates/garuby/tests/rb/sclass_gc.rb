# Singleton classes of dead objects are released (docs/gc.md "Singleton classes"); what still
# names one keeps it: the object, a clone, the class value, a Method / UnboundMethod, a Proc
# made in it, a constant in it, a method copied out of it.
m = Module.new { def ext = :ext }

# Many objects extended, given singleton methods, then dropped.
3000.times do |i|
  [i].extend(m)
  o = Object.new
  o.define_singleton_method(:who) { i }
  def o.x = 1
  class << o
    def y = 2
    Z = 3
  end
end
GC.start

kept = Array.new(20) do |i|
  o = Object.new
  o.define_singleton_method(:who) { i }
  o.extend(m)
  o
end
1000.times { Object.new.define_singleton_method(:junk) { 0 } }
GC.start
p kept.each_with_index.all? { |o, i| o.who == i && o.ext == :ext }
p kept[3].singleton_methods.sort

# Only the singleton class value is kept: its methods, constants and ivars stay.
sc = Object.new.singleton_class
sc.class_eval { def hi = :hi; C = 42 }
sc.instance_variable_set(:@iv, [1, 2])
2000.times { Object.new.singleton_class }
GC.start
p sc.instance_methods(false), sc.const_get(:C), sc.instance_variable_get(:@iv)
p sc.inspect.start_with?("#<Class:#<Object")

# The singleton class of a singleton class, kept only by the inner one's value.
o2 = Object.new
meta = o2.singleton_class.singleton_class
o2 = nil
1000.times { Object.new.extend(m) }
GC.start
p meta.inspect.start_with?("#<Class:#<Class:#<Object")

# An UnboundMethod and a Method of a singleton method.
um = begin
  t = Object.new
  def t.hello(x) = "hello #{x}"
  t.singleton_class.instance_method(:hello)
end
bm = begin
  t = Object.new
  def t.bye = "bye"
  t.method(:bye)
end
1000.times { Object.new.extend(m) }
GC.start
p um.name, um.owner.inspect.start_with?("#<Class:"), bm.call

# A Proc made in a singleton class body, and a lambda made in a singleton method.
pr = begin
  t = Object.new
  class << t
    W = :w
    proc { W }
  end
end
lm = begin
  t = Object.new
  def t.mk = -> { self.class }
  t.mk
end
1000.times { Object.new.extend(m) }
GC.start
p pr.call, lm.call

# A method copied out of a singleton class keeps working.
class Holder; end
src = Object.new
src.define_singleton_method(:greet) { :greet }
Holder.define_method(:greet2, &src.method(:greet).to_proc)
src = nil
1000.times { Object.new.extend(m) }
GC.start
p Holder.new.greet2

# A singleton object referred to only from a singleton class constant of a live object.
host = Object.new
class << host
  INNER = Object.new.tap { |x| def x.v = :inner }
end
1000.times { Object.new.extend(m) }
GC.start
p host.singleton_class::INNER.v

# Inline caches do not hit a recycled class.
def call_who(o) = o.who
objs = Array.new(3) { |i| x = Object.new; x.define_singleton_method(:who) { i * 10 }; x }
p objs.map { |o| call_who(o) }
objs = nil
2000.times { Object.new.extend(m) }
GC.start
fresh = Array.new(3) { |i| x = Object.new; x.define_singleton_method(:who) { i + 100 }; x }
p fresh.map { |o| call_who(o) }
p fresh.map { |o| o.singleton_methods }
