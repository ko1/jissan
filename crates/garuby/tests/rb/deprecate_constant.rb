def Warning.warn(msg, category: nil) = print("W[#{category.inspect}]: ", msg.gsub(__FILE__, "F"))

module M0
  X = 1
  Y = 2
  deprecate_constant :X
end
p M0::X
p M0.deprecate_constant(:Y).equal?(M0)
begin; M0.deprecate_constant(:Nope); rescue NameError => e; p e.message, e.name; end

# Warning[:deprecated] is off: no warning from any read
Warning[:deprecated] = false
module M; Y = 1; Z = 2; deprecate_constant :Y, :Z; end
3.times { M::Y }
def f = M::Y
f
module M; p Y; 2.times { p Z }; end
p M.const_get(:Y), M.const_get("Y"), Object.const_get("M::Z")
class C; include M; end
p C::Y

# on: const_get and remove_const warn on every call (a syntactic reference warns once per site in CRuby: not done here)
Warning[:deprecated] = true
p M.const_get(:Y)
p M.const_get(:Y)
p M.const_get("Y")
p Object.const_get("M::Z")
p C.const_get(:Y)
p M.const_defined?(:Y), M.constants.sort
p M.const_source_location(:Y).class
module N; Y = 1; deprecate_constant :Y; end
p N.send(:remove_const, :Y)
N.const_set(:Y, 2)
p N.const_get(:Y)
module N; deprecate_constant :Y; end
N.const_set(:Y, 3)
p N.const_get(:Y)
Warning[:deprecated] = false
p M::Y
