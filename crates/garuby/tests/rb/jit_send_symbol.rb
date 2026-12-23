# `send` / `__send__` of a Symbol from machine code: the method's body is called at once
# (docs/jit.md 5.13, 5.16).  Each case runs often enough to be compiled at every threshold.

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

# 15. the cache by class and Symbol (docs/jit.md 5.16): one method sent with different numbers
# of arguments; a method redefined, removed, undefined, made a builtin's alias between hits;
# locals of the method that start nil after sends that left more arguments in the registers
class K15
  def n0 = :n0
  def n1(a) = [a]
  def n3(a, b, c) = [a, b, c]
  def loc(a)
    x = nil
    y = nil
    [a, x, y]
  end
  def big(a)
    l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil
    [a, l1, l2, l3, l4, l5, l6, l7, l8, l9]
  end
  def go(*a) = send(*a)
  def go1(m, x) = send(m, x)
  def go3(m, x, y, z) = __send__(m, x, y, z)
  def go0(m) = send(m)
end
k = K15.new
r = []
60.times do |i|
  r << k.go(:n3, i, 2, 3) << k.go(:loc, i) << k.go(:big, i) << k.go3(:n3, 7, 8, i) << k.go1(:loc, i) << k.go1(:big, i) << k.go0(:n0)
  [[:n1], [:n1, 1, 2], [:n3, 1], [:n0, 1], [:loc]].each do |a|
    k.go(*a)
  rescue ArgumentError => e
    r << e.message if i % 20 == 0
  end
  begin
    k.go1(:n3, i)
  rescue ArgumentError => e
    r << e.message if i % 20 == 0
  end
end
p r.size, r.last(16)
r = []
90.times do |i|
  r << (k.go1(:n1, i) rescue $!.class)
  r << (k.go(:n1, i) rescue $!.class)
  case i
  when 35 then K15.class_eval { def n1(a) = [:redef, a] }
  when 45 then K15.class_eval { def n1(a, b = 2) = [:opt, a, b] }
  when 55 then K15.class_eval { remove_method :n1 }
  when 60 then K15.class_eval { def method_missing(m, *a) = [:mm, m, a] }
  when 65 then K15.class_eval { def n1(a) = [:again, a] }
  when 70 then K15.class_eval { undef_method :n1 }
  when 75 then K15.class_eval { alias_method :n1, :loc }
  when 80 then K15.class_eval { alias_method :n1, :itself; def n1(a) = a.to_s }
  when 85 then K15.class_eval { private :n1 }
  end
end
p r.each_slice(10).map(&:last)

# 16. receivers that are not heap objects; two classes with a method of one name at one site;
# a subclass that overrides; a singleton method; send of send, new, initialize, []=
class Integer; def twice15(a) = self * 2 + a; end
class Symbol; def sym15(a) = [self, a]; end
class NilClass; def nil15(a) = [:nil, a]; end
class A16; def v(a) = [:a, a]; def initialize(*) = @i = 0; def init2(x) = send(:initialize, x); def []=(i, x); (@s ||= [])[i] = x; end; attr_reader :s; end
class B16 < A16; def v(a) = [:b, a]; end
class C16; def v(a) = [:c, a]; end
def snd(o, m, x) = o.send(m, x)
def snd3(o, m, x, y) = o.__send__(m, x, y)
os = [A16.new, B16.new, C16.new, A16.new]
def (os[3]).v(a) = [:single, a]
r = []
60.times do |i|
  r << snd(i, :twice15, 1) << snd(:s, :sym15, i) << snd(nil, :nil15, i) << snd(os[i % 4], :v, i)
  r << snd3(os[0], :send, :v, i) << snd3(os[1], :__send__, :v, i) << snd(A16, :new, i).class << snd(os[0], :init2, i).class
  snd3(os[i % 2], :[]=, i % 3, i)
end
p r.last(16), os[0].s, os[1].s
class Integer; def twice15(a) = self * 3 + a; end
p (0...40).map { |i| snd(i, :twice15, 1) }.last(2)

# 17. an exception, a `return` from a block and `throw` through the method; recursion through
# send to the frame limit; the backtrace
class R17
  def boom(a) = a.odd? ? raise(ArgumentError, "odd #{a}") : a
  def blk(a) = ([1, 2, 3].each { |x| return x * a if x == 2 }; 0)
  def thr(a) = throw(:t17, a)
  def deep(n) = send(:deep, n + 1)
  def fact(n) = n < 2 ? 1 : n * send(:fact, n - 1)
  def go(m, a) = send(m, a)
