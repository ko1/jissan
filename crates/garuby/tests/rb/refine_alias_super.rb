# `super` in an alias made in a refinement of a method of the class refined
class K; def m0(x) = [:k0, x]; def m3(x) = [1, x]; def s = :s; end
class K1 < K; def m3(x) = [:k1, super]; define_method(:d) { [:d, (super() rescue :none)] }; def bt = raise("x"); end
module R; refine(K1) { alias m0 m3; alias d2 d; alias_method :s2, :s; alias bt2 bt; alias sz m3; def m3(x) = [:r, super] }; end
using R
o = K1.new
p o.m0(5), o.m3(5), o.d2, o.s2, o.sz(1)
begin; o.bt2; rescue => e; puts e.backtrace[0][/in .*/]; end
p o.method(:m0).owner.inspect, o.method(:m0).super_method&.call(1)
# Method#super_method of an alias goes on from the method it was made of, by its name
class P1; def m = :p1; def m2x = :x; end
class P4 < P1; alias m2 m; alias m2x m; def m = :p4; end
p P4.instance_method(:m2).super_method, P4.new.method(:m2).super_method, P4.new.method(:m2x).super_method&.call, P4.new.method(:m).super_method.call
module Ms; def foo = [:Ms, super]; end
class Oo; def foo = [:Oo]; end
class Co < Oo; include Ms; alias qux foo; end
x = Co.new.method(:qux); n = 0
while x && n < 6; p [x.owner, x.name, x.call]; x = x.super_method; n += 1; end
