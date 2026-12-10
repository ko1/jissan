def t(x)
  [x + 1, x - 1, x < 8, x <= 8, x > 8, x >= 8, x == 8, x != 8]
end
def u(x) = [x & 0xff, x | 0x80]
p t(3), t(8), t(2.5)
p u(0x1234), u(-1)
class Foo
  def method_missing(m, *a) = [m, a]
  def respond_to_missing?(*) = true
end
p t(Foo.new) rescue p $!
p u(Foo.new)
begin
  nil + 1
rescue NoMethodError => e
  p e.message
end
class Integer
  alias old_plus +
  alias old_lt <
  def +(o) = "plus(#{o.inspect})"
  def <(o) = :lt
end
p t(3)
p 5 + 1
class Integer
  alias + old_plus
  alias < old_lt
end
p t(3)
x = 0
i = 0
while i < 10
  x = x + i if i != 3
  i += 1
end
p x
