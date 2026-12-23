# Small methods inlined into their callers (docs/jit-inline.md): what an exit inside a clone
# makes of the frames that were never pushed.  tests/run.rs `jit_inline` checks that the ways
# meant here are taken (GARUBY_JIT_STATS).

def lines(bt) = bt.select { |l| l.include?("jit_inline") }.map { |l| l.sub(/^.*jit_inline\.rb:/, "") }

class V
  attr_accessor :a, :b
  def initialize(a, b)
    @a = a
    @b = b
  end
  def get; @a; end
  def none; @nope; end
  def set(x); @a = x; end
  def pos?; @a > 0; end
  def plus(n); @a + n; end
  def twice(n); plus(n) + plus(n); end
  def thrice(n); twice(n) + plus(n); end
  def pick(f, x, y)
    if f
      x
    else
      y
    end
  end
  def at(l, i); l[i]; end
  def put(l, i, x); l[i] = x; x; end
  def push(l, x); l << x; end
  def len(l); l.size; end
  def not(x); !x; end
  def xor(x, y); x ^ y; end
  def me; self; end
  def two(l); x, y = l; x - y; end
  def attrs(o); o.a + o.b; end
  def setattr(o, x); o.a = x; o.a; end
end

# 1. the values of the caller live across the call: tagged, a double, a String, in a cycle
def live(v, l, n)
  s = "s"
  a = 1
  b = 2
  f = 0.5
  r = nil
  i = 0
  while i < n
    a, b = b, a
    f = f + 0.25
    r = v.twice(l[i])
    i += 1
  end
  [s, a, b, f, r, i]
end
v = V.new(3, 4)
3.times { p live(v, [1] * 60, 60) }
p live(v, [1] * 50 + [1.5], 51)
p live(v, [1] * 50 + [2**62 - 3], 51)
p live(v, [1] * 51 + [2**62], 52)
begin
  live(v, [1] * 50 + [nil], 51)
rescue TypeError => e
  p e.message, lines(e.backtrace)
end
begin
  live(v, [1] * 50 + ["x"], 51)
rescue TypeError => e
  p e.message, lines(e.backtrace)
end

# 2. three deep: every line of the backtrace, caller_locations in what a coerce calls
class Odd
  def coerce(o)
    $locs = caller_locations(0).map { |l| [l.lineno, l.label] }
    [1, 2]
  end
end
def deep(v, x) = v.thrice(x)
60.times { deep(v, 2) }
p deep(v, 2)
p deep(v, Odd.new)
p $locs
begin
  deep(v, nil)
rescue => e
  p e.class, lines(e.backtrace)
end
begin
  deep(v, "a")
rescue => e
  p e.class, lines(e.backtrace), e.backtrace_locations.map(&:label)
end

# 3. handlers of the caller (and of its caller) read their locals after an exit inside
def guarded(v, l)
  t = 0
  s = +"a"
  begin
    l.each_with_index do |x, i|
      t = i
      s << "." if i % 20 == 0
      v.twice(x)
    end
  rescue TypeError => e
    return [:rescued, t, s, e.message]
  ensure
    s << "!"
  end
  [t, s]
end
p guarded(v, [1] * 70)
p guarded(v, [1] * 45 + [nil])
def around(v, l)
  i = 0
  k = 7
  o = Object.new
  while i < l.size
    y = v.plus(l[i])
    i += 1
  end
  [k, y]
ensure
  $seen = [i, k, y, o.class]
end
around(v, [1] * 50)
p around(v, [1] * 50), $seen
begin
  around(v, [2] * 40 + [:sym])
rescue => e
  p e.class, e.message, $seen
end

# 4. the heap: a cold variable, another shape, a frozen object, indexes past the end
def heap(v, l)
  [v.get, v.none, v.set(v.get + 1), v.at(l, 1), v.put(l, 1, 5), v.push(l, 6).size, v.len(l), v.two(l), v.attrs(v), v.setattr(v, 9)]
end
60.times { heap(V.new(1, 2), [4, 3, 2]) }
p heap(V.new(1, 2), [4, 3, 2])
w = V.new(1, 2)
w.instance_variable_set(:@zz, 1)
w.instance_variable_set(:@nope, :there)
p heap(w, [4, 3, 2])
p v.at([1, 2], 7), v.at([1, 2], -1), v.at("str", 1), v.at({ 1 => :h }, 1), v.at(5, 0)
class SubA < Array
  def [](i) = [:sub, i]
  def size = :big
