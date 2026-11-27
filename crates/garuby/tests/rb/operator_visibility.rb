# An operator instruction (`a + b`, `a < b`, ...) checks the visibility as a send does.
class V
  def initialize(n) = @n = n
  attr_reader :n
  def +(o) = V.new(@n + o.n)
  def -(o) = V.new(@n - o.n)
  def <(o) = @n < o.n
  def ==(o) = o.is_a?(V) && @n == o.n
  private :+
  protected :-, :<
  def add(o) = self + o
  def sub(o) = self - o
  def lt(o) = self < o
end
a, b = V.new(3), V.new(1)
p((a + b rescue [$!.class, $!.message]))
p((a - b rescue [$!.class, $!.message]))
p((a < b rescue [$!.class, $!.message]))
p a == b
p a.sub(b).n
p a.lt(b)
p((a.add(b).n rescue [$!.class, $!.message]))
class V
  public :+
end
p (a + b).n
class Integer
  private :+
end
p((1 + 2 rescue [$!.class, $!.message]))
class Integer
  public :+
end
p 1 + 2
