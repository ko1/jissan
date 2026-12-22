# A native `yield` (docs/jit.md 5.10): machine code calls the body of the frame's block.  The
# same output as the interpreter's `yield`, whatever the block is and however it is left.

def each_to(n)
  i = 0
  while i < n
    yield i
    i += 1
  end
  :done
end

def yield1(x) = yield(x)
def yield2(x, y) = yield(x, y)
def yield0 = yield

# 1. the value of a `yield`, captured variables read and written, several blocks at one site
s = 0
p each_to(50) { |i| s += i }
p s
k = 3
acc = []
each_to(40) { |i| acc << i * k if i % 13 == 0 }
p acc
p yield1(4) { |x| x * 2 }, yield1("a") { |x| x + "b" }, yield1(nil) { |x| x.inspect }
p yield2(1, 2) { |a, b| a + b }, yield2(1, 2) { |a| a }, yield2(1, 2) { 7 }
p yield0 { 5 }, yield0 { |a| a }, yield0 { |a, b| [a, b] }
def nested(n) = each_to(n) { |i| each_to(i) { |j| yield i, j } }
t = 0
nested(12) { |i, j| t += i * j }
p t

# 2. `break`: its value is the method's; `next`: the value of the `yield`
p each_to(100) { |i| break i * 2 if i == 33 }
p each_to(100) { |i| break if i == 5 }
def collect(n)
  out = []
  each_to(n) { |i| out << yield(i) }
  out
end
p collect(6) { |i| next :even if i.even?; i }
p collect(40) { |i| break [:stopped, i] if i == 31; i }
def break_twice
  r = []
  3.times do |a|
    r << each_to(10) { |i| break a * 10 + i if i == a + 1 }
  end
  r
end
40.times { break_twice }
p break_twice
# a `while` loop around the yield, left by `break` in the block, and entered again
def loop_yield(n)
  i = 0
  i += yield(i) while i < n
  i
end
p (1..35).map { |n| loop_yield(n) { |i| break -1 if i > 20; 3 } }.uniq

# 3. `return` in a block leaves the method the block is in; `ensure` runs on the way
def find_first(n)
  each_to(n) { |i| return i if yield(i) }
  nil
end
p find_first(50) { |i| i * i > 200 }, find_first(5) { |i| i > 9 }
$log = []
def with_ensure(n)
  each_to(n) do |i|
    begin
      return [:ret, i] if i == 3
      yield i
    ensure
      $log << i
    end
  end
  :end
ensure
  $log << :method
end
40.times { with_ensure(2) { } }
$log.clear
p with_ensure(10) { |i| i }, $log
$log.clear
p with_ensure(10) { |i| break :out if i == 1 }, $log
def ensure_in_yielder
  yield 1
  yield 2
ensure
  $log << :yielder
end
$log.clear
40.times { ensure_in_yielder { } }
p (ensure_in_yielder { |x| break x }), $log.size
def ret_through = [1, 2, 3].each { |x| each_to(5) { |i| return [x, i] if i == 2 } }
40.times { ret_through }
p ret_through

# 4. exceptions: raised in the block, rescued in the yielder, in the caller, in the block;
# the lines of the backtrace
def rescuing(n)
  each_to(n) { |i| yield i }
rescue ArgumentError => e
  [:rescued, e.message]
end
p rescuing(5) { |i| raise ArgumentError, "at #{i}" if i == 3 }
def raising_block(n) = each_to(n) { |i| raise "boom #{i}" if i == n - 1 }
40.times { raising_block(3) rescue nil }
begin
  raising_block(4)
rescue => e
  p e.message, e.backtrace.map { |l| l[/\d+:in .*/] }
end
def yield_in_begin
  begin
    yield 1
  rescue ZeroDivisionError => e
    [:div, e.backtrace.size > 1]
  end
