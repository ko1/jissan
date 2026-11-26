# constants in classes and modules, A::B, lexical scope
X = 1
module Outer
  X = 2
  Y = 20
  class Inner
    X = 3
    def x = X
    def y = Y
    def top = ::X
    def blk = [1].map { X + Y }
  end
  def self.x = X
  module Deep
    def self.y = Y
  end
end
p X
p Outer::X
p Outer::Inner::X
p Outer::Inner.new.x
p Outer::Inner.new.y
p Outer::Inner.new.top
p Outer::Inner.new.blk
p Outer.x
p Outer::Deep.y
p Outer::Inner
p Outer::Deep
p Outer::Inner.name

class Outer::Inner
  Z = 4
  def z = [Z, Outer::Inner::Z]
end
p Outer::Inner.new.z
# reopened with a scoped name: X is not looked up in Outer lexically
class Outer::Inner
  def yy
    Y
  rescue NameError => e
    e.message
  end
end
p Outer::Inner.new.yy

module Outer
  class Inner2 < Inner
    def x2 = X
  end
end
p Outer::Inner2.new.x2
p Outer::Inner2.new.x
Outer::W = 5
p Outer::W

# a constant of a superclass and of an included module
class Base
  LIMIT = 10
end
class Sub < Base
  def limit = LIMIT
end
p Sub.new.limit
p Sub::LIMIT
module Mixin
  M = :m
end
class WithMixin
  include Mixin
  def m = M
end
p WithMixin.new.m

begin
  Outer::Nope
rescue NameError => e
  p e.message
end
begin
  Nope
rescue NameError => e
  p e.message
end
class Outer::Inner
  def nope = Nope
end
begin
  Outer::Inner.new.nope
rescue NameError => e
  p e.message
end
begin
  1::X
rescue TypeError => e
  p e.message
end
p Comparable
p ::Integer
