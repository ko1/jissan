# singleton methods of classes, inherited
class Base < StandardError
  def self.make
    new
  end
  def self.kind
    :base
  end
  def self.twice(x)
    kind == :base ? x * 2 : x * 3
  end
end
class Derived < Base
  def self.kind
    :derived
  end
end
p Base.kind
p Derived.kind
p Base.twice(5)
p Derived.twice(5)
p Derived.make.class
p Base.class
p Derived.superclass
begin
  Integer.nope
rescue NoMethodError => e
  p e
end
begin
  Base.nope
rescue NoMethodError => e
  p e
end

# super
class A < StandardError
  def hello(x)
    x + 1
  end
  def plain
    10
  end
  def self.create
    :a_create
  end
end
class B < A
  def hello(x)
    super(x * 10) + 1000
  end
  def plain
    super + 5
  end
  def self.create

    super
  end
end
class C < B
  def hello(x)
    super
  end
end
b = B.new
p b.hello(2)
p b.plain
p C.new.hello(3)
p B.create
class D < StandardError
  def m
    super
  end
end
begin
  D.new.m
rescue NoMethodError => e
  p e
end

# super passes the block
class P < StandardError
  def each_twice
    yield 1
    yield 2
  end
end
class Q < P
  def each_twice
    super
    yield 3
  end
end
Q.new.each_twice { |i| p i }
class R < P
  def each_twice
    super { |i| p i * 100 }
  end
end
R.new.each_twice { |i| p :never }

# modules, include, module functions
module Greet
  def greet
    hello_value + 1
  end
  def self.version
    42
  end
end
module Loud
  def greet
    super * 10
  end
end
class Person < StandardError
  include Greet
  def hello_value
    6
  end
end
class Shouter < Person
  include Loud
end
p Person.new.greet
p Shouter.new.greet
p Greet.version
p Person.include?(Greet)
p Shouter.include?(Greet)
p Person.include?(Loud)
p Greet === Person.new
p Loud === Person.new
p Person.new.is_a?(Greet)
p Greet.class
p Person.class
p Greet
begin
  class Bad < Greet
  end
rescue TypeError => e
  p e
end

# methods in a module and Integer
module Doubler
  def double
    self * 2
  end
end
class Integer
  include Doubler
end
p 21.double

# a block in a method calls super
class S1 < StandardError
  def val(x)
    x * 2
  end
end
class S2 < S1
  def val(x)
    r = 0
    1.times { r = super(x) + 1 }
    r
  end
end
p S2.new.val(4)
