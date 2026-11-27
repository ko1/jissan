# What a fiber has of its own besides its frames: the objects being walked by inspect / == /
# hash / join (the guard against recursive structures), and why method_missing was called.
# and `$!`.  What it shares: the default visibility of a class body (`private` without arguments).

def vis
  yield
  :public
rescue NoMethodError
  :private
end

# --- a class body suspended in a fiber, another one run meanwhile
f = Fiber.new do
  class A
    def a1; end
    private
    Fiber.yield
    def a2; end
  end
  :a_done
end
g = Fiber.new do
  class B
    def b1; end
    Fiber.yield
    def b2; end
    private
    def b3; end
  end
  :b_done
end
g.resume
f.resume
class C
  private
  def c1; end
end
class D
  def d1; end
end
p g.resume, f.resume
p [vis { A.new.a1 }, vis { A.new.a2 }, vis { B.new.b1 }, vis { B.new.b2 }, vis { B.new.b3 }, vis { C.new.c1 }, vis { D.new.d1 }]

# a fiber made in a class body after `private` defines private methods
class E
  private
  Fiber.new { def e1; end }.resume
  public
  Fiber.new { def e2; end }.resume
end
p [vis { E.new.e1 }, vis { E.new.e2 }]

# --- inspect / to_s / == / hash / join of a structure, suspended in the middle
class Elem
  def initialize(n) = @n = n
  def inspect
    Fiber.yield "inspect #{@n}"
    "E#{@n}"
  end
  def to_s
    Fiber.yield "to_s #{@n}"
    "e#{@n}"
  end
  def ==(o)
    Fiber.yield "== #{@n}"
    true
  end
  def hash
    Fiber.yield "hash #{@n}"
    @n
  end
  def eql?(o) = true
end

shared = [Elem.new(1), [Elem.new(2)]]
shared << shared
i1 = Fiber.new { shared.inspect }
i2 = Fiber.new { shared.inspect }
# Both walk the same Array at once: neither sees the other's walk as a recursion.
p [i1.resume, i2.resume, i1.resume, i2.resume, i1.resume, i2.resume]
# While a fiber is suspended in the Array's inspect, the root inspects an Array of its own.
i3 = Fiber.new { shared.inspect }
i3.resume
plain = [1, [2, 3]]
plain << plain
p plain
p i3.resume, i3.resume

j1 = Fiber.new { [Elem.new(3), [Elem.new(4)]].join(",") }
p j1.resume
p [[1, 2], [3]].join("-")
p j1.resume, j1.resume

other = [Elem.new(5), [Elem.new(6)]]
e1 = Fiber.new { shared[0, 2] == other }
p e1.resume
p [[1], [2]] == [[1], [2]]
rec = [1]
rec << rec
p rec == rec
p e1.resume, e1.resume

h1 = Fiber.new { [Elem.new(7), [Elem.new(8)]].hash.class }
p h1.resume
p [1, [2]].hash == [1, [2]].hash
p rec.hash == rec.hash
p h1.resume, h1.resume

# --- method_missing: the reason is the fiber's
class Miss
  def method_missing(name, *args)
    Fiber.yield "missing #{name}"
    super
  end
  private def hidden; end
end
m1 = Fiber.new do
  begin
    Miss.new.hidden
  rescue NoMethodError => e
    e.message
  end
end
m2 = Fiber.new do
  begin
    Miss.new.nothing
  rescue NoMethodError => e
    e.message
  end
end
p m1.resume, m2.resume
p m1.resume, m2.resume
m3 = Fiber.new do
  begin
    Miss.new.hidden
  rescue NoMethodError => e
    e.message
  end
end
p m3.resume
begin
  novar
rescue NameError => e
  p e.class
end
p m3.resume

# --- $! is the fiber's
ef = Fiber.new do
  p $!
  begin
    raise "in fiber"
  rescue
    Fiber.yield $!.message
    p $!.message
    begin
      raise
    rescue => again
      p again.message
    end
  end
  p $!
  :ef_done
end
begin
  raise "in root"
rescue
  p ef.resume
  p $!.message
end
p $!
begin
  raise "in root again"
rescue
  p ef.resume
  p $!.message
end
p $!
