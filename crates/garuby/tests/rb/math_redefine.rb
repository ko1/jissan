# Math's functions are methods: a redefinition or a prepend changes the result.
p Math.sqrt(4), Math.cos(0)
def Math.sqrt(x) = 42
p Math.sqrt(4)
module Math
  def self.cos(x) = :cos
end
p Math.cos(0), Math.sin(0)
module Loud
  def sin(x) = [:loud, super]
end
Math.singleton_class.prepend(Loud)
p Math.sin(0), Math.singleton_class.ancestors.first(2)
class UsesMath
  include Math
  def go = [sqrt(9), tan(0)]
end
p UsesMath.new.go
module Math
  def tan(x) = :private_tan
  private :tan
end
p UsesMath.new.go, Math.tan(0)
class << Math
  remove_method :sqrt
end
p((Math.sqrt(4) rescue $!.class))
x = 2.0
p Math.hypot(x, x), Math.atan2(x, x)
