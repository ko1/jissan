# Float (docs/float.md): flonum and heap Floats, arithmetic with Integers, the methods we have.
def t
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end

# literals and to_s
p 1.5, 1e3, -0.0, 0.0, 1.0, 0.1, 100.0, 1e16, 1e15, 1e14, 1.0e-5, 0.0001, 1e300, -1e-300, 5e-324
p 1.7976931348623157e308, 123456789.123456789, 1.23456789e-7, -1.0e+100
puts 1.5, 1e20, -2.5e-10
puts "#{0.5} #{-0.0}"
p 1.5.to_s, 1e100.inspect

# boundaries
p 0.1 + 0.2, 1e308 * 10, -1e308 * 10, 0.0 / 0.0, 1.0 / 0, -1.0 / 0, 0.1 * 3
p (-1.5).round, 2.5.round, -2.5.round, 1.5.round, 0.5.round, -0.5.round

# arithmetic, Float and Integer both ways
p 1.5 + 2, 1.5 - 2, 1.5 * 2, 7.0 / 2, 7.5 % 2, -7.5 % 2, 7.5 % -2, 2.0 ** 0.5, 10.0 ** 20, 10.0 ** -2, 2.0 ** -1
p 1 + 1.5, 3 * 0.5, 1 / 2.0, 7 / 2.0, 7 % 2.5, -7 % 2.5, 2 ** 0.5, 4 ** 0.5, 1 - 0.25
p(-1.5, -(1.5), -(-0.0), 1.fdiv(3), 3.to_f, 1.5.to_f, 6.fdiv(2.0))
t { 1.0 % 0 }
t { 1 % 0.0 }
t { 1 / 0 }
t { 1.5 + nil }
t { 1.5 * "a" }

# comparison
p 1 < 1.5, 1.5 > 1, 2 >= 2.0, 2.0 <= 2, 1 == 1.0, 1.0 == 1, 1.0 != 1, 1.5 == 1.5, 1.5 != 2.5
p 1 <=> 1.5, 1.5 <=> 1, 1.5 <=> 1.5, 1.5 <=> nil, 1 <=> 0.0 / 0.0, 1 < 0.0 / 0.0
x = 0.0 / 0.0
p x == x, x.equal?(x), 0.0 == -0.0, 1.0.eql?(1.0), 0.0.eql?(-0.0), 1.eql?(1.0), 1.0.equal?(1.0), -0.0.equal?(-0.0)
p 4611686018427387903 < 4611686018427387904.0, 4611686018427387903 == 4611686018427387904.0

# methods
p 3.7.floor, 3.7.ceil, -3.7.floor, -3.7.ceil, 3.7.to_i, -3.7.to_int, -3.7.truncate, 3.5.round, 1e15.floor
p x.nan?, 1.5.nan?, (1.0 / 0).infinite?, (-1.0 / 0).infinite?, 1.0.infinite?, 1.0.finite?, x.finite?
p 0.0.zero?, -0.0.zero?, 1.0.zero?, -1.5.abs, 1.5.abs, -0.0.abs, 1.5.class, 1e300.class
t { x.to_i }
t { (1.0 / 0).floor }
t { (-1.0 / 0).ceil }

# Array and Hash with Floats
p [3, 1.5, 2, -0.5].sort, [3, 1.5, 2].min, [3, 1.5, 2].max, [1, 2.0].include?(2), [2.0].index(2)
p [[1, 2.0]] == [[1, 2]], [1.5].eql?([1.5])
h = { 1.5 => :a, 0.0 => :b, 1e300 => :c }
p h[1.5], h[-0.0], h[1e300], h[1], 1.5.hash == 1.5.hash, 1e300.hash == 1e300.hash

# heap Floats kept across collections
a = []
i = 0
while i < 2000
  a << 1e300 * i << -0.0 << i * 0.5
  i += 1
end
s = 0.0
a.each { |f| s += f }
p a.size, s, a[3], a[4], a[5], a.last

# Process.clock_gettime
t0 = Process.clock_gettime(Process::CLOCK_MONOTONIC)
t1 = Process.clock_gettime(Process::CLOCK_MONOTONIC)
p t0.class, t1 >= t0, Process::CLOCK_MONOTONIC.class
fps = ((t1 + 0.5 - t0) / 1) ** -1
p fps > 0.0, fps < 2.1