end
def ats(v, l) = [v.at(l, 1), v.len(l)]
60.times { ats(v, [1, 2]) }
p ats(v, SubA.new([1, 2])), ats(v, "ab"), ats(v, { 1 => 2 })
begin
  60.times { v.push([], 1) }
  v.push([1].freeze, 2)
rescue => e
  p e.class, lines(e.backtrace).last(2) # (CRuby's opt_ltlt has no frame for Array#<< here)
end
begin
  heap(V.new(1, 2).freeze, [4, 3, 2])
rescue => e
  p e.class, lines(e.backtrace)
end

# 5. constant arguments, branches on them, `!`, `^`
def consts(v) = [v.pick(true, 1, 2), v.pick(nil, 1, 2), v.pick(false, 1.5, :y), v.pick(0, "s", nil), v.plus(4), v.not(nil), v.not(true), v.xor(6, 3)]
60.times { consts(v) }
p consts(v)
def nots(v, x) = v.not(x)
60.times { |i| nots(v, i.even?) }
p nots(v, nil), nots(v, 3), nots(v, "s"), nots(v, false)
def xors(v, x, y) = v.xor(x, y)
60.times { |i| xors(v, i, 5) }
p xors(v, -1, 5), xors(v, 2**62, 1), xors(v, 2**62 - 1, -(2**62)), xors(v, true, 1)
begin
  xors(v, 1, 1.5)
rescue => e
  p e.class, lines(e.backtrace)
end

# 6. redefinition: of the callee, of what it calls, of an operator; in the middle of the caller
class W
  def f(x) = g(x) + 1
  def g(x) = x * 2
end
def redefs(w, n, at, what)
  r = []
  i = 0
  while i < n
    r << w.f(i) if i % 10 == 0
    w.f(i)
    what.call if i == at
    r << w.f(1) if i == at
    i += 1
  end
  r
end
p redefs(W.new, 60, 100, nil)
p redefs(W.new, 60, 45, -> { W.class_eval { def g(x) = x * 100 } })
p redefs(W.new, 60, 45, -> { W.class_eval { def f(x) = -g(x) } })
p redefs(W.new, 60, 45, -> { W.class_eval { alias_method :g, :hash; def g(x) = [x].size } })
w = W.new
p redefs(w, 60, 45, -> { def w.f(x) = :single })
p redefs(w = W.new, 60, 45, -> { def w.g(x) = 1000 })
p redefs(W.new, 60, 45, -> { W.prepend(Module.new { def g(x) = super + 0.5 }) })
begin
  redefs(W.new, 60, 45, -> { W.send(:private, :f) })
rescue NoMethodError => e
  p e.message[/private method .f. called/], lines(e.backtrace)
end
W.send(:public, :f)
begin
  redefs(W.new, 60, 45, -> { W.send(:undef_method, :f) })
rescue NoMethodError => e
  p e.message[/undefined method .f./], lines(e.backtrace)
end

# 7. the callee's own frame: binding, block_given?, caller in a cold branch (the interpreter
# finishes the callee), its value comes back, its errors too
class C
  def initialize; @n = 0; end
  attr_reader :n
  def step(x, how)
    @n += 1
    y = x + 1
    return cold(y, how) if how
    y
  end
  def cold(y, how)
    case how
    when :caller then lines(caller(0)).first(3)
    when :raise then raise ArgumentError, "cold #{y}"
    when :binding then z = 5; binding.local_variables.sort
    when :given then block_given?
    when :value then [y, self.class]
    when :fiber then Fiber.yield(y)
    when :self then def self.step(x, how) = [:own, x]; y
    when :gc then GC.start; "s#{y}"
    when :throw then throw :out, y
    end
  end
end
def drive(c, how, n = 60)
  s = 0
  k = "k"
  i = 0
  r = nil
  while i < n
    q = c.step(i, i == n - 5 ? how : nil)
    if i == n - 5
      r = q
    else
      s += q if q.is_a?(Integer)
    end
    i += 1
  end
  [r, s, k, c.n]
end
c = C.new
p drive(c, nil), drive(c, :value), drive(c, :caller), drive(c, :binding), drive(c, :given), drive(c, :gc)
begin
  drive(c, :raise)
rescue ArgumentError => e
  p e.message, lines(e.backtrace), c.n
