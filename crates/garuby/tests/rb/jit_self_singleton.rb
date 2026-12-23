# `self` gets a singleton class while a body that assumes its class runs: the calls after that
# are of the singleton's methods, though other objects have bodies made for the class since.
# Each case has a class of its own: a function that has met a second class of `self` assumes
# none from then on.  `sing` (in `W`) makes the singleton class and runs `bar` for others, so
# that it is compiled for the class again; it runs in the warm-up too, for other objects: a
# send that runs for the first time retires the body by itself.
class W
  def sing(o = self)
    o.instance_eval(&SING)
    k = 0
    q = self.class.new
    while k < 40
      q.bar
      k += 1
    end
    0
  end
  def none = 0
end
SING = proc { def self.baz = 2 }

# the rest of one call
class Rest < W
  def baz = 1
  def bar = baz
  def go(f)
    a = bar
    f ? sing : none
    a * 10 + bar
  end
end
60.times { Rest.new.go(false) }
p Rest.new.go(true), Rest.new.go(false)

# a loop that is running
class Turns < W
  def baz = 1
  def bar = baz
  def go(n, at)
    s = 0
    i = 0
    while i < n
      sing if i == at
      s += bar
      i += 1
    end
    s
  end
end
Turns.new.go(5, 3)
Turns.new.go(100, -1)
p Turns.new.go(100, 50), Turns.new.go(100, -1)

# a block that a builtin calls in a loop
class Block < W
  def baz = 1
  def bar = baz
  def go(a, at)
    s = 0
    a.each { |i| sing if i == at; s += bar }
    s
  end
end
Block.new.go([1, 2, 3], 3)
Block.new.go((0...100).to_a, -1)
p Block.new.go((0...100).to_a, 50), Block.new.go((0...100).to_a, -1)

# a block that machine code calls
class Yield < W
  def baz = 1
  def bar = baz
  def each(n)
    i = 0
    while i < n
      yield i
      i += 1
    end
  end
  def go(n, at)
    s = 0
    each(n) { |i| sing if i == at; s += bar }
    s
  end
end
Yield.new.go(5, 3)
Yield.new.go(100, -1)
p Yield.new.go(100, 50), Yield.new.go(100, -1)

# frames below the one that does it
class Deep < W
  def baz = 1
  def bar = baz
  def go(n, f)
    return f ? sing : none if n == 0
    x = go(n - 1, f)
    x * 2 + bar
  end
end
60.times { Deep.new.go(5, false) }
p Deep.new.go(5, true), Deep.new.go(5, false)

# instance variables around it
class Ivars < W
  def baz = 1
  def bar = baz
  def initialize; @v = 5; end
  def go(f)
    @v += 1
    f ? sing : none
    @v += 1
    @w = @v
    [bar, @v, @w]
  end
end
60.times { Ivars.new.go(false) }
p Ivars.new.go(true), Ivars.new.go(false)

# by `extend`, in the method itself
class Ext < W
  def baz = 1
  def bar = baz
  def go(m)
    a = bar
    m ? extend(m) : none
    40.times { Ext.new.bar } if m
    [a, bar]
  end
end
60.times { Ext.new.go(nil) }
p Ext.new.go(Module.new { def baz = 3 }), Ext.new.go(Module.new { def bar = 4 }), Ext.new.go(nil)

# by the block of a `yield`
class ByBlock < W
  def baz = 1
  def bar = baz
  def go(i)
    a = bar
    yield i
    a * 10 + bar
  end
end
60.times { |i| ByBlock.new.go(i) { |x| x } }
o = ByBlock.new
p o.go(1) { |x| W.instance_method(:sing).bind_call(ByBlock.new, o) }, ByBlock.new.go(1) { |x| x }

# from another fiber
class Fib < W
  def baz = 1
  def bar = baz
  def go(n)
    s = 0
    i = 0
    while i < n
      Fiber.yield(s) if i == n / 2
      s += bar
      i += 1
    end
    s
  end
end
3.times { f = Fiber.new { Fib.new.go(80) }; f.resume; f.resume }
fs = 3.times.map { q = Fib.new; [q, Fiber.new { q.go(80) }] }
p fs.map { |_, f| f.resume }
Fib.new.sing(fs[1][0])
p fs.map { |_, f| f.resume }

# a frame in a body that is not its function's any more (another class of `self` came)
class Old < W
  def baz = 1
  def bar = baz
  def go(f)
    a = bar
    if f
      40.times { OldSub.new.go(false) }
      sing
    end
    a * 10 + bar
  end
end
class OldSub < Old; end
60.times { Old.new.go(false) }
p Old.new.go(true), Old.new.go(false)

# `define_method`, `instance_eval`, `send`
class Other < W
  def baz = 1
  def bar = baz
  define_method(:dm) { |f| a = bar; f ? sing : none; [a, bar] }
  def sym(f) = [send(:bar), (f ? sing : none), send(:bar), bar]
end
60.times { Other.new.dm(false); Other.new.sym(false); Other.new.instance_eval { bar } }
p Other.new.dm(true), Other.new.sym(true), Other.new.sym(false)
p Other.new.instance_eval { a = bar; sing; [a, bar] }

# many objects: each gets one in its own method
class D
  def initialize(k); @k = k; extend(M) if k.odd?; @r = tag; end
  def tag = :plain
  attr_reader :r
  module M; def tag = :ext; end
end
p 200.times.map { |i| D.new(i).r }.tally

# main
def name_of = :main
i = 0
r = []
while i < 100
  r << name_of
  singleton_class.define_method(:name_of) { :own } if i == 50
  i += 1
end
p r.tally

# a class: the singleton class of a singleton class (its class was Class until then)
class Class
  def who = :class
  def ask = who
  def meta(f)
    a = ask
    if f
      class << self; def who = :meta; end
      t = (class << Object.new; self; end)
      40.times { t.ask }
    end
    [a, ask]
  end
end
def sclass = (class << Object.new; self; end)
60.times { sclass.meta(false) }
p sclass.meta(true), sclass.meta(false)
