# A module's own includes and prepends come with it into the ancestors (CRuby's order).
module A; def a = "A#a"; def who = "A"; X = 1; end
module B; include A; def b = "B#b"; def who = "B+" + super; end
module P0; def who = "P0+" + super; end
module C0; prepend P0; include B; def who = "C0+" + super; end
class K; include C0; def who = "K+" + super; end
p K.ancestors.take(6)
p K.new.who, K.new.a, K.new.b
p K.include?(A), K.include?(B), K.include?(P0)
p K::X
class K; def x = X; end
p K.new.x
p K.const_get(:X)
p K.new.is_a?(A)

# Already in the ancestors: skipped; in the class's own list: the next ones go after it.
module M1; end
module M2; end
module M3; include M1; include M2; end
class S; include M2; end
class T < S; include M1; include M3; end
p T.ancestors.take(5)
class U; include M1; end
class U; include M3; end
p U.ancestors.take(4)

# Including into a module that is already included elsewhere (Ruby 3.0).
module L1; end
module L2; def l2 = :l2; end
class V; include L1; end
module L1; include L2; end
p V.ancestors.take(3), V.new.l2
module L3; def l3 = :l3; end
module L1; prepend L3; end
p V.ancestors.take(4), V.new.l3

# extend brings the chain too.
o = Object.new
o.extend(B)
p o.singleton_class.ancestors.drop(1).take(2), o.a

# Cycles are refused.
module Y1; end
module Y2; include Y1; end
begin
  module Y1; include Y2; end
rescue ArgumentError => e
  p e.message
end
begin
  module Y1; include Y1; end
rescue ArgumentError => e
  p e.message
end
begin
  module Y1; prepend Y2; end
rescue ArgumentError => e
  p e.message
end
p Y1.ancestors, Y2.ancestors

# Prepending twice, and a module twice through two paths.
module Q; end
class W; prepend Q; prepend Q; end
p W.ancestors.take(2)
module R1; include Comparable; end
class Z; include Comparable; include R1; end
p Z.ancestors.take(4)
