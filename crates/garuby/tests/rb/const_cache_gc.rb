# A get_constant cache that is valid across a collection holds the moved value (Vm::collect).
S = +"abc"
A = [1, [2, 3]]
def s = S
def a = A
r = []
200.times do |i|
  junk = Array.new(i % 7) { |j| "x" * j }
  s << i.to_s if i % 50 == 0
  r << (s.equal?(S) && a.equal?(A) && a[1][1] == 3)
  junk.size
end
p r.all?, s, a
GC.start
p s.equal?(S), a.equal?(A), s
module M
  T = Object.new
  def self.t = T
end
x = M.t
GC.start
p M.t.equal?(x), M.t.equal?(M::T)
