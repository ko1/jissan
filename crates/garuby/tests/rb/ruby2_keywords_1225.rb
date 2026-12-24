# ruby2_keywords (docs/ruby2_keywords.md): the mark on the Hash of keywords, where it comes from and where it goes.
def t(n)
  r = yield
  puts "#{n}: #{r.inspect}"
rescue Exception => e
  puts "#{n}: #{e.class}: #{e.message.lines.first.to_s.strip}"
end
$w = []
$stderr = Class.new { def write(*a) = ($w.concat(a); 0) }.new
def w = $w.map { |x| x.sub(/^\S*:\d+: /, "") }.tap { $w.clear }
def m?(x) = Hash.ruby2_keywords_hash?(x)

class C
  def k(a = nil, h: 0) = [a, h]
  def kr(*a, **k) = [a, k]
  def pos(*a) = a
  def one(a) = a
  def two(a, b) = [a, b]
  def opt(a, b = :none) = [a, b]
  def post(*a, z) = [a, z]
  def none = :none
  def blk(*a, &b) = [a, b&.call]
  def yk(*a) = yield(*a)
  def tag(*) = 1
  ruby2_keywords def r(*a) = a
  ruby2_keywords def r1(x, y = 1, *a, &b) = a
  ruby2_keywords def fwd(m, *a, &b) = send(m, *a, &b)
  ruby2_keywords def fwd2(m, *a, &b) = public_send(m, *a, &b)
  ruby2_keywords def y(*a) = yield(*a)
  ruby2_keywords def lastp(m, *a) = send(m, a.last)
  ruby2_keywords def via_m(m, *a) = method(m).call(*a)
  ruby2_keywords def via_p(pr, *a) = pr.call(*a)
  ruby2_keywords def via_p2(pr, *a) = pr.(*a)
  ruby2_keywords def via_to_proc(m, *a) = method(m).to_proc.call(*a)
  ruby2_keywords def via_dup(m, *a) = send(m, *a.dup)
  ruby2_keywords def via_part(m, *a) = send(m, *a[0..])
  ruby2_keywords def more(m, *a) = send(m, 0, *a)
  ruby2_keywords def after(m, *a) = send(m, *a, 9)
  ruby2_keywords def with_kw(m, *a) = send(m, *a, z: 1)
  ruby2_keywords def with_empty(m, *a) = send(m, *a, **{})
  ruby2_keywords def nested(m, *a) = fwd(m, *a)
end
c = C.new
t("marked") { [m?(c.r(1, h: 2)[-1]), m?(c.r(h: 2)[-1]), m?(c.r(1, { h: 2 })[-1]), m?(c.r(1, **{ h: 2 })[-1]), c.r(1, **{}), m?(c.pos(1, h: 2)[-1]), m?(c.r1(1, 2, h: 3)[-1])] }
t("too few positional") { [c.r1(1, h: 3), c.r1({ a: 1 }, 2, 3)] }
%i[k kr pos one opt post none blk tag].each do |m|
  t("fwd #{m}") { [:fwd, :fwd2, :via_m, :via_to_proc, :via_dup, :via_part, :nested].map { |f| begin; c.send(f, m, h: 1); rescue ArgumentError => e; e.message; end } }
  t("fwd #{m} 1") { [:fwd, :via_m, :nested].map { |f| begin; c.send(f, m, 1, h: 1); rescue ArgumentError => e; e.message; end } }
