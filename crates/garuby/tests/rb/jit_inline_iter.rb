# Integer#times, Array#each and Array#map as loops around their inlined block literal
# (docs/jit-inline.md 9).  What leaves the block makes the builtin's frame and the block's; the
# turn is finished by the interpreter and the turns after it by the runtime.
# tests/run.rs `jit_inline_iter` checks that the ways meant here are taken.

def lines(bt) = bt.select { |l| l.include?("jit_inline_iter") }.map { |l| l.sub(/^.*jit_inline_iter\.rb:/, "") }
def try
  yield
rescue StandardError => e
  [e.class, e.message, lines(e.backtrace)]
end

# 1. values, captured variables, results; none, one and many turns
def each1(a, k)
  t = 0
  r = a.each { |x| t += x * k }
  [t, r.equal?(a)]
end
def map1(a, k) = a.map { |x| x + k }
def times1(n, k)
  t = 0
  r = n.times { |i| t += i * k }
  [t, r]
end
def times0(n)
  t = 0
  n.times { t += 1 }
  t
end
A = (1..10).to_a
50.times { each1(A, 2); map1(A, 2); times1(10, 2); times0(3) }
p each1(A, 3), each1([], 3), each1([1.5, 2, 2**62], 2), each1([2**61, 2**61, 2**61], 3)
p map1(A, 3), map1([], 3), map1([1.5, 2, 2**62 - 1, 1e300], 1), map1([1, 2], 0.5)
p times1(10, 3), times1(0, 3), times1(-5, 3), times1(1, 1.5), times1(4, 2**61)
p times0(7), times0(0), times0(-1)
big = (0...5000).to_a
50.times { map1(big.first(3), 1) }
p map1(big, 1).sum, map1(big, 1).size, map1((0...64).to_a, 1).size, map1((0...65).to_a, 1).last
p map1((0...100_000).to_a, 1).sum
p try { each1([1, 2, nil, 4], 2) }, try { each1([1, "a"], 2) }
p try { map1([1, 2, nil, 4], 2) }, try { map1([1, :a], 2) }, try { times1(3, nil) }
p try { times1(nil, 1) }, try { map1(nil, 1) }, try { times1(2.5, 1) }

# 2. an exit at a turn after the first: what the caller holds, the turns after it
def hold(a)
  s = "s"
  f = 0.5
  l = [s]
  t = 0
  f += 0.25
  m = a.map { |x| t += x; x * 2 }
  [s, f, l, t, m]
end
one = [1] * 30
50.times { hold(one) }
p hold(one)
[2**61, 1.5, 1e308, 2**62 - 1].each { |v| b = one.dup; b[17] = v; b[29] = v; p hold(b) }
def held(a, b, q)
  f = 1.0
  i = 0
  while i < 40
    f = f * q
    m = (i < 30 ? a : b).map { |x| x * 2 }
    3.times { |j| m[j] }
    i += 1
  end
  [f, m[2], m.size]
end
50.times { held([1] * 3, [2] * 3, 1.0) }
[2**61, 1.5, nil].each { |v| [1.0, 1e5, 1e-5].each { |q| p try { held([1] * 3, [1, 1, v, 1], q) } } }
def dbls(a)
  f = 0.1
  a.each { |x| f = f * 1.5 + x }
  g = f * 2.0
  a.map { |x| g + x }
end
50.times { dbls([1, 2, 3]) }
p dbls([1, 2, 3]), dbls([1, 1e200, 3]).map(&:class), dbls([1e-300, 0.0, 3])

# 3. break, next, redo, return, throw, raise, ensure
def brk(a, at)
  t = 0
  r = a.each { |x| break [x, t] if x == at; t += x }
  [r, t]
end
def brkm(a, at) = a.map { |x| break x * 100 if x == at; x }
def brkt(n, at) = n.times { |i| break if i == at }
50.times { brk(A, 0); brkm(A, 0); brkt(5, 9) }
p brk(A, 0), brk(A, 1), brk(A, 10), brk(A, 5), brkm(A, 0), brkm(A, 7), brkt(5, 9), brkt(5, 4)
def nx(a) = a.map { |x| next x * 10 if x > 5; next if x == 3; x }
50.times { nx(A) }
p nx(A)
def rd(a)
  k = 0
  a.map { |x| k += 1; redo if k == 4; [x, k] }
