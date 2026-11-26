# proc, lambda, ->, call
sq = proc { |x| x * x }
p sq.call(4)
p sq.(5)
p sq[6]
p sq.yield(7)
l = lambda { |x, y| x + y }
p l.call(1, 2)
add = ->(a, b = 10) { a + b }
p add.(1)
p add.(1, 2)
p sq.lambda?
p add.lambda?
p proc { |x, y| [x, y] }.call(1)
p proc { |x, y| [x, y] }.call(1, 2, 3)
p proc { |x, y| [x, y] }.call([4, 5])
begin
  l.call(1)
rescue ArgumentError => e
  p e.message
end
p proc { |x| }.arity
p proc { |x, y| }.arity
p proc { |*a| }.arity
p lambda { |x, y = 1| }.arity
p -> {}.arity
p Proc.new { 42 }.call

# closures: captured variables live on after the method returns
def counter
  n = 0
  increment = -> { n += 1 }
  get = -> { n }
  [increment, get]
end
inc, get = counter
3.times { inc.call }
p get.call
inc2, get2 = counter
inc2.()
p get2.()
p get.()

def adder(base)
  ->(x) { base + x }
end
add5 = adder(5)
add10 = adder(10)
p add5.(1)
p add10.(1)

# nested closures share their environments
def make
  a = 1
  f = lambda do
    b = 10
    g = -> { a + b }
    a += 1
    g
  end
  f.call
end
p make.call

# &block parameters, passing a Proc as the block
def take_block(&b)
  b
end
pr = take_block { |x| x + 100 }
p pr.class
p pr.call(1)
p take_block.nil?
def apply(x, &f)
  f.call(x)
end
p apply(3) { |v| v * 3 }
def forward(&b)
  [1, 2, 3].map(&b)
end
p forward { |x| x * 2 }
double = ->(x) { x * 2 }
p [1, 2, 3].map(&double)
p [1, 2, 3].map(&:to_s)
p %w[a b].map(&:upcase)
p [[1, 2], [3, 4]].map(&:first) rescue p :no_first
p [1, 2, 3].inject(&:+) rescue p :no_inject_block
def yielder
  yield 5
end
p yielder(&double)
p :sym.to_proc.call("str") rescue p :no_sym_call

# return and break
def lambda_return
  l = -> { return 1; 2 }
  l.call + 10
end
p lambda_return
def proc_return
  pr = proc { return 3 }
  pr.call
  4
end
p proc_return
def lambda_break
  l = -> { break 7 }
  l.call
end
p lambda_break
def next_in_proc
  pr = proc { next 8; 9 }
  pr.call
end
p next_in_proc
def escaped
  proc { return 1 }
end
begin
  escaped.call
rescue LocalJumpError => e
  p e.class
end

# a default proc
h = Hash.new { |hash, key| hash[key] = key * 2 }
p h[3]
p h
fib = Hash.new { |memo, n| memo[n] = n < 2 ? n : memo[n - 1] + memo[n - 2] }
p fib[40]

# self in a proc, and many closures so that the collector runs
class Box
  def initialize(v)
    @v = v
  end
  def getter
    -> { @v }
  end
end
p Box.new(9).getter.call
procs = []
1000.times { |i| procs << -> { i * 2 } }
p procs.map(&:call).sum
p procs[999].call
