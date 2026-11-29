# Array#<=>, Array.[], Hash.[], Class#allocate, nil.to_a
class V
  attr_reader :n
  def initialize(n) = @n = n
  # allocates (and collects) inside the comparison
  def <=>(o)
    junk = Array.new(20) { |i| "x" * (i + 50) }
    GC.start
    junk.size > 0 ? n <=> o.n : nil
  end
end
p([V.new(1)] <=> [V.new(2)])
p([V.new(2), V.new(1)] <=> [V.new(2), V.new(1)])
p([V.new(3), V.new(5)] <=> [V.new(3), V.new(4)])
p([1, 2, 3] <=> [1, 2, 4])
p([1, 2, 3] <=> [1, 2])
p([1, 2] <=> [1, 2, 3])
p([] <=> [])
p([1, [2, 3]] <=> [1, [2, 4]])
p([1, "a"] <=> [1, 2])
p([1, 2] <=> 5)
p([1, 2] <=> nil)
class W; def to_ary = [1, 2, 3]; end
p([1, 2, 3] <=> W.new)
p([1, 2, 4] <=> W.new)
a = [1]
a << a
p(a <=> a)
b = [1]
b << b
p(a <=> b)

p Array[1, 2], Array[], Array["a", [3]]
class SA < Array; end
p SA[1, 2].class, SA[3]
class SH < Hash; def self.[](*a) = (r = super; r[:own] = true; r); end
p Hash[1, 2, 3, 4], Hash[], Hash[[[:a, 1], [:b]]], Hash[{x: 1}]
p SH[:k, 1], SH[:k, 1].class, SH[[[:a, 2]]]
h = Hash.new(5); h[:z] = 1
p Hash[h][:nope], Hash[h]
def t = yield rescue "#{$!.class}: #{$!.message}"
p t { Hash[1, 2, 3] }
p t { Hash[[[1, 2], 3]] }
p t { Hash[[[1, 2, 3]]] }
p t { Hash[[[1, 2], []]] }
p t { Hash[[nil]] }
class TA; def to_ary = [[5, 6], [7, 8]]; end
p Hash[TA.new]

class Plain; def initialize = @x = 1; def x = @x; end
o = Plain.allocate
p o.class, o.x
class SS < String; end
class SE < StandardError; end
p SS.allocate.class, SS.allocate, SE.allocate.class, Hash.allocate, Array.allocate
p t { Integer.allocate }
p t { Symbol.allocate }
p t { NilClass.allocate }
p t { Plain.singleton_class.allocate }
p t { Proc.allocate }
p nil.to_a
