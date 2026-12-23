# `send` / `__send__` of a Symbol from machine code: the method's body is called at once
# (docs/jit.md 5.13).  Each case runs often enough to be compiled at every threshold.

def lines(e) = e.backtrace.first(3).map { |l| l[/:(\d+):in/, 1].to_i }

# 1. the Symbol changes at the site; a splat; private and protected methods
class C
  D = [[:a, 1], [:b, 2, 3], [:c], [:d, 4]]
  def a(x) = x
  def b(x, y) = x + y
  def c = :c
  def run(i) = send(*D[i % 4])
  def run1(m, x) = send(m, x)
  def run0(m) = __send__(m)
  def pub(m, x) = public_send(m, x)
  def self_send(m, x) = self.send(m, x)
  private def d(x) = -x
  protected def e(x) = x * 2
end
c = C.new
p (0...60).map { |i| c.run(i) }.last(4)
p (0...60).map { |i| c.run1(i.odd? ? :a : :d, i) }.last(2), (0...40).map { |i| c.run1(:e, i) }.last, (0...40).map { |i| c.self_send(:d, i) }.last
p (0...40).map { c.run0(:c) }.last

# 2. public_send: a private or protected method is a NoMethodError
p (0...40).map { |i| c.pub(:a, i) }.last
[:d, :e, :nope].each do |m|
  c.pub(m, 1)
rescue NoMethodError => e
  p e.message
end

# 3. no such method: the message; method_missing, respond_to_missing?
3.times do
  c.run1(:nope, 1)
rescue NoMethodError => e
  p [e.message, e.name, e.receiver.equal?(c)]
end
class C
  def method_missing(m, *a) = m.to_s.start_with?("mm") ? [m, a] : super
  def respond_to_missing?(m, priv = false) = m.to_s.start_with?("mm") || super
end
p (0...40).map { |i| c.run1(i % 2 == 0 ? :mm1 : :a, i) }.last(2), c.respond_to?(:mm2)
begin
  c.run1(:zz, 1)
rescue NoMethodError => e
  p e.message
end

# 4. a String for the name, what is no name, the wrong number of arguments
p (0...40).map { |i| c.run1(i % 2 == 0 ? "a" : :a, i) }.last(2)
[[1, 2], [nil, 2], [:a], [:c, 1]].each do |args|
  p c.send(*args)
rescue TypeError, ArgumentError => e
  p [e.class, e.message]
end
def wrong(c, m) = c.run0(m)
3.times do
  wrong(c, :a)
rescue ArgumentError => e
  # (the callee's own line is CRuby's first entry and not garuby's: not looked at here)
  p [e.message, lines(e) & [14, 57]]
end

# 5. the method is redefined after the body is made; prepend
p (0...40).map { |i| c.run1(:a, i) }.last
class C
  def a(x) = [:new, x]
end
p c.run1(:a, 1), (0...40).map { |i| c.run1(:a, i) }.last
module Pre
  def a(x) = [:pre, super]
end
C.prepend(Pre)
p c.run1(:a, 2), (0...40).map { |i| c.run1(:a, i) }.last

# 6. the receiver's class changes at the site: a subclass, a singleton class
class D2 < C
  def a(x) = [:d2, x]
end
d = D2.new
o = C.new
def o.a(x) = [:single, x]
p (0...60).map { |i| [c, d, o][i % 3].run1(:a, i) }.last(3)

# 7. send itself is redefined; BasicObject#__send__
class E
  def a(x) = x
  def go(m, x) = send(m, x)
  def go2(m, x) = __send__(m, x)
end
e = E.new
p (0...40).map { |i| e.go(:a, i) }.last
class E
  def send(m, x) = [:my_send, m, x]
end
p e.go(:a, 1), e.go2(:a, 1), (0...40).map { |i| e.go(:a, i) }.last
class E
  remove_method :send
end
p e.go(:a, 1)
class BO < BasicObject
  def a(x) = x
  def go(m, x) = __send__(m, x)
end
bo = BO.new
p (0...40).map { |i| bo.go(:a, i) }.last

# 8. with a block, keywords, optional and rest parameters
class F
  def blk(x) = yield(x)
  def kw(x, k: 1) = x + k
  def opt(x, y = 10) = x + y
  def rest(*r) = r
  def go_b(m, x) = send(m, x) { |v| v * 2 }
  def go_k(m, x) = send(m, x, k: 5)
  def go(m, *a) = send(m, *a)
  def go1(m, x) = send(m, x)
end
f = F.new
p (0...40).map { |i| [f.go_b(:blk, i), f.go_k(:kw, i), f.go(:opt, i), f.go(:rest, i, 1), f.go1(:opt, i), f.go1(:rest, i)] }.last

# 9. attr_*, builtins, operators
class G
  attr_accessor :v
  def go1(m, x) = send(m, x)
  def go0(m) = send(m)
end
g = G.new
p (0...40).map { |i| g.go1(:v=, i); [g.go0(:v), g.go0(:class), g.go1(:is_a?, G), g.go0(:frozen?)] }.last
def isend(x, m, y) = x.send(m, y)
p (0...40).map { |i| [isend(i, :+, 1), isend(i, :<, 20), isend("a", :*, 2), isend([1], :<<, i).size, isend(1.5, :+, i), isend(:s, :==, :s), isend(nil, :==, nil)] }.last