end
40.times { yield_in_begin { |x| x } }
p yield_in_begin { |x| x / 0 }, yield_in_begin { |x| x + 1 }
def retry_block
  n = 0
  begin
    n += 1
    yield n
  rescue RuntimeError
    retry if n < 4
    :gave_up
  end
end
p retry_block { |n| raise "no" if n < 3; n }, retry_block { |n| raise "no" }
p (each_to(5) { |i| begin; raise "x" if i == 2; rescue; next; end })
def throwing = each_to(100) { |i| throw :out, i if i == 40 }
p catch(:out) { throwing }

# 5. `redo`
c = 0
r = []
each_to(4) { |i| c += 1; r << i; redo if c == 2 }
p r

# 6. arity and destructuring: the blocks the helper and the interpreter take
p yield1([1, [2, 3], 4, 5]) { |a, (b, c), *d| [a, b, c, d] }
p yield1([1, 2]) { |a, b| [a, b] }, yield1([1, 2]) { |a| a }, yield1([1, 2]) { |*a| a }
p yield2(1, 2) { |a, b, c| [a, b, c] }, yield2(1, 2) { |*a| a }, yield2(1, 2) { |a, *b| [a, b] }
p yield1(1) { |a, b| [a, b] }, yield1(nil) { |a, b| [a, b] }
p yield1(3) { |a, b = 5| [a, b] }, yield2(3, 4) { |a, b = 5| [a, b] }
def yield_kw(x) = yield(x, k: 2)
p yield_kw(1) { |a, k:| [a, k] }, yield_kw(1) { |a, k: 0, **o| [a, k, o] }, yield_kw(1) { |a, b| [a, b] }
def yield_many = yield(1, [2, 3], 4, 5, k: 6)
p yield_many { |a, (b, c), *d, k:| [a, b, c, d, k] }
def yield_splat(a) = yield(*a)
p yield_splat([1, 2, 3]) { |a, b, c| [c, b, a] }, yield_splat([]) { |a| a }, yield_splat([[1, 2]]) { |a, b| [a, b] }
def yield_splat2(a, b) = yield(a, *b)
p yield_splat2(0, [1, 2]) { |*x| x }, yield_splat2(0, []) { |x, y| [x, y] }
p yield1(1) { |a, &b| [a, b] }
40.times { yield1(1) { |a| a } }
p yield1([5, 6]) { |a, (b, c)| [a, b, c] }, yield1([[5, 6]]) { |(a, b)| [a, b] }

# 7. no block: LocalJumpError, `block_given?`
def maybe(x) = block_given? ? yield(x) : :no_block
p maybe(1), maybe(1) { |x| x + 1 }
40.times { maybe(1); maybe(1) { |x| x } }
p maybe(2), maybe(2) { |x| x + 1 }
def must_yield(x) = yield(x)
40.times { must_yield(1) { |x| x } }
begin
  must_yield(1)
rescue LocalJumpError => e
  p e.class, e.message, e.backtrace[0][/\d+:in .*/]
end
def plain_callee(x) = x + yield_or(x)
def yield_or(x)
  yield x
rescue LocalJumpError
  -1
end
p plain_callee(1), (1..40).sum { |i| plain_callee(i) }

# 8. `&blk`, `proc`, `lambda`, `Proc#call`, a Method and a Symbol as the block
def pass_on(n, &b) = each_to(n, &b)
t = 0
pass_on(40) { |i| t += i }
p t
pr = proc { |i| t -= i }
each_to(40, &pr)
p t
la = lambda { |i| t += 2 * i }
each_to(40, &la)
p t
begin
  yield2(1, 2, &lambda { |a| a })
rescue ArgumentError => e
  p e.message
end
p yield1(3, &lambda { |a| return a * 2 }), yield1(3, &proc { |a| next a * 3 })
p yield1(-4, &:abs), yield1("s", &:upcase), yield2(5, 3, &:+)
def double(x) = x * 2
p yield1(21, &method(:double))
def call_it(pr, x) = pr.call(x)
p (1..40).map { |i| call_it(proc { |x| x + i }, 1) }.last
def make_counter
  n = 0
  [proc { n += 1 }, proc { n }]
