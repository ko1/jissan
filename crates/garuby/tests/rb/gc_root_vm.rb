# The paths of vm.rs and jit/rt.rs that the audit of the rooting rule read (docs/gc.md, heap5-vm): the
# values of a call are heap objects and the callee, a conversion, a hook or a lazy load allocates.
def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
def junk = Array.new(3) { |i| "junk#{i}" }

# bmethods
class B
  define_method(:rest) { |a, *r| junk; [a, r] }
  define_method(:opt) { |a, b = ("o" + "pt"), *r, k: ("k" + "w"), &blk| junk; [a, b, r, k, blk ? blk.call("x" + "y") : nil] }
  define_method(:pack) { |*r| junk; r }
  define_method(:sym, &:upcase)
  define_method(:one) { |a| junk; a }
end
b = B.new
t { p b.rest("a" + "b", "c" + "d", "e" + "f") }
t { p b.opt("a" + "b") }
t { p b.opt("a" + "b", "c" + "d", "e" + "f", k: "g" + "h") { |x| x + "!" } }
t { p b.pack("a" + "b", ["c" + "d"]) }
t { p b.one("a" + "b") }
t { p b.one }
t { p b.send(:rest, *["a" + "b", "c" + "d"]) }
t { p b.public_send(:opt, "q" + "r", k: "s" + "t") }

# method_missing, with the first call of a method of ext.rb
class M
  def method_missing(n, *a, **k, &b) = (junk; [n, a, k, b ? b.call("bl" + "k") : nil])
  def respond_to_missing?(*) = true
end
t { p M.new.foo("a" + "b", "c" + "d", z: "k" + "w") { |x| x * 2 } }
t { p ("abc" + "def").index("d" + "e") }
t { p ("abc" + "def").rindex("d" + "e") }
t { p ("x" + "y").nosuch("a" + "b") }
t { begin; nosuch_var; rescue NameError => e; junk; p e.name, e.receiver; end }
class NamedC; def self.name = (junk; "Nm" + "C"); end
t { NamedC.zork("a" + "b") }
class InspC; def self.name = nil; def self.inspect = (junk; "Insp" + "C"); end
t { InspC.zork("a" + "b") }

# to_proc of an object, symbols
class TP; def to_proc = (junk; proc { |x| junk; x + "!" }); end
class TPBad; def to_proc = (junk; "no" + "pe"); end
def y1(a) = yield(a)
t { p y1("a" + "b", &TP.new) }
t { p ("a" + "b").then(&TP.new) }
t { p y1("a" + "b", &TPBad.new) }
t { p ["a" + "b", "c" + "d"].map(&:ord) }
t { p ["a" + "b", "c" + "d"].map(&:codepoints) }
t { p y1(["ab" + "", "cd" + ""], &:first) }
t { p [["a" + "b", "c" + "d"]].each_with_index.map { |(a, b), i| junk; a + b + i.to_s } }

# constants: lazy ones, const_missing, reassigning with a warning that allocates
module Warning; def self.warn(m, **) = (junk; $stdout.puts m[/warning: [^\n]*/]); end
GX = "a" + "b"
$VERBOSE = false
t { GX = "c" + "d"; p GX }
class CM; def self.const_missing(n) = (junk; "cm-" + n.to_s); end
t { p CM::Nope, ("x" + "y") }
t { p [("a" + "b"), ObjectSpace.class, ("c" + "d")] }
t { p [("a" + "b"), File::RDONLY, ("c" + "d")] }
t { p [("a" + "b"), Mutex.class, ("c" + "d")] }
t { p [("a" + "b"), Time.class, ("c" + "d")] }
t { p [("a" + "b"), Math::PI.floor, ("c" + "d")] }
t { p [("a" + "b"), RbConfig.class, ("c" + "d")] }
t { p [("a" + "b"), TOPLEVEL_BINDING.class, ("c" + "d")] }
t { p [("a" + "b"), Signal.class, ("c" + "d")] }
t { p [("a" + "b"), Complex.class, ("c" + "d")] }
t { p [("a" + "b"), NoSuchConst, ("c" + "d")] }
t { p [("a" + "b"), String::NoSuchConst, ("c" + "d")] }
module PC; X = 1; private_constant :X; def self.inspect = (junk; "P" + "C"); end
t { p PC::X }

