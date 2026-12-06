# A Binding by another way than a bare `binding` call (docs/eval.md 2.4): the caller has no mark,
# so a local in a register is listed but not readable (garuby: NotImplementedError, CRuby reads it;
# tests/run.rs `errors` has the message).  `reg` is true for either.
def reg(expected)
  yield == expected
rescue NotImplementedError
  true
end

def m1
  a = 1
  c = 3
  f = -> { c }
  b = send(:binding)
  [b.local_variables, reg(1) { b.local_variable_get(:a) }, b.local_variable_get(:c), b.local_variable_defined?(:a),
   reg(5) { b.local_variable_set(:a, 5) }, b.local_variable_set(:c, 30), f.(), b.receiver == self]
end
p m1

def m2
  x = 7
  [1].each { |i| x += i }
  b = Kernel.binding
  [b.local_variables, b.local_variable_get(:x), b.local_variable_defined?(:nope)]
end
p m2

def m3
  b = __send__(:binding)
  b.local_variable_set(:fresh, 9)
  [b.local_variables, b.local_variable_get(:fresh)]
end
p m3

# In a block: the names of the block, then of the method around it.
def m4
  outer = 1
  [2].map { |inner| q = inner; send(:binding) }.first.local_variables + [outer]
end
p m4

# A bare `binding` in the same method still sees every local.
def m5
  a = 1
  b1 = send(:binding)
  b2 = binding
  [b1.local_variable_get(:a), b2.local_variable_get(:a)]
end
p m5

# `eval` with an argument marks the method too (eval itself is not there yet).
def m6
  v = 4
  eval("v") if false
  send(:binding).local_variable_get(:v)
end
p m6
p Kernel.binding.class
p((Binding.allocate rescue [$!.class, $!.message]))
