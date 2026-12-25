# `super` in methods and blocks of scopes with other refinements, called by turns.
class A; def m = :A; def n = :An; end
class B < A; def m = [:B, super]; end
def hot(o, k = :m) = 40.times.map { o.__send__(k) }.uniq
p hot(B.new)
module R1; refine(A) { def m = [:R1, super]; def n = [:R1n, super] }; end
module R2; refine(A) { def m = [:R2, super]; def n = [:R2n, super] }; end
module R3; refine(B) { def m = [:R3, super] }; end
p hot(B.new)
# the same owner and name, two scopes: the body is a block of each
S1 = Module.new { eval("using R1; X1 = proc { [:x, super()] }") rescue p $!.class }
class C < A; end
src = "module %s; using %s; Object.const_set(:%s, proc { [:x, super()] }); end"
begin
  eval(src % %w[Z1 R1 P1], TOPLEVEL_BINDING.dup)
  eval(src % %w[Z2 R2 P2], TOPLEVEL_BINDING.dup)
rescue => e
  p e.class, e.message
end
def two(o) = [P1, P2].map { |b| o.instance_exec(&b) rescue $!.class } if defined?(P1)
eval("using R1\nclass D < A; def m = [:D, super]; def n = [:D, super]; end\np hot(D.new), hot(D.new, :n)")
eval("using R2\nclass E < D; def m = [:E, super]; end\np hot(E.new), hot(D.new)")
eval("using R3\np B.new.m, hot(B.new)\nclass F < B; def m = [:F, super]; end\n3.times { p F.new.m, B.new.m }")
# one class, the method taken from two scopes by turns
f1 = eval("using R1\nm = Module.new { def m = [:M, super] }; m")
f2 = eval("using R2\nm = Module.new { def m = [:M, super] }; m")
g = Class.new(A) { include f1 }
h = Class.new(A) { include f2 }
p 40.times.map { [g.new.m, h.new.m] }.uniq
using R1
p hot(B.new), hot(D.new), B.new.m
class B; def n = [:Bn, super]; end
p hot(B.new, :n), hot(E.new)
