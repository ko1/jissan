# A class that is a constant of a module made by Module.new: the module's name goes before it.
m = Module.new
Object.const_set(:M1, m)
m.const_set(:B, Class.new)
p m::B, m::B.name, m::B.new.class
# (named in the other order)
m2 = Module.new
c2 = Class.new
m2.const_set(:C, c2)
puts c2.name.sub(/0x\h+/, "0x")
M2 = m2
p c2, M2::C.name, M2.name
# modules that hold each other
a, b = Module.new, Module.new
a.const_set(:B, b)
b.const_set(:A, a)
M3 = a
p a.name, b.name, a::B::A.name
# no instances by new
p [Integer, Float, Symbol, NilClass, TrueClass, FalseClass].map { |c| c.respond_to?(:new) }
begin; Float.new(1); rescue NoMethodError => e; puts e.message; end
begin; Integer.new; rescue NoMethodError => e; puts e.message; end
