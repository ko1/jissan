# Each method here is called for the first time by a C function (docs/lazy-compile.md): all kinds of parameters and bodies, twice.
$LOAD_PATH.unshift ARGV[0]; require "first"; F = First
def t(l) = ($stdout.write("#{l}: #{2.times.map { (begin; yield; rescue Exception => e; "raised #{e.class}: #{e.message}"; end).inspect.gsub(/0x\h+/, "0x") }.inspect}\n"); $stdout.flush)
class A
  include Comparable
  def none = 1
  def req(a, b) = [a, b]
  def opt(a, b = a.to_s + "x", *r, z) = [a, b, r, z]
  def kw(a, k: a * 2, **o) = [a, k, o]
  def nokw(a, **nil) = a
  def blk(x, &b) = [x, b ? b.call(x) : nil, block_given? && yield(9)]
  def fwd(...) = opt(...)
  def nested
    def made(x) = [:made, x, __method__]
    made(1)
  end
  def cls = Class.new { def in = [:in, self.class.name]; attr_accessor :v }.new.in
  def loops(n) = (s = 0; n.times { |i| next if i.odd?; s += i; break if s > 20 }; while n > 0; n -= 1; end; [s, n])
  def exc(x)
    raise KeyError, "k#{x}" if x > 1
    x
  rescue KeyError => e
    [e.message, $!.equal?(e)]
  ensure
    @seen = x
  end
  def again(n = 0)
    n += 1
    raise "x" if n < 3
    n
  rescue
    retry
  end
  def bind(a) = binding.local_variables.size.then { |n| [n, eval("a + 1")] }
  def re(s) = s =~ /(?<y>\d+)-#{s.size}?/ ? [$~[:y], $1, $`] : nil
  def heredoc = <<~X
    a #{1 + 1}
      b
  X
  def line = [__LINE__, __FILE__ == $0, __dir__ == File.dirname(File.expand_path(__FILE__))]
  def lits = [[1, 2, 3], { a: 1, "b" => 2.5 }, 1..3, :s, "s", 10**20, 2r, %w[a b]]
  def pat(x) = case x; in [Integer => a, *r] then [a, r]; in { k: } then k; else :no; end
  def deep(n) = n == 0 ? 0 : 1 + F.call(self, :deep, n - 1)
  def deepf(n) = n == 0 ? 0 : 1 + F.call(self, :deepf, n - 1)
  def each = (yield 1; yield [2, 3]; self)
  def to_s = "tos#{none}"
  def inspect = "insp"
  def ==(o) = o == 1
  def to_int = 7
  def to_str = "str"
  def to_ary = [4, 5]
  private def priv = :priv
  protected def prot = :prot
  def method_missing(n, *a, **k) = n.to_s.start_with?("mm") ? [n, a, k] : super
  def respond_to_missing?(n, all) = n.to_s.start_with?("mm")
  define_method(:dm) { |a, b = 2| [a, b, none] }
  alias al req
end
a = A.new
t(:none) { F.call(a, :none) }
t(:req) { [F.call(a, :req, 1, 2), F.call(a, :al, 3, 4)] }
t(:req_bad) { F.call(a, :req, 1) }
t(:opt) { [F.call(a, :opt, 1, 2), F.call(a, :opt, 1, 2, 3), F.call(a, :opt, 1, 2, 3, 4, 5)] }
t(:kw) { [F.call(a, :kw, 1), F.callkw(a, :kw, 1, { k: 5, j: 6 })] }
t(:kw_pos) { F.call(a, :kw, 1, { k: 5 }) }
t(:nokw) { F.callkw(a, :nokw, 1, { k: 5 }) }
t(:blk) { [F.callblk(a, :blk, 1) { |x| x + 1 }, F.callblk(a, :blk, 2)] }
t(:blk_break) { F.callblk(a, :blk, 1) { break :out } }
t(:fwd) { F.call(a, :fwd, 1, 2) }
t(:nested) { F.call(a, :nested) }
t(:cls) { F.call(a, :cls) }
t(:loops) { F.call(a, :loops, 9) }
t(:exc) { [F.call(a, :exc, 1), F.call(a, :exc, 2), $!] }
t(:again) { F.call(a, :again) }
t(:bind) { F.call(a, :bind, 1) }
t(:re) { [F.call(a, :re, "ab12-4"), $~] }
t(:heredoc) { F.call(a, :heredoc) }
t(:line) { F.call(a, :line) }
t(:lits) { F.call(a, :lits) }
t(:pat) { [F.call(a, :pat, [1, 2]), F.call(a, :pat, { k: 3 }), F.call(a, :pat, 1)] }
t(:deep) { F.call(a, :deep, 200) }
t(:fiber) { f = Fiber.new { F.call(a, :deepf, 20) + Fiber.yield(1) }; [f.resume, f.resume(5)] }
t(:each) { F.each(a) }
t(:conv) { F.conv(a) }
t(:conv2) { F.conv2(a) }
t(:priv) { [F.call(a, :priv), F.call(a, :prot)] }
t(:priv_public) { F.callpub(a, :priv) }
t(:missing) { [F.call(a, :mm1, 1), F.callkw(a, :mm2, { k: 1 }), F.check(a, :mm3, 2), F.check(a, :nothing)] }
t(:missing_not) { F.call(a, :nothing) }
t(:dm) { F.call(a, :dm, 1) }
class I; attr_reader :v; def initialize(a, b = a + 1) = @v = [a, b]; end
t(:init) { [F.make(I, 1).v, F.make(I, 1, 5).v] }
t(:init_bad) { F.make(I) }
class P; def go(a, b = :d) = [:ruby, a, b]; end
class C < P; include F::Sup; end
t(:super) { [C.new.go(1), C.new.go(1, 2)] }
class E; def initialize(x) = @x = x; def body = @x ? raise(IndexError, "b") : :body; def after = ($after = [@x, $!.class]); def resc(e) = [:resc, e.message]; end
t(:ensure) { [F.ens(E.new(false)), $after, (F.ens(E.new(true)) rescue $!.message), $after] }
t(:rescue) { [F.res(E.new(false)), F.res(E.new(true))] }
class K; attr_reader :k; def initialize(k) = @k = k; def hash = @k.hash; def eql?(o) = @k == o.k; end
t(:hash) { h = {}; [F.aset(h, K.new(1)), F.aset(h, K.new(1)), h.size] }
t(:block) { F.pass(3) { |x| def self.late(y) = y * 2; late(x) } }
module R; refine(Integer) { def tw = self * 2 }; end
using R
class U; def r(x) = x.tw; end
t(:refined) { F.call(U.new, :r, 4) }
eval("class V; def ev(a) = [a, __LINE__]; end", nil, "ev.rb", 40)
t(:evaled) { F.call(V.new, :ev, 1) }
# many methods, each called once, with collections in between
src = (0...300).map { |i| "def m#{i}(a, k: #{i}) = [a, k, 'l#{i}', [#{i}, \"\#{a}\"]]" }.join("\n")
class M; end
M.class_eval(src)
t(:many) { m = M.new; r = (0...300).map { |i| GC.start if i % 50 == 0; F.call(m, :"m#{i}", i) }; [r.size, r[7], r.sum { |x| x[1] }] }