end
50.times { rd([1]) }
p rd([1, 2, 3, 4])
def rt(a, at)
  a.each { |x| return [:ret, x] if x == at }
  :end
end
def rte(a, at, log)
  a.each { |x| return x if x == at }
  :end
ensure
  log << :e
end
def rtm(n, at)
  r = n.times { |i| return i if i == at }
  [r]
end
50.times { rt(A, 0); rte(A, 0, []); rtm(4, 9) }
log = []
p rt(A, 0), rt(A, 6), rte(A, 0, log), rte(A, 6, log), log, rtm(4, 9), rtm(4, 2)
def th(a, at) = catch(:t) { a.each { |x| throw :t, x if x == at }; :no }
50.times { th(A, 0) }
p th(A, 0), th(A, 4)
def rs(a, at)
  t = 0
  begin
    a.each do |x|
      t += 1
      raise ArgumentError, "at #{x}" if x == at
    end
  rescue ArgumentError => e
    return [t, e.message, lines(e.backtrace)]
  ensure
    t += 100
  end
  t
end
50.times { rs(A, 0) }
p rs(A, 0), rs(A, 7)
def inres(a)
  a.map { |x| x == 3 ? (Integer("z") rescue :r) : x }
end
50.times { inres([1, 2]) }
p inres(A)

# 4. the frames: caller_locations with the builtin's, a backtrace of an op, __method__, self
class Odd
  def coerce(o)
    $locs = caller_locations(0).map { |l| [l.lineno, l.label] }
    [1, 2]
  end
end
class Z
  K = 5
  def initialize = @v = 3
  attr_reader :v
  def sum(a) = a.map { |x| @v + x }
  def set(n)
    n.times { |i| @v = i; @w = i }
    [@v, @w]
  end
  def me(a) = a.map { |x| x == 4 ? [self.class, __method__, K, v, block_given?, binding.local_variables.sort] : v }
  def got(a)
    r = []
    a.each { |x| r << x; yield x if x > 3 }
    r
  end
end
z = Z.new
50.times { z.sum(A); z.me([1, 2]); z.set(3); z.got([1, 2]) }
z = Z.new
p z.sum(A), z.sum([1, Odd.new]), $locs.first(5)
p try { z.sum([1, nil]) }
p z.me([1, 4]), z.me([4, 1]) { 1 }
s = 0
p z.got(A) { |x| s += x }, s, try { z.got(A) }
p z.set(4), Z.new.set(2)
def where(a) = a.each { |x| p caller(0, 4).map { |l| l.sub(/^.*jit_inline_iter\.rb:/, "") } if x == 9 }
50.times { where([1, 2]) }
where([1, 9, 2])
def wheret(n) = n.times { |x| p caller_locations(0, 3).map { |l| [l.lineno, l.label, l.base_label] } if x == 9 }
50.times { wheret(3) }
wheret(11)

# 5. closures, binding, a block that becomes a Proc, &b, instance_exec, a lambda, a Symbol
def clo(a)
  t = 0
  get = -> { t }
  seen = []
  a.each { |x| t += x; seen << get.call if x % 4 == 0 }
  b = binding
  b.local_variable_set(:t, 1000)
  [t, get.call, seen]
end
50.times { clo([1, 2]) }
p clo(A)
def procs(a)
  ps = []
  a.each { |x| ps << -> { x } if x > 7 }
  ps.map(&:call)
end
50.times { procs([1, 2]) }
p procs(A)
def pass(a, &b) = a.map(&b)
50.times { pass(A) { |x| x + 1 } }
p pass(A) { |x| x + 2 }, pass(A, &:to_s), pass(A, &->(x) { x * 2 }), pass([[1, 2]]) { |x, y| [y, x] }
def ie(z, a) = z.instance_exec(a) { |b| b.map { |x| @v.to_i + x } }
50.times { ie(z, [1, 2]) }
p ie(z, A)

