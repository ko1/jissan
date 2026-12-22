# OSR (docs/jit.md 5.11): a loop that reaches the threshold is compiled alone and the frame
# that is running goes on in its machine code.  Each loop turns more often than the default
# threshold (30), so that it is entered with `--jit` as with GARUBY_JIT_THRESHOLD=1 and 3.

# --- the kinds of loops, at the top level
i = 0
s = 0
while i < 100
  s += i
  i += 1
end
p [:while, i, s]

i = 0
s = 0
until i >= 100
  s += i * 2
  i += 1
end
p [:until, i, s]

i = 0
s = 0
loop do
  break if i >= 100
  s += i
  i += 1
end
p [:loop, i, s]

i = 0
s = 0
begin
  s += i
  i += 1
end while i < 100
p [:begin_while, i, s]

i = 0
begin
  i += 1
end until i >= 100
p [:begin_until, i]

s = 0
for k in 1..100
  s += k
end
p [:for, s]

# --- nested loops: the inner one is entered first, then the outer one (with the inner in it)
def nested(n, m)
  t = 0
  i = 0
  while i < n
    j = 0
    while j < m
      t += i * j
      j += 1
    end
    i += 1
  end
  t
end
p [:nested, nested(50, 50), nested(3, 100), nested(100, 3), nested(100, 0), nested(0, 100)]

def triple(n)
  c = 0
  i = 0
  while i < n
    j = 0
    while j < n
      k = 0
      while k < n
        c += 1 if (i + j + k) % 3 == 0
        k += 1
      end
      j += 1
    end
    i += 1
  end
  c
end
p [:triple, triple(12), triple(40)]

# --- a value made in the loop and read after it; values from before it
def after(n)
  a = "x"
  b = [1, 2]
  last = nil
  i = 0
  while i < n
    last = i * 2
    i += 1
  end
  [a, b, last, i]
end
p [:after, after(100), after(0), after(1)]

# --- an exception just after the loop is entered: rescued outside the loop, and in it
def raise_out(n, at)
  i = 0
  begin
    while i < n
      raise ArgumentError, "at #{i}" if i == at
      i += 1
    end
    :done
  rescue ArgumentError => e
    [e.message, i]
  end
end
p [:raise_out, raise_out(100, 1), raise_out(100, 31), raise_out(100, 99), raise_out(100, 200)]

def raise_in(n)
  i = 0
  got = []
  while i < n
    begin
      raise "odd #{i}" if i % 25 == 1
      Integer("x") if i == 40
      i += 1
    rescue ArgumentError => e
      got << e.class
      i += 2
    rescue => e
      got << e.message
      i += 1
    end
  end
  [got, i]
end
p [:raise_in, raise_in(100)]

def zero_div(n)
  i = 0
  t = 0
  while i < n
    t += 100 / (50 - i)
    i += 1
  end
  t
rescue ZeroDivisionError => e
  [e.message, i, t]
end
p [:zero_div, zero_div(40), zero_div(100)]

# --- break (with a value), next, redo, return
def brk(n, at)
  i = 0
  r = while i < n
    break i * 10 if i == at
    i += 1
  end
  [r, i]
end
p [:break, brk(100, 1), brk(100, 50), brk(100, 500)]

def nxt(n)
  i = 0
  s = 0
  while i < n
    i += 1
    next if i % 3 == 0
    s += i
  end
  s
end
p [:next, nxt(100)]

def redo_it(n)
  c = 0
  tries = 0
  n.times do |i|
    tries += 1
    if i % 10 == 5 && tries % 2 == 1
      redo
    end
    c += i
  end
  [c, tries]
end
p [:redo, redo_it(100)]

def ret(n, at)
  i = 0
  while i < n
    return [:early, i] if i == at
    i += 1
  end
  [:end, i]
end
p [:return, ret(100, 2), ret(100, 60), ret(100, -1)]