end
p catch(:out) { drive(c, :throw) }, c.n
f = Fiber.new { drive(c, :fiber) }
g = Fiber.new { drive(C.new, :fiber, 80) }
p f.resume, g.resume
GC.start
p f.resume(:back), g.resume("again")
p drive(c, :self)
p c.step(1, nil)

# 8. always the cold branch: the clone is not worth it
c = C.new
r = 0
400.times { |i| r += c.step(i, :value)[0] }
p r, c.n

# 9. SystemStackError with inlined callees at the end of the stack, and calls after it
class R
  def leaf(x) = x + 1
  def mid(x) = leaf(x) + leaf(x)
  def down(n)
    $d = n
    mid(n)
    down(n + 1) + mid(n)
  end
end
2.times do
  begin
    R.new.down(0)
  rescue SystemStackError => e
    p e.message, $d > 1000
  end
end
p R.new.mid(4)
class R
  def down2(n) = n == 0 ? mid(0) : down2(n - 1) + mid(n)
end
p R.new.down2(3000)

# 10. doubles in both frames at an exit: one Float each
class Fl
  def scale(x, k) = x * k
  def norm(x, y) = scale(x, 2.0) + scale(y, 2.0)
end
def floats(o, ys)
  x = 1.0
  i = 0
  r = nil
  while i < ys.size
    x = x * 1.25
    r = o.norm(x, ys[i])
    i += 1
  end
  [x, r]
end
p floats(Fl.new, [0.5] * 60)
p floats(Fl.new, [0.5] * 60 + [3])
p floats(Fl.new, [0.5] * 60 + [1e300, 1e308])
def big(o, y)
  x = 1e300 * 1.5
  z = o.scale(x, y)
  [x, z, x.equal?(o.scale(x, 1) ? x : nil)]
end
60.times { big(Fl.new, 2.0) }
p big(Fl.new, 2.0), big(Fl.new, 3), big(Fl.new, 1e10)

class Fl
  def mix(x, w, y) = y * 2.0 + x + w * 0.5
  def mix2(x, w, y) = mix(x, w, y) - x
end
# (x and w are no flonums: kept as doubles, made objects by the exit, for both frames)
def objects(o, ys)
  x = 1e200
  w = 1e-200
  i = 0
  r = nil
  while i < ys.size
    x = x * 1.5
    w = w * 0.5
    r = o.mix2(x, w, ys[i])
    i += 1
  end
  [x, w, r]
end
p objects(Fl.new, [0.5] * 60)
p objects(Fl.new, [0.5] * 60 + [1e250])
p objects(Fl.new, [0.5] * 61 + [7])
p objects(Fl.new, [0.5] * 45 + [1e250, 3, 0.5, 1e260])

# 11. receivers: several classes, self, Integer, a class, nil
class Integer
  def dbl = self * 2
end
class NilClass
  def dbl = :nil
end
class S1; def k = 1; def self.make(x) = x + 1; end
class S2; def k = 2; end
def recvs(l) = l.map { |o| o.k }
p recvs([S1.new] * 50 + [S2.new] * 50).tally
def ints(x) = x.dbl
60.times { |i| ints(i) }
p ints(4), ints(2**62), ints(nil)
def cls(x) = S1.make(x)
60.times { |i| cls(i) }
p cls(1), cls(1.5)
S1.define_singleton_method(:make) { |x| [x] }
p cls(1)

# 12. an operator that a clone does as an instruction, and `!`, redefined at the end
def ops(v, n)
  r = []
  i = 0
  while i < n
    r << v.xor(i, 1) << v.not(i.even?) if i % 25 == 0 || i > n - 4
    v.xor(i, 1)
    v.not(true)
    yield if i == n - 6
    i += 1
  end
  r
end
p ops(V.new(1, 2), 60) {}
p(ops(V.new(1, 2), 60) { class Integer; def ^(o) = [:xor, o]; end })
p(ops(V.new(1, 2), 60) { class TrueClass; def ! = :no; end })

# 13. `send` of a Symbol: in a clone (the callee is not inlined, or finished by the interpreter),
# and of a method that is inlined elsewhere
class Sy
  def one(x) = x + 1
  def via(x) = send(:one, x)
  def seldom(x, f)
    return send(f, x) if f
    x
  end
  def two(x) = one(x) + one(x)
