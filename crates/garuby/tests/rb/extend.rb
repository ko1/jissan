# obj.extend(M): M's methods on that object only (its singleton class includes M).
module Greet
  def hi = "hi from #{name}"
end
module Loud
  def hi = super.upcase + "!"
end
class Person
  attr_reader :name
  def initialize(n) = @name = n
end
a, b = Person.new("a"), Person.new("b")
p a.extend(Greet).equal?(a)
p a.hi, b.respond_to?(:hi), a.is_a?(Greet), Person.include?(Greet)
a.extend(Loud)
p a.hi
module ClassMethods
  def build(*args) = new(*args)
end
class Person
  extend ClassMethods
end
p Person.build("c").name
module Util
  extend self
  def twice(x) = x * 2
end
p Util.twice(4)
o = Object.new
def o.hi = "own"
o.extend(Greet)
p o.hi
p((Object.new.extend(1) rescue [$!.class, $!.message]))
p((Object.new.extend rescue $!.class))
p((1.extend(Greet) rescue $!.class))
module IA; def w = :a; end
module IB; def w = :b; end
class IC; include IA, IB; end
p IC.new.w
o = Object.new
o.extend(IA, IB)
p o.w
