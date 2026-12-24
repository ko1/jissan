# Method and UnboundMethod: eql? and hash go with ==.
#   a.method(:size).eql?(a.method(:size))  actual (garuby 8554ab9): false   expected: true
a = [1]
b = [1]
p a.method(:size) == a.method(:size), a.method(:size).eql?(a.method(:size)), a.method(:size).hash == a.method(:size).hash
p({ a.method(:size) => 1 }[a.method(:size)], { a.method(:size) => 1 }[b.method(:size)])
p a.method(:size).eql?(b.method(:size)), a.method(:size).eql?(a.method(:push)), a.method(:size).eql?(1)
u = Array.instance_method(:size)
p u.eql?(Array.instance_method(:size)), u.hash == Array.instance_method(:size).hash, u.eql?(Array.instance_method(:push))
class C
  def x = 1
  attr_reader :y
  define_method(:z) { 2 }
end
c = C.new
p %i[x y z].map { |n| c.method(n).eql?(c.method(n)) && c.method(n).hash == c.method(n).hash }
p [c.method(:x), c.method(:x), c.method(:z)].uniq.size
