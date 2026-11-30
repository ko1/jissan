a = 1
b = binding
def e; yield; rescue NameError => x; p [x.class, x.message.sub(/0x\h+/,"X"), x.name, x.receiver.class]; end
e { b.local_variable_get(:zz) }
e { b.local_variable_get(:A) }
e { b.local_variable_get(:"a b") }
e { b.local_variable_get(:@a) }
e { b.local_variable_set(:$a, 1) }
e { b.local_variable_defined?(:A) }
begin; b.local_variable_get(1); rescue => x; p x.class, x.message; end
p b.local_variable_get("a")
p b.inspect.sub(/0x\h+/,"X"), b.to_s.sub(/0x\h+/,"X")
p b.local_variables
b.local_variable_set(:q, 3)
p b.local_variables, b.local_variable_get(:q), b.local_variable_defined?(:q)
p b.receiver, [File.basename(b.source_location[0]), b.source_location[1]]
p Binding.instance_methods(false).include?(:local_variable_get)
begin; Binding.new; rescue NoMethodError => x; p x.message; end
x = 10
p binding.local_variable_get(:x)
p binding.local_variable_set(:x, 11), x
def m(p1, p2 = 2, *r, k: 1, &blk)
  l = 5
  [1].each { |i; sh| z = 3; return binding.local_variables }
end
p m(1)
def m2 = binding
b2 = m2
p b2.local_variables, b2.receiver
class K; def initialize; @v = 1; end; def bb; q = 9; binding; end; end
kb = K.new.bb
p kb.receiver.class, kb.local_variable_get(:q)
kb.local_variable_set(:q, 10)
p kb.local_variable_get(:q)
def counter
  n = 0
  inc = -> { n += 1 }
  [inc, binding]
end
inc, cb = counter
inc.(); inc.()
p cb.local_variable_get(:n)
cb.local_variable_set(:n, 100)
p inc.()
p proc { |u| w = 1; binding.local_variables }.call(2)
y = 5
p proc { |u| w = 1; binding.local_variables }.call(2)
