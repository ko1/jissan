# The value of `a.x = v` and `a[i] = v` is `v`, not what the setter returns.
class O
  def initialize; @foo = 1; @h = {}; end
  def foo; @foo; end
  def foo=(v); @foo = v; :ignored; end
  def [](*k); @h[k]; end
  def []=(*a); v = a.pop; @h[a] = v; :ignored; end
end
o = O.new
p(o.foo = 5)
p(o[1] = 2)
p(o[1, 2] = 3)
x = (o.foo = 7)
p x
p(o.foo += 1)
p(o.foo -= 3)
p(o[1] += 1)
p(o[9] ||= 4)
p(o[9] ||= 5)
p(o[9] &&= 6)
p(o.foo ||= 1)
p(o.foo &&= 11)
y = o.foo = o[3] = 12
p y, o.foo, o[3]
p [o.foo = 1, o[0] = 2]

a = [1, 2]
p(a[*[0]] = 5)
p(a[*[0, 1]] = [6])
p a
p(a.[]=(0, 9))
p(o.send(:foo=, 3))

n = nil
p(n&.foo = 1)
p(o&.foo = 13)
p o.foo

class P
  def set; [(self.v = 1), (self[0] = 2)]; end
  private
  def v=(x); :no; end
  def []=(i, x); :no; end
end
p P.new.set
