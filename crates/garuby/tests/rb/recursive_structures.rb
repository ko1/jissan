a = [1, "two"]
a << a
p a
puts a.to_s
puts a.inspect
h = {x: 1}
h[:self] = h
p h
b = [1]
b << [b, 2]
p b
puts a
puts b
begin; a.join("-"); rescue ArgumentError => e; p e.message; end
c = []; d = [c]; c << d
begin; c.join; rescue ArgumentError => e; p e.message; end
begin; a.flatten; rescue ArgumentError => e; p e.message; end
begin; c.flatten; rescue ArgumentError => e; p e.message; end
p a.flatten(1).size
x = [1, 2]; 3.times { x << x }
y = [1, 2]; 3.times { y << y }
p x == y, x.eql?(y), x == x
z = [1, 2]; 3.times { z << z }; z << 9
p x == z
h1 = {x: 1}; h1[:s] = h1
h2 = {x: 1}; h2[:s] = h2
p h1 == h2
e = []; e << e
p e.hash == [e].hash, e.hash == [[e]].hash, x.hash == y.hash
class Foo; def initialize; @me = self; end; end
p Foo.new.inspect.end_with?(" ...>>")
p [1, [2, [3]]].flatten, [[1, [2]], 3].eql?([[1, [2]], 3])
