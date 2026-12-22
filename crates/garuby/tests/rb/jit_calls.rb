# Native calls between compiled methods (docs/jit.md 3.3-3.5, 5.6): the same output as the
# interpreter's sends, whatever happens to the methods, the classes and the frames meanwhile.

# 1. recursion, mutual recursion, arguments in order
def fib(n) = n < 2 ? n : fib(n - 1) + fib(n - 2)
p fib(20)
def tak(x, y, z) = y < x ? tak(tak(x - 1, y, z), tak(y - 1, z, x), tak(z - 1, x, y)) : z
p tak(12, 6, 0)
def ev(n) = n == 0 ? true : od(n - 1)
def od(n) = n == 0 ? false : ev(n - 1)
p ev(100), od(7), ev(7)
def args5(a, b, c, d, e) = [e, d, c, b, a]
def pass5(a, b) = args5(a, b, a, b, a + b)
p pass5(1, 2), pass5("x", "y")
def same(a) = a
def twice(a) = [same(a), same(a), same(same(a))]
p twice(:s), twice(nil), twice(2**70), twice(1.5)

# 2. a method redefined after its caller was compiled; while its caller runs; by the callee
def callee1(x) = x + 1
def caller1(x) = callee1(x) * 2
40.times { caller1(1) }
p caller1(1)
def callee1(x) = x + 100
p caller1(1)
def callee1(x) = x.to_s
p caller1(1)

def swap_me(x) = x
def redefining(n)
  s = 0
  i = 0
  while i < n
    Object.send(:define_method, :swap_me) { |x| x * 1000 } if i == 50
    s += swap_me(i)
    i += 1
  end
  s
end
p redefining(60)

def step_a(x) = x + 1
def step_b(x)
  Object.class_eval { def step_a(x) = x - 1 } if x == 3
  Object.class_eval { def step_a(x) = x + 1 } if x == 5
  x
end
def two(x) = step_a(step_b(x)) + step_a(x)
p (0..7).map { |i| two(i) }

# the callee redefines itself and goes on
def self_redef(n)
  return n if n == 0
  Object.class_eval { def self_redef(n) = -n } if n == 3
  1 + self_redef(n - 1)
end
p self_redef(6)
Object.class_eval do
  def self_redef(n)
    return n if n == 0
    1 + self_redef(n - 1)
  end
end
p self_redef(6)

# 3. remove_method, undef_method, a subclass's method added later
class A1
  def m = :a
  def call_m = m
  def call_x(o) = o.m
end
class B1 < A1
  def m = :b
end
b = B1.new
a = A1.new
40.times { b.call_m; a.call_m; a.call_x(b) }
p b.call_m, a.call_m, a.call_x(b), a.call_x(a)
class B1
  remove_method :m
end
p b.call_m, a.call_x(b)
class B1
  def m = :b2
end
p b.call_m, a.call_x(b)
class B1
  undef_method :m
end
p((b.call_m rescue $!.class), (a.call_x(b) rescue $!.class), a.call_m)
class B1
  def m = :b3
end
p b.call_m

# 4. prepend, include, a module's method that appears and goes
module P1
  def m = [:p, super]
end
class C1
  def m = :c
  def go = m
  def go2 = extra
  def out(o) = o.m
end
c = C1.new
40.times { c.go; c.out(c) }
p c.go, c.out(c)
C1.prepend(P1)
p c.go, c.out(c)
module I1
  def extra = :i
end
p((c.go2 rescue $!.class))
C1.include(I1)
p c.go2
module I1
  def extra = :i2
end
p c.go2
module I0
  def extra = :i0
end
C1.include(I0)
p c.go2
I0.send(:remove_method, :extra)
p c.go2

# 5. a singleton method on the receiver, on self; extend
class D1
  def v = 1
  def get = v
  def of(o) = o.v
end
d = D1.new
e = D1.new
40.times { d.get; d.of(e) }
p d.get, d.of(e)
def e.v = 2
p d.get, d.of(e), e.get, e.of(d)
def d.v = 3
p d.get, d.of(e), e.get, e.of(d)
module X1
  def v = 4
end
f = D1.new
p f.get
f.extend(X1)
p f.get, d.of(f), D1.new.get
# self gets a singleton class while its method runs
class D2
  def v = :plain
  def run(n)
    r = []
    i = 0
    while i < n
      singleton_class.send(:define_method, :v) { :single } if i == 2
      r << v
      i += 1
    end
    r
  end
