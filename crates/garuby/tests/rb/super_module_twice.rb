# `super` in a lambda or a define_method method of a module that is prepended twice.
#   module M; def m = ->{ [:M, *super()] }.call; end;  class C; prepend M; ...; class SC < C; prepend M; ...
#   actual (garuby 6f377da):  SystemStackError (super went back to the first M)
#   expected:                 [:M, :SC, :M, :C]
module M; def m = ->{ [:M, *super()] }.call; def k = [1].map { [:Mk, *super()] }.first; end
class C; prepend M; def m = [:C]; def k = [:C]; end
class SC < C; prepend M; def m = [:SC, *super]; def k = [:SC, *super]; end
p SC.new.m, SC.new.k
module N; define_method(:n) { [:N, *super()] }; define_method(:l) { -> { [:Nl, *super()] }.() }; end
class C2; prepend N; def n = [:C]; def l = [:C]; end
class SC2 < C2; prepend N; def n = [:SC, *super]; def l = [:SC, *super]; end
p SC2.new.n, SC2.new.l
o = SC.new; r = nil
1_000.times { r = o.m }
p r
# a module's method bound to an object that does not have the module: its super is the object's own
module P; def x = [:P, *super]; end
class D; def x = [:D]; end
class E; include P; end
p P.instance_method(:x).bind_call(D.new), P.instance_method(:x).bind(D.new).call