# globals
class TS; def to_str = (junk; "prog" + "name"); end
class TSBad; def to_str = (junk; 1); end
class TI; def to_int = (junk; 7); end
t { $0 = TS.new; p $0 }
t { $0 = TSBad.new; p $0 }
t { $. = TI.new; p $. }
t { $; = "s" + "ep"; p $; }
t { $, = "s" + "ep"; p $, }
t { $/ = 5 }
t { $~ = "x" + "y" }
t { $VERBOSE = true; p $gc_root_undefined_global; $VERBOSE = false }
t { begin; raise "a" + "b"; rescue => e; junk; p $!, $@.class; $@ = ["x" + "y"]; p $@; end }
t { alias $new_g $0; p $new_g }

# hooks
class H
  def self.method_added(n) = (junk; puts "added #{n}")
  def self.singleton_method_added(n) = (junk; puts "sadded #{n}")
  def self.inherited(k) = (junk; puts "inherited #{k}"; super)
  def a = 1
  def self.b = 2
  define_method(:c) { |x| x }
  alias d a
  attr_accessor :e
  private def f = 3
  module_function rescue p $!.class
end
class H2 < H; def g = 1; end
o = "ab" + "cd"
def o.sing = (junk; self + "!")
class << o; def sing2 = (junk; self + "?"); attr_accessor :z; end
t { p o.sing, o.sing2; o.z = "z" + "z"; p o.z }
m = Module.new { def self.method_added(n) = (junk; puts "m added #{n}"); module_function; def mf(x) = x + "mf" }
t { p m.mf("a" + "b") }
t { Class.new(o.singleton_class) }
t { Class.new(Class) }

# frozen errors with an inspect that allocates
class FZ; def initialize = @a = "a" + "b"; def inspect = (junk; "#<F" + "Z>"); def set = @b = "x" + "y"; attr_writer :w; end
t { f = FZ.new.freeze; f.set }
t { f = FZ.new.freeze; f.w = "a" + "b" }
t { f = FZ.new.freeze; f.instance_variable_set(:@q, "a" + "b") }
t { ("a" + "b").freeze << "c" }
t { a = ["a" + "b"].freeze; a << "c" }
t { a = ["a" + "b"].freeze; a[0] = "c" }
t { o = FZ.new.freeze; def o.x = 1 }
t { k = Class.new { def self.inspect = (junk; "K" + "K") }; k.freeze; k.class_eval { def x = 1 } }
t { k = Class.new { def self.inspect = (junk; "K" + "K") }; k.freeze; k.const_set(:A, 1) }
t { o = FZ.new; o.singleton_class; o.freeze; class << o; def y = 1; end }

# yield, block arguments
class TA; def initialize(v) = @v = v; def to_ary = (junk; @v); end
class TAa; def to_a = (junk; ["t" + "a", "a" + "a"]); end
class TAb; def to_a = (junk; 5); end
def y1(a) = yield(a)
def y2(a, b) = yield(a, b)
def ys(a) = yield(*a)
t { y1(TA.new(["a" + "b", "c" + "d"])) { |a, b| junk; p [a, b] } }
t { y1(TA.new("x" + "y")) { |a, b| junk; p [a, b] } }
t { y1(TA.new(["a" + "b", "c" + "d", "e" + "f"])) { |a, *b, k: ("k" + "w")| junk; p [a, b, k] } }
t { y2("a" + "b", "c" + "d") { |*r| junk; p r } }
t { y2("a" + "b", "c" + "d") { |a, (b, c), *d, &e| junk; p [a, b, c, d, e] } }
t { ys(["a" + "b", ["c" + "d", "e" + "f"]]) { |a, (b, c), d = ("d" + "d")| junk; p [a, b, c, d] } }
t { ys(["a" + "b", {k: "v" + "v"}]) { |a, k: ("x" + "")| junk; p [a, k] } }
t { p [*TAb.new] }
t { a, b = TA.new(["m" + "a", "s" + "g"]); p [a, b] }
t { a, (b, *c), d = "o" + "ne", TA.new(["t" + "wo", "th" + "ree", "fo" + "ur"]), "f" + "ive"; junk; p [a, b, c, d] }
t { a, b = TA.new(5); p [a, b] }
def kw(a, *r, k: "d" + "k", **o, &b) = (junk; [a, r, k, o, b ? b.call : nil])
t { p kw("a" + "b", "c" + "d", k: "e" + "f", z: "g" + "h") { "bl" + "k" } }
t { p kw(*["a" + "b", "c" + "d"], **{z: "g" + "h"}) }
def po(a, b = "b" + "b", *r, c, d) = (junk; [a, b, r, c, d])
t { p po("1" + "", "2" + "", "3" + "") }
t { p po("1" + "", "2" + "", "3" + "", "4" + "", "5" + "", "6" + "") }
t { p po("1" + "") }
t { l = ->(a, *r) { junk; [a, r] }; p l.("a" + "b", "c" + "d"), l.curry.("x" + "y") }
t { pr = proc { |a, b = ("b" + ""), *r| junk; [a, b, r] }; p pr.call(["a" + "b"]), pr.("x" + "", "y" + "", "z" + ""), pr.yield(TA.new(["q" + "", "r" + ""])) }

