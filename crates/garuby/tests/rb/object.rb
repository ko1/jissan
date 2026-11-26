# objects, initialize, instance variables, attr_*
class Point
  attr_reader :x, :y
  attr_accessor :label

  def initialize(x, y)
    @x = x
    @y = y
  end

  def +(other)
    Point.new(@x + other.x, @y + other.y)
  end

  def to_s
    "(#{@x}, #{@y})"
  end

  def ==(other)
    other.is_a?(Point) && x == other.x && y == other.y
  end
end

a = Point.new(1, 2)
b = Point.new(10, 20)
c = a + b
p c.x
p c.y
puts c
puts "c is #{c}"
p a == Point.new(1, 2)
p a == b
p a != b
p a.label
a.label = "first"
p a.label
p a.instance_variable_get(:@x)
a.instance_variable_set(:@x, 100)
p a.x
p Point.new(0, 0).class
p a.is_a?(Point)
p a.respond_to?(:x)
p a.respond_to?(:z)

class Counter
  def initialize
    @count = 0
  end
  def incr
    @count += 1
    self
  end
  def count
    @count
  end
  def reset
    @count = nil
    @count ||= 7
  end
end
cnt = Counter.new
5.times { cnt.incr }
p cnt.count
p cnt.incr.incr.count
p cnt.reset
begin
  Point.new(1)
rescue ArgumentError => e
  p e
end
begin
  Counter.new(1)
rescue ArgumentError => e
  p e
end

# class-level instance variables
class Config
  @setting = 42
  def self.setting
    @setting
  end
end
p Config.setting

# a top-level instance variable
@top = 5
p @top

# strings
s = "hello"
p s
puts s
p s.size
p s + " world"
p s * 3
p s.upcase
p s.reverse
p s == "hello"
p s == "world"
p s.include?("ell")
p s.start_with?("he")
p s.end_with?("lo")
p s[1]
p s[-1]
p s[10]
p "abc" <=> "abd"
t = "x"
t << "y" << "z"
p t
p "multi\tline\n\"quoted\""
p "#{1}+#{2}=#{1 + 2}"
p "sym: #{:foo} nil: #{nil} true: #{true}"
p :foo.to_s
p "bar".to_sym
p 255.to_s
p 255.to_s(16)
p 255.to_s(2)
p "42".to_i + 1
p "  pad".strip
p "ab".ljust(5, ".")
p "ab".rjust(5)
p "ab".center(6, "*")
p "".empty?
p "Ruby".capitalize
p "AbC".downcase

# exceptions with messages, user exceptions
class ValidationError < StandardError
  def initialize(field)
    super("invalid #{field}")
    @field = field
  end
  def field
    @field
  end
end
begin
  raise ValidationError.new("name")
rescue ValidationError => e
  p e
  p e.message
  p e.field
end
begin
  raise ArgumentError, "bad value"
rescue => e
  p e.message
  puts e
end
begin
  raise "plain"
rescue => e
  p e
  p e.class
end
e = RuntimeError.new("made")
p e.message

# many objects, so that the collector runs
list = nil
i = 0
while i < 20000
  node = Point.new(i, i * 2)
  node.label = "node #{i}"
  list = node if i % 1000 == 0
  i += 1
end
p list.x
p list.label
sum = 0
3000.times { |k| sum += Point.new(k, 1).x }
p sum
