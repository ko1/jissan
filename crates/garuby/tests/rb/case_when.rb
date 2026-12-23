# case / when (opt_eqq): each kind of literal, class and Range against each kind of value, then
# with === and == redefined.
class Eq; def initialize(r) = @r = r; def ==(o) = @r; def inspect = "#<Eq #{@r.inspect}>"; end
class Str < String; end
class ToStr; def to_str = "abc"; def inspect = "#<ToStr>"; end
module Mod; end
class WithMod; include Mod; def inspect = "#<WithMod>"; end
class Sub < WithMod; end
ONCE = Object.new
def ONCE.inspect = "#<ONCE>"
def ONCE.is_a?(c) = true
def ints(x) = case x when 1 then :i1 when 2, 3 then :i23 when -5 then :m5 when 4611686018427387903 then :max when 4611686018427387904 then :big when -18446744073709551616 then :nbig end
def flos(x) = case x when 1.0 then :f1 when 2.5 then :f25 when 1e300 then :f300 when -0.0 then :zero end
def syms(x) = case x when :a then :sa when :b, :"c d" then :sb else :other end
def words(x) = case x when nil then :nil when true then :true when false then :false end
def strs(x) = case x when "abc" then :abc when "" then :empty when "d#{1 + 1}" then :d2 when "é" then :e end
def classes(x) = case x when Integer then :int when Str then :str when String then :string when Mod then :mod when Comparable then :cmp when NilClass, TrueClass then :nt when Class then :class end
def ranges(x) = case (Float === x && x.nan? ? 0 : x) when 1..3 then :r13 when 4...6 then :r45 when 10.. then :r10 when ..-10 then :rm10 when 6.5..7.5 then :rf when "a".."c" then :rs end
def mixed(x) = case (ToStr === x ? 0 : x) when 1, :a, nil, "abc" then :lit when Float then :flo when /b/ then :re when ->(v) { v == [1] } then :pr end
def splat(x, *l) = case x when *l, 9 then :in else :out end
def none(x) = case when x == 1 then :one when x then :true else :no end
def patt(x) = case x; in 1 | :a then :lit; in Integer => n then [:int, n]; in "abc" then :s; in nil then :nil; in 1.5 then :f; in [1, *] then :ary else :no end
def direct(x) = [1 === x, :a === x, nil === x, "abc" === x, Integer === x, (1..3) === x, 1.5 === x, true === x]
VALUES = [0, 1, 2, 3, 5, 6, 7, -5, 10, -10, -11, 2**62 - 1, 2**62, -2**64, 1.0, 2.5, 7.0, 1e300, -0.0, 0.0, Float::NAN, Float::INFINITY,
          :a, :b, :"c d", :zz, nil, true, false, "abc", "", "d2", "é", "b", Str.new("abc"), ToStr.new, [1], [], {}, 1..3, Integer, Mod, WithMod.new, Sub.new,
          Eq.new(true), Eq.new(false), Eq.new(nil), 1r, 1i, ONCE]
METHODS = %i[ints flos syms words strs classes ranges mixed none patt direct]
def try
  yield
rescue Exception => e
  "#{e.class}: #{e.message}"
end
def table = METHODS.map { |m| [m, VALUES.map { |v| try { send(m, v) } }] }
# each for one kind of value first
60.times { ints(2); flos(2.5); syms(:b); words(true); strs("d2"); classes(1); ranges(5); mixed(:a); patt(3); direct(1) }
first = table
VALUES.each_with_index { |v, i| p [Float === v && v.nan? ? "NaN" : v, *first.map { |_, r| r[i] }] }
40.times { table == first or raise "changed" }
p splat(1, 1, 2), splat(9, 1), splat(:a, 1, :a), splat(nil)
def counted(n)
  c = Hash.new(0)
  i = 0
  while i < n
    case i % 7
    when 0 then c[:zero] += 1
    when 1, 2 then c[:low] += 1
    when 3..4 then c[:mid] += 1
    else c[:hi] += 1
    end
    i += 1
  end
  c
end
p counted(700)
# a value whose == runs code, and one that raises
class Loud; def ==(o) = (puts "== #{o.inspect}"; o == 2); end
p ints(Loud.new), syms(Loud.new), words(Loud.new)
class Bad; def ==(o) = raise("no ==") ; end
p try { ints(Bad.new) }, try { syms(Bad.new) }
begin
  ints(Bad.new)
rescue => e
  puts e.backtrace[0][/in .*/], e.backtrace[-1][/in .*/]
end
# redefined, and put back
def all = [ints(1), ints(2), ints(:a), flos(1.0), syms(:a), syms(1), words(nil), words(1), words(false), strs("abc"), classes(1), classes("s"), ranges(2), ranges(5), direct(1)]
50.times { all }
p all
def redefine(klass, name, body)
  klass.class_eval do
    alias_method :saved, name if method_defined?(name)
    define_method(name, &body)
  end
  p [klass, name, all, all == all]
  40.times { all }
  p all
ensure
  klass.class_eval do
    alias_method name, :saved
    remove_method :saved
  end
  p all
end
[Integer, Symbol, NilClass, FalseClass, String, Float].each { |k| redefine(k, :===, ->(o) { :new }) }
[Symbol, NilClass, String].each { |k| redefine(k, :==, ->(o) { 1.equal?(o) || o.nil? }) }
redefine(Range, :===, ->(o) { o == 5 })
class << Integer; def ===(o) = o == "s"; end
p classes(1), classes("s")
50.times { classes(1) }
class << Integer; remove_method :===; end
p classes(1), classes("s")
module Kernel
  alias old_eqq ===
  def ===(o) = o == :kernel
end
p all, ints(:kernel)
module Kernel
  alias === old_eqq
end
p all
