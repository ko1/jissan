# Long Array literals: of immediates one object is copied (`dup_array`), others are made in pieces.
def ints = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, -31, 32]
def mixed = [0, nil, true, false, :a, :"b c", 1.5, -0.0, 4611686018427387903, 1e300, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]
def big = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 4611686018427387904, :é]
a = ints
a[0] = :changed
a << 1
p ints, a, ints.equal?(ints), ints.frozen?, mixed, big
p mixed[7].to_s, big[32].class
total = 0
500.times { |i| total += ints[i % 33] + ints.size }
p total
b = 0
500.times { x = ints; x[3] = 100; b += ints[3] }
p b
FROZEN = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32].freeze
p FROZEN.sum, FROZEN.frozen?
one, two, *rest = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32]
p one, two, rest.size

# Thousands of elements that are objects, or code: in order, each once.
[1, 1023, 1024, 1025, 2048, 3000].each do |n|
  $n = 0
  src = "[" + (0...n).map { |i| i % 3 == 0 ? "\"s#{i}\"" : i % 3 == 1 ? "($n += 1)" : i.to_s }.join(", ") + "]"
  x = eval(src)
  puts "#{n}: #{x.size} #{x.first.inspect} #{x.last.inspect} #{$n} #{x.each_with_index.count { |v, i| i % 3 == 2 && v == i }} #{x.each_slice(3).with_index.all? { |(s, c, _), i| s == "s#{3 * i}" && (c.nil? || c == i + 1) }}"
end
def stops = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, (1.zero? ? 32 : (return :early)), 33]
p stops
