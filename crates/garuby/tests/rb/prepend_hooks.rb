# Module#prepend, Module#ancestors / included_modules, and the hooks included / extended /
# prepended / inherited.
module Loud
  def hello(x) = super(x).upcase + "!"
end
module Twice
  def hello(x) = super(x) * 2
end
class Greeter
  def hello(x) = "hello #{x}"
  prepend Loud
end
p Greeter.new.hello("a")
p Greeter.ancestors.take(3)
Greeter.prepend(Twice)
p Greeter.new.hello("b"), Greeter.ancestors.take(4)
p Greeter.include?(Loud), Greeter.new.is_a?(Twice), Loud === Greeter.new
p Greeter.prepend(Loud).ancestors.take(4)

class Sub < Greeter
  def hello(x) = "sub " + super
end
p Sub.new.hello("c"), Sub.ancestors.take(5)

module M1; end
module M2; end
class Multi
  prepend M1, M2
  include Comparable
end
p Multi.ancestors.take(4), Multi.included_modules.take(3)

# a method defined after the prepend still goes under the module
module Wrap
  def late = [:wrap, super]
end
class Late
  prepend Wrap
  def late = :late
end
p Late.new.late

$log = []
module Hooked
  define_singleton_method(:included) { |base| $log << [:included, base] }
  define_singleton_method(:extended) { |obj| $log << [:extended, obj.class] }
  define_singleton_method(:prepended) { |base| $log << [:prepended, base] }
end
class Host
  include Hooked
  prepend Hooked
end
Object.new.extend(Hooked)
p $log

class Parent
  @subs = []
  def self.inherited(sub)
    super
    Parent.subs << [self.name, sub.name]
  end
  def self.subs = @subs
end
class Child < Parent; end
class GrandChild < Child; end
Anon = Class.new(Parent)
p Parent.subs

module ModHook
  def self.included(base)
    base.extend(ClassMethods)
  end
  module ClassMethods
    def class_hi = "class hi from #{name}"
  end
end
class UsesHook
  include ModHook
end
p UsesHook.class_hi

begin
  Greeter.prepend(1)
rescue TypeError => e
  p e.message
end
begin
  Greeter.prepend
rescue ArgumentError => e
  p e.message
end