end
p D2.new.run(4), D2.new.run(2), D2.new.run(4)
# class methods: self is the class
class D3
  def self.twice(x) = add(x, x)
  def self.add(a, b) = a + b
end
class D4 < D3
end
p D3.twice(2), D4.twice(3), D3.twice("a")
class D4
  def self.add(a, b) = a * b
end
p D3.twice(4), D4.twice(4)

# 6. visibility
class V1
  def pub = :pub
  def inner = pub
  def outer(o) = o.pub
end
v = V1.new
40.times { v.inner; v.outer(v) }
p v.inner, v.outer(v)
class V1
  private :pub
end
p v.inner, (v.outer(v) rescue $!.class)
class V1
  public :pub
end
p v.inner, v.outer(v)
class V1
  protected :pub
end
p v.inner, v.outer(v), (V1.new.pub rescue $!.class)
class V2 < V1
  private :pub
end
p V2.new.inner, (v.outer(V2.new) rescue $!.class)

# 7. method_missing, respond_to_missing?
class M1
  def known = :known
  def ask = known
  def ask_other(o) = o.known
  def method_missing(name, *args) = [:missing, name, args]
  def respond_to_missing?(name, priv = false) = name == :ghost
end
m = M1.new
40.times { m.ask; m.ask_other(m) }
p m.ask, m.ask_other(m), m.ghost(1), m.respond_to?(:ghost), m.respond_to?(:known)
class M1
  remove_method :known
end
p m.ask, m.ask_other(m), m.respond_to?(:known)
class M1
  def known = :again
end
p m.ask, m.ask_other(m)
o = Object.new
def o.method_missing(n, *a) = [:mm, n, a]
p m.ask_other(o), (m.ask_other(nil) rescue $!.class), (m.ask_other(1) rescue $!.class)

# 8. receivers of several classes at one site
class S1
  def name = :s1
end
class S2
  def name = :s2
end
class S3 < S1
end
class S4 < S1
  def name = :s4
end
def name_of(o) = o.name
objs = [S1.new, S2.new, S3.new, S4.new, S1.new, S2.new]
p 60.times.map { |i| name_of(objs[i % 6]) }.tally
class Integer
  def name = :int
  def twice_me = dbl(self)
  def dbl(x) = x + x
end
class NilClass
  def name = :nil
end
class Symbol
  def name = :sym_name
end
p name_of(1), name_of(2**70), name_of(nil), name_of(:x), name_of(objs[0]), name_of(3)
p 5.twice_me, (2**70).twice_me, 6.twice_me
def int_site(x) = x.dbl(x)
40.times { int_site(1) }
p int_site(2), int_site(2**64), int_site(3)
# a shared method with self of several classes
module Shared
  def me = tag
  def tag = [:shared, self.class]
end
class T1
  include Shared
end
class T2
  include Shared
  def tag = :t2
end
p T1.new.me, T2.new.me, T1.new.me, T2.new.me, T1.new.me

# singleton classes that die: their numbers are other classes' later
class R1
  def v = :r1
end
class R2
  def v = :r2
end
def call_v(o) = o.v
def churn(n)
  r = Hash.new(0)
  i = 0
  while i < n
    GC.start if i % 500 == 499
    o = (i.odd? ? R1 : R2).new
    o.singleton_class
    r[[o.class, call_v(o)]] += 1
    i += 1
  end
  r
end
p churn(3000)

# 9. deep recursion: SystemStackError, its message, the frames it had
def deep(n) = deep(n + 1) + 1
begin
  deep(0)
rescue SystemStackError => e
  p e.class, e.message, e.backtrace.size > 1000, e.backtrace.first[/in .*/]
end
def deep2(n) = n == 0 ? 0 : 1 + deep2(n - 1)
p deep2(3000), deep2(9000)
def count_down(n) = n == 0 ? caller.size : count_down(n - 1)
p count_down(0) + 200 == count_down(200), count_down(2000) - count_down(0)
def deep_msg
  deep(0)
rescue SystemStackError => e
  e.message
end
p deep_msg, deep2(500), deep_msg

# 10. exceptions: the lines of the backtrace, rescue and ensure in the caller and the callee
def raiser(x)
  raise ArgumentError, "bad #{x}" if x == 3
  x
end
def mid(x)
  raiser(x) + 1
end
def top(x)
  mid(x) * 2
end
40.times { top(1) }
begin
  top(3)
