# `super` from and into refined methods
class A; def m = [:A]; def n = [:An]; end
class B < A; def m = [:B, *super]; end
class D < B; end
module R1; refine(A) { def m = [:R1A, *super]; def n = [:R1An, *super]; def only = (super rescue $!.class) }; end
module R2; refine(B) { def m = [:R2B, *super] }; end
module R3; refine(A) { def m = [:R3A, *super] }; end
p D.new.m
using R1
p A.new.m, B.new.m, D.new.m, D.new.n, A.new.only
class B; def n = [:Bn, *super]; end          # this method is in the scope: its super sees R1
p B.new.n, D.new.n
using R2
p B.new.m, D.new.m
using R3
p A.new.m, B.new.m
# a refine block sees what was in force around it: super goes on there
module R4; refine(A) { def m = [:R4A, *super] }; end
using R4
p A.new.m, A.new.method(:m).super_method.call, A.new.method(:m).super_method.owner.inspect
# explicit arguments, blocks, keywords, zsuper with changed arguments
class E; def m(a, b = 2, *r, k: 0, &blk) = [a, b, r, k, blk&.call]; end
module RE
  refine E do
    def m(a, b = 3, *r, k: 9, &blk) = [super, super(a), super(a, b, k: 1) { :own }]
    def each2 = [1, 2].each { |x| return super() rescue return [$!.class, x] }
  end
end
using RE
p E.new.m(1), E.new.m(1, 2, 3, k: 4) { 5 }, E.new.each2
# prepends come after the refinement of the class, before the class; the refinement of a module before the module
module P; def m = [:P, *super]; end
module I; def m = [:I, *(defined?(super) ? super : [])]; end
class F; prepend P; include I; def m = [:F, *super]; end
module RF; refine(F) { def m = [:RF, *super] }; refine(P) { def m = [:RP, *super] }; refine(I) { def m = [:RI, *super] }; end
using RF
p F.new.m
# a module there twice, in lambdas and define_method too
module M; def m = ->{ [:M, *super()] }.call; define_method(:q) { [:Mq, *super()] }; end
class G; prepend M; def m = [:G]; def q = [:G]; end
class H < G; prepend M; def m = [:H, *super]; def q = [:H, *super]; end
module RM; refine(M) { def m = [:RM, *super]; define_method(:q) { [:RMq, *super()] } }; end
p H.new.m, H.new.q
using RM
p H.new.m, H.new.q, H.new.method(:m).call
m = H.new.method(:m); l = []; while m; l << [m.owner.inspect, m.call]; m = m.super_method; end; l.each { p _1 }
# in the singleton class
o = Object.new; def o.s = [:s]
O_S = Object.new; def O_S.s = [:own]
module RS; refine(O_S.singleton_class) { def s = [:RS, *super] }; end
using RS
p O_S.s, o.s
p((Object.new.m rescue $!.class))
module RN; refine(A) { def nosuper = super }; end
using RN
begin; A.new.nosuper; rescue NoMethodError => e; puts e.message.sub(/0x\h+/, "XX"); end