def ret_from_block_loop(n)
  [1, 2, 3].each do |x|
    i = 0
    while i < n
      return [x, i] if i == 70 && x == 2
      i += 1
    end
  end
  :none
end
p [:return_block, ret_from_block_loop(100), ret_from_block_loop(50)]

def loop_break_value
  i = 0
  loop do
    i += 1
    break i * 3 if i > 80
  end
end
p [:loop_break, loop_break_value]

# --- a method redefined while a frame is in the loop; an operator redefined
def helper(x) = x + 1
def redefine_in_loop(n)
  i = 0
  s = 0
  while i < n
    s += helper(i)
    if i == 50
      eval("def helper(x) = x + 1000")
    end
    i += 1
  end
  s
end
p [:redefine, redefine_in_loop(100)]
eval("def helper(x) = x + 1")
p [:redefine_again, redefine_in_loop(40)]

class Acc
  attr_accessor :v
  def initialize = @v = 0
  def add(x) = @v += x
end
def ivars(n)
  a = Acc.new
  i = 0
  while i < n
    a.add(i)
    a.v = a.v + 1 if i % 10 == 0
    i += 1
  end
  a.v
end
p [:ivars, ivars(100)]

def plus_redefined(n)
  i = 0
  s = 0
  while i < n
    s = s + i
    if i == 45
      Integer.class_eval do
        alias_method :osr_plus, :+
        def +(o) = osr_plus(o).osr_plus(1)
      end
    end
    i = i.osr_plus(1) rescue i += 1
  end
  s
ensure
  Integer.class_eval do
    alias_method :+, :osr_plus if method_defined?(:osr_plus)
    remove_method :osr_plus if method_defined?(:osr_plus)
  end
end
p [:plus_redefined, plus_redefined(100)]
p [:plus_back, 1 + 1, plus_redefined(46)]
p [:plus_back2, 1 + 1]

def lt_redefined(n)
  i = 0
  c = 0
  while i < n
    c += 1
    if i == 60
      Integer.class_eval do
        alias_method :osr_lt, :<
        def <(o) = false
      end
    end
    i += 1
  end
  [i, c]
ensure
  Integer.class_eval do
    alias_method :<, :osr_lt if method_defined?(:osr_lt)
    remove_method :osr_lt if method_defined?(:osr_lt)
  end
end
p [:lt_redefined, lt_redefined(100), 1 < 2]

# --- a collection just after the loop is entered, and objects made in it
def gc_loop(n)
  a = []
  str = "s"
  i = 0
  while i < n
    GC.start if i == 1 || i == 35
    a << [i, str + i.to_s]
    i += 1
  end
  [a.size, a[0], a[-1], a.map { |x| x[0] }.sum]
end
p [:gc, gc_loop(100)]

# --- a Fixnum that becomes a Bignum; the type changes in the loop
def overflow(n)
  x = 4611686018427387000
  i = 0
  while i < n
    x += 13
    i += 1
  end
  [x, x.class]
end
p [:overflow, overflow(100)]

def mul_overflow(n)
  x = 1
  i = 0
  while i < n
    x *= 3
    i += 1
  end
  x
end
p [:mul_overflow, mul_overflow(100)]

def to_float(n)
  x = 0
  i = 0
  while i < n
    x += (i == 50 ? 0.5 : 1)
    i += 1
  end
  x
end
p [:to_float, to_float(100)]

def floats(n)
  x = 0.0
  y = 1.5
  i = 0
  while x < n
    x += y
    i += 1
  end
  [x, i]
end
p [:floats, floats(200.0), floats(1e300 * 0)]

def to_string(n)
  x = 0
  i = 0
  while i < n
    x = x.to_s if i == 40
    x += (x.is_a?(String) ? "a" : 1)
    i += 1
  end
  x
end
p [:to_string, to_string(100).size, to_string(30)]

def nil_cond(a)
  i = 0
  while (x = a[i])
    i += 1
  end
  i
