# send(:name) looks the method up through a cache (Vm::send_cache): every change must be seen.
class A
  def m(x = 0) = "A#m #{x}"
  def run(name, *args) = send(name, *args)
  private def priv = "A#priv"
end
a = A.new
3.times { puts a.run(:m, 1) }
class A
  def m(x = 0) = "A#m again #{x}"
end
puts a.run(:m, 2)
module M
  def m(x = 0) = "M#m #{x} " + super
end
class A
  prepend M
end
puts a.run(:m, 3)
def a.m(x = 0) = "singleton #{x}"
puts a.run(:m, 4)
puts A.new.run(:m, 5)
puts a.run(:priv)
puts a.__send__(:priv)
class B < A
  def m(x = 0) = "B#m #{x}"
end
b = B.new
puts b.run(:m, 6)
class B
  remove_method :m
end
puts b.run(:m, 7)
class B
  undef_method :m
end
begin
  b.run(:m, 8)
rescue NoMethodError => e
  puts e.message
end
class C
  def method_missing(name, *args) = "missing #{name} #{args.inspect}"
  def run(name, *args) = send(name, *args)
end
c = C.new
puts c.run(:nope, 1, 2)
class C
  def nope(*args) = "now defined #{args.inspect}"
end
puts c.run(:nope, 1, 2)
ops = [[:m, 9], [:priv], [:m]]
x = A.new
ops.each { |op| puts x.send(*op) }
p 1.send(:+, 2), "ab".send(:upcase), [3, 1].send(:sort)
