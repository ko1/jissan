# a&.b tests for nil itself (branch_nil): no method of the receiver is called for the test
class Liar
  def nil? = true
  def ==(o) = true
  def !() = true
  def v = :liar
end
p Liar.new&.v
o = BasicObject.new
def o.v = :basic
p o&.v

class NilClass
  alias_method :orig_nil_p, :nil?
  def nil? = false
  def ==(o) = false
end
p nil&.v
class NilClass
  alias_method :nil?, :orig_nil_p
  remove_method :==
end

# false is not nil
p false&.inspect

# in a loop: nil and not nil, the value after the join
s = 0
a = [1, nil, 2, nil, 3]
i = 0
while i < a.size
  s += (a[i]&.succ || 0)
  i += 1
end
p s

# rescue around &.
begin
  nil&.no_such
  1&.no_such
rescue NoMethodError => e
  p e.class
end

# the deconstruct cache: a pattern that does not deconstruct, then one that does
class D
  def initialize = @n = 0
  def deconstruct = (@n += 1; [1, 2])
  attr_reader :n
end
d = D.new
case d
in [9, 9] then p :no
in [1, x] then p x
end
p d.n
