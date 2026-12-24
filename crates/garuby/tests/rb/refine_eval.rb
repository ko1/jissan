# `using` and refinements in the code of eval, and in Bindings
class C; def f = "C"; end
module M; refine(C) { def f = "M" }; end
module N; refine(C) { def f = "N(#{super})" }; end
c = C.new
p eval("c.f"), eval("using M; c.f"), c.f, eval("c.f")
b = binding
p eval("using M; c.f", b), eval("c.f", b), b.eval("c.f")
b2 = binding
p b2.eval("c.f")
def m(c) = [eval("c.f"), binding.eval("c.f"), (eval("using N") rescue $!.message)]
p m(c)
class K
  using N
  C1 = C.new
  p eval("C1.f"), binding.eval("C1.f"), instance_eval("C1.f"), class_eval("C1.f"), C1.instance_eval("f"), C1.instance_eval { f }
  class_eval("def viaeval = C1.f; def nested = [1].map { eval('C1.f') }")
  B = binding
  def self.bind = binding
end
p K.new.viaeval, K.new.nested, K::B.eval("C1.f"), K.bind.eval("C1.f"), c.f
p K.class_eval("C1.f"), K.class_eval { C1.f rescue C.new.f }
x = Module.new { module_eval("using M; p C.new.f; X = 1; p X"); p C.new.f }
p eval("[1].map { using N; c.f }"), c.f
p eval("def later(c) = c.f; using N; def later2(c) = c.f; [later(c), later2(c)]")
p later(c), later2(c)
src = "c.f"
2.times { p eval(src) }
using M
p eval(src), eval(src, b), eval(src, b2), binding.eval(src)
3.times { |i| using N if i == 1; p eval(src) }
z = binding
p z.local_variable_get(:src), z.eval("[c].map(&:f)"), z.eval('"#{c.f}"')
begin; Module.new.instance_eval("using M"); rescue => e; p e.class; end
p TOPLEVEL_BINDING.eval("C.new.f")