end
def syms(o, n)
  r = []
  i = 0
  while i < n
    a = o.via(i)
    b = o.seldom(i, i % 20 == 19 ? :one : nil)
    c = o.send(:two, i)
    d = o.two(i)
    r << [a, b, c, d] if i % 19 == 0 || i > n - 4
    yield i
    i += 1
  end
  r
end
p syms(Sy.new, 60) { }
p(syms(Sy.new, 60) { |i| class Sy; def one(x) = x * 10; end if i == 57 })
begin
  syms(Sy.new, 60) { |i| class Sy; def one(x) = raise("one #{x}"); end if i == 57 }
rescue => e
  p e.message, lines(e.backtrace)
end

# 14. what the callee and its caller read of `self` after an exit inside the callee
class Me
  attr_reader :k
  def initialize(k) = @k = k
  def late(x)
    @t = x + 1
    @k
  end
  def me(x)
    y = x + 1
    self
  end
  def own(x)
    y = x * 2
    one(y)
  end
  def one(x) = @k
  def both(x, o)
    a = o.late(x)
    a == @k
  end
  def outer(x, o)
    a = o.me(x)
    b = one(x)
    a == self || b
  end
end
def selves(a, b, x) = [a.late(x), a.me(x).k, a.own(x), a.both(x, b), b.outer(x, a), a.outer(x, a)]
a = Me.new(:a)
b = Me.new(:b)
60.times { |i| selves(a, b, i) }
p selves(a, b, 1), selves(a, b, 1.5), selves(a, b, 2**62 - 1), selves(a, b, 2r)

# 15. a method table changes in a call right before an inlined send (no operator between)
class Re
  def f(x) = x
  def g(x) = f(x)
end
def before(o, n, x, what)
  r = nil
  i = 0
  while i < n
    what.call(i)
    r = o.f(x)
    what.call(-i)
    q = o.g(x)
    i += 1
  end
  [r, q]
end
p before(Re.new, 60, :x, ->(i) { })
p before(Re.new, 60, :x, ->(i) { Re.class_eval { def f(x) = [:new, x] } if i == 59 })
p before(Re.new, 60, :x, ->(i) { Re.class_eval { def f(x) = [:newer, x] } if i == -59 })
p before(Re.new, 60, :x, ->(i) { Re.class_eval { def g(x) = :g } if i == -59 })

# 16. doubles that are no flonums any more, in both frames, made objects by an exit; the callee
# has other objects in its registers meanwhile
class Fl
  def keep(x, w, y, s, l) = y * 2.0 + x + w * 0.5 + s.size + l.size
  def keep2(x, w, y, s, l)
    t = keep(x, w, y, s, l)
    [t, x, w, s, l]
  end
  def keep3(x, w, y, s, l) = keep(x, w, y, s, l) + w
end
def grown(o, ys)
  x = 1.0
  w = 1.0
  s = "str"
  l = [1, "two"]
  i = 0
  r = nil
  while i < ys.size
    x = x * 100.0
    w = w * 0.01
    r = o.keep3(x, w, ys[i], s, l)
    i += 1
  end
  [x, w, r, s, l]
end
p grown(Fl.new, [0.5] * 38)
p grown(Fl.new, [0.5] * 60 + [1e250])
p grown(Fl.new, [0.5] * 61 + [7])
p grown(Fl.new, [0.5] * 45 + [1e250, 3, 0.5, 1e260, "a".size])

# 17. the constant scope of a callee finished by the interpreter; `!` redefined in a call; two
# levels finished, each value to its own caller; another class with the variable elsewhere
KK = :top
module Mo
  KK = :mo
  class In
    attr_reader :q
    def initialize(q) = (@q = q; @r = 1)
    def c(x, f)
      return [KK, x, Module.nesting] if f
      x
    end
    def c2(x, f)
      y = c(x, f)
      [y, x, @q]
    end
    def c3(x, f)
      return [] if x == :never
      z = c(x, f)
      z
    end
    def c4(x, f)
      z = c3(x, f)
      w = c3(:w, nil)
      z ? w : z
    end
    def neg(x) = !x
    def rd(o) = o.q
  end
  class Other
    attr_reader :q
    def initialize(q) = (@z = :z; @r = 2; @q = q)
  end
end
def scopes(o, n)
  r = nil
  a = b = c = 0
  i = 0
  while i < n
    f = i > n - 3
    a = o.c(i, f)
    b = o.c3(i, f)
    c = o.c4(i, f)
    r = [a, b, c, o.neg(true)]
    yield i
    i += 1
  end
  r
