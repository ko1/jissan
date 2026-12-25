# The body of a method is compiled when it is first called (docs/lazy-compile.md): what can be asked
# before that, and each way to come to it first.
def report(name) = puts("#{name}: #{yield.inspect}")
def error = yield
rescue_of = lambda do |&b|
  b.call
rescue Exception => e
  [e.class, e.message.lines.first.chomp]
end

class Shape
  def none; end
  def all(a, b = a * 2, *r, c, k:, o: b, **kw, &blk) = [a, b, r, c, k, o, kw, blk&.call]
  def dots(...) = all(...)
  def anon(*, **, &) = all(*, **, &)
  def nokey(**nil) = 1
  def split((a, b), c) = [a, b, c]
  def self.single(x) = x + 1
  def line = __LINE__
  def name_of = __method__
end

report("arity") { Shape.instance_methods(false).sort.map { |m| [m, Shape.instance_method(m).arity] } }
report("parameters") { Shape.instance_methods(false).sort.map { |m| Shape.instance_method(m).parameters } }
report("lines") { Shape.instance_methods(false).sort.map { |m| Shape.instance_method(m).source_location[1] } }
report("inspect") { Shape.instance_method(:all).inspect[/\(.*\)/][0, 40] }
s = Shape.new
report("wrong count") { [rescue_of.call { s.none(1) }, rescue_of.call { s.nokey(a: 1) }, rescue_of.call { Shape.single }] }
report("calls") { [s.none, s.all(1, 2, k: 3), s.dots(1, 9, 8, 7, k: 0, z: 1) { :blk }, s.anon(5, 6, k: 7), s.split([1, 2], 3), Shape.single(1), s.line, s.name_of] }

# First called by the core, by send, by method_missing, by a coercion, as initialize, as a block's to_proc.
class Ways
  include Comparable
  attr_reader :v
  def initialize(v = 0) = @v = v
  def <=>(o) = v <=> o.v
  def each = 3.times { |i| yield i + v }
  include Enumerable
  def to_s = "W#{v}"
  def to_str = to_s
  def to_proc = ->(x) { x * v }
  def coerce(n) = [Ways.new(n), self]
  def +(o) = Ways.new(v + o.v)
  def ==(o) = v == o.v
  def hash = v.hash
  def eql?(o) = self == o
  def method_missing(m, *a) = m == :gone ? [m, a] : super
  def respond_to_missing?(m, p) = m == :gone
  def [](i) = v + i
  def []=(i, x)
    @v = i + x
  end
  def -@ = Ways.new(-v)
  def !~(x) = :nomatch
  def call(x) = [:call, x]
  def ===(x) = x == v
  def deconstruct = [v, v]
  def deconstruct_keys(_) = { v: v }
end
w = Ways.new(2)
report("compare") { [w > Ways.new(1), [Ways.new(3), w].min.v, w.clamp(w, w).v] }
report("each") { [w.to_a, w.map { |x| x * 2 }, w.include?(3), w.sort_by { |x| -x }] }
report("strings") { ["#{w}", "a" + w, [w].join("-"), File.join("x", w)] }
report("procs") { [[1, 2].map(&w), %w[a b].map(&:upcase)] }
report("coerce") { (1 + w).v }
report("hash") { [{ w => 1 }[Ways.new(2)], [w, Ways.new(2)].uniq.size] }
report("missing") { [w.gone(1), w.respond_to?(:gone), rescue_of.call { w.not_there }[0]] }
report("index") { w[1] = 1; w[0] += 3; [w[0], (-w).v, w !~ 1, w.(7)] }
report("case") do
  x = case w.v
      when w then :eq
      end
  y = case w
      in [a, b] then [a, b]
      end
  z = case w
      in { v: } then v
      end
  [x, y, z]
end
report("send") { [w.send(:call, 1), w.public_send(:call, 2), w.__send__("call", 3), w.method(:call).unbind.bind(w).call(4), w.method(:call).to_proc.(5)] }

# A Method kept while the method is defined again, undefined, removed; an alias; a copy of the module.
module M
  def m = [:m1, x]
  def x = :x
  alias_method :am, :m
  def gone = :gone1
end
old = M.instance_method(:m)
Copy = M.dup
module M
  def m = [:m2, x]
  undef gone
end
class C1; include M; end
class C2; include Copy; end
report("redefined") { [C1.new.m, C1.new.am, old.bind(C1.new).call, C2.new.m, C2.new.am, C2.new.gone, rescue_of.call { C1.new.gone }[0]] }
class C3
  define_method(:dm, M.instance_method(:am))
  define_method(:x) { :x3 }
  define_singleton_method(:ds) { |a, b = a| [a, b] }
end
report("define_method") { [C3.new.dm, C3.ds(1), C3.instance_method(:dm).source_location[1]] }
report("alias label") { C1.instance_method(:am).name }

# super into and out of a method not called yet; a def in a def; a def in a block; a singleton; private.
class P
  def f(a, b = 2, k: 3) = [a, b, k]
  def self.inherited(c) = (super; (@kids ||= []) << c.name)
  def self.kids = @kids
  private def hidden = :hidden
  def shown = hidden
  protected def prot = :prot
  def ask(o) = o.prot
