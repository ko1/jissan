# alias new old: the method as it is now, under another name
class A
  def hello = "hello from A"
  alias hi hello
  alias :greet :hello
  def hello = "changed"
end
a = A.new
p a.hi, a.greet, a.hello

# of an inherited method, of a builtin, and with super
class B < A
  alias b_hi hi
  def to_s = "a B"
  alias str to_s
  alias size_of_inspect inspect
  def hello = "B, then " + super
  alias hello2 hello
end
b = B.new
p b.b_hi, b.str, b.hello2

# operators and predicate names
class Num
  def initialize(n) = @n = n
  def plus(o) = Num.new(@n + o.n)
  def n = @n
  alias + plus
  alias value? n
end
p (Num.new(1) + Num.new(2)).n, Num.new(3).value?

# an alias redefines what a call site found before
class C
  def x = 1
  def y = 2
end
c = C.new
r = []
2.times do |i|
  r << c.x
end
class C
  alias x y
end
r << c.x
p r

# at the top level (Object), in a module, in a singleton class
def top_m = :top
alias top_alias top_m
p top_alias
module M
  def mm = :mm
  alias mm2 mm
end
class D
  include M
end
p D.new.mm2
o = Object.new
class << o
  def s = :s
  alias s2 s
end
p o.s2

# the value of alias is nil
p((alias zz top_m))

# a method that does not exist: NameError
begin
  class A
    alias nope no_such_method
  end
rescue NameError => e
  p e.class, e.message
end
begin
  module M
    alias nope no_such_method
  end
rescue NameError => e
  p e.message
end
