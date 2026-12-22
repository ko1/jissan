# The ops of `run`'s loop and the `attr_*` sends that machine code does through helpers of
# their own, and frames that Rust code runs in their bodies (docs/jit.md 5.9).  Each case runs
# often enough to be compiled with its caches filled when the threshold is above 1.

# 1. instance variables: several shapes under one reader / writer, shapes that change
class IvA
  def initialize(a, b)
    @a = a
    @b = b
  end
  def sum = @a + @b
  def a = @a
  def set_a(x) = (@a = x)
  def bump = (@a = @a + 1)
end
class IvB < IvA
  def initialize(a, b)
    @b = b
    @a = a
  end
end
class IvC < IvA
  def initialize(a, b)
    @z = 0
    super
  end
end
objs = [IvA.new(1, 2), IvB.new(3, 4), IvC.new(5, 6)]
p 60.times.map { |i| objs[i % 3].sum }.sum
p 60.times.map { |i| o = objs[i % 3]; o.set_a(i); o.bump; o.a }.last(3)
o = IvA.new(1, 2)
40.times { o.sum }
o.instance_variable_set(:@c, 9)
p o.sum, o.bump, o.a
o.remove_instance_variable(:@a)
p((o.sum rescue $!.class), o.a, o.instance_variables)
f = IvA.new(1, 2).freeze
p((f.set_a(3) rescue $!.class), (f.bump rescue $!.class), f.sum)
class IvU
  def get = @nope
  def get2 = [@x, @y]
  def setx(v) = (@x = v)
end
u = IvU.new
p 40.times.map { u.get }.uniq, u.get2, u.setx(4), u.get2
class Integer
  def iv_get = @q
end
p 40.times.map { |i| i.iv_get }.uniq
class Integer
  remove_method :iv_get
end

# 2. attr_reader / attr_writer sends
class At
  attr_accessor :v, :w
  attr_reader :r
  def initialize(v)
    @v = v
    @w = v * 2
    @r = :r
  end
end
class At2 < At
  def initialize(v)
    @w = v
    @v = -v
    @r = :r2
  end
end
def at_get(o) = o.v
def at_set(o, x) = (o.v = x)
def at_w(o) = o.w
def at_r(o) = o.r
as = [At.new(1), At2.new(2), At.new(3)]
p 60.times.map { |i| at_get(as[i % 3]) + at_w(as[i % 3]) }.sum
p 60.times.map { |i| at_set(as[i % 3], i) }.last(3), as.map(&:v)
AtS = Struct.new(:v, :w)
p at_get(AtS.new(7, 8)), at_w(AtS.new(7, 8)), at_set(AtS.new(1, 2), 5)
p((at_get(nil) rescue $!.class), (at_get(5) rescue $!.class))
class At
  def v = @v.to_s + "!"
end
p at_get(as[0]), at_get(as[1])
class At
  attr_reader :v
end
p at_get(as[0])
class At2
  def v = :at2
end
p at_get(as[0]), at_get(as[1]), 40.times.map { |i| at_get(as[i % 3]) }.uniq
class At2
  remove_method :v
end
p at_get(as[1])
module AtPre
  def v = [:pre, super]
  def v=(x)
    super(x * 10)
  end
end
At.prepend(AtPre)
p at_get(as[0]), at_set(as[0], 4), as[0].v
class At
  private :w
end
p((at_w(as[0]) rescue $!.class), 3.times.map { (at_w(as[2]) rescue :private) })
class At
  public :w
end
p at_w(as[0])
class At
  undef_method :r
end
p((at_r(as[0]) rescue $!.class))
class At
  def method_missing(n, *a) = n == :r ? [:mm, a] : super
  def respond_to_missing?(n, p = false) = n == :r || super
end
p at_r(as[0]), as[0].respond_to?(:r), (as[0].zz rescue $!.class)
fz = At.new(1).freeze
p((at_set(fz, 2) rescue $!.class), at_get(fz))
sg = At.new(8)
def sg.w = :single
p at_w(sg), at_w(as[2])

# 3. locals of blocks and their environments
def lv_count(n)
  a = 0
  b = 1
  n.times { |i| a += i; b = a + b if i.odd? }
  [1, 2, 3].each { |x| [x].each { |y| a += x * y } }
  [a, b]
