# Not reproductions: builtins that read a value, reach a GC point (a conversion, a comparison,
# a block, an allocation) and go on, which the second audit of the rooting rule (docs/gc.md,
# heap5-b2) read and found right.  Each line is the same as CRuby's under GC stress.
def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
def junk = Array.new(3) { |i| "junk#{i}" }

class IntObj; def initialize(n) = @n = n; def to_int = (junk; @n); def <=>(o) = 0; end
class StrObj; def initialize(s) = @s = s; def to_str = (junk; @s + ""); end
class Co; def coerce(o) = (junk; [o.to_f, 2.5]); end
class CoBad; def coerce(o) = (junk; ["x" + "y", "z" + "w"]); end
class Cmp
  include Comparable
  attr_reader :n
  def initialize(n) = @n = n
  def <=>(o) = (junk; o.is_a?(Cmp) ? @n <=> o.n : nil)
  def succ = Cmp.new(@n + 1)
  def to_s = "c#{@n}"
  def inspect = "#<Cmp #{@n}>"
  def hash = (junk; @n.hash)
  def eql?(o) = (junk; o.is_a?(Cmp) && @n == o.n)
  def ==(o) = (junk; o.is_a?(Cmp) && @n == o.n)
end
class NoCmp; def <=>(o) = (junk; nil); def inspect = "#<NoCmp>"; end

# Integer and Float operators with coerce
t { p 3 ** Co.new, 3 + Co.new, 3 < Co.new, 3 <=> Co.new, (2**70) * Co.new }
t { p 3 & CoBad.new }
t { p 3 < NoCmp.new }
t { p 3 + NoCmp.new }
t { p 1.5 + Co.new, 1.5 < Co.new, 3.fdiv(Co.new), (2**70).fdiv(Co.new) }
t { p 1.5 < NoCmp.new }
t { p 1.5 * NoCmp.new }
class Inf; def infinite? = (junk; -1); end
t { p Float::INFINITY <=> Inf.new, -Float::INFINITY <=> Inf.new, 1.5 <=> Inf.new }
t { p 65.chr(Encoding::UTF_8), 300.chr(Encoding::UTF_8) }
t { p 3.upto(5.5).to_a, 5.downto(2.5).to_a, 3.step(9, 3).to_a }