end
t("two") { [c.fwd(:two, 1, h: 2), c.nested(:two, 1, h: 2)] }
t("not marked for the callee") { [m?(c.fwd(:pos, h: 1)[-1]), m?(c.fwd(:one, h: 1)), m?(c.fwd(:r, h: 1)[-1]), m?(c.nested(:r, h: 1)[-1])] }
t("the last of them, alone") { [c.lastp(:k, 1, h: 2), c.lastp(:pos, 1, h: 2), m?(c.lastp(:one, 1, h: 2)), m?(c.lastp(:pos, 1, h: 2)[-1])] }
t("others around") { [c.more(:kr, 1, h: 2), c.after(:kr, 1, h: 2), c.with_kw(:kr, 1, h: 2), c.with_empty(:kr, 1, h: 2)] }
t("yield") { [c.y(1, h: 2) { |a, h: 0| [a, h] }, c.y(1, h: 2) { |*a| a }, c.y(1, h: 2) { |*a, **k| [a, k] }, c.y(h: 2) { |a| a }, c.y([1, 2], h: 2) { |a, b| [a, b] }, c.y(h: 2) { |a, h: 0| [a, h] }] }
t("a Proc, a lambda") { [c.via_p(proc { |a, h: 0| [a, h] }, 1, h: 2), c.via_p2(->(a, h: 0) { [a, h] }, 1, h: 2), c.via_p(->(*a) { m?(a.last) }, h: 1), c.via_p(:k.to_proc, c, 1, h: 5)] }
t("a kept one") { a = c.r(1, h: 2); [c.k(*a), c.kr(*a), (c.k(1, a.last) rescue $!.message), a, m?(a.last), c.k(*a.map(&:itself)), c.k(*[1, a[-1]]), c.k(*a.to_a.reverse.reverse)] }
t("copies") { h = c.r(h: 1)[0]; [m?(h.dup), m?(h.clone), m?(h.merge(i: 2)), m?(h.merge), m?(h.to_h), m?(h.itself), m?(h.reject { false }), m?({ **h }), m?(h.replace({ j: 1 })), h] }
t("changed later") { a = c.r(h: 1); a[0][:i] = 5; r = c.kr(*a); r[1][:j] = 6; [r, a, m?(a[0])] }
t("emptied") { a = c.r(1, h: 1); a[-1].clear; [m?(a[-1]), c.kr(*a), c.pos(*a), c.k(*a), a.size, c.one(*a), c.y(*a) { |*x| x }] }
class C
  def kro(a = nil, *r, **o) = [a, r, o]
  def yl(h, *r) = yield(h, *r)
  def sup(a = nil, *r, **o) = [a, r, o]
end
class C2 < C; def sup(h, *r) = super(h, *r); end
t("before an empty splat") { h, e = c.r(h: 1)[0], []; [c.kro(h, *e), c.kro(1, h, *e), c.yl(h, *e) { |a = nil, **o| [a, o] }, c.send(:kro, h, *e), C2.new.sup(h, *e), c.kro(*e, h, *e), c.kro(*[1], h, *e), c.kro(1, *[h]), c.kro(h, 2, *[h]), c.pos(h, *e)[0].equal?(h)] }
class CZ < C
  def kro(x = 1, *a) = super
  def sup(x, *) = super
  def kr(*a, x) = super
end
t("super without arguments") { h = c.r(h: 1)[0]; z = CZ.new; [z.kro(h), z.kro(h, 2), z.kro(1, h), z.sup(h), z.sup(1, *[h]), z.kr(h)] }
t("the same Hash to a marked method") { h = c.r(h: 1)[0]; [c.r(*[h])[0].equal?(h), c.pos(*[h])[0].equal?(h), c.send(:r, *[h])[0].equal?(h), c.send(*[:pos, h])[0].equal?(h)] }
class BlkP; ruby2_keywords define_method(:db) { |x = 9, *a, &b| [x, m?(a.last), b&.call] }; end
t("a block with &b") { [proc { |*a, &b| [m?(a.last), a] }.ruby2_keywords.call(1, h: 1), BlkP.new.db(1, h: 2), BlkP.new.db(1, 2, h: 2) { 3 }] }
t("inspect") { [c.method(:r), c.method(:r1), C.instance_method(:fwd)].map { |m| m.inspect[/\(.*?\) /] } }
def ek(k: 0) = yield(k)
t("to_enum, Fiber#resume, Hash.new, filter_map") { [to_enum(:ek, k: 5).to_a, enum_for(:ek, k: 6).next, Fiber.new { |*a, **o| [a, o] }.resume(1, k: 1), (Hash.new(k: 10) rescue $!.message), Hash.new(3, capacity: 5)[1], Hash.new(capacity: 5), Hash.new({ k: 1 })[0], { k: 1 }.filter_map { _1 }, { k: 1 }.filter_map { |k, v| v }, (Class.new(Class) rescue 0), (eval("class CC1 < Class; end") rescue $!.message)] }
t("other keys") { [c.fwd(:kr, "s" => 1, h: 2), c.fwd(:k, 1, "s" => 1), (c.fwd(:k, zz: 1) rescue $!.message)] }