rescue => e
  p e.message, e.backtrace.take(4).map { |l| l[/jit_calls\.rb:\d+:in .*/] }
end
def rescuing(x)
  mid(x)
rescue ArgumentError => e
  [:rescued, e.message]
ensure
  $ensured = ($ensured || 0) + 1
end
p rescuing(1), rescuing(3), rescuing(2), $ensured
def ensure_callee(x)
  raiser(x)
ensure
  $log << x
end
def ensure_caller(x) = ensure_callee(x) + 10
$log = []
p ensure_caller(1), (ensure_caller(3) rescue :r), ensure_caller(2), $log
def retrying(x)
  n = 0
  begin
    n += 1
    raiser(n < 3 ? 3 : x)
  rescue ArgumentError
    retry
  end
end
p retrying(7)
# the pc a call leaves in its frame: the line of the backtrace, the handler that covers it
def inc0(x) = x + 1
def line_of_call(x)
  a = inc0(x)
  b = raiser(a)
  inc0(b)
end
40.times { line_of_call(0) }
begin
  line_of_call(2)
rescue => e
  p e.backtrace.take(3).map { |l| l[/:(\d+):in/, 1].to_i - __LINE__ }
end
def first_in_range(x)
  inc0(x)
  begin
    raiser(x)
  rescue ArgumentError
    :caught
  end
end
def last_in_range(x)
  begin
    inc0(x)
  rescue ArgumentError
    :caught
  end
  raiser(x)
end
40.times { first_in_range(1); last_in_range(1) }
p first_in_range(3), (last_in_range(3) rescue :not_caught), first_in_range(2)
def zdiv(a, b) = a / b
def zcall(a, b) = zdiv(a, b) + 1
40.times { zcall(4, 2) }
p zcall(9, 3), (zcall(1, 0) rescue $!.class), zcall(2**70, 2), zcall(7.0, 2)

# 11. blocks: break, next, return and yield through native frames
def each3
  yield 1
  yield 2
  yield 3
end
def find_first(limit)
  each3 { |x| return x * 10 if x > limit }
  :none
end
def find_caller(l) = find_first(l)
p find_caller(1), find_caller(5), find_caller(0)
def breaker(l) = each3 { |x| break x if x > l }
def break_caller(l) = [breaker(l)]
p break_caller(1), break_caller(9)
def nexter = [1, 2, 3].map { |x| next 0 if x == 2; twice_val(x) }
def twice_val(x) = x * 2
p nexter, nexter
def yielder(x) = yield(inc(x))
def inc(x) = x + 1
def yield_caller(x) = yielder(x) { |y| inc(y) }
p yield_caller(1), yield_caller(10)
def lam_return = lambda { |x| return inc(x) }.call(1) + 1
p lam_return, lam_return
def proc_return
  pr = proc { |x| return inc(x) }
  call_it(pr)
  :not_here
end
def call_it(pr) = pr.call(5)
p proc_return, proc_return
# a proc whose frame is gone, called from a frame at the same depth
def make_proc0 = proc { return 1 }
def call_orphan(pr) = pr.call
def orphan
  pr = make_proc0
  call_orphan(pr)
end
def orphan_caller = (orphan rescue $!.class)
p orphan_caller, orphan_caller
def catcher(x) = catch(:done) { thrower(x); :no }
def thrower(x) = deeper(x)
def deeper(x) = x > 1 ? throw(:done, x) : x
p catcher(1), catcher(2), catcher(3)

# 12. binding and eval see and set the locals of a compiled frame; caller
def with_binding(a)
  b = inc(a)
  bd = binding
  c = bd.local_variable_get(:b) + 1
  bd.local_variable_set(:a, 100)
  [a, b, c, bd.local_variables.sort, eval("a + b"), inc(a)]
end
def binding_caller(x) = with_binding(x)
p binding_caller(1), binding_caller(2)
def get_binding(x)
  y = inc(x)
  binding
end
def use_binding(x) = get_binding(x).eval("x + y")
p use_binding(1), use_binding(5)
def who = caller(0, 3).map { |l| l[/in .*/] }
def who2 = who
def who3 = who2
p who3
def lineno = __LINE__
def lines = [lineno - __LINE__, caller_line - __LINE__]
def caller_line = caller(1, 1)[0][/:(\d+):in/, 1].to_i
p lines

# 13. fibers in and under compiled frames
def fib_y(n)
  return Fiber.yield(n) if n < 2
  fib_y(n - 1) + fib_y(n - 2)
