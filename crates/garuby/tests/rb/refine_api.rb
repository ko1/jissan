$VERBOSE = nil
class C; def f; "C"; end; def priv; end; end
module M; refine(C) { def f; "M"; end; def g(x=1); "Mg"; end; def self.sing; f = 1; self; end; X = 1 } end
using M
c = C.new
p :f.to_proc.call(c)
pr = :g.to_proc
p((pr.call(c) rescue $!.message))
puts C.instance_method(:g).inspect[/.*\)/]
puts c.method(:g).inspect[/.*\)/], c.method(:g).unbind.inspect[/.*\)/]; p c.method(:g).owner, c.method(:g).receiver.class
puts c.method(:f).super_method.inspect[/.*\)/]
p c.method(:g).super_method
p c.method(:g) == c.method(:g)
p M.const_defined?(:X), Object.const_defined?(:X)
p M.refinements[0].instance_methods(false)
p (method(:using) rescue $!.message)
module N; refine(C) { def f; "N"; end }; end
m = method(:using)
begin; m.call(N); p c.f; rescue => e; p e.class, e.message; end
module N2; refine(C) { def f; "N2"; end }; end
begin; send(:using, N2); p c.f; rescue => e; p e.class, e.message; end
module N3; refine(C) { def f; "N3"; end }; end
begin; public_send(:using, N3); p c.f; rescue NoMethodError => e; p e.class, e.message; end
begin; __send__("using", N3); p c.f; rescue => e; p e.class, e.message; end
module N4; refine(C) { def f; "N4"; end }; end
module Z; p C.new.f; end
module N5; refine(C) { def f; "N5"; end }; end
eval("using N5"); p c.f
p eval("using N5; c.f")
eval("using N5", binding); p c.f
module N6; refine(C) { def f; "N6"; end }; end
[1].each { using N6; p c.f }; p c.f
module N7; refine(C) { def f; "N7"; end }; end
C.class_eval { using N7; p new.f } rescue p $!.message
p c.f
C.class_eval("using N7; p new.f") rescue p $!.message
p c.f
c.instance_eval { p f } 
module N8; refine(C) { def f; "N8" ; end } ; end
o = Class.new { using N8; define_method(:t) { C.new.f }; def u; C.new.f; end }
p o.new.t, o.new.u, c.f
module Nest; refine(C) { p self; refine(Integer) { def nn; :nn; end } rescue p $!.class, $!.message.lines[0]; def q; 1.nn; end }; end
p Nest.refinements
using Nest
p((c.q rescue $!.message))
module Imp; def imp; "#{f}/#{1 + 1}/#{[self].map(&:f)}/#{helper}"; end; def helper; "h"; end; end
module Imp2; include Imp; attr_reader :zz; end
module I1; refine(C) { import_methods Imp; def f; "If"; end }; end
using I1
p c.imp
module I3; refine(C) { import_methods Kernel rescue p $!.class }; end
module I4; refine(C) { p import_methods(Module.new { def aa; 1; end }).equal?(self);  import_methods(3) rescue p $!.class, $!.message }; end
begin; M.refinements[0].import_methods Imp; rescue NoMethodError; p $!.message; end
module Blk; refine(Array) { def each2(&b); each(&b); end; def sum2; s = 0; each { |x| s += x.dbl }; s; end }; refine(Integer) { def dbl; self * 2; end }; end
using Blk
p [1, 2].sum2
module Late; refine(C) { def late1; late2; end }; end
using Late
module Late; refine(C) { def late2; "late2"; end }; end
p c.late1, c.late2
module Late; refine(String) { def slate; "slate"; end }; end
p(("x".slate rescue $!.class))
class Sub < C; def f; "Sub(#{super})"; end; end
p Sub.new.f
class Sub2 < C; end
p Sub2.new.f
class C; prepend Module.new { def f; "Pre(#{super})"; end }; end
p c.f
module Pv; refine(C) { private def hid; 1; end; def callhid; hid; end; def f; "Pv:" + super; end; private :f }; end
using Pv
p c.callhid, (c.hid rescue $!.message), (c.f rescue $!.message), c.send(:f), c.send(:hid)
module Al; refine(C) { alias f3 f; alias_method :f4, :f; attr_accessor :acc; define_method(:dm) { |x| "dm#{x}#{f3}" }; def mm(...) = dm(...); undef f3 }; end
using Al
p c.f4, (c.f3 rescue $!.class), (c.acc = 3), c.acc, (c.dm(1) rescue $!.class), (c.mm(2) rescue $!.class)
p C.instance_methods(false).sort
c2 = c.dup
p c2.f4
module Gk; refine(C.singleton_class) { def cm; "cm"; end }; end
using Gk
p C.cm, Sub.cm
module Cv; @@cv = 1; X9 = 9; refine(C) { def cv; [@@cv, X9, Module.nesting]; end }; end
using Cv
p c.cv
class Outer; def oc; [C.new.cv, Module.nesting]; end; end
p Outer.new.oc
module MM2; refine(C) { def method_missing(n, *a); "mm #{n}"; end; def respond_to_missing?(*) = true }; end
using MM2
p [(c.zork rescue $!.class), c.respond_to?(:zork)]
p Module.used_modules.size
def kw(a, k: 1, &b) = [a, k, b&.call]
module Kw; refine(C) { def kk(a, *r, k: 1, **o, &b) = [a, r, k, o, b&.call]; def yy = yield(self) }; end
using Kw
p c.kk(1, 2, k: 3, z: 4) { 5 }
p c.kk(*[1, 2], **{k: 9}), c.yy { |x| x.f4 }, c&.kk(1)
p proc { c.f4 }.call, ->{ c.f4 }.()
p c.then(&:f4), [c].map(&:f4), [c].each_with_object([]).map { |x, _| x.f4 }
