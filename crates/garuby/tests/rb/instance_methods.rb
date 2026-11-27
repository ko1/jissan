# Module#instance_methods and the others, BasicObject#__id__, Symbol#<=>, Module#const_set.
module M
  def m_pub; end
  def m_priv; end
  private :m_priv
end
class A
  include M
  def a_pub; end
  def a_prot; end
  protected :a_prot
  def a_priv; end
  private :a_priv
  def gone; end
  attr_accessor :acc
end
class B < A
  def b_pub; end
  private :a_pub
  undef gone
  public :m_priv
end
own = ->(c, m) { c.send(m) - Object.send(m) }
p A.instance_methods(false).sort, A.public_instance_methods(false).sort
p A.private_instance_methods(false).sort, A.protected_instance_methods(false).sort
p own.(A, :instance_methods).sort, own.(B, :instance_methods).sort
p own.(B, :private_instance_methods).sort, own.(B, :public_instance_methods).sort
p B.instance_methods(false).sort, B.private_instance_methods(false).sort
p M.instance_methods.sort, M.private_instance_methods.sort, M.instance_methods(true).sort
p B.instance_methods.include?(:gone), A.instance_methods.include?(:gone)
p Comparable.instance_methods.sort
p B.instance_method(:b_pub).owner

o = Object.new
p o.__id__ == o.object_id, 1.__id__ == 1.object_id, nil.__id__ == nil.object_id
p BasicObject.instance_methods.include?(:__id__)

p :a <=> :b, :b <=> :a, :a <=> :a, :a <=> "a", :abc <=> :ab
p %i[c a b].sort, [:b, :a].max

p M.const_set(:K, 1), M::K
begin
  M.const_set(:lower, 1)
rescue NameError => e
  p e.message
end
p A.const_set("S", :s), A::S
