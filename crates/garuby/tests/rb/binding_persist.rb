# A Binding keeps its new locals (docs/eval.md 8 E4): `local_variable_set` of a new name and
# `Binding#eval` of a new local each add a layer of the Binding's own; the caller does not see
# them.  The Binding keeps the caller's block (`yield` in `Binding#eval`).  `dup` / `clone`.

def m1
  b = binding
  b.local_variable_set(:z, 1)
  r = [b.local_variables.first(2), b.local_variable_get(:z), b.eval("z"), b.local_variable_defined?(:z)]
  b.eval("w = z + 1")
  b.local_variable_set(:v, 3)
  r << b.local_variables << b.eval("[v, w, z]") << defined?(z) << defined?(w)
  b.local_variable_set(:z, 10)
  r << b.eval("z") << b.eval("proc { z += 1 }").call << b.local_variable_get(:z)
  r
end
p m1

def m2
  b = binding
  d = b.dup
  d.local_variable_set(:only_d, 1)
  c = b.clone
  c.eval("only_c = 2")
  [b.local_variable_defined?(:only_d), d.local_variable_defined?(:only_d), c.local_variable_defined?(:only_d),
   c.local_variable_get(:only_c), b.local_variable_defined?(:only_c), d.class, c.receiver == self]
end
p m2

# A new name that is a keyword is still a local of the Binding.
def m3
  b = binding
  b.local_variable_set(:if, 5)
  [b.local_variable_get(:if), b.local_variables.first]
end
p m3

# The existing locals are shared with the frame; new ones are not.
def m4
  x = 1
  b = binding
  b.local_variable_set(:x, 2)
  b.local_variable_set(:y, 3)
  [x, defined?(y), b.local_variable_get(:y)]
end
p m4

# `yield` in `Binding#eval` calls the block of the method the Binding was made in, also after it returned.
def m5 = binding
p m5 { 42 }.eval("yield")
p m5 { |a, b| a + b }.eval("yield 1, 2")
p m5.eval("block_given?")
def m6
  [1].map { binding }.first
end
p m6 { :outer }.eval("yield")
begin
  m5.eval("yield")
rescue LocalJumpError => e
  p e.class
end

# Many new names (a layer each), under GC.
def m7
  b = binding
  30.times { |i| b.local_variable_set(:"v#{i}", "s#{i}") }
  GC.start
  [b.local_variables.size, b.local_variable_get(:v0), b.local_variable_get(:v29), b.eval("v3 + v4")]
end
p m7

begin
  binding.local_variable_set(:Foo, 1)
rescue NameError => e
  p e.message.sub(/0x\h+/, "XX")
end