# jumps with heap values through ensure and builtins
def brk = [1, 2].each { |x| begin; break "br" + "k#{x}"; ensure; junk; end }
def ret = [1, 2].each { |x| begin; return "re" + "t#{x}"; ensure; junk; end }
def nxt = [1, 2].map { |x| begin; next "nx" + "t#{x}"; ensure; junk; end }
def pr_ret = (pr = proc { return "pr" + "ret" }; [1].each { pr.call }; "no")
def thr = catch(:t) { [1].each { begin; throw :t, "th" + "row"; ensure; junk; end } }
def lp = loop { begin; break "lo" + "op"; ensure; junk; end }
def wh; i = 0; while true; begin; i += 1; break "wh" + "ile" if i > 2; ensure; junk; end; end; end
def ens_raise = begin; raise "bo" + "om"; ensure; junk; end
def ret_ens = begin; return "a" + "b"; ensure; junk; end
def stop_it = (e = ["a" + "b"].each; e.next; begin; e.next; rescue StopIteration => s; junk; s.result; end)
t { p brk, ret, nxt, pr_ret, thr, lp, wh, ret_ens, stop_it }
t { ens_raise }
t { pr = proc { break "x" + "y" }; pr.call }
t { l = lambda { break "l" + "b" }; p l.call }
t { p [3, 4].each_slice(1).map { |a| begin; next a.to_s + "s"; ensure; junk; end } }
t { p (1..3).each_with_object("a" + "") { |i, s| begin; break s + "brk" if i == 2; ensure; junk; end } }
t { p [1].each { |x| [2].each { |y| begin; break "in" + "ner"; ensure; junk; end }; break "ou" + "ter" } }
def rescue_retry; n = 0; begin; n += 1; raise "r" + n.to_s if n < 3; "done" + n.to_s; rescue => e; junk; retry; end; end
t { p rescue_retry }
class E1 < StandardError; def initialize(m = "e" + "1") = (junk; super); def self.===(o) = (junk; super); end
t { begin; raise E1; rescue *[ArgumentError, E1] => e; junk; p e.message; end }
t { begin; raise E1, "cu" + "stom"; rescue E1, TypeError => e; junk; p e.message, e.backtrace.class; end }
t { x = "ca" + "se"; case x; when *["a" + "", "ca" + "se"] then junk; p :hit; end }
t { def exc_m = raise(TypeError, "t" + "e"); exc_m rescue (junk; p $!.message) }
t { begin; Integer("z" + "z"); rescue => e; begin; raise "se" + "cond"; rescue => e2; junk; p e2.cause.message; end; end }

# interpolation, ranges, hashes, misc ops
class GS; def to_s = (junk; "g" + "s"); end
class HK; def initialize(s) = @s = s; def hash = (junk; @s.hash); def eql?(o) = (junk; true); end
t { p "#{GS.new}-#{"a" + "b"}-#{1.5e300 * 10}-#{2**70}-#{nil}-#{:sym}" }
t { p ("a" + ""..."d" + "").to_a }
t { h = {HK.new("a" + "b") => "v" + "1", ("k" + "2") => "v" + "2", HK.new("a" + "b") => "v" + "3"}; junk; p h.size, h.values }
t { a = ["a" + "b"]; b = ["c" + "d"]; p [*a, *b, *nil, *(1..3)], [*"s" + "t"] }
t { p(-> { x = "lam" + "bda"; -> { junk; x } }.call.call) }
t { def bp(&b) = (junk; b); pr = bp { |x| junk; x + "p" }; p pr.call("a" + "") }
t { o = Object.new; class << o; attr_accessor :a; end; o.a = "s" + "c"; junk; p o.a }
t { p defined?(String.new), defined?(@@x), defined?(yield), defined?(super), defined?(Zork), defined?($zz), defined?(@a) }
class CV; @@v = "c" + "v"; def self.g = (junk; @@v); def self.s(x) = @@v = x; end
t { CV.s("n" + "v"); p CV.g }
t { p :"sy#{"m" + "b"}ol", "a#{1}b".to_sym }
t { x = 10**30; y = x + 1; junk; p y - x, (x << 3) > x, x[2], [1, 2, 3][1], "abc" << "d" }
t { p !GS.new, GS.new.size rescue p $!.class }
t { a = [1, 2]; a[5] = "f" + "ive"; h = {}; h["k" + "ey"] = "v" + "al"; junk; p a, h }