end
p scopes(Mo::In.new(1), 60) { }
p Mo::In.new(1).c2(1, true)
def negs(o, n, what)
  r = nil
  i = 0
  while i < n
    what.call(i)
    r = o.neg(true)
    i += 1
  end
  r
end
p negs(Mo::In.new(1), 60, ->(i) { })
p negs(Mo::In.new(1), 60, ->(i) { TrueClass.class_eval { def ! = :nope } if i == 58 })
def reads(o, l) = l.map { |x| o.rd(x) }
two = [Mo::In.new(:in)] * 60 + [Mo::Other.new(:other), Mo::In.new(:in)]
p reads(Mo::In.new(1), two).last(3)
u = Mo::In.new(:u)
u.instance_variable_set(:@more, 1)
v2 = Mo::In.allocate
v2.instance_variable_set(:@r, 8)
v2.instance_variable_set(:@q, 9)
p reads(Mo::In.new(1), [Mo::In.new(:in)] * 60 + [u, v2]).last(3)

# 18. as 16, with the loop warm on flonums: the exit makes objects of the doubles
class Fl; def mix(x, y, s) = y * 2.0 + x + s.size * 0.5; end
def growing(o, ys)
  x = 1.0
  t = 0.0
  s = "str"
  i = 0
  while i < ys.size
    x = x * 100.0
    y = ys[i]
    t = t + o.mix(x, y, s)
    i += 1
  end
  [x, t, s]
end
120.times { growing(Fl.new, [0.5] * 38) }
p growing(Fl.new, [0.5] * 60 + [1e250])
p growing(Fl.new, [0.5] * 61 + [7])
p growing(Fl.new, [0.5] * 45 + [1e250, 3, 0.5, 1e260, "a".size])

# 19. an index from the end, past it, and the size of a String or a Hash: often
def ends(v, l, s, n)
  r = 0
  i = 0
  while i < n
    r += v.at(l, -1) + v.len(s) + (v.at(l, 9) ? 1 : 0)
    i += 1
  end
  r
end
p ends(V.new(1, 2), [1, 2, 3], "string", 700), ends(V.new(1, 2), [1, 2, 3], { 1 => 2 }, 700)
p ends(V.new(1, 2), [1, 2, 3], SubA.new([1]), 1) rescue p $!.class

# 20. after an exit: a variable that was never read before (nothing says that the callee still
# needs `self`), a nil that no op writes; what two levels give when the inner one is finished
class Af
  def initialize(k) = @k = k
  def cold(x, f)
    y = x + 1
    return @k if f
    y
  end
  def none(x)
    y = x + 1
    nil
  end
  def inner(x, f)
    return [KK, x].size if f
    x
  end
  def outer(x, f)
    z = inner(x, f)
    z == 2 ? 40 : 50
  end
  def fill(a, b, c, d)
    e = a + b
    f = e + c
    [a, b, c, d, e, f].size
  end
  def mix(x, y, s) = y * 2.0 + x + s.size * 0.5
end
def colds(o, l, f)
  r = q = nil
  i = 0
  while i < l.size
    o.fill(i, 2, 3, 4) if i % 5 == 0 # (its frame was where the clones' would be)
    r = o.cold(l[i], f && i == l.size - 1)
    q = o.none(l[i])
    i += 1
  end
  [r, q]
end
def outers(o, n)
  r = 0
  i = 0
  while i < n
    r += o.outer(i, i == n - 1)
    i += 1
  end
  r
end
3.times { colds(Af.new(:k), [1] * 60, nil) }
p colds(Af.new(:k), [1] * 60 + [1.5], true), colds(Af.new(:k), [1] * 60 + [2**62], nil)
p outers(Af.new(1), 60)
def refilled(o, ys)
  x = 1.0
  t = 0.0
  i = 0
  while i < ys.size
    s = "str#{i % 7}"
    o.fill(s, "b", "c", s) if i % 5 == 0
    x = x * 100.0
    y = ys[i]
    t = t + o.mix(x, y, s)
    i += 1
  end
  [x, t, s]
end
120.times { refilled(Af.new(1), [0.5] * 38) }
p refilled(Af.new(1), [0.5] * 61 + [1e250])
p refilled(Af.new(1), [0.5] * 63 + [7])
