# attr_reader read by send_op_other through the slot cached in the call site's cache.
class P
  attr_reader :a, :b, :c
  def initialize(order)
    order.each { |n| instance_variable_set(n, n.to_s) }
  end
end
objs = [P.new([:@a, :@b]), P.new([:@b, :@a]), P.new([:@c]), P.new([]), P.new([:@a, :@b])]
def read_all(objs) = objs.map { |o| [o.a, o.b, o.c] }
3.times { p read_all(objs) }
o = objs[0]
o.instance_variable_set(:@c, :later)
p read_all([o, o])
o.remove_instance_variable(:@a)
p read_all([o, o])
class P
  def a = "method a"
end
p read_all(objs)
class Q < P
  attr_reader :a
end
q = Q.new([:@a])
p read_all([q, objs[1], q])
class R
  attr_reader :x
  private :x
  def initialize = @x = 1
  def own = x
end
r = R.new
p r.own
begin
  r.x
rescue NoMethodError => e
  puts e.message
end
class S
  attr_reader :y
  protected :y
  def initialize(y) = @y = y
  def other(s) = s.y
end
p S.new(1).other(S.new(2))
begin
  S.new(1).y
rescue NoMethodError => e
  puts e.message
end
def many(n)
  s = Struct.new(:v)
  k = Class.new { attr_reader :v; def initialize(v) = @v = v }
  (1..n).map { |i| k.new(i).v }.sum
end
p many(300)
big = Class.new do
  attr_reader :last
  def initialize
    70.times { |i| instance_variable_set(:"@v#{i}", i) }
    @last = :end
  end
end
b = big.new
p [b.last, b.last]
GC.start
p [b.last, objs[1].a]
