class A
  def add(x, y = 10, *r, k: 0, &b) = [self.class, x, y, r, k, b ? b.call(x) : nil]
  def to_s = "A"
end
class B < A; end
um = A.instance_method(:add)
p um.bind_call(B.new, 1)
p um.bind_call(A.new, 1, 2, 3, 4, k: 5) { |v| v * 2 }
p um.bind_call(B.new, "x" * 3, [1, 2]) { |v| (v + "y") * 2 }
p((um.bind_call(Object.new, 1) rescue [$!.class, $!.message]))
p((um.bind_call rescue $!.class))
# a module's method binds to any object
um2 = Kernel.instance_method(:class)
p um2.bind_call("s"), um2.bind_call(:a)
# a builtin method, bound to a subclass instance; blocks that allocate
class MyArr < Array; end
um3 = Array.instance_method(:map)
r = um3.bind_call(MyArr.new.push(1, 2, 3)) { |v| "s#{v}" * 2 }
p r
um4 = Array.instance_method(:push)
a = []
200.times { |i| um4.bind_call(a, "e#{i}", [i]) }
p a.size, a.last
# bound later through bind, same result
p um.bind(B.new).call(7) == um.bind_call(B.new, 7)
# an exception from the method propagates
um5 = Integer.instance_method(:+)
p((um5.bind_call(1, nil) rescue $!.class))
