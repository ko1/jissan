# A native call of a method under an alias: the call is invalid when the name the site
# sends is redefined, not the method's own name (jitfuzz seed 130061, docs/jit.md 5.13).

def hot(n = 40) = (0...n).map { |i| yield i }.last(2)

# 1. alias_method, then a def of the alias's name
def f1(a) = [:f1, a]
Object.class_eval { alias_method :f0, :f1 }
def call0(a) = f0(a)
p hot { |i| call0(i) }
Object.class_eval { def f0(a) = [:new_f0, a] }
p call0(1), hot { |i| call0(i) }, f1(2)

# 2. the alias keyword in a class; the original redefined (the alias keeps the old one)
class A
  def orig(x) = x + 1
  alias other orig
  def go(x) = other(x)
  def go2(x) = orig(x)
end
a = A.new
p hot { |i| a.go(i) }, hot { |i| a.go2(i) }
class A
  def orig(x) = x + 100
end
p a.go(1), a.go2(1), hot { |i| a.go(i) }, hot { |i| a.go2(i) }
class A
  def other(x) = x - 100
end
p a.go(1), a.go2(1), hot { |i| a.go(i) }

# 3. the alias removed (the superclass's method of that name), undefined, made private
class B0
  def name2(x) = [:b0, x]
end
class B < B0
  def real(x) = [:real, x]
  alias_method :name2, :real
  def go(x) = name2(x)
  def ext(o, x) = o.name2(x)
end
b = B.new
p hot { |i| b.go(i) }, hot { |i| b.ext(b, i) }
B.send(:remove_method, :name2)
p b.go(1), hot { |i| b.go(i) }, b.ext(b, 2)
B.send(:alias_method, :name2, :real)
p hot { |i| b.go(i) }, hot { |i| b.ext(b, i) }
B.send(:private, :name2)
p b.go(3)
begin
  b.ext(b, 4)
rescue NoMethodError => e
  p e.message
end
B.send(:undef_method, :name2)
begin
  b.go(5)
rescue NoMethodError => e
  p e.message
end

# 4. an alias in a subclass and a module's method under the alias's name; a singleton's
class C
  def m(x) = [:c, x]
  alias_method :al, :m
  def go(x) = al(x)
end
class D < C
end
c, d = C.new, D.new
p hot { |i| c.go(i) }, hot { |i| d.go(i) }
class D
  def al(x) = [:d_al, x]
end
p c.go(1), d.go(1), hot { |i| d.go(i) }
module M
  def al(x) = [:m_al, super]
end
C.prepend(M)
p c.go(2), hot { |i| c.go(i) }
def c.al(x) = [:single, x]
p c.go(3), hot { |i| c.go(i) }

# 5. in a block called by a builtin, with the redefinition in the loop (the seed's form)
def g1(a, b) = raise(IndexError, "b#{b}")
Object.class_eval { alias_method :g0, :g1 }
def loop_(a)
  t = 0
  [1, 2].each_with_index { |u, k| t = g0(a, [u, k]) }
  t
end
r = (0...40).map do |i|
  Object.class_eval { def g0(a, b) = a / (b[0] - 2) } if i == 35
  loop_(i)
rescue => e
  "#{e.class}: #{e.message}"
end
p r.last(6)

# 6. send of a Symbol that is an alias
class E
  def tgt(x) = [:tgt, x]
  alias_method :al, :tgt
  def go(m, x) = send(m, x)
end
e = E.new
p hot { |i| e.go(:al, i) }
class E
  def al(x) = [:al2, x]
end
p e.go(:al, 1), hot { |i| e.go(:al, i) }