# machine code: sends of builtins, send(:sym), blocks called by builtins, exits, loops, exceptions
class P; attr_accessor :a, :b; def initialize(a, b) = (@a = a; @b = b); def add(o) = P.new(a + o.a, b + o.b); def to_s = "P(#{a},#{b})"; end
def cat(x, y) = x + y
def sendsym(o, n, *r) = o.send(n, *r)
def blk_map(a) = a.map { |x| x + "!" }
def blk_each(a) = (s = "s" + ""; a.each { |x| s << x }; s)
def fl(n) = (x = 1.5e300; i = 0; while i < n; x = x * 1.0000001 + i; i += 1; end; x)
def big(n) = (x = 2**62; i = 0; while i < n; x = x + i; i += 1; end; x)
def strs(n) = (a = []; i = 0; while i < n; a << "s#{i}"; i += 1; end; a)
def rec(d, s) = d == 0 ? s + "." : rec(d - 1, s + d.to_s) + rec(d - 1, s)[0, 2]
def exc(d, s) = d == 0 ? s.nosuch : (exc(d - 1, s + "x") + "y")
def ens(d, s) = begin; d == 0 ? raise(s) : ens(d - 1, s + "e"); ensure; junk; end
def yl(a) = (r = []; i = 0; while i < a.size; r << yield(a[i]); i += 1; end; r)
def ivs(n) = (ps = []; i = 0; while i < n; q = P.new("a#{i}", "b#{i}"); q.a = q.a + q.b; ps << q.add(q).to_s; i += 1; end; ps)
def hs(n) = (h = {}; i = 0; while i < n; h["k#{i}"] = [i.to_s, i.to_f * 1e300]; i += 1; end; h)
t { 5.times { |i| p cat("a" + i.to_s, "b"), cat([i], ["x" + ""]), cat(1.5e300, i), cat(2**64, i) } }
t { 5.times { |i| p sendsym("ab" + i.to_s, :upcase), sendsym("ab", :+, "c" + i.to_s), sendsym(["q" + ""], :first), sendsym(P.new("1" + "", "2" + ""), :add, P.new("3" + "", "4" + "")).to_s } }
t { 4.times { |i| p blk_map(["a" + i.to_s, "b" + ""]), blk_each(["x" + i.to_s, "y" + ""]) } }
t { 3.times { p fl(40) > 1.0, big(40), strs(6) } }
t { 3.times { p rec(4, "r" + "") } }
t { 4.times { |i| begin; exc(i, "z" + ""); rescue NoMethodError => e; p e.receiver, e.name; end } }
t { 4.times { |i| begin; ens(i, "boom" + ""); rescue => e; p e.message; end } }
t { 4.times { |i| p yl(["a" + i.to_s, "b" + ""]) { |x| junk; x * 2 } } }
t { 3.times { p ivs(4), hs(3) } }
t { 4.times { |i| p [["a" + "", "b" + i.to_s]].each_with_index.map { |(a, b), j| a + b + j.to_s }, [1.5e300, 2.5e300].sum { |x| x * 2 }, %w[a b].each_with_object([]) { |x, acc| acc << x + i.to_s } } }
def osr_raise(n) = (i = 0; s = "s" + ""; while true; i += 1; s = s + i.to_s; raise s if i > n; end)
t { 3.times { begin; osr_raise(20); rescue => e; p e.message.size; end } }
def osr_break(n) = [1, 2, 3].each { |x| i = 0; s = "q" + ""; while i < n; i += 1; s = s + x.to_s; break if i > 30; end; return s if x == 2 }
t { 3.times { p osr_break(35) } }
def fib_s(n) = n < 2 ? n.to_s : fib_s(n - 1) + fib_s(n - 2)[0, 1]
t { p fib_s(12) }
def lam_env(d, a) = (l = -> { d }; d <= 0 ? a.nosuch : lam_env(d - 1, a + a) + lam_env(d - 2, a))
t { 3.times { begin; lam_env(3, 1.0e300 * 10 % 3.0); rescue NoMethodError => e; p e.class; end } }
