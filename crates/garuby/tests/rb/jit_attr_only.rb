# Bodies whose only assumption of the method tables is an `attr_*` method in line: a change of
# the method while the loop runs must reach them.
def cls(&b) = Class.new { attr_accessor :x; def initialize; @x = 1; end; class_eval(&b) if b }
def reader(c, change)
  o = c.new
  i = 0
  s = []
  while i < 120
    s << o.x
    change.call(c, o) if i == 60
    i += 1
  end
  s.tally
end
def writer(c, change)
  o = c.new
  i = 0
  while i < 120
    o.x = i
    change.call(c, o) if i == 60
    i += 1
  end
  o.instance_variable_get(:@x)
end
# (each its own loop: a body of a function above has other sends too)
o = cls.new
c = o.class
pr = proc { c.class_eval { def x = 10 } }
i = 0
s = 0
while i < 200
  s += o.x
  pr.call if i == 100
  i += 1
end
p s

o = cls.new
c = o.class
pr = proc { c.class_eval { def x=(v); @x = v + 1000; end } }
i = 0
while i < 200
  o.x = i
  pr.call if i == 100
  i += 1
end
p o.x

p reader(cls, proc { |k, _| k.class_eval { def x = :def } })
p reader(cls { def y = :alias }, proc { |k, _| k.class_eval { alias_method :x, :y } })
p reader(cls, proc { |k, _| k.prepend(Module.new { def x = :prepend }) })
p reader(cls, proc { |_, o| def o.x = :singleton })
p reader(cls, proc { |_, o| o.extend(Module.new { def x = :extend }) })
p reader(Class.new(cls), proc { |k, _| k.class_eval { def x = :sub } })
p reader(Class.new(cls), proc { |k, _| k.include(Module.new { def x = :include }) })
p reader(cls, proc { |k, _| k.class_eval { attr_reader :x; undef_method :x; define_method(:x) { :bmethod } } })
p((reader(cls, proc { |k, _| k.class_eval { private :x } }) rescue $!.class))
p((reader(cls, proc { |k, _| k.class_eval { undef_method :x } }) rescue $!.class))
p((reader(cls, proc { |k, _| k.class_eval { remove_method :x } }) rescue $!.class))
p writer(cls, proc { |k, _| k.class_eval { def x=(v); @x = [v]; end } })
p writer(cls, proc { |_, o| def o.x=(v); @x = -v; end })
p((writer(cls, proc { |_, o| o.freeze }) rescue $!.class))

# methods of nothing but the send, changed between their calls
class P; attr_accessor :x; def initialize; @x = 1; end; end
def get(o) = o.x
def set(o, v) = (o.x = v)
o = P.new
i = 0
while i < 200
  get(o)
  set(o, 5)
  i += 1
end
class P
  def x = :new
  def x=(v); @x = v * 100; end
end
p get(o)
set(o, 7)
p o.instance_variable_get(:@x)

# singleton classes that are released, and their numbers given to others
class Q; attr_accessor :x; def initialize(x); @x = x; end; end
i = 0
s = 0
mk = proc do |k|
  o = Q.new(k)
  o.define_singleton_method(:y) { 1 }
  class << o; attr_reader :x; end if k.even?
  (def o.x = -1) if k.odd?
  o
end
while i < 300
  o = mk.call(i)
  s += o.x
  s += o.x
  GC.start if i % 50 == 0
  i += 1
end
p s
