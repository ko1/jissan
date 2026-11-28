class Pt
  attr_accessor :x, :y
  def initialize(x, y) = (@x, @y = x, y)
  def initialize_copy(o)
    puts "initialize_copy #{o.x}"
    super
    @y = o.y * 10
  end
end
a = Pt.new(1, 2)
b = a.dup
p a.equal?(b), b.class, b.x, b.y, a.y
b.x = 99
p a.x
def a.hi = 1
p a.dup.respond_to?(:hi)
p a.clone.x

s = "abc"
t = s.dup
t << "d"
p s, t, s.equal?(t)
class MyS < String; end
m = MyS.new("q").dup
p m.class, m

r = (1..3)
p r.dup, r.dup.equal?(r)
p 1.dup, :a.dup, nil.dup, 1.5.dup, true.clone

u = +"lit"
p u, (-u)
