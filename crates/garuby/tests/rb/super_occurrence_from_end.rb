# Which occurrence of its module a method runs as: counted from the end of the ancestors, kept by Procs; a
# method given to define_method (2026-12-24, second review of ref-1)
class C0_1; def a = [:C0_1]; end
module M3_1; def a = [:M3_1, super]; end
class C1_1 < C0_1; prepend M3_1; def a = [:C1_1, super]; end
module M1_1; def a(o = nil) = o ? o.instance_exec { super() } : [:M1_1, super()]; end
class C1_1; prepend M1_1; end
class C2_1 < C1_1; prepend M3_1; end
$n = 0
p C1_1.new.a(C2_1.new)
module M_2; def lam = -> { [:lam, super()] }; def run = (yield; [:run, super()]); end
class A_2; def lam = [:Alam]; def run = [:Arun]; end
class B_2 < A_2; include M_2; end
l = B_2.new.lam
class B_2; def lam = [:Blam, super]; end
B_2.prepend M_2
p((l.call rescue $!.class))
class B2_2 < A_2; include M_2; def run = [:B2_2, super]; end
p B2_2.new.run { B2_2.prepend M_2 }
module M_3; def o = [:o, (super rescue :none)]; alias a o; end
class A_3; include M_3; end
class C_3 < A_3; define_method(:a, M_3.instance_method(:a)); end
p C_3.new.a
module Lb_4; def lb = raise("lb"); end
class Lc_4; define_method(:lb, Lb_4.instance_method(:lb)); define_method(:lc, Lb_4.instance_method(:lb)); end
begin; Lc_4.new.lb; rescue => e; puts e.backtrace[0][/in .*/]; end
begin; Lc_4.new.lc; rescue => e; puts e.backtrace[0][/in .*/]; end
class Ld_4 < Lc_4; define_method(:le, Lc_4.instance_method(:lb)); end
begin; Ld_4.new.le; rescue => e; puts e.backtrace[0][/in .*/]; end
class Lp_4; def lp = raise("x"); end; class Lq_4 < Lp_4; define_method(:lp, Lp_4.instance_method(:lp)); end
begin; Lq_4.new.lp; rescue => e; puts e.backtrace[0][/in .*/]; end
class A_5; def x = :Ax; end
class B_5 < A_5; def x = -> { super() }; end
class Z_5; def x = :Zx; end
module M_5; def y = proc { super() }; end
class A_5; def y = :Ay; end
class C_5 < A_5; include M_5; end
class Z_5; def y = :Zy; end
p((Z_5.new.instance_exec(&C_5.new.y) rescue $!.class))
