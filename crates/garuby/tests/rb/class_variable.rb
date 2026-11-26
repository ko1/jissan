# Class variables: the class of the lexical scope (past singleton classes) and its ancestors.
class A
  p defined?(@@x)
  @@x = 1
  p defined?(@@x)
  def get = @@x
  def self.sget = @@x
  class << self
    def ssget = @@x
    p @@x
  end
  def inc = @@x += 1
end
class B < A
  def bget = @@x
  def bset(v) = @@x = v
  @@y ||= 5
  @@y ||= 6
  p @@y
end
p A.new.get, A.sget, A.ssget, B.new.bget
B.new.bset(10)
p A.new.get, A.new.inc
module M
  @@m = :m
  def mget = @@m
end
class C
  include M
  p @@m
end
p C.new.mget
begin
  class D; p @@nope; end
rescue NameError => e
  p e.message
end
begin
  @@top = 1
rescue RuntimeError => e
  p e.message
end
def topm = @@x
begin
  topm
rescue RuntimeError => e
  p e.message
end
p defined?(@@zz)
p [1].map { A.new.get }
class A
  p [1].map { @@x }
  @@x &&= 99
  p @@x
end
module M2
  @@n ||= 1
  p @@n
end
class E
  @@a, @@b = 1, 2
  class << self
    @@c = 3
    def all = [@@a, @@b, @@c]
  end
  def blk = [1, 2].map { |i| @@a += i }
  def missing = @@missing
  p defined?(@@a), defined?(@@missing)
end
p E.all, E.new.blk, E.all
begin
  E.new.missing
rescue NameError => e
  p e.message
end
class F < E
  @@a = :from_f
  @@f = 1
end
p E.all, defined?(E::X)
class E
  p defined?(@@f)
end
class G
  @@s = [1, "x" * 3]
  def self.s = @@s
end
junk = (1..50).map { |i| "j#{i}" }
p G.s, junk.size
