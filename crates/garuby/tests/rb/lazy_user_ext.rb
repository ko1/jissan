# A method the program defined before a lazily loaded core source stays.
class Array
  def union(*) = :mine
  def product(*) = :mine_product
end
class Integer
  def nonzero? = :mine_nz
end
p [1].union([2])
p "a".ord
p [1].union([2])
p [1].product([2])
p [1, 2].sum
p 5.nonzero?
p [1].union([2])
class E
  include Enumerable
  def each = yield(1)
end
module Enumerable
  def cycle(*) = :mine_cycle
end
p E.new.cycle
p E.new.collect_concat { |x| [x, x] }
p E.new.cycle
p 1.respond_to?(:nonzero?)
