# `using` by a name that is not a literal where it is called, and a refined respond_to? that calls super
class C; def f = "C"; end
module M; refine(C) { def f = "M" }; end
module N; refine(C) { def f = "N"; def g = "g" }; end
name = :using
c = C.new
p c.f
send(name, M)
p c.f
class K
  [[:using, N]].each { |n, m| send(n, m) }
  p C.new.f
  def k = C.new.g
end
p K.new.k, c.f
module R; refine(C) { def respond_to?(*) = super; def h = 1 }; end
using R
p c.respond_to?(:h), c.respond_to?(:zz), c.respond_to?(:f)