end
inc, get = make_counter
each_to(40) { inc.call }
p get.call
def blk_to_proc(&b) = b
kept = blk_to_proc { |x| x * 7 }
p yield1(6, &kept), kept.call(6), kept.(1), kept[2]
orphan = proc { break 1 }
begin
  yield1(0, &orphan)
rescue LocalJumpError => e
  p e.message
end

# 9. methods that `define_method` made of blocks: one that takes a block, one called in a block;
# `self` in a block
class Dm
  define_method(:twice) { |x, &b| [b.call(x), b.call(x + 1)] }
  define_method(:plain) { |x| x * 2 }
  def each3 = (yield 1; yield 2; yield 3)
  def sum3 = (s = 0; each3 { |x| s += plain(x) }; s)
  def me = yield0 { self }
end
d = Dm.new
p d.twice(1) { |x| x * 10 }, d.sum3
40.times { d.sum3 }
p d.sum3, d.me.equal?(d)

# 10. `instance_eval` / `instance_exec` / `class_eval`: another `self` for the same block
class Ie
  def initialize(v) = @v = v
  def v = @v
end
getter = proc { @v }
objs = [Ie.new(1), Ie.new(:two), Ie.new("three")]
p objs.map { |o| o.instance_eval(&getter) }, objs.map { |o| o.instance_exec(5) { |x| [v, x] } }
def self_of = yield
p self_of { self }, objs[0].instance_eval { self_of { self.v } }
40.times { objs.each { |o| o.instance_eval { self_of { v } } } }
p objs.map { |o| o.instance_eval { self_of { v } } }
p 5.instance_eval { self_of { self + 1 } }, nil.instance_eval { self_of { inspect } }
class Other
  def v = :other
  def run = self_of { v }
end
p Other.new.run, objs[1].instance_eval { self_of { v } }

# 11. `binding` and `eval` read and write the block's variables and the method's
def with_binding
  x = 10
  each_to(3) { |i| y = i; eval("x += y + i", binding) }
  x
end
p with_binding
40.times { with_binding }
p with_binding
def block_binding = yield1(4) { |a| b = a * 2; binding }
bb = block_binding
p bb.local_variables.sort, bb.local_variable_get(:a), bb.eval("a + b")
bb.local_variable_set(:a, 100)
p bb.eval("a + b")
def yielder_binding
  z = 1
  yield binding
  z
end
p yielder_binding { |b| b.local_variable_set(:z, 42) }
40.times { yielder_binding { |b| b } }
p yielder_binding { |b| b.eval("z += 1") }

# 12. Fiber and Enumerator (the external iterator), `yield` under them
def gen(n) = each_to(n) { |i| Fiber.yield i * i }
f = Fiber.new { gen(5); :end }
p 7.times.map { f.alive? ? f.resume : nil }
class Coll
  include Enumerable
  def initialize(*a) = @a = a
  def each
    i = 0
    while i < @a.size
      yield @a[i]
      i += 1
    end
    self
  end
end
c = Coll.new(3, 1, 2)
p c.map { |x| x * 2 }, c.sort, c.include?(2), c.first, c.first(2), c.min, c.each_slice(2).to_a, c.each_with_index.to_a
e = c.each_entry
p e.next, e.next, e.next, (e.next rescue :stop)
e2 = c.to_enum(:each)
p e2.next, e2.peek, e2.next, e2.next
p c.lazy.map { |x| x + 1 }.select(&:even?).first(2), c.zip(c), c.each_cons(2).to_a
fibs = 3.times.map { |k| Fiber.new { each_to(4) { |i| Fiber.yield [k, i] }; nil } }
p 5.times.map { fibs.map { |fb| fb.alive? ? fb.resume : :dead } }.last(2)
en = Enumerator.new { |y| each_to(50) { |i| y << i * 3 } }
p en.take(4), en.lazy.select(&:odd?).first(3), en.next, en.next

