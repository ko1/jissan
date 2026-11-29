module M
  Z = 1
  A = 2
  class K; end
  module Inner; Y = 2; class Deep; end; end
end
module Mix; MX = 1; end
class Base; B1 = 1; include Mix; B0 = 0; end
class Derived < Base; D1 = 1; D0 = 0; end
p M.constants.sort
p M::Inner.constants.sort
p Derived.constants.sort
p Derived.constants(false).sort
p Base.constants.sort
p Mix.constants.sort
p Module.new.constants.sort
M.const_set(:LATE, 3)
p M.constants.sort
p Object.constants.include?(:M), Object.constants.include?(:String)
p M.const_defined?(:Z), M.const_defined?("Z"), M.const_defined?(:Nope)
p M.const_defined?("Inner::Y"), M.const_defined?("Inner::Deep"), M.const_defined?("Inner::Nope::X")
p M.const_defined?(:String), M.const_defined?(:String, false)
p Object.const_defined?("M::Inner::Y"), Object.const_defined?("::M"), Object.const_defined?("::Nope")
p Derived.const_defined?(:B1), Derived.const_defined?(:B1, false), Derived.const_defined?(:MX), Derived.const_defined?(:Object)
p M.const_defined?("Inner::String"), M.const_defined?("Z::Q") rescue p $!.class, $!.message
['', 'foo', 'Nx::', '::', 'Nx::::B', '::Nx', 'Foo:Bar', 'Foo::bar'].each do |s|
  r = begin; M.const_defined?(s); rescue NameError => e; [e.class, e.message]; end
  p [s, r]
end
begin; M.const_defined?(:lower); rescue NameError => e; p e.message, e.name; end
begin; M.const_defined?; rescue ArgumentError => e; p e.message; end
begin; M.const_defined?(1); rescue TypeError => e; p e.message; end
