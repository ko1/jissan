# The inline cache of attr_writer: each call site runs several times, so that the cached path
# (same shape, slot present, not frozen) and its misses are both taken.
class P
  attr_accessor :x, :y
  def initialize(x) = @x = x
end

def set(o, v) = o.x = v
def val(o, v) = (o.x = v)

o = P.new(1)
3.times { |i| p val(o, i * 10) }
p o.x

# a new shape at the same site: the first assignment of @y, then cached
os = 3.times.map { P.new(0) }
os.each_with_index { |q, i| q.y = i }
p os.map(&:y)
os.each { |q| q.y = :again }
p os.map(&:y)

# objects of different shapes through one site
a = P.new(1)
b = P.allocate
3.times { |i| set(a, i); set(b, -i) }
p [a.x, b.x, b.instance_variables]

# frozen after the cache was filled
f = P.new(1)
2.times { set(f, 2) }
f.freeze
begin
  set(f, 3)
rescue => e
  p e.class, e.message.sub(/0x\h+/, "0x"), e.receiver.equal?(f)
end
p f.x

# redefined attr_writer
class P
  def x=(v)
    @x = v * 100
  end
end
set(o, 2)
p o.x
class P
  remove_method :x=
end
begin
  set(o, 3)
rescue NoMethodError => e
  p e.message
end
class P
  attr_writer :x
end
set(o, 4)
p o.x

# prepend
module Pre
  def x=(v)
    super(v + 1)
  end
end
P.prepend(Pre)
set(o, 5)
p o.x

# singleton x=
s = P.new(0)
3.times { |i| set(s, i) }
def s.x=(v)
  @x = :singleton
end
set(s, 9)
p s.x
set(o, 6)
p o.x

# private writer
class Q
  attr_writer :z
  private :z=
  def z = @z
  def via_self(v) = self.z = v
end
q = Q.new
2.times do |i|
  begin
    q.z = i
  rescue NoMethodError => e
    p e.message
  end
end
p q.via_self(7), q.z

# method_missing
class R
  def method_missing(m, *a) = [m, a]
end
r = R.new
p r.send(:w=, 1)
2.times { p((r.w = 2)) }

# safe navigation, op-assign, multiple assignment
n = nil
p((n&.x = 1))
t = P.new(1)
3.times { t.x += 1 }
p t.x
t.x, t.y = 7, 8
p [t.x, t.y]
p((t&.x = 9), t.x)

# Struct setters
S = Struct.new(:a, :b)
st = S.new(1, 2)
3.times { |i| st.a = i }
p st
st.freeze
begin
  st.a = 1
rescue => e
  p e.class
end

# attr_writer on a non-object receiver's class
class Integer
  attr_writer :zz
end
begin
  1.zz = 2
rescue => e
  p e.class, e.message
end
