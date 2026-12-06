# Kernel#eval and Binding#eval (docs/eval.md 4.1, 4.3, 4.4)

p eval("1 + 2")
p eval("")

def m1
  eval("x = 1")
  eval("defined?(x)")
end
p m1

def m2
  b = binding
  b.eval("x = 1")
  [b.eval("x"), b.local_variables, b.local_variable_get(:x), b.local_variable_defined?(:x)]
end
p m2

def m3
  b = binding
  b.eval("qq = 1")
  defined?(qq)
end
p m3

def m4
  y = 1
  eval("y = 7")
  y
end
p m4

def m5
  a = 0
  [1, 2, 3].each { |i| eval("a += i") }
  a
end
p m5

def m6
  z = 5
  b = binding
  b.local_variable_set(:z, 9)
  [z, eval("z", b)]
end
p m6

p eval("[__FILE__, __LINE__]", nil, "foo.rb", 10)
p eval("__LINE__")
p eval("__FILE__").sub(/:\d+\)\z/, ":N)").sub(/\(eval at .*\//, "(eval at ")

def m9
  eval("raise 'x'")
rescue => e
  e.backtrace[0..2].map { |l| l.gsub(%r{[^ (]*/}, "") }
end
p m9

def m10
  eval("return 3")
  4
end
p m10

begin
  eval("next 1")
rescue SyntaxError => e
  p e.class
  p e.message.lines.first.sub(/\(eval at .*\//, "(eval at ")
end

begin
  eval("break 1")
rescue SyntaxError => e
  p e.class
end

def m12
  eval("yield 5")
end
p m12 { |v| v * 2 }

def m13
  q = 1
  eval("eval('q + 1')")
end
p m13

def m14
  w = 2
  [1].map { |i| eval("w * 10 + i") }
end
p m14

p [1, 2].map { |i| eval("i * 3") }

x = 10
p eval("x + 1")
p eval("[1, 2].sum { |v| v + x }")
p eval("i = 0; while i < 3; i += 1; break if i == 2; end; i")

class Foo
  private
  eval("def pv; end")
  p private_instance_methods(false)
  p eval("self")
  p eval("Module.nesting")
end

def m15
  eval("1 +")
rescue SyntaxError => e
  e.message.lines.first.sub(/\(eval at .*\//, "(eval at ")
end
puts m15

begin
  eval(1)
rescue TypeError => e
  p e.message
end
begin
  eval("1", 1)
rescue TypeError => e
  p e.message
end
begin
  eval
rescue ArgumentError => e
  p e.message
end
o = Object.new
def o.to_str = "40 + 2"
p eval(o)

def m16
  b = binding
  b.eval("n1 = 1")
  b.eval("n2 = n1 + 1")
  [b.eval("n1 + n2"), b.local_variables]
end
p m16

def m17
  pr = eval("v = 3; proc { v += 1 }")
  [pr.call, pr.call]
end
p m17

p Kernel.eval("6 * 7")
p binding.eval("1 + 1")