end
fb = Fiber.new { fib_y(5) }
r = []
x = fb.resume
while fb.alive?
  r << x
  x = fb.resume(x + fib(3))
end
p r, x
def gen(n) = Fiber.new { n.times { |i| Fiber.yield(sq(i)) }; :end }
def sq(i) = i * i
def drain(f)
  a = []
  a << f.resume while f.alive?
  a
end
def drain2(n) = drain(gen(n))
p drain2(3), drain2(4)
f1 = Fiber.new { deep2(50) + Fiber.yield(deep2(60)) }
f2 = Fiber.new { deep2(70) + Fiber.yield(deep2(80)) }
p f1.resume, f2.resume, f1.resume(1), f2.resume(2)
e = Enumerator.new { |y| 3.times { |i| y << fib(i + 5) } }
p e.next, e.next, e.next, (e.next rescue $!.class)
fz = Fiber.new do
  begin
    deep(0)
  rescue SystemStackError => e
    Fiber.yield(e.message)
  end
  deep2(100)
end
p fz.resume, fz.resume

# 14. a callee that leaves its machine code (a type it was not compiled for): the caller's values
def add3(a, b, c) = a + b + c
def use_add(x, y)
  k = x * 2
  r = add3(x, y, k)
  [k, r, x, y]
end
40.times { use_add(1, 2) }
p use_add(1, 2), use_add(1.5, 2), use_add("a", "b"), use_add(2**62, 1), use_add(1, 2**64), use_add(3, 4)
def poly_chain(v) = [same(v), add3(v, v, v), same(v)]
p poly_chain(1), poly_chain(0.5), poly_chain("s"), poly_chain([1]), poly_chain(2)
def cmp_callee(a, b) = a < b ? a : b
def cmp_caller(a, b) = [cmp_callee(a, b), cmp_callee(b, a), a, b]
40.times { cmp_caller(1, 2) }
p cmp_caller(3, 4), cmp_caller(1.5, 0.5), cmp_caller("b", "a"), cmp_caller(2**70, 1), cmp_caller(5, 6)

# 15. allocation and collection in callees; many arguments, large frames
def mk(i) = [i, i.to_s, { i => i }]
def mk2(i) = [mk(i), mk(i + 1)]
def mk_many(n)
  a = []
  i = 0
  while i < n
    a << mk2(i)
    i += 1
  end
  a
end
r = mk_many(300)
p r.size, r[0], r[299], r.flatten.size
def big_frame(a)
  b = a + 1; c = b + 1; d = c + 1; e = d + 1; f = e + 1; g = f + 1; h = g + 1
  i = h + 1; j = i + 1; k = j + 1; l = k + 1; m = l + 1; n = m + 1; o = n + 1; q = o + 1
  [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, q].sum + same(q)
end
def big_caller(x) = big_frame(x) + big_frame(x + 1)
p big_caller(1), big_caller(10)
def opt_arg(a, b = inc(a)) = [a, b]
def opt_caller(x) = [opt_arg(x), opt_arg(x, 0)]
def kw_arg(a, k: 1) = [a, k]
def kw_caller(x) = [kw_arg(x), kw_arg(x, k: inc(x))]
def splat_arg(*a) = a
def splat_caller(x) = [splat_arg(x, x), splat_arg(*[x, inc(x)])]
def blk_arg(a, &b) = b ? b.call(a) : a
def blk_caller(x) = [blk_arg(x), blk_arg(x) { |y| inc(y) }]
p opt_caller(1), kw_caller(1), splat_caller(1), blk_caller(1)
class Sup
  def m(x) = [:sup, x]
end
class Sub < Sup
  def m(x) = [:sub, super, super(inc2(x))]
  def inc2(x) = x + 2
  def go(x) = m(x)
end
p Sub.new.go(1), Sub.new.go(2)
class Att
  attr_accessor :v
  def initialize(v) = @v = v
  def get = v
  def set(x) = self.v = x
  def both(x) = [set(x), get, v]
end
at = Att.new(1)
p at.get, at.both(5), at.both(6)

# 16. frames that machine code pushed and nothing looked at until a deep one asks (5.7)
def c4(x) = [__LINE__, caller(0, 5).map { |l| [l[/:(\d+):in/, 1].to_i, l[/in '(.*)'/, 1]] }, caller_locations(0, 5).map { |l| [l.lineno, l.label] }]
def c3(x)
  y = x + 1
  c4(y)
