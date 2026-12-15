# freeze / frozen? / FrozenError (message and receiver)
def try
  yield
rescue => e
  puts "#{e.class}: #{e.message}"
  e
end

class Foo
  attr_accessor :a
  def initialize; @a = 1; end
  def set_b(v) = @b = v
  def inspect = "#<Foo>"
end

p [1.frozen?, :a.frozen?, nil.frozen?, true.frozen?, 1.5.frozen?, (1..2).frozen?, Range.new(1, 3).frozen?]
p [Object.new.frozen?, "x".frozen?, [].frozen?, {}.frozen?, Foo.frozen?, 1e300.frozen?]
o = Foo.new
p o.freeze.equal?(o)
p o.frozen?
p o.a
e = try { o.a = 2 }
p e.receiver.equal?(o)
try { o.set_b(3) }
try { o.instance_variable_set(:@c, 4) }
try { o.instance_variable_set(:@a, 4) }
p o.instance_variables
o2 = Foo.new
o2.set_b(1)
o2.set_b(2)
p o2.instance_variable_get(:@b)
# a frozen object of a shape whose ivar sets are cached
xs = Array.new(3) { Foo.new }
xs[1].freeze
xs.each { |x| try { x.set_b(5) } }
p xs.map { |x| x.instance_variable_get(:@b) }
try { 1.instance_variable_set(:@a, 1) }
try { :s.instance_variable_set(:@a, 1) }
e = try { (1..2).instance_variable_set(:@a, 1) }
p e.receiver
try { FrozenError.new("m").receiver }
p FrozenError.ancestors.include?(RuntimeError)
p 1.freeze, nil.freeze
try { o.remove_instance_variable(:@a) }
class Foo; end
Foo.instance_variable_set(:@k, 1)
Foo.freeze
try { Foo.instance_variable_set(:@k, 2) }
p Foo.instance_variable_get(:@k)
