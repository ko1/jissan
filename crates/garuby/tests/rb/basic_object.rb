# BasicObject: Object's superclass, and what a subclass of it has (no Kernel).
p Object.superclass, BasicObject.superclass, BasicObject.class
p Object.ancestors, Class.ancestors, Comparable.ancestors
p Object.new.is_a?(BasicObject), BasicObject === 1, Integer.ancestors.last

class Bare < BasicObject
  def initialize(x) = @x = x
  def x = @x
  def method_missing(name, *args) = [:missing, name, args]
  def respond_to_missing?(*) = true
end
b = Bare.new(3)
p b.x, b == b, b != b, !b, b.equal?(b), b.__send__(:x), b.instance_eval { @x }, b.instance_exec(4) { |n| @x + n }
p b.foo(1), b.inspect
p Bare.ancestors, Bare.superclass

class Bare2 < BasicObject; end
begin
  Bare2.new.foo
rescue NoMethodError => e
  p e.message
end
begin
  Bare2.new.inspect
rescue NoMethodError => e
  p e.message
end

# a constant of Object is not found inside a BasicObject subclass, ::X is
class Bare3 < BasicObject
  def kernel_class = ::Kernel
  def string_class = String
end
p Bare3.new.kernel_class
begin
  Bare3.new.string_class
rescue NameError => e
  p e.message
end

# the operators of an object still go through BasicObject's ==
class Pt
  attr_reader :v
  def initialize(v) = @v = v
  def ==(o) = o.is_a?(Pt) && v == o.v
end
p Pt.new(1) == Pt.new(1), Pt.new(1) != Pt.new(2), [Pt.new(1)].include?(Pt.new(1))
begin
  Object.new.instance_eval { initialize(1) }
rescue ArgumentError => e
  p e.message, e.backtrace.first.split(":in ").last
end
