# Methods that yield, inlined with the block literal they are given (docs/jit-inline.md 8).
# What leaves a clone makes the method's frame, the block (`Ctx::blocks`) and the block's frame.
# tests/run.rs `jit_inline_block` checks that the ways meant here are taken.

def lines(bt) = bt.select { |l| l.include?("jit_inline_block") }.map { |l| l.sub(/^.*jit_inline_block\.rb:/, "") }

class Y
  attr_reader :n
  def initialize(n) = @n = n
  def up(n)
    i = 0
    while i < n
      yield i
      i += 1
    end
    :up
  end
  def one(x) = yield(x)
  def two(x) = yield(x) + yield(x + 1)
  def pair(x) = yield(x, @n)
  def none = yield
  def sum(n)
    s = 0
    i = 0
    while i < n
      s += yield(i)
      i += 1
    end
    s
  end
  def guarded(n)
    return :no_block unless block_given?
    i = 0
    while i < n
      yield i
      i += 1
    end
    n
  end
  def nest(n) = one(n) { |x| x + 1 }
  def last(n)
    i = 0
    r = nil
    while i < n
      r = yield(i)
      i += 1
    end
    r
  end
  def ens(n)
    up(n) { |i| return [i, @n] if i == 5 }
  end
end
Y0 = Y.new(7)

# 1. a captured variable written by the block, read after; the arguments, next, extra and missing
def cap(y, n, k)
  t = 0
  y.up(n) { |i| t += i * k }
  t
end
40.times { cap(Y0, 10, 2) }
p cap(Y0, 100, 3)
p cap(Y0, 100, 0.5)
p cap(Y0, 10, 2**61)
p (cap(Y0, 3, nil) rescue [$!.class, lines($!.backtrace)])
p (cap(Y0, 3, "x") rescue [$!.class, lines($!.backtrace)])

def nexts(y, l)
  r = []
  a = y.sum(l.size) { |i| next 100 if l[i]; i }
  b = y.pair(1) { |v| v }
  c = y.pair(1) { |v, w| v + w }
  d = y.one(1) { |v, w| [v, w] }
  e = y.none { 5 }
  f = y.pair(3) { 6 }
  g = y.two(3) { |x| x * 2 }
  r << a << b << c << d << e << f << g
end
40.times { nexts(Y0, [nil, 1, nil]) }
p nexts(Y0, [nil, 1, nil])
def spread(y, a) = y.one(a) { |v, w| [v, w] }
40.times { spread(Y0, [1, 2]) }
p spread(Y0, [1, 2]), spread(Y0, 3), spread(Y0, [])

# 2. values of the block's method that live across: doubles, Strings; a bignum in the middle
def livey(y, n, l)
  s = "s"
  f = 0.5
  t = 0
  r = y.sum(n) { |i| t += l[i]; l[i] }
  f += 0.25
  [s, f, t, r]
end
l = [1] * 60
40.times { livey(Y0, 60, l) }
p livey(Y0, 60, l)
l[41] = 2**62 - 1
p livey(Y0, 60, l)
l[41] = 1.5
p livey(Y0, 60, l)
l[41] = 1e308
p livey(Y0, 60, l)
l[41] = "a"
p (livey(Y0, 60, l) rescue [$!.class, $!.message, lines($!.backtrace)])

def floats(y, n)
  a = 0.1
  b = 1.5
  y.up(n) { |i| a = a * b + i }
  a
end
40.times { floats(Y0, 10) }
p floats(Y0, 10), floats(Y0, 1000).class
def dbl(y, n, x)
  a = x * 1.5
  r = y.last(n) { |i| i + a }
  [a, r]
end
40.times { dbl(Y0, 10, 1.0) }
p dbl(Y0, 10, 1.0), dbl(Y0, 10, 1e300), dbl(Y0, 3, 1e-300)

# 3. leaving by break, return, throw, raise, redo; ensure on the way
def brk(y, n, at)
  t = 0
  r = y.up(n) { |i| break [i, t] if i == at; t += 1 }
  [r, t]
end
40.times { brk(Y0, 5, 9) }
p brk(Y0, 5, 9), brk(Y0, 5, 0), brk(Y0, 50, 30)
def brk0(y, n) = y.up(n) { |i| break if i == 2 }
40.times { brk0(Y0, 2) }
p brk0(Y0, 2), brk0(Y0, 9)
def ret(y, n, at)
  y.up(n) { |i| return [:ret, i] if i == at }
  :end
end
40.times { ret(Y0, 5, 9) }
p ret(Y0, 5, 9), ret(Y0, 5, 3)
def reten(y, n, at, log)
  begin
    y.up(n) { |i| return [:ret, i] if i == at }
  ensure
    log << :ens
  end
  :end
