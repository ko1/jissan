class A
  def pub; end
  def helper; end
  private :helper
  protected def prot; end
end
module M
  def from_m; end
end
class B < A
  include M
  def own; end
end
b = B.new
def b.single; end

p b.methods.include?(:pub), b.methods.include?(:prot), b.methods.include?(:helper)
p b.methods.include?(:single), b.methods.include?(:from_m), b.methods.include?(:own)
p b.methods(false)
p b.public_methods.include?(:prot), b.public_methods.include?(:pub)
p b.private_methods.include?(:helper), b.private_methods.include?(:puts)
p b.protected_methods.include?(:prot), b.protected_methods
p b.public_methods(false).include?(:own), b.public_methods(false).include?(:pub)
p b.public_methods(false).include?(:single)
p b.private_methods(false).include?(:helper)
p B.new.methods(false)
p B.new.methods.include?(:single)
p B.methods(false)
class B; def self.cm; end; end
p B.methods(false)
p B.methods.include?(:cm), B.methods.include?(:new)
p 1.methods.include?(:+), 1.methods.include?(:positive?)
p nil.methods.include?(:nil?)
p (b.methods - Object.instance_methods).sort
begin
  b.methods(1, 2)
rescue ArgumentError => e
  puts e.message
end
