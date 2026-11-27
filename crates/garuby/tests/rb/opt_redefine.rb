# opt_* instructions behave as the sends they stand for: redefined, private and protected operators, method_missing.
p 1 + 2, 3 - 1, 2 * 3, 7 / 2, 7 % 3, 1 < 2, 1 <= 1, 2 > 1, 2 >= 3, 1 == 1, 1 != 1
p 1.5 + 2, "a" + "b", [1] + [2], nil == nil, nil != 1, !nil, !1, !"x"

class Foo
  def +(o) = "Foo+#{o}"
  def ==(o) = :eq
  def !() = :not
  def method_missing(m, *a) = "mm #{m} #{a.inspect}"
  def respond_to_missing?(*) = true
end
f = Foo.new
p f + 1, f == 2, f != 2, !f, f - 3, f < 4

class Bar
  private def +(o) = "private+"
  protected def -(o) = "protected-"
  def add_self = self + 1
  def sub_other(o) = o - 1
end
b = Bar.new
begin; b + 1; rescue NoMethodError => e; p e.message; end
begin; b - 1; rescue NoMethodError => e; p e.message; end
p b.add_self
p b.sub_other(Bar.new)

def boom(x) = x + nil
begin
  boom(1)
rescue TypeError => e
  p e.message
end

class Baz
  def +(o) = raise("in +")
end
begin
  Baz.new + 1
rescue => e
  p e.message
end

class Integer
  alias old_plus +
  def +(o) = old_plus(o).old_plus(100)
end
p 1 + 2
class Integer
  remove_method :+
  alias + old_plus
end
p 1 + 2
class Integer
  def ==(o) = :int_eq
end
p 1 == 1, 1 != 1
class Float
  def +(o) = :float_plus
end
p 1.5 + 1
class NilClass
  def !() = :nil_not
end
p !nil, !false
class Integer
  private :-
end
begin; p 3 - 1; rescue NoMethodError => e; p e.message; end
