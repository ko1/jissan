# Kernel#singleton_class, Module#singleton_class?, Kernel#singleton_methods.
class A
  def self.a1 = 1
  class << self
    def a2 = 2
    private def a3 = 3
  end
end
class B < A
  def self.b1 = 1
end
module Ext
  def ext = :ext
end
o = Object.new
s = o.singleton_class
p s == o.singleton_class, s.singleton_class?, A.singleton_class?, Ext.singleton_class?
def o.hi = :hi
p o.singleton_methods, s.instance_method(:hi).owner == s
o.extend(Ext)
p o.singleton_methods.map(&:to_s).sort, o.singleton_methods(false)
p A.singleton_methods.map(&:to_s).sort, B.singleton_methods.map(&:to_s).sort, B.singleton_methods(false)
p A.singleton_class == A.singleton_class, B.singleton_class.superclass == A.singleton_class
p A.singleton_class.instance_method(:a2).owner == A.singleton_class
p nil.singleton_class, true.singleton_class, false.singleton_class
[1, :sym].each do |x|
  begin
    x.singleton_class
  rescue TypeError => e
    p e.message
  end
end
p Object.new.singleton_methods, 1.singleton_methods
A.singleton_class.define_method(:a4) { :a4 }
p A.a4, B.a4
p o.singleton_class.include?(Ext), o.is_a?(Ext)