end
def c2(x)
  y = x + 1
  z = c3(y)
  z
end
def c1(x) = c2(x + 1)
def c0
  base = __LINE__
  line, bt, locs = c1(0)
  [line - base, bt.map { |l, n| [l - base, n] }, locs.map { |l, n| [l - base, n] }]
end
p c0, c0
def b3(x) = binding
def b2(x)
  y = x * 2
  b = b3(y)
  b.local_variable_set(:x, 99)
  [b.local_variable_get(:x), b.local_variables, binding.local_variables.sort, y, b.receiver.equal?(self)]
end
def b1(x) = b2(x + 1)
p b1(1), b1(2)
def mk_counter(n) = proc { n += 1 }
def two_counters(a, b) = [mk_counter(a), mk_counter(b)]
k1, k2 = two_counters(10, 20)
k3, k4 = two_counters(30, 40)
p [k1.call, k2.call, k1.call, k3.call, k4.call, k2.call]
def mk_ret = proc { return :gone }
def call_later(pr) = pr.call
def chain_orphan = call_later(mk_ret)
p((chain_orphan rescue $!.class), (chain_orphan rescue $!.class))
def nl3(pr) = pr.call(3)
def nl2(pr) = nl3(pr) + 1
def nl1(pr) = nl2(pr) + 1
def nl_top
  pr = proc { |v| return v * 100 }
  nl1(pr)
  :not_reached
end
p nl_top, nl_top
def lam3(l) = l.call(3)
def lam2(l) = lam3(l) + 1
def lam_top = lam2(lambda { |v| return v * 10 }) + 1
p lam_top, lam_top
def e3(x) = x.zero? ? raise("deep") : x
def e2(x) = e3(x) + 1
def e1(x) = e2(x) + 1
def e0(x)
  e1(x)
rescue => e
  [e.message] + e.backtrace.take(4).map { |l| l[/in '(.*)'/, 1] }
end
p e0(1), e0(0), e0(2)
def z3(a, b) = a / b
def z2(a, b) = z3(a, b) + 1
def z1(a, b) = z2(a, b) + 1
def z0(a, b) = (z1(a, b) rescue $!.backtrace.take(3).map { |l| l[/in '(.*)'/, 1] })
40.times { z0(4, 2) }
p z0(4, 2), z0(1, 0), z0(2**70, 2), z0(9.0, 2), z0(8, 2)
def fy3(x) = Fiber.yield(x) + 1
def fy2(x) = fy3(x) + 1
def fy1(x) = fy2(x) + 1
fy = Fiber.new { fy1(1) + fy1(2) }
p fy.resume, fy.resume(10), fy.resume(20)
def g3(a) = (GC.start; a.to_s)
def g2(a) = [a.to_s, g3(a + 1)]
def g1(a) = [[a], g2(a + 1)]
p g1(1), g1(5)
def th3(tag, x) = x > 2 ? throw(tag, x) : x
def th2(tag, x) = th3(tag, x + 1) + 1
def th1(tag, x) = th2(tag, x + 1) + 1
p catch(:t) { th1(:t, 0) }, catch(:t) { th1(:t, 1) }
def en3(log, x) = x == 1 ? raise(ArgumentError, "e") : x
def en2(log, x)
  en3(log, x) + 1
ensure
  log << [:en2, x]
end
def en1(log, x) = en2(log, x) + 1
def en0(x)
  log = []
  [(en1(log, x) rescue :r), log]
end
p en0(0), en0(1), en0(2)

# 17. the same after the call sites learned that their callees' frames need a record (5.7:
# the caller's next body writes all of it), and a frame without a record that calls one
r0 = c0
p 300.times.map { c0 }.uniq == [r0], c0 == r0
rb = b1(1)
p 300.times.map { b1(1) }.uniq == [rb]
p 300.times.map { |i| e0(i % 3) }.uniq.size, e0(0)
p 300.times.map { |i| z0(i % 2 + 1, i % 5 == 0 ? 0 : 1) }.uniq.size, z0(1, 0)
p 300.times.map { nl_top }.uniq, 300.times.map { lam_top }.uniq
p 300.times.map { (chain_orphan rescue $!.class) }.uniq
ks = 300.times.map { |i| two_counters(i, -i) }
p ks.map { |a, b| a.call + b.call }.uniq, ks[7][0].call, ks[7][1].call
p 300.times.map { |i| en0(i % 3) }.uniq.size, 300.times.map { |i| catch(:t) { th1(:t, i % 2) } }.uniq
fz = Fiber.new { 300.times { |i| fy1(i) }; :done }
p 300.times.map { |i| fz.resume(i) }.last(2), fz.resume(0)
def lean_leaf(x) = x + 1
def needs(x) = [x, caller(0, 3).map { |l| l[/in '(.*)'/, 1] }]
def lean_mid(x) = lean_leaf(x) + needs(x)[0]
def lean_top(n)
  i = 0
  s = 0
  while i < n
    s += lean_mid(i)
    i += 1
  end
  s
