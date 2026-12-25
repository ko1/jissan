# A method of a core class whose code is loaded at its first use, when the program has one of the
# same name further up (docs/lazy-core.md): the class's own is found, not the program's.
class Object
  def between?(a, b) = :object
  def digits = :object
end
module Kernel
  def tally = :kernel
  def nonzero? = :kernel
end
module Up
  def index(x) = :up
  def cycle = :up
  def unpack1(f) = :up
end
class String
  include Up
end
class Array
  include Up
  def product(*a) = [:own, a]
end

p "abc".index("c")
p 5.between?(1, 9), nil.between?(1, 2)
p 12.digits, "12".digits
p [1, 1].tally, 5.tally
p 5.nonzero?, "".nonzero?
p [1, 2].product([3])
p "AB".unpack1("C")

# removed: the core's is gone with the program's
class Array
  remove_method :product
end
begin
  [1].product([2])
rescue NoMethodError => e
  puts e.message
end

# undefined before its first use
class Integer
  undef_method :ceildiv
end
begin
  5.ceildiv(2)
rescue NoMethodError => e
  puts e.message
end
p 5.respond_to?(:ceildiv), 5.respond_to?(:fdiv)