end
o = R17.new
r = []
60.times do |i|
  r << (o.go(:boom, i) rescue [$!.message, lines($!)])
  r << o.go(:blk, i) << catch(:t17) { o.go(:thr, i) } << o.go(:fact, 10 + i % 3)
end
p r.last(8)
2.times do
  o.go(:deep, 0)
rescue SystemStackError => e
  p e.class
end
p Fiber.new { begin; o.go(:deep, 0); rescue SystemStackError => e; e.class; end }.resume, o.go(:fact, 5)

# 18. a send in `begin` / `rescue`: what only the handler reads; `ensure`; `retry`
class T18
  def boom(a) = a > 2 ? raise("b#{a}") : a
  def f(a, m)
    x = a + 100
    y = [a]
    begin
      send(m, a)
    rescue => e
      return [x, y, e.message]
    end
    0
  end
  def g(a, m)
    n = 0
    begin
      n += 1
      send(m, a - n)
    rescue
      retry if n < 9
    ensure
      n += 100
    end
  end
  def h(*a)
    s = "s"
    begin
      send(*a)
    rescue => e
      s + e.message
    end
  end
end
t = T18.new
p (0...50).map { |i| t.f(i % 5, :boom) }.last(5), (0...50).map { |i| t.g(i % 9, :boom) }.last(5), (0...50).map { |i| t.h(:boom, i % 5) }.last(5)

# 19. the name is no Symbol at a site made for Symbols; a method that is no simple function
# (optional and rest parameters, a block parameter, attr_*, define_method, a builtin, an
# alias of a builtin); many Symbols at one site (more than the cache's entries hold apart)
class K19
  attr_accessor :at
  def opt(a, b = 2) = [a, b]
  def rest(*a) = a
  def blk(a, &b) = [a, b]
  define_method(:dm) { |a| [:dm, a] }
  alias_method :al, :itself
  def plain(a) = [:plain, a]
  300.times { |i| class_eval("def m#{i}(a) = a + #{i}") }
  def go(m, a) = send(m, a)
  def go0(m) = send(m)
  def all(n) = (s = 0; i = 0; (s += send(:"m#{i}", i); i += 1) while i < n; s)
end
k = K19.new
r = []
40.times do |i|
  [:plain, "plain", :opt, :rest, :blk, :dm, :at=, :instance_variable_get, :plain].each do |m|
    r << (k.go(m, m == :instance_variable_get ? :@at : i) rescue $!.class)
  end
  r << k.go0(:at) << k.go0(:al).class << (k.go(nil, 1) rescue $!.message) << (k.go(1, 1) rescue $!.message)
end
p r.last(13), (0...4).map { k.all(300) }

# 20. a name that is an Integer whose bits are those of the Symbol sent before it
r = []
40.times { k.go(:plain, 1) }
(0...400_000).each do |i|
  k.go(i, 1)
  r << i
rescue TypeError
  nil
end
p r.size, r.first(3)

# 21. singleton classes that die and whose ids are used again, each with its own method
def single(i)
  o = Object.new
  case i % 3
  when 0 then def o.sg(a) = [:sg0, a]
  when 1 then def o.sg(a) = [:sg1, a, a]
  else def o.sg(a) = [:sg2, tag21(a)]; def o.tag21(a) = a + 1
  end
  o
end
def sgo(o, m, x) = o.send(m, x)
r = Hash.new(0)
600.times do |i|
  x = sgo(single(i), :sg, i)
  y = [[:sg0, i], [:sg1, i, i], [:sg2, i + 1]][i % 3]
  r[x == y] += 1
  GC.start if i % 100 == 99
end
p r

# 22. `send` becomes another builtin (`public_send` by an alias), or a method of two
# registers, after the site's body was made with the builtin `send`
class A22
  def go(m, x) = send(m, x)
  def go0(m) = send(m)
  def pub(x) = [:pub, x]
  def zero = 0
  private def priv(x) = [:priv, x]