end
p lean_top(500), needs(1), lean_mid(4)
def lean_mid2(x) = needs(lean_leaf(x))
p 300.times.map { |i| lean_mid2(i)[1] }.uniq
def deep_fill(n) = n == 0 ? caller(0).size : deep_fill(n - 1)
p 200.times.map { |i| deep_fill(i % 40) - deep_fill(0) - i % 40 }.uniq
def gcs(n) = n == 0 ? (GC.start; [n.to_s]) : gcs(n - 1) << n.to_s
p 80.times.map { |i| gcs(i % 9).join }.uniq.size

# 18. an operator redefined while frames are in bodies whose typed ops assumed it was not
# (5.8: the guard is a patch point)
def rd_leaf(a, b) = a - b
def rd_mid(a, b, flip)
  x = rd_leaf(a, b)
  flip.call if flip
  y = a - b
  z = rd_leaf(a, b)
  [x, y, z]
end
def rd_loop(n, at, flip, a, b)
  i = 0
  out = []
  while i < n
    out << rd_mid(a, b, i == at ? flip : nil) << (i - 1)
    i += 1
  end
  out
end
40.times { rd_mid(10, 3, nil) }
40.times { rd_mid(1.5, 0.25, nil) }
int_on = proc { Integer.class_eval { alias_method :__minus, :-; define_method(:-) { |o| __minus(o) * 100 } } }
int_off = proc { Integer.class_eval { alias_method :-, :__minus; remove_method :__minus } }
flo_on = proc { Float.class_eval { alias_method :__minus, :-; define_method(:-) { |o| __minus(o) * 100.0 } } }
flo_off = proc { Float.class_eval { alias_method :-, :__minus; remove_method :__minus } }
p rd_loop(3, 99, nil, 10, 3), rd_loop(3, 99, nil, 1.5, 0.25)
r = rd_loop(5, 2, int_on, 10, 3)
int_off.call
p r, rd_loop(3, 99, nil, 10, 3)
r = rd_loop(5, 2, flo_on, 1.5, 0.25)
r2 = rd_loop(2, 99, nil, 10, 3)
flo_off.call
p r, r2, rd_loop(3, 99, nil, 1.5, 0.25)
outs = []
12.times do |k|
  r = rd_loop(4, k % 4, int_on, 10, 3)
  int_off.call
  outs << r << rd_loop(40, 99, nil, 10, 3).last(2)
end
p outs.uniq.size, outs.last(2)
def rd_fib(n, flip) = n < 2 ? (flip.call if n == 1 && flip; n) : rd_fib(n - 1, flip) + rd_fib(n - 2, nil)
40.times { rd_fib(5, nil) }
plus_on = proc { Integer.class_eval { alias_method :__plus, :+; define_method(:+) { |o| __plus(o).__plus(1000) } } }
r = rd_fib(6, plus_on)
Integer.class_eval { alias_method :+, :__plus; remove_method :__plus }
p r, rd_fib(6, nil), 50.times.map { rd_fib(6, nil) }.uniq
module RdTwice
  def *(o) = super(o).succ
end
def rd_mul(a, b) = a * b
def pc_line(x)
  y = x
  z = y
  [z, UndefinedConstHere]
end
def pc_line0 = (pc_line(1) rescue [$!.class, $!.backtrace[0][/:(\d+):in/, 1].to_i - __LINE__])
p pc_line0, pc_line0
def pc_rescue(x)
  y = x
  begin
    UndefinedConstHere
  rescue NameError
    y + 1
  end
end
def pc_rescue0(x) = pc_rescue(x) + 1
p pc_rescue0(1), pc_rescue0(2)
# (only Integers before: a body of typed ops)
p 40.times.map { |i| rd_mul(i, 3) }.last(2)
Integer.prepend(RdTwice)
p rd_mul(7, 3), rd_mul(1.5, 2.0), rd_mul(2**70, 1)