# String
s = "hello " + "world"
t { p s[IntObj.new(1), IntObj.new(3)], s[IntObj.new(1)..IntObj.new(3)], s[IntObj.new(2)] }
t { p s[StrObj.new("lo w")] }
t { p s[IntObj.new("x")..2] }
t { p s[1..IntObj.new("x")] }
t { p s[/l(l)o/, 1], $~[0], $1, $`, $', $+ }
t { p s <=> StrObj.new("hello"), s.split(StrObj.new("o")), s.ljust(IntObj.new(14), StrObj.new("ab")) }
t { p s.sub(StrObj.new("world"), "you" + "!"), s.gsub(/o/) { junk; $~[0].upcase }, s.gsub(/[el]/, "e" => "3", "l" => "1") }
t { p s.scan(/(l)(.)/) { |a, b| junk; print a, b, "\n" } }
t { p s.scan(/o./), $~[0] }
t { p String(StrObj.new("ab")), Integer(IntObj.new(12)), Array(nil), Array([1]), Array(1..2) }
class BadS; def to_str = (junk; nil); def to_s = (junk; "bads" + "!"); end
t { p String(BadS.new) }
t { p "ab".concat(StrObj.new("cd"), StrObj.new("ef")), "ab".chomp(StrObj.new("b")) }

# Array
a = [Cmp.new(3), Cmp.new(1), Cmp.new(2)]
t { p a.min, a.max, a.minmax, a.sort, a.min { |x, y| junk; y <=> x }, a.max(2), a.uniq.size, a.rindex(Cmp.new(1)), a.index(Cmp.new(2)) }
t { p [Cmp.new(1), NoCmp.new].min }
t { p [NoCmp.new, Cmp.new(1)].max }
t { p [Cmp.new(1), NoCmp.new].sort }
t { p [NoCmp.new, NoCmp.new].minmax }
t { p [3, 1, 2].min { |x, y| junk; nil } }
t { p (a + a).uniq { |x| junk; x.n.to_s }.map(&:n), a.dup.tap { |b| b.concat(a); b.uniq! }.size }
class Ary; def initialize(*x) = @x = x; def to_ary = (junk; @x); end
t { p [1, [2, [3, Ary.new(4, [5])]], Ary.new(6)].flatten, [1, Ary.new(2)].flatten(1), [[1, 2], [3, 4]].transpose }
t { p [1, 2, 3][IntObj.new(1), IntObj.new(5)], [1, 2, 3].fetch(IntObj.new(9)) { |i| junk; i.class } }
t { p [1, StrObj.new("x"), Ary.new(2, "y"), :z, 4.5, nil].join(", ") }
t { p [0.5, 1, 2**70, "x".size].sum, [1, 2].sum(0.0) { |x| junk; x * 1.5 }, [Cmp.new(1)].sum("a") { |x| junk; x.to_s } }
t { p [1, 2, 3].sum { |x| junk; x == 2 ? "s" : x } }
t { p Hash[[[Cmp.new(1), "a" + "b"], Ary.new("k" + "1", "v" + "1")]].map { |k, v| [k.to_s, v] }, Hash["a" + "", 1, Cmp.new(2), 3].size }
t { p Hash[[1]] }
t { p Hash[[Ary.new(1, 2, 3)]] }

# Hash with keys whose hash / eql? allocate
h = { Cmp.new(1) => "one" + "", Cmp.new(2) => "two" + "", (Cmp.new(1)..Cmp.new(3)) => "range" + "", [Cmp.new(4)] => "ary" + "" }
t { p h[Cmp.new(2)], h[Cmp.new(1)..Cmp.new(3)], h[[Cmp.new(4)]], h[Cmp.new(9)], h.key?(Cmp.new(1)), h.size }
t { p h.to_h { |k, v| junk; [v, k.class] }, h.rehash.size, h.hash == h.dup.hash, h == h.dup, h.eql?(h.dup), [h].hash == [h.dup].hash }
t { d = Hash.new { |hh, k| junk; hh[k] = k.to_s * 2 }; p d[Cmp.new(5)], d[:x], d.default(:y), d.size }
t { p h.to_h { |k, v| junk; 1 } }
t { p h.delete(Cmp.new(2)), h.size, h.shift.last, h.any? { |k, v| junk; v == "ary" }, h.each_pair.map { |k, v| v } }

# Range of objects and of Strings
r = Cmp.new(1)..Cmp.new(4)
t { p r.min, r.max, r.minmax, r.cover?(Cmp.new(2)), r.cover?(Cmp.new(7)), r === Cmp.new(4), r.include?(Cmp.new(3)), r == (Cmp.new(1)..Cmp.new(4)), r.eql?(Cmp.new(1)..Cmp.new(4)), r.hash == (Cmp.new(1)..Cmp.new(4)).hash, r.inspect }
t { p Range.new(Cmp.new(1), NoCmp.new) }
sr = ("a" + "x").."bc"
t { p sr.to_a, sr.include?("b" + "a"), sr.cover?("b"), sr.max(2), sr.min(2), sr.first(IntObj.new(2)), sr.each { |x| junk }.size, sr.count, ("a".."e").include?("c"), ("a".."e").step(2).to_a }
t { p (1..(2**70)).first(2), ((2**70)..(2**70 + 2)).to_a.size, (1.0..2.0).step(0.5).to_a, (1..4).minmax { |x, y| junk; y <=> x }, (1..2.5).max, (1..9).last(2) }
t { p rand(Cmp.new(1)..Cmp.new(2)) }

# format
t { p format("%<a>s %<b>5.2f|%{c}|", a: "x" + "y", b: 1.5, c: Cmp.new(1)), format("%*d|%-*d|", IntObj.new(5), 42, IntObj.new(4), 7), format("%s %p %d %c %f", Cmp.new(2), Cmp.new(3), IntObj.new(9), IntObj.new(65), 2) }
t { d = Hash.new { |hh, k| junk; "dflt-#{k}" }; p format("%<zz>s|%<q>10s|", d) }
t { p format("%1$s %2$*1$d", IntObj.new(4), 3).sub(/0x\h+/, "XX") }
t { p format("%d", NoCmp.new) }

# Kernel, exceptions, random
class R; def rand(n) = (junk; 0); def bytes(n) = (junk; "\x01" * n); end
t { p [1, 2, 3].shuffle(random: R.new), [1, 2, 3].sample(random: R.new), [1, 2, 3].sample(2, random: R.new), [1, 2, 3].shuffle!(random: R.new) }
t { p Random.rand(IntObj.new(1)), rand(IntObj.new(1)), Random.new(3).rand(1.0).class, Random.rand(2**70).class, Random.rand(1..1), Random.rand(1.5..1.5) }
t { p Random.rand(-1.5) }
t { p Random.rand(nil) }
t { p Random.rand(3..1) }
class E2 < StandardError; def initialize(m = "e2") = (junk; super); end
t { begin; raise "inner" + "!"; rescue => e; raise E2, "outer" + "?", cause: e; end }
t { begin; begin; raise "in"; rescue; raise E2; end; rescue => e; p e.message, e.cause.message, e == e.dup, e.backtrace.class, e.backtrace_locations.class; end }
t { e = RuntimeError.new("m" + "sg"); e.set_backtrace(["a:1", "b:2"]); p e.backtrace, e.set_backtrace("c:" + "3"), e.backtrace_locations }
t { e = RuntimeError.new("x"); e.set_backtrace([1]) }
t { Thread.current[:gcb2] = "v" + "al"; p Thread.current[:gcb2], Thread.current[:none] }
class Iv; def initialize = (@a = "s" + "t"; @b = [Cmp.new(1)]; @c = self); end
t { puts Iv.new.inspect.gsub(/0x\h+/, "XX"); puts [1, [Cmp.new(2), [nil]], "s"]; print Cmp.new(3), "\n"; p Cmp.new(4), Cmp.new(5) }
t { p Math.sqrt(IntObj.new(4)) rescue p $!.class; p Math.sqrt(4), Math.hypot(3, 4), Math.sqrt(2**70).class }
class Fl < Numeric; def to_f = (junk; 6.25); end
t { p Math.sqrt(Fl.new), Math.atan2(Fl.new, Fl.new), format("%.1f", Fl.new) }

# Module, Method, Binding
module GcB2; module In; V = "v" + "1"; end; end
t { p Object.const_get("GcB2::In::V"), GcB2.const_get("In::V"), GcB2.const_source_location("In").class }
t { Object.const_get("GcB2::In::V::W") }
t { o = Object.new; def o.sing(a, b = 1) = 1; m = o.method(:sing); puts m.inspect.gsub(/0x\h+/, "XX").sub(/ \S+:\d+>/, ">"); p m.unbind.class, m.arity, m.owner == o.singleton_class }
class GcB2A; def f = "a"; end; class GcB2B < GcB2A; def f = "b"; define_method(:g) { junk; f * 2 }; end
t { m = GcB2B.new.method(:f); p m.super_method.call, m.super_method.super_method, GcB2B.new.g, GcB2B.instance_method(:f).bind_call(GcB2B.new) }
t { b = binding; b.local_variable_set(:gcb2_new, "n" + "v"); p b.local_variable_get(:gcb2_new), b.eval("gcb2_new + s[0, 2]"), b.receiver, b.source_location.class, eval("1 + 1", b, StrObj.new("f.rb"), IntObj.new(7)) }
t { eval("raise 'at'", binding, "evf.rb", 42) }
St = Struct.new(:a, :b, keyword_init: true)
t { p St.new(a: "x" + "", b: Cmp.new(1)), St.members }