# --- Hash.ruby2_keywords_hash
class HS < Hash; end
t("ruby2_keywords_hash") { x = { h: 9 }; h = Hash.ruby2_keywords_hash(x); [m?(h), m?(x), h.equal?(x), c.k(1, *[h]), Hash.ruby2_keywords_hash(HS[a: 1]).class, Hash.ruby2_keywords_hash(Hash.new(3)).default, m?(Hash.ruby2_keywords_hash({}))] }
t("ruby2_keywords_hash of the empty one") { h = Hash.ruby2_keywords_hash({}); [c.pos(*[h]), c.pos(h), c.k(*[1, h])] }
t("wrong types") { [(m?(1) rescue $!.message), (Hash.ruby2_keywords_hash(nil) rescue $!.message), (Hash.ruby2_keywords_hash([]) rescue $!.message)] }

# --- builtins that take the splat
t("builtins") { a = c.r(1, h: 2); z = [].push(*a); [z, m?(z[-1]), (Struct.new(:x, :h).new(*a) rescue $!.class), Struct.new(:h, keyword_init: true).new(*c.r(h: 3)), Array(*c.r(h: 3))] }
S = Struct.new(:a, :b)
t("Class#new") { k = Class.new { attr_reader :v; def initialize(a, h: 0) = @v = [a, h] }; [k.new(*c.r(1, h: 2)).v, S.new(*c.r(h: 2, i: 3)), S.new(*c.r(a: 2, b: 3))] }

# --- super, method_missing, define_method, aliases, blocks
class D < C
  ruby2_keywords def k(*a) = super
  ruby2_keywords def kr(*a) = super(*a)
  ruby2_keywords def pos(*a) = [super, m?(super[-1])]
  ruby2_keywords def method_missing(n, *a) = n == :gone ? k(*a) : super
  def respond_to_missing?(n, p = false) = n == :gone
  ruby2_keywords define_method(:dm) { |*a| [k(*a), m?(a[-1])] }
  ruby2_keywords def orig(*a) = a
  alias al orig
  def al2(*a) = a
  alias al3 al2
  ruby2_keywords :al3
end
d = D.new
t("super") { [d.k(1, h: 2), d.kr(1, h: 2), d.pos(1, h: 2)] }
t("method_missing") { [d.gone(1, h: 3), d.method(:gone).call(1, h: 3), (d.nope(1) rescue $!.class)] }
t("define_method") { d.dm(1, h: 4) }
t("aliases") { [m?(d.al(h: 1)[0]), m?(d.al2(h: 1)[0]), m?(d.al3(h: 1)[0])] }
t("Proc") { pr = proc { |*a| c.k(*a) }; q = pr.ruby2_keywords; l = lambda { |x, *a| m?(a.last) }.ruby2_keywords; [q.equal?(pr), pr.call(1, h: 4), pr.(1, h: 4), pr.yield(1, h: 4), l.call(1, h: 1), l.lambda?, [[1, 2]].each(&proc { |*a| a }.ruby2_keywords)] }
t("the block of a method") { def self.mk = proc { |*a| m?(a.last) }; x, y = mk, mk; x.ruby2_keywords; [x.call(h: 1), y.call(h: 1)] }
t("parameters") { [C.instance_method(:r).parameters, C.instance_method(:r1).parameters, C.instance_method(:r).arity, proc { |*a| }.ruby2_keywords.parameters, C.instance_method(:pos).parameters] }
def top_r(*a) = m?(a.last)
ruby2_keywords :top_r
t("main") { top_r(h: 1) }