# 6. arity, destructuring, numbered parameters, defaults, rest, no block
def ar(a)
  [a.map { 7 }, a.map { |x, y| [x, y] }, a.map { |x, | x }, a.map { |(x, y)| y }, a.map { |*x| x }, a.map { |x, y = 5| [x, y] }, a.map { _1 }, a.map { it }, a.map { |x; y| y = x; y }]
end
50.times { ar([1, [2, 3]]) }
p ar([1, [2, 3]]), ar([[1, 2]]), ar([nil])
def enu(a, n) = [a.each.class, a.map.with_index.to_a, n.times.to_a, a.each.next, n.times.size]
50.times { enu([1, 2], 2) }
p enu([1, 2], 2)

# 7. the block changes the receiver: longer, shorter, other elements, cleared, replaced, frozen
def grow(a)
  t = 0
  a.each { |x| t += x; a << 1 if a.size < 40 }
  [t, a.size]
end
def shrink(a)
  r = []
  a.each { |x| r << x; a.pop if x < 4 }
  r
end
def swap(a) = a.map { |x| a[-1] = 50 if x == 1; a[0] = 7; x }
def clear(a)
  t = 0
  a.each { |x| t += x; a.clear if x == 3 }
  t
end
def repl(a) = a.map { |x| a.replace([9] * 6) if x == 2; x }
def rebind(a) = a.map { |x| a = [0] if x == 2; x }
50.times { grow([1, 2]); shrink([4, 5]); swap([0, 3]); clear([1, 2]); repl([1]); rebind([1]) }
p grow([1, 2]), shrink([1, 2, 3, 4, 5, 6]), swap([1, 2, 3]), clear(A.dup), repl([1, 2, 3]), rebind([1, 2, 3])
def shift(a)
  r = []
  a.each { |x| r << x; a.shift if x.odd? }
  r
end
50.times { shift([2, 4]) }
p shift((1..9).to_a)
def fz(a) = a.map { |x| a.freeze; x }
50.times { fz([1]) }
p fz([1, 2, 3])
class Sub < Array; end
p map1(Sub.new([1, 2]), 1).class, each1(Sub.new([1, 2]), 1)
q = [1, 2]
def q.each = :single
p each1([1, 2], 1), (q.each { |x| x })

# 8. nested, recursion, a deep stack; the loop around is hot, not the method
def nest(n)
  t = 0
  n.times { |i| i.times { |j| [i, j].each { |k| t += k } } }
  t
end
50.times { nest(4) }
p nest(9)
def rec(a, d)
  return 1 if d == 0
  t = 0
  a.each { |x| t += x + rec(a, d - 1) }
  t
end
p rec([1, 2, 3], 6)
def inf(a) = a.each { |x| inf(a) }
begin
  inf([1])
rescue SystemStackError => e
  p e.class
end
def near(a, d) = d == 0 ? each1(a, 2) : near(a, d - 1)
p near(A, 3000)
def lim(a, n)
  a.each { |x| return n if x == 2 }
  lim(a, n + 1)
end
begin
  lim([1, 3], 0)
rescue SystemStackError => e
  p e.class
end
p each1(A, 3)
t = 0
i = 0
while i < 300
  [1, 2, 3].each { |x| t += x * i }
  3.times { |j| t += j }
  t += [i].map { |x| x + 1 }[0]
  i += 1
end
p t

# 9. GC and fibers
def gcm(a) = a.map { |x| x == 40 ? "s" * 3 : x.to_s }
def gcn(a)
  k = "k"
  r = a.map { |x| GC.start if x % 16 == 0; [x, k] }
  r.last(2)
end
50.times { gcm([1, 2]); gcn([1, 2]) }
p gcm((30..45).to_a).last(7), gcn((1..70).to_a)
def fib(a)
  r = a.map { |x| Fiber.yield(x) if x > 7; "v#{x}" }
  r.join
end
50.times { fib([1, 2]) }
f = Fiber.new { fib(A) }
r = []
4.times { r << f.resume; Fiber.new { 300.times { "x" * 9 }; GC.start }.resume }
p r
def fibn(a) = a.map { |x| Fiber.yield(x) if x > 7; x + 1 }
50.times { fibn([1, 2]) }
f = Fiber.new { fibn(A) }
r = []
4.times { r << f.resume; Fiber.new { 300.times { "x" * 9 }; GC.start }.resume }
p r