# 13. the yielder, the block's method, `each` and operators redefined after they were compiled
def redef_target(n)
  s = 0
  each_to(n) { |i| s += i }
  s
end
40.times { redef_target(5) }
p redef_target(10)
def each_to(n)
  i = n
  while i > 0
    i -= 1
    yield i * 100
  end
  :redone
end
p redef_target(10)
class Coll
  def each = @a.reverse_each { |x| yield x }
end
p c.map { |x| x }, c.first
class Array
  alias_method :__each, :each
  def each
    i = size
    yield self[i -= 1] while i > 0
    self
  end
end
o = []
[1, 2, 3].each { |x| o << x }
p o
class Array
  alias_method :each, :__each
end
o = []
[1, 2, 3].each { |x| o << x }
p o
def add_in_block(n) = (s = 0; each_to(n) { |i| s = s + 1 }; s)
40.times { add_in_block(3) }
class Integer
  alias_method :__plus, :+
  def +(o) = __plus(o).__plus(1000)
end
r = add_in_block(2)
class Integer
  alias_method :+, :__plus
end
p r, add_in_block(2)

# 14. one `yield` site and many blocks: of other functions, lambdas, with other `self`s, in turn
def site(x) = yield(x)
blocks = [proc { |x| x + 1 }, proc { |x| x * 2 }, lambda { |x| -x }, :succ.to_proc, proc { |x, y| [x, y] }, proc { |*x| x }, method(:double).to_proc, proc { 0 }]
p (0...40).map { |i| site(i, &blocks[i % blocks.size]) }
p (0...40).map { |i| site(i) { |x| x } }.sum, (0...40).map { |i| site(i) { |x| x + i } }.sum
def site2(x)
  a = yield x
  b = yield a
  [a, b]
end
p (1..40).map { |i| i.odd? ? site2(i) { |x| x + 1 } : site2(i) { |x| x * 2 } }.last(2)
# the same block function made in frames of several receivers
class Holder
  def initialize(n) = @n = n
  def n = @n
  def get(x) = site(x) { |y| y + n }
end
class Negated < Holder
  def n = -@n
end
hs = [Holder.new(1), Holder.new(10), Class.new(Holder).new(100), Holder.new(1000)]
p (0...40).map { |i| hs[i % 4].get(i) }.sum
hn = [Holder.new(1), Negated.new(10), Holder.new(100), Negated.new(1000), 5.0]
def hn.[](i) = i == 39 ? super(4) : super(i % 4)
p (0...40).map { |i| (hn[i].get(i) rescue :no_method) }
def hs.[](i) = super(3 - i)
hs[0].define_singleton_method(:n) { -5 }
p (0...8).map { |i| hs[i % 4].get(i) }

# 15. deep: a block that yields to its method's block, recursion through blocks, the stack's end
def deep(n, &b) = n == 0 ? yield(0) : deep(n - 1) { |x| b.call(x + 1) }
p deep(50) { |x| x }, deep(80) { |x| x * 2 }
def rec_yield(n) = n == 0 ? 0 : each_to(1) { |_| return 1 + rec_yield(n - 1) }
p rec_yield(200)
def forever(&b) = yield1(1) { |x| forever(&b) }
begin
  forever { }
rescue SystemStackError => e
  p e.class
end
def many_regs(a, b, c, d, e, f, g, h, i, j, k, l, m, n, o) = yield(a, o) + yield(b, n)
p many_regs(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15) { |x, y| x * y }
p yield2(1, 2) { |a, b| c = a; d = b; e = c + d; f = e * 2; g = f + 1; h = g + a; i = h + b; j = i + c; k = j + d; l = k + e; m = l + f; n = m + g; o = n + h; q = o + i; r = q + j; s = r + k; s }

