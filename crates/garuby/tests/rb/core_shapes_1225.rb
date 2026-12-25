# What reflection says of a core method that is written in Ruby here (docs/lazy-core.md 4): CRuby's owner and arguments,
# before and after its first use; and the conversions, whose methods are looked up through a cache, after a definition.
def show(m) = p([m.name, m.owner, m.parameters, m.arity])
show Class.instance_method(:clone)
show Module.instance_method(:clone)
show Object.instance_method(:clone)
show Object.new.method(:clone)
show String.instance_method(:unpack)
show Set.instance_method(:freeze)
show Float.instance_method(:div)
show Integer.instance_method(:finite?)
show 7.0.method(:remainder)
show Comparable.instance_method(:clamp)
show Comparable.instance_method(:between?)
p 3.between?(1, 4), 7.0.div(2)
show Comparable.instance_method(:between?)
show Float.instance_method(:div)
class Set
  def freeze = super
end
class Float
  def div(other, by: 1) = by
end
show Set.instance_method(:freeze)
show Float.instance_method(:div)
module Comparable
  def between?(low, high) = :mine
end
show Comparable.instance_method(:between?)

class Q; end
q = Q.new
def two(q)
  a, b = q
  [a.class, b]
end
conv = lambda do
  r = [two(q), [*q].size, Array(q).size, [[q]].each { |(x, y)| break y }]
  r << (1 + q rescue $!.class) << ([5, 6][q] rescue $!.class) << (("a" + q) rescue $!.class)
end
3.times { p conv.() }
class Q; def to_ary = [1, 2]; end
3.times { p conv.() }
class Q; def to_a = [1, 2, 3]; def to_int = 1; def to_str = "s"; def coerce(o) = [o, 10]; end
p conv.()
class Q; undef to_ary; undef to_int; end
p conv.()
class Q; remove_method :to_a; def respond_to_missing?(m, all) = m == :to_ary; def method_missing(m, *) = m == :to_ary ? [7, 8] : super; end
2.times { p conv.() }
class Q; def respond_to?(m, all = false) = false; end
p conv.()
q.define_singleton_method(:respond_to?) { |m, all = false| m == :to_ary }
p conv.()