end
p 40.times.map { |i| lv_count(i % 5) }.last(3)
def lv_proc
  x = 0
  [proc { x += 1 }, proc { x }, binding]
end
inc, get, bn = lv_proc
40.times { inc.call }
p get.call, bn.local_variable_get(:x), bn.eval("x + 1")
bn.local_variable_set(:x, 100)
p inc.call, eval("x * 2", bn)

# 4. `[]`, `size`, `length`: other receivers, redefinition after the body is made
def ar_get(a, i) = a[i]
def ar_size(a) = a.size
def ar_len(a) = a.length
p 40.times.map { |i| ar_get([i, i + 1], i % 3) }.last(4), ar_get({ 1 => :h }, 1), ar_get("str", 1), ar_get(5, 0), ar_get(2**70, 70), (ar_get(nil, 0) rescue $!.class)
p 40.times.map { |i| ar_size([0] * (i % 4)) + ar_len([0] * (i % 3)) }.last(4), ar_size("abc"), ar_len({ a: 1 }), (ar_size(nil) rescue $!.class)
class Array
  alias_method :__aref, :[]
  alias_method :__size, :size
  alias_method :__length, :length
  def [](i) = __aref(i).to_s
  def size = __size + 100
  def length = 77
end
r = [ar_get([1, 2], 0), ar_size([1]), ar_len([1])]
class Array
  alias_method :[], :__aref
  alias_method :size, :__size
  alias_method :length, :__length
  remove_method :__aref, :__size, :__length
end
p r, ar_get([1, 2], 0), ar_size([1]), ar_len([1, 2])
class ArSub < Array
  def [](i) = [:sub, super]
  def size = -1
end
p ar_get(ArSub.new([4, 5]), 1), ar_size(ArSub.new([1])), ar_get([4, 5], -1), ar_get([4, 5], 9)

# 5. blocks: `break`, `next`, `return`, `ensure` out of frames that builtins and `yield` call
def bk_each(a) = a.each { |x| return x * 10 if x > 2 }
def bk_break(a) = a.each { |x| break x * 100 if x > 1 }
def bk_next(a) = a.map { |x| next -x if x.odd?; x }
def bk_yield(n)
  i = 0
  while i < n
    yield i
    i += 1
  end
  :done
end
def bk_ens(log)
  [1, 2, 3].each do |x|
    begin
      return x if x == 2
    ensure
      log << x
    end
  end
  :none
end
def bk_nested(a)
  a.each { |x| a.each { |y| return [x, y] if x + y == 5 } }
  nil
end
def bk_brk_nested(a) = a.map { |x| a.each { |y| break y * x if y == 2 } }
40.times do |i|
  log = []
  r = [bk_each([1, 2, 3, 4]), bk_break([1, 2, 3]), bk_next([1, 2, 3]), bk_yield(3) { |j| log << j }, bk_ens(log), bk_nested([1, 2, 3, 4]), bk_brk_nested([1, 2])]
  r << (bk_yield(5) { |j| break j * 7 if j == 3 }) << [1, 2, 3].each_with_index.map { |x, k| x * k } << log
  p r if i == 0 || i == 39
end

# 6. exceptions through such frames: `rescue`, `retry`, `ensure`, the backtrace; `throw`
def ex_raise(x) = x.zero? ? raise(ArgumentError, "zero") : x
def ex_each(a) = a.map { |x| ex_raise(x) }
def ex_rescue(a)
  depth = caller.size
  ex_each(a)
rescue ArgumentError => e
  [e.message, e.backtrace.size - depth, e.backtrace[0][/:(\d+):in/, 1].to_i - __LINE__, e.backtrace[1][/in '(.*)'/, 1]]
end
def ex_retry(a)
  n = 0
  begin
    n += 1
    a.each { |x| ex_raise(x - n) }
    n
  rescue ArgumentError
    retry if n < 5
    :gave_up
  ensure
    $ex_log << n
  end