# --- warnings, errors
w
class W
  def a(x) = 1
  def b(*a, k: 1) = 1
  def c(*a, **k) = 1
  def d(*a, z) = 1
  def e(*a, **nil) = 1
  attr_reader :f
  def g(*a) = 1
  define_method(:h) { |x| 1 }
  define_method(:i, &:size)
  define_method(:j, instance_method(:g))
end
class W2 < W; def z(*a) = 1; end
W.send(:define_method, :own_itself, W.instance_method(:itself))
t("warns of a core method") { W.send(:ruby2_keywords, :own_itself); w }
class HK < Hash; def each; yield :a, 1; yield :b, 2; self; end; end
t("Hash#filter_map with an each of its own") { h = HK.new; [h.filter_map { |*a| a }, h.filter_map { |x| x }] }
%i[a b c d e f g h i j].each { |n| t("warns #{n}") { [W.send(:ruby2_keywords, n), w] } }
t("in a subclass") { [W2.send(:ruby2_keywords, :g, "z"), w] }
t("no such method") { W.send(:ruby2_keywords, :nope) }
t("no name") { [(W.send(:ruby2_keywords) rescue $!.message), (W.send(:ruby2_keywords, 1) rescue $!.message), (Class.new { def a(*x) = 1 }.freeze.send(:ruby2_keywords, :a) rescue $!.class), (W.ruby2_keywords(:g) rescue $!.class)] }
t("Proc warns") { [proc { |x| }.ruby2_keywords.class, w, proc { |*a, k: 1| }.ruby2_keywords.class, w, :size.to_proc.ruby2_keywords.class, w, (proc { |*a| }.freeze.ruby2_keywords rescue $!.class)] }
t("of a method") { [method(:p).to_proc.ruby2_keywords.class, w.map { |x| x[/\(.*/] }] }
t("instance_exec, class_exec") { o = Object.new; h = [1, Hash.ruby2_keywords_hash({ k: 2 })]; [o.instance_exec(1, k: 2) { |a, k: 0| [a, k] }, o.instance_exec(*h) { |a, k: 0| [a, k] }, String.class_exec(*h) { |*a, **k| [a, k] }, o.instance_exec(*h) { |*a| a }, String.class_exec(k: 1) { |a| a }] }
t("quiet") { v, $VERBOSE = $VERBOSE, nil; W.send(:ruby2_keywords, :a); $VERBOSE = v; w }
t("Module method") { m = Module.new { def self.s(*a) = a; singleton_class.send(:ruby2_keywords, :s); def mm(*a) = a; ruby2_keywords :mm, :mm }; [m?(m.s(h: 1)[0]), m?(Object.new.extend(m).mm(h: 1)[0]), w] }

# --- in a loop (machine code), with a collection now and then
class L
  def k(a, h: 0) = a + h
  ruby2_keywords def f(*a) = k(*a)
  ruby2_keywords def s(n, *a) = send(n, *a)
  def two(a, b) = b.size
  def run(n)
    x = 0
    i = 0
    while i < n
      x += f(i, h: 1) + s(:k, i, h: 2) + s(:two, i, h: 3, j: 4)
      y = [:k, i, 5]
      x += (send(*y) rescue 1)
      i += 1
      GC.start if i == n / 2
    end
    x
  end
end
t("loop") { L.new.run(1000) }
A5 = Array.new(20) { |i| c.r(i, h: "v#{i}") }
t("marks survive a collection") { GC.start; Array.new(2000) { "x" * 10 }; GC.start; [A5.all? { |a| m?(a[-1]) }, A5.map { |a| c.k(*a) }.last] }