# 10. an exception in the method: the backtrace's lines; GC in the method; recursion; too deep
class H
  def bad(x) = raise("bad #{x}")
  def gc(x) = (GC.start if x % 13 == 0; "g#{x}")
  def go(m, x) = send(m, x)
  def deep(m, n) = n == 0 ? 0 : 1 + send(m, m, n - 1)
  def loop_(m) = send(m, m)
end
h = H.new
3.times do
  h.go(:bad, 1)
rescue => e
  p [e.message, lines(e)]
end
p (0...40).map { |i| h.go(:gc, i) }.last, h.deep(:deep, 200)
begin
  h.loop_(:loop_)
rescue SystemStackError => e
  p e.class
end
p h.go(:gc, 1)

# 11. the method becomes private, is undefined, becomes a define_method one
class H
  private :gc
end
p h.go(:gc, 2)
class H
  undef_method :gc
end
begin
  h.go(:gc, 3)
rescue NoMethodError => e
  p e.message
end
class H
  define_method(:gc) { |x| [:bm, x] }
end
p h.go(:gc, 4), (0...40).map { |i| h.go(:gc, i) }.last

# 12. instance variables through send; a splat of an Array made each time; an empty one
class I
  def set(x) = @x = x
  def get = @x
  def go(m, *a) = send(*[m, *a])
  def go2(a) = send(*a)
end
i = I.new
p (0...40).map { |k| i.go2([:set, k]); i.go2([:get]) }.last, (0...40).map { |k| i.go(:set, k.to_f) }.last
[[], ["get", 1], [:set]].each do |a|
  i.go2(a)
rescue ArgumentError => e
  p e.message
end

# 13. one site, receivers of several classes: one has its own send; one function for selfs
# of several classes; a `return` from a block in the method; too deep in a Fiber
class S1
  def a(x) = [:s1, x]
  def tagged(x) = [tag, x, helper(x)]
  def tag = :s1
  def helper(x) = x + 1
  def ret(x) = ([x].each { |y| return y + 1 }; :no)
  def lam(x) = ->(y) { return y * 2 }.call(x) + 1
  def rec(m) = send(m, m)
end
class S2 < S1
  def send(m, x) = [:own_send, m, x]
  def tag = :s2
end
class S3 < S1
  def tag = :s3
  def helper(x) = x - 1
end
def gsend(o, m, x) = o.send(m, x)
def gsend2(o, m, x) = o.__send__(m, x)
# (S1 before the calls that reach thresholds 3 and 30: the site's cache holds the builtin
# `send` when the body is made, and the next receiver is the one with its own)
os = [S2.new, S1.new, S3.new]
p (0...90).map { |k| gsend(os[k % 3], :a, k) }.last(3), (0...90).map { |k| gsend(os[k % 3], :tagged, k) }.last(3)
p (0...90).map { |k| gsend2(os[k % 3], :tagged, k) }.last(3), (0...60).map { |k| gsend2(os[k % 3], :ret, k) }.last(3), (0...60).map { |k| gsend2(os[k % 3], :lam, k) }.last(3)
# a body of `tagged` made for S1's self, then called by `__send__` for S3's only; a `return`
# (`tagged2`: no self of another class before)
class S1
  def tagged2(x) = [tag, x, helper(x)]
end
s1, s3 = S1.new, S3.new
p (0...60).map { |k| s1.tagged2(k) }.last
def gsend3(o, m, x) = o.__send__(m, x)
# (the site's body is made with S3's receiver before `tagged2` sees one)
p (0...60).map { |k| gsend3(s3, :helper, k) }.last
p (0...60).map { |k| gsend3(s3, :tagged2, k) }.map { |t, x, h| [t, h - x] }.tally
p (0...60).map { |k| gsend3(s3, :ret, k) }.last(2), (0...60).map { |k| gsend3(s3, :lam, k) }.last(2)
def blk_ret(o, k) = o.__send__(:each_ret, k)
class S1
  def each_ret(k) = ((1..3).each { |y| return [y, k] if y == 2 }; :no)
end
p (0...60).map { |k| blk_ret(s3, k) }.last(2)
fb = Fiber.new do
  os[1].rec(:rec)
rescue SystemStackError => e
  e.class
end
p fb.resume, gsend(os[1], :a, 1)

# 14. GC in the method called by send: the receiver, the arguments (objects, a splat's Array
# made each time) and what the caller reads after the call
class GcSend
  def initialize = @name = "gs"
  def cat(a, b) = (GC.start if b.size % 7 == 0; t = "#{@name}:#{a}"; GC.start if b.size % 5 == 0; [t, b, a.size])
  def go(m, i) = (s = "s#{i}"; r = send(m, s, "b" * (i % 9)); [r, s])
  def sp(m, i) = (args = [m, "p#{i}", [i]]; r = send(*args); [r, args.size, args[1]])
end
gs = GcSend.new
p (0...45).map { |i| gs.go(:cat, i) }.last(2), (0...45).map { |i| gs.sp(:cat, i) }.last(2)
