# where and when `using` takes effect
class C; def f; "C"; end; def g; "Cg"; end; end
module M; refine(C) { def f; "M"; end }; end
module N; refine(C) { def f; "N(#{super})"; end; def g; "Ng"; end }; end
def before(c) = c.f
early = proc { |c| c.f }
early_l = ->(c) { c.f }
c = C.new
p c.f
p Module.used_modules, Module.used_refinements
r = []
2.times { |i| r << c.f; using M if i == 0; r << c.f }
p r
p c.f, before(c), early.call(c), early_l.(c)
def after(c) = c.f
p after(c)
class Foo
  p "".then { C.new.f }
  def m(c) = c.f
  p Module.used_modules, Module.used_refinements
end
p Foo.new.m(c)
p Module.used_modules
using N if false
p c.g
using N
p c.f, c.g, after(c), before(c), Foo.new.m(c)
p Module.used_modules, Module.used_refinements
class Foo; def m2(c) = [c.f, c.g]; end
p Foo.new.m2(c)
p [1].map { c.f }
def meth; using M; end
begin; meth; rescue => e; p e.class, e.message; end
begin; self.meth; rescue => e; p e.class, e.message; end
def um; self.class.send(:using, M); end
begin; um; rescue Exception => e; p e.class, e.message.lines.first; end
module Q
  begin; using 3; rescue => e; p e.class, e.message; end
  begin; using C; rescue => e; p e.class, e.message; end
  begin; refine(C); rescue => e; p e.class, e.message; end
  begin; refine(3) { }; rescue => e; p e.class, e.message; end
  begin; refine(C, &proc { }); rescue => e; p e.class, e.message; end
  begin; refine(C, &:x); rescue => e; p e.class, e.message; end
  p using(M).equal?(self)
  p C.new.f
end
begin; Q.using M; rescue NoMethodError => e; p e.message; end
begin; Q.send(:using, M); rescue => e; p e.class, e.message; end
begin; using 3; rescue => e; p e.class, e.message; end
begin; using; rescue => e; p e.class, e.message; end
begin; using C; rescue => e; p e.class, e.message; end
p using(M).inspect
p Module.private_method_defined?(:refine), Module.private_method_defined?(:using), Module.method_defined?(:refinements)
p Module.private_instance_methods(false).include?(:using)
p self.private_methods(false).include?(:using)
class NotMod; begin; refine(C) {}; rescue NoMethodError => e; puts e.message; end; end
class Kl
  using N
  p C.new.g
end
p M.refinements, N.refinements, C.refinements rescue p $!.message
p M.refinements[0].class, Refinement.superclass, Refinement.instance_methods(false).sort, Refinement.private_instance_methods(false).sort
p M.refinements[0].target
begin; p M.refinements[0].refined_class; rescue NoMethodError; puts $!.message; end
R0 = M.refinements[0]
p R0, R0.name, R0.to_s, R0.ancestors, R0.instance_methods.include?(:f), R0.instance_methods(false)
begin; Refinement.new; rescue NoMethodError; puts $!.message; end
begin; C.include R0; rescue => e; p e.class, e.message; end
begin; C.prepend R0; rescue => e; p e.class, e.message; end
begin; c.extend R0; rescue => e; p e.class, e.message; end
begin; R0.include Comparable; rescue => e; p e.class, e.message; end
begin; R0.prepend Comparable; rescue => e; p e.class, e.message; end
begin; R0.send :include, Comparable; rescue => e; p e.class, e.message; end
begin; R0.send :append_features, C; rescue NoMethodError => e; puts e.message; end
begin; R0.send :prepend_features, C; rescue NoMethodError => e; puts e.message; end
begin; R0.send :extend_object, C; rescue NoMethodError => e; puts e.message; end
am = Module.new { refine(C) { def z; :z; end; p self.inspect.sub(/0x\h+/, "XX") } }
using am
p c.z
p M.instance_methods, M.ancestors
p Class.new.instance_method(:object_id).owner
module Und; refine(C) { undef_method :g rescue p $!; def h; :h; end; undef h }; end
using Und
begin; p c.g; rescue NoMethodError => e; puts e.message; end
begin; p c.h; rescue NoMethodError => e; puts e.message; end
module Er; refine(C) { def boom; raise "x"; end; def loc; __method__; end; private def pv; end } ; end
using Er
begin; c.boom; rescue => e; puts e.backtrace.map { |l| l[/[^\/]*$/] }; end
p c.loc
begin; c.pv; rescue NoMethodError => e; puts e.message; end
begin; c.nope; rescue NoMethodError => e; puts e.message; end
