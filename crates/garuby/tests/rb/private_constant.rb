module A
  B = 1
  C = 2
  private_constant :B
  def self.inner = B
  def self.viaself = self::B
  def self.viaA = A::B
  class In; def f = B; end
  module M; D = 5; end
  private_constant :M
end
def t; yield; rescue NameError => e; [e.class, e.message, e.name, e.receiver]; end
p A.inner, A::In.new.f
p t { A::B }
p t { A.viaself }
p t { A.viaA }
p A::C
p A.const_get(:B)
p t { A.const_get(:B, false) }
p A.constants.sort
p A.const_defined?(:B)
p A.private_constant(:C)
p t { A.send(:private_constant, :Nope) }
p t { A::M::D }
class A::In
  p B rescue p $!.class
end
module A; public_constant :B; end
p A::B
p A.constants.sort
p t { A.send(:public_constant, :Nope) }
class Sub; include A; end
p t { Sub::C }
p A.send(:private_constant, "C", :C)
module A; E = 1; private_constant "E"; end
p t { A::E }
p defined?(A::E), defined?(A::B)
Q = A.dup
p t { Q::C }
p Q.constants.sort