end
class B22 < A22; end
class C22 < A22; end
a = A22.new
p (0...60).map { |i| [a.go(:pub, i), a.go(:priv, i), a.go0(:zero)] }.last
class B22; alias_method :send, :public_send; end
class C22; def send(m) = m; end
b, c = B22.new, C22.new
p (0...60).map { |i| [b.go(:pub, i), (b.go(:priv, i) rescue $!.class), c.go0(:zero)] }.last
class A22; alias_method :send, :public_send; end
p (0...60).map { |i| [a.go(:pub, i), (a.go(:priv, i) rescue $!.class)] }.last
class A22; def send(m) = [:mine, m]; end
p (0...60).map { a.go0(:zero) }.last, (a.go(:pub, 1) rescue $!.message)
# (the other site has found the method by the class and the Symbol since `send` was defined)
class D22
  def go(m, x) = send(m, x)
  def go2(m, x) = __send__(m, x)
  def f(x) = [:f, x]
end
d = D22.new
p (0...60).map { |i| [d.go(:f, i), d.go2(:f, i)] }.last
class D22; def send(m, x) = [:mine, m, x]; end
p (0...3).map { |i| d.go2(:f, i) }, d.go(:f, 1), d.go(:f, 2)
# (one site that sees receivers with either, a few times each; an `attr_writer` whose
# argument is in register 2)
class E22
  def zero = 0
end
class F22 < E22
  attr_writer :w
  alias_method :send, :w=
end
def s22(o, m) = o.send(m)
e, f = E22.new, F22.new
p (0...400).map { |i| s22(i % 7 < 3 ? e : f, :zero) }.tally
p (0...400).map { |i| s22(i % 11 < 8 ? e : f, :zero) }.tally

# 23. more classes than the cache has entries, each with its own method of one name
cs = Array.new(600) { |i| Class.new { class_eval("def v(a) = a + #{i}") }.new }
def s23(o, m, x) = o.send(m, x)
40.times { |i| s23(cs[0], :v, i) }
p cs.each_with_index.count { |o, i| (0...4).all? { |x| s23(o, :v, x) == x + i } }
p cs.each_with_index.count { |o, i| (0...4).all? { |x| s23(o, :v, x) == x + i } }