end
log = []
40.times { reten(Y0, 5, 9, []) }
p reten(Y0, 5, 3, log), reten(Y0, 5, 9, log), log
40.times { Y0.ens(3) }
p Y0.ens(3), Y0.ens(9)
def thr(y, n, at)
  catch(:x) { y.up(n) { |i| throw :x, i * 2 if i == at }; :none }
end
40.times { thr(Y0, 5, 9) }
p thr(Y0, 5, 9), thr(Y0, 5, 3)
def res(y, n, at)
  t = 0
  y.up(n) do |i|
    t += 1
    raise ArgumentError, "at #{i}" if i == at
  end
  t
rescue ArgumentError => e
  [t, e.message, lines(e.backtrace).first(4)]
end
40.times { res(Y0, 5, 9) }
p res(Y0, 5, 9), res(Y0, 5, 3)
def red(y, n)
  k = 0
  t = 0
  y.up(n) { |i| k += 1; redo if k == 3; t += i }
  [k, t]
end
40.times { red(Y0, 5) }
p red(Y0, 5)

# 4. every line of the backtrace, caller_locations, __method__, self, constants, binding
class Odd
  def coerce(o)
    $locs = caller_locations(0).map { |l| [l.lineno, l.label] }
    [1, 2]
  end
end
class Z
  K = :zk
  def initialize = @v = 3
  def go(y, n, x)
    y.sum(n) { |i| i == n - 1 ? @v + x : 1 }
  end
  def who(y, n)
    y.last(n) { |i| i == 4 ? [self.class, __method__, K, @v, block_given?, binding.local_variables.sort, lines(caller(0)).first(4)] : @v }
  end
  def set(y, n)
    y.up(n) { |i| @v = i; @w = i }
    [@v, @w]
  end
end
z = Z.new
60.times { z.go(Y0, 4, 1); z.who(Y0, 3); z.set(Y0, 3) }
p z.go(Y0, 4, Odd.new), $locs.first(6)
p (z.go(Y0, 4, nil) rescue lines($!.backtrace))
p z.set(Y0, 3), Z.new.set(Y0, 5)
p z.who(Y0, 5), z.who(Y0, 5) { 1 }

# 5. the captured variables are the binding's and other closures'
def shared(y, n)
  t = 0
  get = -> { t }
  seen = []
  y.up(n) { |i| t += 1; seen << get.call if i % 4 == 3 }
  b = binding
  b.local_variable_set(:t, b.local_variable_get(:t) + 100)
  [t, get.call, seen]
end
40.times { shared(Y0, 3) }
p shared(Y0, 9)

# 6. the block becomes a Proc, is passed on, runs after its method
def keep(y, n)
  ps = []
  t = 0
  y.up(n) { |i| t += i; ps << proc { [i, t] } if i > 2 }
  ps.map(&:call)
end
40.times { keep(Y0, 3) }
p keep(Y0, 5)
class Y
  def amp(n, &b) = up(n, &b)
  def saved(&b) = b
  def fwd(n) = up(n) { |i| yield i + 1 }
end
def viaamp(y, n)
  t = 0
  y.amp(n) { |i| t += i }
  y.fwd(n) { |i| t += i }
  t
end
40.times { viaamp(Y0, 4) }
p viaamp(Y0, 6)
def dead(y) = y.saved { |x| return x }
p (dead(Y0).call(1) rescue $!.class)
def deadbrk(y) = y.saved { |x| break x }
p (deadbrk(Y0).call(1) rescue $!.class)
sq = ->(x) { x * x }
def lam(y, l) = y.sum(4, &l)
40.times { lam(Y0, sq) }
p lam(Y0, sq), lam(Y0, :to_i), lam(Y0, proc { |x| x + 1 })
def iex(y, o, n)
  o.instance_exec(n) { |m| y.sum(m) { |i| @v + i } }
end
40.times { z.set(Y0, 2); iex(Y0, z, 3) }
p iex(Y0, z, 5)

# 7. block_given?, no block
def bg(y, n)
  t = 0
  r = y.guarded(n) { |i| t += i }
  [t, r, y.guarded(n)]
end
40.times { bg(Y0, 3) }
p bg(Y0, 5)
def nob(y) = y.up(2)
p (nob(Y0) rescue [$!.class, $!.message])

# 8. nested: a clone in a clone, a literal in a literal, recursion
def nested(y, n)
  t = 0
  y.up(n) { |i| y.up(i) { |j| t += j } }
  t
end
40.times { nested(Y0, 4) }
p nested(Y0, 9)
40.times { Y0.nest(4) }
p Y0.nest(4), Y0.nest(2**62 - 1), Y0.nest(1.5)
def recur(y, n)
  return 0 if n == 0
  t = 0
  y.up(2) { |i| t += i + recur(y, n - 1) }
  t
