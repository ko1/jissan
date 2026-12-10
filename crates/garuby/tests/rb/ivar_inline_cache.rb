# The inline cache of get_instance_variable lives in the op (vm.rs `get_ivar_miss`): the same
# site sees objects of other shapes, classes, removed and unset ivars, and a collection.
class A
  def initialize(order)
    order.each { |n| instance_variable_set(n, n.to_s) }
  end
  def x = @x
  def y = @y
  def xy = [@x, @y]
  def flag = @f ? :yes : :no
  def setf(v) = @f = v
end
objs = [A.new([:@x, :@y]), A.new([:@y, :@x]), A.new([:@y]), A.new([]), A.new([:@z, :@x])]
3.times { p objs.map(&:x), objs.map(&:y), objs.map(&:xy) }
o = objs[0]
o.remove_instance_variable(:@x)
p o.x, o.y, objs[1].x
o.instance_variable_set(:@x, 5)
p o.x, o.xy
p objs.map(&:flag)
objs[2].setf(nil)
objs[3].setf(1)
p objs.map(&:flag)
GC.start
p objs.map(&:xy)

class K
  @c = :class_level
  def self.c = @c
end
p K.c, K.c
p Class.new(K).c

module M
  def m = @m
end
class B; include M; def initialize = @m = :b; end
class C2; include M; def initialize; @q = 1; @m = :c; end; end
p [B.new, C2.new, B.new, C2.new].map(&:m)

s = Struct.new(:a)
class Object; def iv = @iv; end
p 1.iv, :s.iv, nil.iv, s.new(1).iv, "str".iv
