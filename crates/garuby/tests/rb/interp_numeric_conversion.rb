# Integer conversions of repetition counts, bit offsets, shift widths, and radices.
def check
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end

check { "ab" * (2**64) }
check { "ab" * 2.5 }
check { [1, 2] * 2.5 }
check { 3 >> 1.5 }
check { 1 << 2.5 }
check { (2**64) << 1.5 }
check { 1[2.5] }
check { (2**64)[2.5] }
check { 7.to_s(2.5) }
check { "ab" * -1.0e20 }
check { "ab" * -0.5 }
check { [1] * Float::INFINITY }
check { 7.to_s(2**32) }
check { (2**64).to_s(2, 3) }
check { (2**64) >> (-1.75) }
check { (-2**64)[(2**80)] }
check { 4[Float::NAN] }

class Count
  def initialize(count)
    @count = count
  end

  def to_int
    "allocate".dup
    @count
  end
end

width = Count.new(3)
big = 2**64
p ["ab" * width, ["ab"] * width, big.to_s(width), big << width, big[Count.new(64)]]
p [0 << Count.new(2**70), 1 << Count.new(65), 1 >> Count.new(-65)]
check { "ab" * Count.new(nil) }
check { big << Count.new("bad") }

class Separator < Count
  def to_str = ":".dup
end
p [1, 2] * Separator.new(3)

class GrowingCount
  def initialize(array)
    @array = array
  end

  def to_int
    @array << "b"
    2
  end
end
a = ["a"]
p a * GrowingCount.new(a)
