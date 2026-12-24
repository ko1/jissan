# `super` in a lambda of a define_method method, whose home is that of the block around it
module M0; end
class C0; def b(x = 0) = [:base, x]; end
class C1 < C0; end
class C2 < C1; prepend M0; end
o = C2.new
p o.b
M0.include(Module.new { define_method(:b) { |x = 0| [:n24, (super(x) rescue $!.message), -> { super(x + 3) }.call] } })
p((o.b rescue $!.message))
p C2.ancestors.size
m = Module.new { define_method(:b) { |x = 0| [:n25, super(x)] } }
class C3 < C0; end
C3.include m
p C3.new.b
C1.prepend(Module.new { def b(x = 0) = [:n26, super] })
p((o.b rescue $!.message))
