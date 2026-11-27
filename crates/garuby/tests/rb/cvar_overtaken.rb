# A class variable set in a subclass first and in its superclass later is "overtaken".
class A; end
class B < A
  @@x = 1
  def self.x = @@x
  def self.set(v) = @@x = v
end
class A
  @@x = 2
  def self.x = @@x
end
p A.x
p((B.x rescue [$!.class, $!.message]))
p((B.set(3) rescue [$!.class, $!.message]))
p A.x
module M
  @@y = :m
end
class C
  include M
  def self.y = @@y
end
p C.y
class D < C
  def self.y2 = @@y
end
p D.y2
