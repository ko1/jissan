# What a review of the refinements found (2026-12-24).
module M0; def b = [:M0, (super rescue 0)]; end
module M1; prepend M0; def b = [:M1, (super rescue 0)]; end
class C; include M1; end
class D; prepend M1; def b = :D; end
module R; refine(M1) { def b = [:r, super] }; end
using R
p C.new.b, D.new.b
M2 = Module.new { include M1 }
class E; include M2; end
p E.new.b, C.new.method(:b).owner, C.new.send(:b)
p C.new.method(:b).super_method.call
class T3; def c = [:C]; end
module T0; refine(T3) { def c = 0 }; end
module T1; refine(T3) { def c = 1 }; end
using T0
using T1
module T0; refine(T3) { def c = ($n += 1) > 9 ? :loop : [:T0, super] }; end
module T1; refine(T3) { def c = ($n += 1) > 9 ? :loop : [:T1, super] }; end
$n = 0; p T3.new.c