# 24. a frame of more registers than machine code calls (its locals start nil after a method
# that left values there); more arguments in a splat than a small frame holds
class G24
  def huge(a)
    l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil
    [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact
  end
  def fill(a)
    l1 = a; l2 = a; l3 = a; l4 = a; l5 = a; l6 = a; l7 = a; l8 = a; l9 = a; l10 = a; l11 = a; l12 = a; l13 = a; l14 = a; l15 = a; l16 = a; l17 = a; l18 = a; l19 = a; l20 = a
    l1 + l2 + l3 + l4 + l5 + l6 + l7 + l8 + l9 + l10 + l11 + l12 + l13 + l14 + l15 + l16 + l17 + l18 + l19 + l20
  end
  def many(l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20) = [l1, l20]
  def go(m, x) = send(m, x)
  def sp(a) = send(*a)
end
g = G24.new
p (0...60).map { |i| [g.go(:fill, i), g.go(:huge, i), g.sp([:fill, i]), g.sp([:huge, i])] }.last
p (0...60).map { |i| g.sp([:many, *(i...i + 20)]) }.last, (0...3).map { |i| g.sp([:huge, *(0...14 + i)]) rescue $!.message }
# (a method the interpreter still runs, after one whose locals the interpreter wrote)
class G24
  def junk(a)
    l1 = a.to_s; l2 = a.to_s; l3 = a.to_s; l4 = a.to_s; l5 = a.to_s; l6 = a.to_s; l7 = a.to_s; l8 = a.to_s; l9 = a.to_s; l10 = a.to_s; l11 = a.to_s; l12 = a.to_s; l13 = a.to_s; l14 = a.to_s; l15 = a.to_s; l16 = a.to_s; l17 = a.to_s; l18 = a.to_s; l19 = a.to_s; l20 = a.to_s
    binding.local_variables.size + [l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].size
  end
  def h0(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
  def h1(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
  def h2(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
  def h3(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
  def h4(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
  def h5(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
  def h6(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
  def h7(a) = (l1 = nil; l2 = nil; l3 = nil; l4 = nil; l5 = nil; l6 = nil; l7 = nil; l8 = nil; l9 = nil; l10 = nil; l11 = nil; l12 = nil; l13 = nil; l14 = nil; l15 = nil; l16 = nil; l17 = nil; l18 = nil; l19 = nil; l20 = nil; [a, l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, l15, l16, l17, l18, l19, l20].compact)
end
40.times { |i| g.go(:fill, i) }
p (0...8).map { |i| [g.go(:junk, i), g.go(:"h#{i}", i), g.go(:junk, i), g.go(:"h#{i}", i)] }

# 25. what only the handler reads after the method raised: constants, computed values, objects,
# Floats, a parameter; in `rescue`, `ensure`, `retry`, `else`, nested
class X25
  def die(n) = n % 4 == 3 ? raise("d#{n}") : n
  def die2(n, x) = n % 4 == 3 ? raise("e#{x}") : [n, x]
  def imm(n, m); k = 11; s = :sym; t = true; z = nil; begin; send(m, n); rescue; return [k, s, t, z]; end; 0; end
  def one(n, m); k = 11; begin; send(m, n); rescue; return k; end; 0; end
  def one_s(n, a); k = 11; begin; __send__(*a, n); rescue; return k; end; 0; end
  def splat(n, a); k = 11; begin; send(*a); rescue; return k; end; 0; end
  def calc(n, m); k = n * 3 + 1; j = n - 100; begin; send(m, n); rescue; return [k, j]; end; 0; end
  def flo(n, m); f = n * 0.5; g = f + 1e300; begin; send(m, n); rescue; return [f, g]; end; 0; end
  def heap(n, m); s = "s#{n}"; a = [n, s]; begin; send(m, n); rescue => e; return [s, a, e.message]; end; 0; end
  def par(n, m, q); begin; send(m, n); rescue; return q; end; 0; end
  def arg(n, m, x); begin; send(m, n, x); rescue => e; return [x, e.message]; end; 0; end
  def els(n, m); k = 7; j = n + 1; begin; r = send(m, n); rescue; [:res, k, j]; else; [:els, r, k, j]; end; end
  def ens(n, m, o); k = 5; j = n * 2; begin; send(m, n); ensure; o << k << j; end; end
  def ret(n, m); k = 9; c = 0; begin; c += 1; send(m, n - c + 1); rescue; retry if c < 3 && k == 9; [k, c]; end; end
  def nest(n, m)
    k = 1; j = n + 10
    begin
      l = 2
      begin; send(m, n); rescue ArgumentError; return :no; ensure; k += l; end
    rescue => e
      return [k, j, l, e.message]
    end
    [k, j, l]
  end
  def loop25(n, m); t = 0; i = 0; while i < n; k = 3; j = i * 2; begin; send(m, i); rescue; t += k + j; end; i += 1; end; t; end
  def twice(n, m); k = 4; begin; send(m, n); k = 5; send(m, n + 1); rescue; return k; end; 0; end
end
x = X25.new
n = 240
p n.times.map { |i| x.one(i, :die) }.tally, n.times.map { |i| x.one_s(i, [:die]) }.tally, n.times.map { |i| x.splat(i, [:die, i]) }.tally
p n.times.map { |i| x.imm(i, :die) }.tally, n.times.map { |i| x.twice(i, :die) }.tally
p n.times.count { |i| x.calc(i, :die) == (i % 4 == 3 ? [i * 3 + 1, i - 100] : 0) }
p n.times.count { |i| x.flo(i, :die) == (i % 4 == 3 ? [i * 0.5, i * 0.5 + 1e300] : 0) }
p n.times.count { |i| x.heap(i, :die) == (i % 4 == 3 ? ["s#{i}", [i, "s#{i}"], "d#{i}"] : 0) }
p n.times.count { |i| x.par(i, :die, "q#{i}") == (i % 4 == 3 ? "q#{i}" : 0) }
p n.times.count { |i| x.arg(i, :die2, "q#{i}") == (i % 4 == 3 ? ["q#{i}", "eq#{i}"] : 0) }
p n.times.count { |i| x.els(i, :die) == (i % 4 == 3 ? [:res, 7, i + 1] : [:els, i, 7, i + 1]) }
o = []
n.times { |i| x.ens(i, :die, o) rescue o << $!.message }
p o.size, o.last(6), o.each_slice(9).count { |s| s[0] == 5 && s[2] == 5 }
p n.times.map { |i| x.ret(i, :die) }.tally.size, n.times.map { |i| x.ret(i, :die) }.last(6), n.times.map { |i| x.nest(i, :die) }.last(4)
p n.times.count { |i| x.nest(i, :die) == (i % 4 == 3 ? [3, i + 10, 2, "d#{i}"] : [3, i + 10, 2]) }
p x.loop25(400, :die), (0...40).map { |i| x.loop25(i, :die) }.sum