# 16. the collector while blocks run; values kept across a `yield`
def gc_each(n)
  i = 0
  out = []
  while i < n
    s = "v#{i}"
    out << [s, yield(s)]
    i += 1
  end
  out
end
r = gc_each(40) { |s| GC.start if s.end_with?("7"); [s * 2, Object.new.class] }
p r.size, r[7], r[39], r.all? { |a, (b, c)| b == a * 2 && c == Object }
strs = []
each_to(60) { |i| strs << ("x" * (i % 7)) + i.to_s; GC.start if i % 25 == 0 }
p strs.size, strs[0], strs[-1], strs.map(&:size).sum

# 17. the block's other registers start nil whatever was there, and whatever the `yield` gives
def junk(a, b, c, d, e, f, g) = [a, b, c, d, e, f, g].size
def y_nil(x) = (junk(x, :b, :c, :d, :e, :f, :g); yield(x))
p (1..40).map { |i| y_nil(i) { |a| u1 = 1 if a > 100; u2 = 2 if a > 100; [u1, u2] } }.uniq
def y_extra(x, y) = (junk(x, :b, :c, :d, :e, :f, :g); yield(x, y, :third))
p (1..40).map { |i| y_extra(i, :extra) { |a| u1 = 1 if a > 100; u2 = 2 if a > 100; u3 = 3 if a > 100; [a, u1, u2, u3] } }.last
p (1..40).map { |i| y_extra(i, :extra) { u1 = 1 if i > 100; u2 = 2 if i > 100; [u1, u2] } }.uniq

# 18. a method that was given a block, then called natively without one at the same depth
def yo(x)
  yield x
rescue LocalJumpError
  -1
end
def via(x) = yo(x) { |y| y * 2 }
def pc(x) = x + yo(x)
def both(x) = via(x) + pc(x)
p (1..40).map { |i| both(i) }
def both2(x) = [via(x), pc(x), yo(x) { |y| y + 1 }, pc(x)]
p (1..40).map { |i| both2(i) }.last

# 19. one function as a proc and as a lambda at one site (`return` tells them apart)
def mk_ret(kind) = send(kind) { |a| return a * 2 }
def site_r(x)
  yield(x)
rescue LocalJumpError
  :lje
end
pr = mk_ret(:proc)
la = mk_ret(:lambda)
p la.lambda?, pr.lambda?
p (1..40).map { |i| site_r(i, &(i > 20 ? la : pr)) }
def site_q(x)
  yield(x)
rescue LocalJumpError
  :lje
end
p (1..40).map { |i| site_q(i, &(i > 20 ? pr : la)) }
def site_s(x)
  yield(x)
rescue LocalJumpError
  :lje
end
p (1..60).map { |i| i <= 20 ? site_s(i) { |v| v } : site_s(i, &(i.odd? ? la : pr)) }

# 20. a block made in frames of a class and of its subclass: the body does not assume `self`'s class
class Ha
  def initialize(n) = @n = n
  def n = @n
  def each1(x) = yield(x)
  def get(x) = each1(x) { |v| v + n }
end
class Hb < Ha
  def n = -@n
end
a = Ha.new(1)
b = Hb.new(1)
p (0...40).map { |i| a.get(i) }.sum
p (0...40).map { |i| b.get(i) }.sum
p (0...40).map { |i| (i.odd? ? a : b).get(i) }

# 21. too deep through blocks
def dive(n) = yield(n)
def deep_y(n) = dive(n) { |m| deep_y(m + 1) }
def too_deep
  deep_y(0)
rescue SystemStackError => e
  e.class
end
p too_deep, too_deep
def dive2(n) = yield(n)
def deep_z(n, lim) = n >= lim ? n : dive2(n) { |m| dive2(m) { |k| deep_z(k + 1, lim) } }
p deep_z(0, 50), deep_z(0, 500)
def too_deep_z
  deep_z(0, 1_000_000)
rescue SystemStackError => e
  e.class
end
p too_deep_z, too_deep_z
