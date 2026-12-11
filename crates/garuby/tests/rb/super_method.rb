module M
  def foo = "M#foo"
end
class A
  def foo = "A#foo"
  def bar = "A#bar"
end
class B < A
  include M
  def foo = "B#foo"
end
class C < B
  def foo = "C#foo"
end
m = C.new.method(:foo)
p m.owner, m.call
s = m.super_method
p s.owner, s.call, s.receiver.class
s = s.super_method
p s.owner, s.call
s = s.super_method
p s.owner, s.call
p s.super_method
p C.new.method(:bar).super_method
um = C.instance_method(:foo)
p um.super_method.owner, um.super_method.class
p um.super_method.super_method.super_method.owner
p um.super_method.super_method.super_method.super_method
p 1.method(:to_s).super_method.owner
p [].method(:map).super_method.owner
class D < A
  def bar = super
  undef_method :foo
end
p D.new.method(:bar).super_method.owner
