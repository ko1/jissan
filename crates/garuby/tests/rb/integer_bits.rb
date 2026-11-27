# Integer#& | ^ ~ << >> [] and #step (Fixnums only).
def t
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end

vals = [0, 1, 2, 3, 7, 8, 15, 255, 256, 0x7fff, 0xffffffff, -1, -2, -3, -8, -255, -256, -0x8000, 4611686018427387903, -4611686018427387904]
vals.each do |x|
  vals.each do |y|
    puts "#{x} #{y} #{x & y} #{x | y} #{x ^ y}"
  end
  puts "~#{x} #{~x}"
end

[0, 1, 5, -1, -5, 0x7fffffff, -0x80000000].each do |x|
  [0, 1, 3, 8, 15, 31, 62, 63, 64, 100, -1, -3, -31].each do |s|
    puts "#{x} >> #{s} = #{x >> s}"
  end
  [0, 1, 3, 8, 15, 31, -1, -3, -64, -100].each do |s|
    puts "#{x} << #{s} = #{x << s}"
  end
  [0, 1, 2, 7, 15, 31, 62, 63, 64, 1000, -1, -100].each do |i|
    puts "#{x}[#{i}] = #{x[i]}"
  end
end
p 0 << 1000
p 1 << 61
p -1 << 62
p 4611686018427387903 >> 1
p 0x1234 >> 4 & 7
p 0x8000[15]

t { 1 & nil }
t { 1 | "a" }
t { 1 ^ :a }
t { 1 & true }
t { 1 << nil }
t { 1 >> "a" }
t { 5[nil] }
t { 5["a"] }

r = []
p 1.step(10, 3) { |i| r << i }
p r
r = []
p 10.step(1, -4) { |i| r << i }
p r
r = []
p 1.step(3) { |i| r << i }
p r
r = []
p 5.step(1) { |i| r << i }
p r
r = []
p 1.step(1, -1) { |i| r << i }
p r
r = []
p 341.step(589, 8) { |i| r << i }
p r.size, r.last
p 1.step(nil, 2) { |i| break i if i > 6 }
p 1.step { |i| break i if i > 3 }
r = []
4611686018427387900.step(4611686018427387903, 2) { |i| r << i }
p r
t { 1.step(3, 0) { } }
t { 1.step(3, nil) { } }
p 1.step(nil, 1) { |i| break i }
t { 1.step(3, 1, 2) { } }
