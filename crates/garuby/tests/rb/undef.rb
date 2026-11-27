# undef, undef_method, remove_method
def try
  yield
rescue => e
  e.message
end
class A
  def f = 1
  def g = 2
  def h = 3
end
class B < A
  undef f, :g
end
p(try { B.new.f })
p A.new.f
p B.method_defined?(:f), B.new.respond_to?(:g), B.new.h
class B
  def f = :again
end
p B.new.f

$x = "dyn"
class A
  def dyn1 = 1
  undef :"#{$x}1"
end
p A.method_defined?(:dyn1)

begin
  class A
    undef nope
  end
rescue NameError => e
  p e.message
end
begin
  module M
    undef puts
  end
rescue NameError => e
  p e.message
end

p(class B; remove_method(:f); end)
p B.new.respond_to?(:f)
p(class A; undef_method(:h, "g"); end)
p(try { B.new.h })
begin
  class B; remove_method :zz; end
rescue NameError => e
  p e.message
end

# super past an undef'd method
class C1; def m = :c1; end
class C2 < C1; def m = super; end
class C3 < C2; def m = super; end
class C2; undef m; end
p(try { C3.new.m })

# an operator of Integer
class Integer
  undef -
end
p(try { 5 - 2 })
p 5 + 2
