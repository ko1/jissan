# What names a class's constants when a module is prepended to a superclass: `constants` and
# `defined?(A::B)` go by the classes first, a lookup by the prepended module first.
def try
  yield
rescue NameError => e
  "#{e.class}: #{e.message}"
end
class A; K1 = 1; end
class B < A; K0 = 0; end
module P; K2 = 2; end
module I; K3 = 3; end
A.include(I)
A.prepend(P)
p B.constants, A.constants, B.constants(false)
# private in the class, public in the module; and the other way round
class A1; X = 1; private_constant :X; end
class B1 < A1; end
module P1; X = 5; end
A1.prepend(P1)
p try { B1::X }, defined?(B1::X), B1.constants, B1.const_defined?(:X), B1.const_get(:X)
module P2; Y = 5; private_constant :Y; end
class A2; Y = 1; end
class B2 < A2; end
A2.prepend(P2)
p try { B2::Y }, defined?(B2::Y), B2.constants, B2.const_get(:Y)
class B3 < A2; Y = 3; end
p B3.constants, A2.constants, defined?(B3::Y), B3::Y
p defined?(A2::Nope), defined?(A2::String), defined?(Object::String), defined?(P2::Y)
module M; KM = 1; end
class C; end
class D < C; Z = 2; end
Object.prepend(M)
p defined?(C::KM), defined?(D::Z), defined?(C::String)
p C.constants, D.constants, Class.new.constants, Object.constants.include?(:KM), C.constants(false), Module.new.constants