end
p [:nil_cond, nil_cond((1..80).to_a), nil_cond([1, false, 3])]

# --- binding and eval see the loop's variables, and write them
def with_binding(n)
  i = 0
  s = 0
  b = nil
  while i < n
    s += i
    if i == 40
      b = binding
      eval("s += 1000", b)
    end
    eval("i += 1") if i == 70
    i += 1
  end
  [s, i, b.local_variables.sort, b.local_variable_get(:s), eval("i + s", b)]
end
p [:binding, with_binding(100)]

def captured(n)
  i = 0
  s = 0
  add = ->(x) { s += x }
  while i < n
    add.(i)
    i += 1
  end
  [s, i]
end
p [:captured, captured(100)]

# --- loops in a block, a Fiber, an Enumerator
r = [10, 60, 100].map do |n|
  i = 0
  t = 0
  while i < n
    t += i
    i += 1
  end
  t
end
p [:in_block, r]

f = Fiber.new do |n|
  i = 0
  while i < n
    Fiber.yield i if i % 30 == 0
    i += 1
  end
  :fin
end
p [:fiber, f.resume(100), f.resume, f.resume, f.resume, f.resume]

e = Enumerator.new do |y|
  i = 0
  while i < 100
    y << i * i if i % 40 == 0
    i += 1
  end
end
p [:enumerator, e.to_a, e.next, e.take(2)]

def yielder(n)
  i = 0
  while i < n
    yield i
    i += 1
  end
  i
end
t = 0
p [:yield_in_loop, yielder(100) { |x| t += x }, t]
p [:yield_break, yielder(100) { |x| break x * 2 if x == 55 }]

# --- in an ensure clause, and a loop left through one
def in_ensure(n)
  log = []
  begin
    log << :body
  ensure
    i = 0
    while i < n
      i += 1
    end
    log << i
  end
  log
end
p [:in_ensure, in_ensure(100)]

def through_ensure(n)
  log = []
  i = 0
  while i < n
    begin
      break if i == 80
      i += 1
    ensure
      log << i if i % 20 == 0
    end
  end
  [i, log]
end
p [:through_ensure, through_ensure(100)]

def in_rescue(n)
  raise "x"
rescue
  i = 0
  i += 1 while i < n
  i
end
p [:in_rescue, in_rescue(100)]

# --- define_method, a class body, a lambda
class Holder
  define_method(:dm) do |n|
    i = 0
    s = 0
    while i < n
      s += i
      i += 1
    end
    s
  end
  i = 0
  T = []
  while i < 100
    T << i if i % 33 == 0
    i += 1
  end
  COUNT = i
end
p [:define_method, Holder.new.dm(100), Holder::T, Holder::COUNT]

l = lambda do |n|
  i = 0
  i += 2 while i < n
  i
end
p [:lambda, l.(101)]

# --- the same loop entered again (a second call), with other types
def twice(x, n)
  i = 0
  while i < n
    x += x.class == String ? "b" : 1
    i += 1
  end
  x
end
p [:twice, twice(0, 100), twice(0, 100), twice(1.5, 100), twice("a", 40).size, twice(2**70, 40), twice(0, 5)]

# --- two loops in one function, one after the other; a loop with many exits
def two(n)
  i = 0
  a = 0
  while i < n
    a += i
    i += 1
  end
  j = 0
  b = 0
  while j < n
    b += a + j
    j += 2
  end
  [a, b]
end
p [:two, two(100)]

def exits(n)
  i = 0
  while true
    i += 1
    break if i > n
    next if i.odd?
    return [:even, i] if i == 64
  end
  [:out, i]
end
p [:exits, exits(100), exits(40)]

# --- deep recursion with a loop in each frame
def deep(d)
  i = 0
  s = 0
  while i < 40
    s += i
    i += 1
  end
  d == 0 ? s : s + deep(d - 1)
end
p [:deep, deep(50)]
p :done