end
$ex_log = []
p 40.times.map { |i| [ex_rescue([1, i % 3, 2]), ex_retry([3, 1, 2]), ex_retry([1, 2, 3, 4, 5])] }.uniq, $ex_log.size, $ex_log.uniq
def tc_deep(a, t) = a.each { |x| [x].each { |y| throw t, y * 2 if y == 3 } }
p 40.times.map { |i| catch(:k) { tc_deep([1, 2, 3, 4], :k); :no } }.uniq, (tc_deep([3], :zz) rescue $!.class)

# 7. fibers
def fb_gen(n) = Fiber.new { n.times { |i| Fiber.yield i * i }; :end }
fb = 40.times.map { fb_gen(3) }
p fb.map { |f| [f.resume, f.resume] }.uniq, fb.map { |f| [f.resume, f.resume, f.alive?] }.uniq
en = [1, 2, 3].each
p en.next, en.next, en.next, (en.next rescue $!.class)
def fb_ext = [10, 20, 30].each_with_index.map { |x, i| x + i }
p 40.times.map { fb_ext }.uniq

# 8. collections while such frames run
def gc_blk(n) = n.times.map { |i| s = "s#{i}"; GC.start if i == 2; [s, i.to_s] }
class GcI
  attr_accessor :a
  def initialize = @a = "x" * 3
  def cat(o)
    @a = @a + o.a
    GC.start if @a.size == 12
    @a
  end
end
g = GcI.new
p 40.times.map { |i| gc_blk(4).last }.uniq, 6.times.map { g.cat(GcI.new).size }

# 9. `new`, `super`, `define_method`, `send`, Method, Proc, lambda, `instance_exec`
class Nw
  attr_reader :a
  def initialize(a, b = 2, *r, k: 1, &blk) = @a = [a, b, r, k, blk&.call]
end
class Nw2 < Nw
  def initialize(a) = super(a, 3, 4, k: 5) { :blk }
end
p 40.times.map { |i| [Nw.new(i % 2).a, Nw2.new(1).a] }.uniq
class Dm
  define_method(:dm) { |x = 1, &b| [x, self.class, b ? b.call : nil] }
  def call_dm = dm(2) { 3 }
end
p 40.times.map { Dm.new.call_dm }.uniq, Dm.new.dm, Dm.new.method(:dm).call(5), Dm.new.send(:dm, 6), Dm.new.public_send(:call_dm)
lm = lambda { |x| return x * 2; 0 }
pr = proc { |x, y| [x, y] }
def pr_ret = [1, 2].each { |x| proc { return x }.call }
p 40.times.map { |i| [lm.call(i % 2), lm.(3), pr.call(1), pr.call([4, 5]), pr.(6, 7, 8), pr_ret] }.uniq
p 40.times.map { |i| 5.instance_exec(i % 2) { |y| self + y } }.uniq, (lm.call rescue $!.class)

# 10. iterators and block parameters
def it_all(a)
  h = a.each_with_index.to_h
  [a.sort_by { |x| -x }, a.inject { |s, x| s + x }, a.each_with_object([]) { |x, acc| acc << x * 2 }, h.map { |k, v| k * v }, a.each_slice(2).map { |x, y| [y, x] }, a.zip(a).map { |(x, y)| x + y }, a.select(&:even?), a.map(&:to_s)]
end
p 40.times.map { it_all([3, 1, 2]) }.uniq

# 11. attr_* redefined while the site's cache holds it (one class at the site)
class Mono; attr_accessor :v; def initialize; @v = 1; end; end
def mono_rd(o) = o.v
def mono_wr(o, x) = (o.v = x)
mono = Mono.new
p 100.times.sum { mono_wr(mono, 1); mono_rd(mono) }
class Mono; def v = 42; def v=(x); @w = x; end; end
p mono_rd(mono), mono_wr(mono, 5), mono.instance_variable_get(:@w), mono.instance_variable_get(:@v)
class Mono; attr_accessor :v; end
p mono_rd(mono), mono_wr(mono, 6), mono_rd(mono)
class Mono; private :v; end
p((mono_rd(mono) rescue $!.class), mono_wr(mono, 7))
class Mono; undef_method :v=; def method_missing(n, *a) = [:mm, n, a]; end
p mono_rd(mono), mono_wr(mono, 8)
