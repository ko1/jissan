# What the core says of methods whose code is loaded at their first use (docs/lazy-core.md).
p 5.respond_to?(:digits), nil.respond_to?(:digits), "".respond_to?(:unpack1), [].respond_to?(:product)
p Object.new.respond_to?(:exit), Object.new.respond_to?(:exit, true), Kernel.respond_to?(:exit)
p Array.method_defined?(:tally), Array.method_defined?(:tally, false), Enumerable.method_defined?(:tally, false)
p Kernel.private_method_defined?(:exit), Kernel.public_method_defined?(:exit)
p (Integer.instance_methods(false) & %i[digits pow ceildiv]).sort
p (Kernel.private_instance_methods(false) & %i[exit catch throw trap at_exit sleep]).sort
p Process.respond_to?(:kill), (Process.singleton_methods & %i[exit kill abort]).sort
p defined?(5.digits), defined?([].cycle), defined?(5.nothing), defined?(5.exit)
begin
  5.exit
rescue NoMethodError => e
  puts e.message
end
begin
  5.public_send(:exit)
rescue NoMethodError => e
  puts e.message
end
p Set.method_defined?(:add), Set.instance_methods(false).include?(:add), Set[1, 2].size

# a copy of a class has them
S = String.dup
p S.new("abc").index("c"), S.new("ab").unpack("C*")
A = Array.clone
p A.new([1, 1]).tally, A.new([1, 2]).cycle.first(3)

class Array
  alias my_cycle cycle
  private :product
end
p [1, 2].my_cycle.first(3)
begin
  [1].product([2])
rescue NoMethodError => e
  puts e.message
end
p [1].method(:lazy).owner, 5.method(:digits).arity, [].method(:cycle).arity
p 5.method(:clamp).super_method

class Many < Array
  def product(*a) = [:many, super]
  def tally = [:many, super]
  public :product
end
p Many[1, 2].product([3]), Many[1, 1].tally
p catch(:x) { throw :x, 3 }
