# Calls, returns and non-local exits through the control frame stack (docs/frames.md):
# Ruby-to-Ruby calls and yields run in one `run`; builtins in between nest a `run`.

def f(n) = n == 0 ? 0 : 1 + f(n - 1)
p f(3_000)

def g(n) = g(n + 1)
begin
  g(0)
rescue SystemStackError => e
  p [e.class, e.message]
end
p f(10) # the stack is usable again

# too deep through Rust (a builtin calling the block, and `to_s` in an interpolation, nest a
# `run` at every level): the same error, not a crash; how deep differs from CRuby
def nest_times = 1.times { nest_times }
begin
  nest_times
rescue SystemStackError => e
  p [e.class, e.message]
end
class DeepToS
  def to_s = "#{DeepToS.new}"
end
begin
  "#{DeepToS.new}"
rescue SystemStackError => e
  p [e.class, e.message]
end
p f(10)

def raise_at(n) = n == 0 ? raise("bottom") : raise_at(n - 1)
begin
  raise_at(1_000)
rescue => e
  p e.message
end

# rescue in a frame below, past frames that only have a handler for something else
def caught(n)
  begin
    n == 0 ? raise(ArgumentError, "deep") : caught(n - 1)
  rescue TypeError
    :wrong
  end
end
p((caught(500) rescue [$!.class, $!.message]))

# ensure in every frame on the way out
$ensured = 0
def ens(n)
  return raise("x") if n == 0
  ens(n - 1)
ensure
  $ensured += 1
end
begin
  ens(500)
rescue => e
  p [e.message, $ensured]
end

# break out of a block given down many frames
def brk(n, &b) = n == 0 ? yield : brk(n - 1, &b)
p brk(500) { :broke }
p(brk(10) { break :broken } )

# break through a builtin (each), from deep inside
r = [1, 2, 3].each do |x|
  break brk(200) { x * 100 } if x == 2
end
p r

# return from a block, many frames down, to its method
def ret_from_block(n)
  brk(n) { return :returned }
  :not_returned
end
p ret_from_block(300)

# return through an ensure, and an ensure that sees the break
def ret_ensure
  [1].each do
    begin
      return :from_each
    ensure
      p :ensure_on_return
    end
  end
  :after
end
p ret_ensure

def brk_ensure
  r = brk(3) do
    begin
      break :b
    ensure
      p :ensure_on_break
    end
  end
  [r, :after]
end
p brk_ensure

# yield to a block that calls a method that yields
def each2
  yield 1
  yield 2
end
s = 0
each2 { |a| each2 { |b| s += a * b } }
p s

# a lambda's return and break leave only the lambda
l = -> { return 7 }
p l.call
m = lambda { |x| break x * 2 }
p m.call(21)

# next in a block is its value
p [1, 2, 3].map { |x| next x * 10 if x > 1; x }

# a builtin between Ruby frames: times calls the block, which recurses
def times_rec(n)
  return 0 if n == 0
  x = nil
  1.times { x = times_rec(n - 1) }
  x + 1
end
p times_rec(300)

# an exception raised in a block called by a builtin, rescued in the method below it
def rescue_through_builtin
  [1, 2].each { |x| raise "in each #{x}" }
rescue => e
  e.message
end
p rescue_through_builtin

# the value of a method entered from Rust (Class#new -> initialize)
class Point
  def initialize(x) = @x = depth_x(x, 50)
  def depth_x(x, n) = n == 0 ? x : depth_x(x, n - 1)
  attr_reader :x
end
p Point.new(5).x

# super through several frames
class A; def m(n) = n == 0 ? :a : m(n - 1); end
class B < A; def m(n) = super(n); end
p B.new.m(50)

# splat arguments and keyword arguments through the pushed frame
def sp(a, b, *r, k: 0) = [a, b, r, k]
args = [1, 2, 3, 4]
p sp(*args)
p sp(1, 2, k: 3)
