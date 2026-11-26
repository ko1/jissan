# def obj.x, class << obj, def self.x at the top level
o = Object.new
def o.hello = "hello from o"
p o.hello
other = Object.new
begin
  other.hello
rescue NoMethodError => e
  p e.class
end
p o.class

class Point
  def initialize(x) = @x = x
  def x = @x
end
pt = Point.new(3)
def pt.double = x * 2
p pt.double
p pt.x
p pt.class
p pt.is_a?(Point)

def self.top_single = :top
p top_single

class << o
  def bye = "bye from o"
  def hello2 = hello + "!"
end
p o.bye
p o.hello2

class Config
  class << self
    def setting = @setting ||= 42
    def name2 = "Config"
    attr_accessor :level
  end
end
p Config.setting
p Config.name2
Config.level = 3
p Config.level

module Util
  class << self
    def helper(x) = x + 1
  end
end
p Util.helper(1)

def nil.nothing = :nil_single
p nil.nothing

# a singleton method of an exception object still rescues as its class
err = RuntimeError.new("boom")
def err.extra = :extra
begin
  raise err
rescue RuntimeError => e
  p [e.message, e.extra]
end

# the singleton method calls the class's method through super
class Greeter
  def greet = "hi"
end
g = Greeter.new
def g.greet = super + " there"
p g.greet
p Greeter.new.greet
one = 1
begin
  def one.foo = 1
rescue TypeError => e
  p e.message
end
