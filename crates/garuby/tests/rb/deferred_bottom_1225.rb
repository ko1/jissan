# The first call of a method where little of the stack is left, in the main program and in a Fiber: SystemStackError
# there, and further up it is compiled and runs (docs/lazy-compile.md 5).
NEST = 300
2.times do |i|
  eval "def deep_body#{i}(x) = " + "[" * NEST + "x" + "]" * NEST
  eval "def small_body#{i}(x) = [x, x.to_s * 2].map { |y| y }.first"
end
def native(n, &b)
  [n].each { |x| native(x + 1, &b) }
rescue SystemStackError
  $refused += 1
  $got ||= b.call
end
def unwrap(v)
  v = v[0] while v.is_a?(Array)
  v
end
$refused = 0
native(0) { [small_body0(1), unwrap(deep_body0(2))] }
p $got, $refused > 0
$got = nil
Fiber.new { $refused = 0; native(0) { [small_body1(3), unwrap(deep_body1(4))] } }.resume
p $got, $refused > 0
p unwrap(deep_body0(5)), unwrap(deep_body1(6)), small_body0(7)