# 10. the world changes in a turn: the iterator, an operator, a method the block calls
def opr(n, at)
  t = 0
  n.times do |i|
    t += 1
    if i == at
      Integer.class_eval { alias old_plus +; def +(o) = old_plus(o).old_plus(1) }
    end
  end
  t
end
50.times { opr(5, 9) }
r = opr(6, 2)
class Integer; alias + old_plus; end
p r, opr(6, 9)
def tim(n, at)
  t = 0
  r = n.times do |i|
    t += i
    if i == at
      Integer.class_eval { alias old_times times; def times = yield(100) }
    end
  end
  [t, r]
end
50.times { tim(5, 9) }
p tim(5, 2), tim(5, 9)
class Integer; alias times old_times; end
p tim(5, 9)
class Array
  alias every each
  alias old_size size
  alias old_lt <<
end
def ev(a)
  t = 0
  a.every { |x| t += x }
  t
end
50.times { ev(A) }
p ev(A)
class Array
  def size = 1
  def <<(x) = :no
  def [](i) = :el
end
p each1(A, 2), map1(A, 2)
class Array
  alias size old_size
  alias << old_lt
  remove_method :[] rescue p $!.class
end
class Array
  def every = yield(5)
end
p ev(A)
def mine(a) = a.map { |x| helper(x) }
def helper(x) = x + 1
50.times { mine(A) }
p mine(A)
def helper(x) = x - 1
p mine(A)
def mixed(l) = l.map { |a| a.each { |x| x } }
50.times { mixed([[1], [2]]) }
p mixed([[1], { a: 1 }, 1..2])

# 11. `self` of the block's frame when nothing in line read it: a set that adds a variable
class Fresh
  def each(a) = a.each { |x| @fresh = x if x == 9; x }
  def map(a) = a.map { |x| @other = x if x == 9; x }
  def times(n) = n.times { |x| @third = x if x == 9; x }
  def none(a) = a.map { |x| x == 9 ? helper : x }
  def helper = :mine
end
o = Fresh.new
50.times { o.each([1]); o.map([1]); o.times(2); o.none([1]) }
o.each([1, 9]); o.map([1, 9]); o.times(11)
p o.instance_variables.map { |v| [v, o.instance_variable_get(v)] }, o.none([1, 9, 2]), nil.instance_variables

# 12. `binding` in a block without variables of its own: the environment of its frame
def bnd(n)
  t = 0
  s = nil
  n.times { t += 1; s = binding.local_variable_get(:t) if t == 9 }
  [t, s]
end
50.times { bnd(3) }
p bnd(11)

# 13. `self` is an Integer that is no Fixnum (`times` of `self`), or an Array of another class
class Integer
  def cnt
    n = 0
    r = times { |i| n += 1; return [:many, n] if n > 5 }
    [n, r]
  end
  def cnta(l) = (times { |i| l << i; break :b if i == 3 })
end
class Array
  def tot(k)
    t = 0
    r = each { |x| t += x * k }
    [t, r.class, map { |x| x + k }.class]
  end
end
60.times { 3.cnt; 2.cnta([]); [1, 2].tot(2) }
p 3.cnt, (-(2**70)).cnt, (2**70).cnt, 3.cnt, -1.cnt
p (-(2**64)).cnta([]), (2**64).cnta(l = []), l, 3.cnta([])
p [1, 2].tot(3), Sub.new([1, 2]).tot(3)

# 14. the iterator is another between two sends of one activation
def seq(a, at)
  r = []
  i = 0
  while i < 5
    t = 0
    a.each { |x| t += x }
    u = 0
    3.times { |x| u += x }
    r << t << u << a.map { |x| x + 1 }
    if i == at
      Array.class_eval { alias oe each; alias om map; def each = yield(70); def map = [yield(80)] }
      Integer.class_eval { alias ot times; def times = yield(90) }
    end
    i += 1
  end
  r
end
50.times { seq([1, 2], 9) }
p seq([1, 2], 1)
class Array; alias each oe; alias map om; end
class Integer; alias times ot; end
p seq([1, 2], 9)
