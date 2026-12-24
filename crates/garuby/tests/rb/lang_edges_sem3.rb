# Found by ruby/spec's language files: `**nil`, `_` twice and super, blocks with keywords and one Array,
# defined? and respond_to_missing?, rescue of no class, to_ary through respond_to?, private constants.
def t(n) = (r = begin; yield; rescue Exception => e; [e.class, e.message.lines.first.chomp]; end; puts "#{n}: #{r.inspect}".gsub(/0x\h+/, "XX").gsub(%r{/\S*/(?=lang_edges)}, ""))
@iv = 1; $gv = 1; lv = 1
t(:frz) { [defined?(self), defined?(nil), defined?([1]), defined?(@iv), defined?($gv), defined?(lv), defined?(String), defined?(puts), defined?(a = 1), defined?(1.to_s)].map(&:frozen?) }
def kw(*a, **k) = [a, k]
t(:nilsplat) { kw(**nil) }
t(:nilsplat2) { [kw(1, **nil), {**nil}, {a: 1, **nil}, kw(a: 1, **nil)] }
n = nil
t(:nilsplat3) { [kw(1, **n), {**n}, {a: 1, **n, b: 2}, kw(a: 1, **n)] }
t(:nilsplat4) { x = {b: 1}; [kw(**x), {**x, **n}] }
t(:nilsplat5) { kw(**1) }
t(:nilsplat6) { {**1} }
class SK; def to_hash = {q: 1}; end
t(:nilsplat7) { [kw(**SK.new), {**SK.new}] }
class CC; end; module MO; end; CV = 1
t(:c1) { class CV; end }
t(:c2) { class MO; end }
t(:c3) { module CC; end }
t(:c4) { module CV; end }
t(:c5) { class CC < String; end }
t(:c5m) { begin; class CC < String; end; rescue TypeError => e; e.message; end }
t(:c3m) { begin; module CC; end; rescue TypeError => e; e.message; end }
t(:c1m) { begin; class CV; end; rescue TypeError => e; e.message; end }
t(:c1s) { begin; class Integer < String; end; rescue TypeError => e; e.message; end }
t(:c1i) { begin; module String; end; rescue TypeError => e; e.message; end }
class P1; def m(*a) = a; def k(a, b, c = 3) = [a, b, c]; end
class P2 < P1; def m(_, _) = super; end
class P3 < P1; def m(_, _); _ = 9; super; end; end
class P4 < P1; def k(_, _, _ = 7) = super; end
class P5 < P1; def m(_, *_) = super; end
t(:zs) { [P2.new.m(1, 2), P3.new.m(1, 2), P4.new.k(1, 2), P5.new.m(1, 2, 3)] }
def y1 = yield([1, 2])
def y2 = yield([1, {a: 1}])
def y3 = yield([[1, 2]])
t(:ya) { y1 { |a, **k| [a, k] } }
t(:yb) { y1 { |*a, **k| [a, k] } }
t(:yc) { y1 { |a, b = 5, **k| [a, b, k] } }
t(:yd) { y1 { |a = 5, **k| [a, k] } }
t(:ye) { y1 { |a = 5, b = 6, **k| [a, b, k] } }
t(:yf) { y1 { |a, k: 1| [a, k] } }
t(:yg) { y2 { |a, **k| [a, k] } }
t(:yh) { y2 { |a, *r, **k| [a, r, k] } }
t(:yi) { y1 { |a, | a } }
t(:yj) { y1 { |a, *| a } }
t(:yk) { y1 { |*a, b, **k| [a, b, k] } }
t(:yl) { y1 { |a = 1| a } }
t(:ym) { y1 { |(a, b), **k| [a, b, k] } }
t(:yn) { proc { |a, **k| [a, k] }.call([1, 2]) }
t(:yo) { proc { |*a, **k| [a, k] }.call([1, 2]) }
t(:yp) { proc { |a, **k| [a, k] }.call([1, {b: 2}]) }
t(:yq) { [[1, 2]].each { |a, **k| p [a, k] } }
t(:yr) { [[1, 2]].map { |a, k: 2| [a, k] } }
t(:ys) { {a: 1}.map { |a, **k| [a, k] } }
t(:yt) { y1 { |a, b, **nil| [a, b] } }
t(:yu) { y1 { |a, **nil| [a] } }
t(:yv) { y1 { |**k| k } }
t(:yw) { y1 { |k: 1| k } }
t(:yx) { [[1, 2]].each_with_index.map { |a, **k| [a, k] } }
t(:lb) { lambda { |a, | a }.call(1) }
class NC; Foo = 1; Bar = Class.new; private_constant :Foo, :Bar; def self.const_missing(n) = [:cm, n]; end
t(:pc1) { NC::Foo }
t(:pc4) { class NC; class Bar; self; end; end }
class ND; Bar = Class.new; private_constant :Bar; end
t(:pc5) { ND::Bar }
t(:pc6) { class ND::Bar; end }
t(:cv1) { eval("@@top") }
class CVa; end
class CVb < CVa; @@ov = :sub; def self.g = @@ov; end
class CVa; @@ov = :sup; end
t(:cv2) { CVb.g }
class RN; def respond_to?(n, p = false) = ($q = [n, p]; false); def to_ary = [1, 2]; def to_a = [3, 4]; end
t(:ma1) { a, b = RN.new; [a.class, b, $q] }
t(:ma2) { $q = nil; [[*RN.new].size, $q] }
t(:ma3) { $q = nil; r = RN.new; def r.x = yield(self); r.x { |a, b| [a.class, b, $q] } }
class RM; def respond_to_missing?(n, p) = n == :to_ary || n == :foo; def method_missing(n, *) = n == :to_ary ? [5, 6] : super; end
t(:ma4) { a, b = RM.new; [a, b] }
t(:ma5) { r = RM.new; [defined?(r.foo), defined?(r.bar), r.respond_to?(:foo)] }
t(:res1) { begin; raise "x"; rescue "str"; 1; end }
t(:res2) { begin; raise "x"; rescue *[1]; 1; end }
t(:res3) { begin; raise "x"; rescue nil; 1; end }
t(:vis1) { Class.new { private; [1].each { def vv = 1 } }.private_instance_methods(false) }
t(:vis2) { Class.new { def mk = (Class.new { private; define_method(:zz) { } ; [1].each { def z2 = 1 } }.private_instance_methods(false).sort) }.new.mk }
t(:al) { o = Object.new; class << o; def value = 1; alias __value value; end; [o.methods(false), o.singleton_methods, o.methods - Object.instance_methods, o.public_methods(false).first(2)] }
b = binding
t(:num) { [1].each { _1; $bb = binding }; $bb.local_variable_get(:_1) }
t(:num2) { $bb.local_variable_set(:_1, 1) }
t(:num3) { $bb.local_variable_defined?(:_1) }
module Cm; def self.name = "x"; end
t(:ur2) { Module.new::NOPE }
t(:ur3) { Class.new::NOPE }
class Mc; class << self; def ham = 1; class << self; def ham2 = 2; end; end; end

o = Object.new
t(:dyn) { k = Class.new { def foo = :foo }; x = k.new; x.define_singleton_method(:foo) { super() }; x.foo }
Dir.pwd
p "a".encoding
