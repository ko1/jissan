# What a review of the refinements found (2026-12-24).
using Module.new
class B < BasicObject
  def method_missing(n, *a) = :mm
  def f = "x#{1}"
end
p B.new.f
module RI; refine(Integer) { def z = 1 }; end
using RI
class BB < BasicObject
  def f = foo
  def g(x) = x + 1
  def h = self == 1
  def i = !self
end
p BB.new.g(1), BB.new.h, BB.new.i
p((BB.new.f rescue $!.class))