end
class Q < P
  def f(a, b = 5, k: 6)
    [super, super(a), super(a, k: 0), [1].map { super }]
  end
  def outer
    def inner(x = (def third = 3)) = [x, third]
    self.class.class_eval { def fourth = [1].each { |i| def fifth = 5 } }
    inner
  end
end
report("super") { Q.new.f(1) }
report("nested") { q = Q.new; [q.outer, q.fourth, q.fifth, q.third] }
report("visibility") { [Q.new.shown, rescue_of.call { Q.new.hidden }[0], Q.new.ask(Q.new), rescue_of.call { Q.new.prot }[0], P.kids] }
o = Object.new
def o.s(x) = [self.equal?(TOPLEVEL_BINDING.local_variable_get(:o)), x]
class << o
  def t = singleton_methods.sort
end
report("singleton") { [o.s(1), o.t] }

# binding, eval, constants, class variables, globals, `it`, numbered parameters, flip-flop, rescue, ensure, redo.
class Env
  LIMIT = 3
  @@count = 0
  def bind(a, b = a + 1)
    c = 10
    binding
  end
  def ev(src, z = 5) = eval(src)
  def consts = [LIMIT, self.class::LIMIT, Module.nesting]
  def count = @@count += 1
  def implicit = [[1, 2].map { it * 2 }, [[1, 2]].map { _1 + _2 }]
  def flip = (1..9).select { |i| true if (i == 3)..(i == 5) }
  def again
    n = 0
    r = [1, 2].map { |x| n += 1; redo if n == 1; [x, n] }
    r
  end
  def guarded(x)
    log = []
    begin
      raise ArgumentError, "no" if x
      log << 1
    rescue ArgumentError => e
      log << e.message
      return log
    else
      log << :else
    ensure
      log << :ensure
    end
    log
  end
  def once = 3.times.map { |i| /#{i}/o.source }
  def heredoc = <<~TEXT
    a #{LIMIT}
      b
  TEXT
  def lit = ["same", :sym, 1.5, 2r, 3i, 10**20, "あ", %w[a b], { a: 1 }, (1..), nil]
end
e = Env.new
report("binding") { b = e.bind(1); [b.local_variables, b.local_variable_get(:b), b.eval("a + b + c")] }
report("eval") { [e.ev("z + 1"), e.ev("def made(q) = q * 2; made(z)"), e.made(4), e.ev("[1].map { |i| i + z }")] }
report("constants") { e.consts }
report("class variable") { [e.count, e.count] }
report("blocks") { [e.implicit, e.flip, e.again, e.guarded(true), e.guarded(false)] }
report("literals") { [e.once, e.once, e.heredoc, e.lit, e.lit[0].equal?(e.lit[0])] }

# The place of an exception, and of the caller.
def raises
  1 +
    nil
end
report("backtrace") do
  raises
rescue TypeError => x
  x.backtrace.first(1).map { |l| l[/deferred.*/] }
end
def where = caller_locations(1, 1).first.lineno
def outer_where = where
report("caller") { [where, outer_where] }

# The first call at the bottom of the stack: SystemStackError, and the method can be called after it.
class Deep
  def down(n) = down(n + 1) + unseen(n)
  def bottom(n)
    bottom(n + 1)
  rescue SystemStackError
    late(n)
  end
  def late(n) = [1, 2].map { |x| x + 1 }[1]
  def unseen(n) = n
end
d = Deep.new
report("deep") { [rescue_of.call { d.down(0) }[0], d.unseen(4), (d.bottom(0) rescue :again), d.late(1)] }
report("fiber") { [Fiber.new { Deep.new.bottom(0) rescue :again }.resume.class, Fiber.new { |x| def in_fiber(y) = Fiber.yield(y); in_fiber(x) }.resume(8)] }

# First called with keywords, by name, through send, a Method, a block, super; and where nothing is remembered.
class Named
  def k1(a, k: a, l: 2) = [a, k, l]
  def k2(a, b = 1, *r, k:, **o) = [a, b, r, k, o]
  def k3(...) = k1(...)
  def k4(k:) = k
  def initialize(x: 1, y: x) = @xy = [x, y]
  attr_reader :xy
  def respond_to_missing?(n, p) = false
  def method_missing(n, *a, k: 0, **o) = [n, a, k, o]
end
class NamedSub < Named
  def k1(a, k: 9, l: 8) = super
  def initialize(y: 5) = super
end
n = Named.new(y: 3)
h = { k: 7 }
report("keywords") { [n.k1(1, l: 3), n.k2(1, k: 2, z: 3), n.k3(1, k: 5), n.k4(k: 6), n.xy, NamedSub.new.xy, NamedSub.new.k1(1, l: 0), n.nothing(1, k: 2, j: 3)] }
report("keywords by send") { m = Class.new(Named) { def k5(a, k: a, l: 2) = [a, k, l]; def k6(k:) = k; def k7(a = 1, k: 2) = [a, k]; def k8(k:, **) = k }.new; [m.send(:k5, 1, l: 3), m.method(:k6).call(k: 1), [4].map { |x| m.k7(x, **h) }, m.public_send(:k8, **h), rescue_of.call { m.send(:k6, k: 1, zz: 2) }] }
