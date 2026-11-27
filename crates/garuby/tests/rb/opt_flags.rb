# What turns an opt_* op's fast path off and on again: a redefinition in the class, in a module it
# includes (for a method it inherits), in Object, undef, remove_method, visibility.
def ops(x, y) = [x + y, x - y, x * y, x / y, x % y, x < y, x <= y, x > y, x >= y, x == y, x != y]
p ops(7, 2)

class Integer
  alias orig_minus -
  def -(o) = :minus
end
p ops(7, 2)
class Integer
  alias - orig_minus
end
p ops(7, 2)

class Integer
  alias orig_lt <
  undef_method :<
end
begin
  p 1 < 2
rescue NoMethodError => e
  p e.message
end
class Integer
  alias < orig_lt
end
p 1 < 2

class Integer
  alias orig_eq ==
  def ==(o) = o == :one
end
p 1 == 1, 1 == :one, 1 != 1, 1 != :one
class Integer
  alias == orig_eq
end
p 1 == 1, 1 != 1

module NotM
  def !() = :m_not
end
p !true, !false, !nil
class TrueClass
  include NotM
end
p !true, !false, !nil
class FalseClass
  def !() = :false_not
end
p !true, !false, !nil

class Object
  def !=(o) = :object_neq
end
p 1 != 1, 1.0 != 1, nil != 1

class Float
  private :+
end
begin
  p 1.5 + 1
rescue NoMethodError => e
  p e.message
end
class Float
  public :+
end
p 1.5 + 1

def count(n)
  i = 0
  i += 1 while i < n
  i
end
p count(5)
class Integer
  def <(o) = false
end
p count(5)