end
p recur(Y0, 6)
def deep(y, n) = y.one(n) { |x| deep(y, x + 1) }
begin
  deep(Y0, 0)
rescue SystemStackError => e
  p e.class
end
p cap(Y0, 100, 3)

# 9. fibers: a yield out of the block while another fiber collects
def fib(y, n)
  t = +"t"
  y.up(n) { |i| t << i.to_s; Fiber.yield(i) if i > 3 }
  t
end
40.times { fib(Y0, 3) }
f = Fiber.new { fib(Y0, 7) }
r = []
4.times { r << f.resume; Fiber.new { Array.new(1000) { "x" * 9 }; GC.start }.resume }
p r

# 10. Float self, Integer self, a singleton class
class Float
  def fup(n) = yield(self + n)
  def fblk(n) = fup(n) { |x| x * self }
end
class Integer
  def iup(n) = yield(self + n)
  def iblk(n) = iup(n) { |x| x * self }
end
def flt(x, n) = x.fblk(n)
60.times { flt(1.5, 1); flt(2, 1) if false }
p flt(1.5, 1), flt(1e300, 1), flt(1e-300, 0)
def int(x, n) = x.iblk(n)
60.times { int(3, 1) }
p int(3, 1), int(2**62 - 1, 1)

# 11. the world changes: the method, an operator, the shape, block_given?, from inside the block
class W
  def up(n)
    i = 0
    while i < n
      yield i
      i += 1
    end
    :w1
  end
  def bg = block_given?
  def bgt = bg { 1 }
end
def chg(w, n, at)
  t = 0
  r = w.up(n) do |i|
    t += i
    if i == at
      w.class.class_eval { def up(n) = (yield(n); :w2) }
    end
  end
  [t, r]
end
w = W.new
40.times { chg(w, 5, 9) }
p chg(w, 5, 9), chg(w, 5, 2), chg(w, 5, 9)
40.times { w.bgt }
p w.bgt, w.bg
class W
  def block_given? = :mine
end
p w.bgt
def opr(y, n, at)
  t = 0
  y.up(n) do |i|
    t += 1
    if i == at
      Integer.class_eval { alias old_plus +; def +(o) = old_plus(o).old_plus(1) }
    end
  end
  t
end
40.times { opr(Y0, 5, 9) }
r = opr(Y0, 6, 2)
class Integer; alias + old_plus; end
p r
p opr(Y0, 5, 9)

# 12. OSR: the loop around is hot, not the method
def osr(y)
  t = 0
  i = 0
  while i < 300
    y.up(3) { |j| t += i * j }
    i += 1
  end
  t
end
p osr(Y0)
j = 0
top = 0
while j < 300
  Y0.up(3) { |x| top += x + j }
  j += 1
end
p top
p [Y0.one(3) { |x| x }, Y0.one(nil) { |x| x }]

# 13. `self` of the block's frame when nothing in line read it: a set that adds a variable
class Fresh
  def go(y, n) = y.up(n) { |i| @fresh = i if i == 9; i }
  def call(y, n) = y.last(n) { |i| i == 9 ? helper : i }
  def helper = :mine
end
o = Fresh.new
50.times { o.go(Y0, 3); o.call(Y0, 3) }
o.go(Y0, 11)
p o.instance_variables, o.instance_variable_get(:@fresh), o.call(Y0, 10)

# 14. `binding` in a block without variables of its own: the environment of its frame
def bnd(y, n)
  t = 0
  s = nil
  y.up(n) { t += 1; s = binding.local_variable_get(:t) if t == 9 }
  [t, s]
end
50.times { bnd(Y0, 3) }
p bnd(Y0, 11)

# 15. the method is another between two sends of one activation; Float selfs that are results
class V
  def up(n) = (yield n; :v1)
end
def seq(v, at)
  r = []
  i = 0
  while i < 5
    t = 0
    r << v.up(2) { |x| t += x } << t
    V.class_eval { def up(n) = (yield 50; :v2) } if i == at
    i += 1
  end
  r
end
50.times { seq(V.new, 9) }
p seq(V.new, 1), seq(V.new, 9)
def fres(x, q, l)
  y = x * q
  z = y + 1.0
  [y.fblk(1), z.fup(1) { |v| l[0] + v }, z]
end
60.times { fres(1.5, 2.0, [1]) }
p fres(1.5, 2.0, [1]), fres(1.5, 1e300, [1]), fres(1e-300, 1e-5, [2**64])
p (fres(2.0, 1e200, ["a"]) rescue $!.class)
