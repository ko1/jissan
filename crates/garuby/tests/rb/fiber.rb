# Fiber: resume / Fiber.yield / alive? / the FiberErrors / exceptions / break and return /
# transfer / raise / Fiber.current.

# --- resume and Fiber.yield pass values both ways
f = Fiber.new do |a, b|
  p [:start, a, b]
  x = Fiber.yield(a + b)
  p [:got, x]
  y, z = Fiber.yield(1, 2)
  p [:got2, y, z]
  w = Fiber.yield
  p [:got3, w]
  :done
end
p f.alive?
p f.resume(10, 20)
p f.resume(:x)
p f.resume(:y, :z)
p f.alive?
p f.resume(:last)
p f.alive?

# --- a block with no parameters, extra arguments are dropped
p Fiber.new { 42 }.resume(1, 2, 3)
p Fiber.new { |*a| a }.resume(1, 2, 3)
p Fiber.new { |a| a }.resume([1, 2])
p Fiber.new { |a, b| [a, b] }.resume([1, 2])

# --- a generator
gen = Fiber.new do
  3.times { |i| Fiber.yield i * i }
  nil
end
a = []
while (v = gen.resume)
  a << v
end
p a

# --- the errors
def error
  yield
rescue FiberError => e
  puts "FiberError: #{e.message}"
rescue LocalJumpError => e
  puts "LocalJumpError: #{e.message}"
end

dead = Fiber.new { 1 }
dead.resume
error { dead.resume }
error { Fiber.yield }
error { Fiber.current.resume }
me = nil
me = Fiber.new { error { me.resume }; :self_done }
p me.resume
p FiberError.superclass
begin
  Fiber.new
rescue ArgumentError => e
  puts "ArgumentError: #{e.message}"
end

# a resumes b, b resumes a (saruby's unsafe_catalog 38: it broke the native stack there)
fa = fb = nil
fa = Fiber.new do
  p [:a_got, fb.resume]
  :a_done
end
fb = Fiber.new do
  error { fa.resume }
  Fiber.yield :b_yielded
  :b_done
end
p fa.resume
p fb.resume
error { fb.resume }

# a double resume: c resumed d, which resumed e, which resumes d
fd = fe = nil
fd = Fiber.new { fe.resume; :d_done }
fe = Fiber.new { error { fd.resume }; :e_done }
p fd.resume

# the root from a fiber
root = Fiber.current
p Fiber.new { error { root.resume }; 1 }.resume

# --- an exception in a fiber is raised by resume; the fiber has ended
boom = Fiber.new do
  Fiber.yield 1
  raise ArgumentError, "boom"
end
p boom.resume
begin
  boom.resume
rescue ArgumentError => e
  p [:rescued, e.message, boom.alive?]
end
error { boom.resume }

# ensure runs when the exception leaves the fiber
p(begin
  Fiber.new do
    begin
      raise "inner"
    ensure
      puts "ensure in fiber"
    end
  end.resume
rescue => e
  e.message
end)

# rescued inside: the fiber goes on
p Fiber.new {
  begin
    raise "x"
  rescue => e
    Fiber.yield e.message
  end
  :after
}.then { |g| [g.resume, g.resume] }

# --- break and return in the block
error { Fiber.new { break 1 }.resume }
def ret
  f = Fiber.new { return 1 }
  f.resume
  :not_reached
end
error { p ret }
l = Fiber.new(&lambda { |x| return x * 2 })
p l.resume(21)
# next is the block's value
p Fiber.new { next 7; 8 }.resume
# break out of a loop inside the fiber is the loop's
p Fiber.new { [1, 2, 3].each { |x| break x * 10 if x == 2 } }.resume

# --- fibers in fibers
outer = Fiber.new do
  inner = Fiber.new do
    Fiber.yield :inner1
    :inner2
  end
  Fiber.yield inner.resume
  Fiber.yield inner.resume
  :outer_done
end
p outer.resume, outer.resume, outer.resume

# --- Fiber.current
p Fiber.current.class
p Fiber.current.equal?(Fiber.current)
cur = nil
g = Fiber.new { cur = Fiber.current; 1 }
g.resume
p cur.equal?(g)
p Fiber.current.alive?

# --- a method that yields from deep inside
def deep(n)
  return Fiber.yield(:bottom) if n == 0
  deep(n - 1) + 1
end
d = Fiber.new { deep(100) }
p d.resume
p d.resume(5)

# --- local variables and self are the block's
class Counter
  def initialize; @n = 0; end
  def fiber
    Fiber.new do
      loop { Fiber.yield(@n += 1) }
    end
  end
end
c = Counter.new.fiber
p [c.resume, c.resume, c.resume]

# --- transfer
t2 = nil
t1 = Fiber.new do |x|
  p [:t1, x]
  y = t2.transfer(:to_t2)
  p [:t1_back, y]
  :t1_done
end
t2 = Fiber.new do |x|
  p [:t2, x]
  t1.transfer(:to_t1)
  :not_reached
end
p t1.transfer(:first)
p t1.alive?, t2.alive?
error { t2.resume }
y = Fiber.new { Fiber.yield 1 }
y.resume
error { y.transfer }
p Fiber.current.transfer(:same)
error { dead.transfer }

# --- Fiber#raise
r = Fiber.new do
  begin
    Fiber.yield :waiting
  rescue => e
    [:raised_in, e.class, e.message]
  end
end
p r.resume
p r.raise("hello")
r2 = Fiber.new { Fiber.yield; :no }
r2.resume
begin
  r2.raise(TypeError, "typed")
rescue TypeError => e
  p [:came_back, e.message, r2.alive?]
end
error { Fiber.new { }.raise("x") }
begin
  Fiber.current.raise(ArgumentError, "self")
rescue ArgumentError => e
  p e.message
end

# --- many fibers, each finished: their stacks are used again
sum = 0
1000.times { |i| sum += Fiber.new { |x| Fiber.yield(x); x * 2 }.then { |h| h.resume(i) + h.resume } }
p sum
# many that never finish
live = (0...200).map { |i| Fiber.new { Fiber.yield i; :end } }
p live.map(&:resume).sum
p live.map(&:resume).uniq
