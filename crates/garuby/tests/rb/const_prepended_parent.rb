# A constant of a module prepended to a superclass comes before the superclass's own, one of a
# module prepended to the class itself after the class's own; also with the readers warmed up.
def try
  yield
rescue NameError => e
  "#{e.class}: #{e.message}"
end
module X; K = :x; ONLY = :x_only; end
module Y; K = :y; end
module Z; K = :z; end
class G; K = :g; def g = K; end
class P < G; K = :p; def r = K; def self.s = K; end
class I < P; def r = K; def self.s = K; def b = [1].map { K }[0]; def o = ONLY; end
class J < I; def r = K; end
def all
  i, j, pp = I.new, J.new, P.new
  [i.r, i.b, I.s, I::K, j.r, J::K, pp.r, P.s, P::K, G.new.g, G::K, try { i.o }, try { I::ONLY },
   I.const_get(:K), P.const_get(:K)].map(&:to_s)
rescue NameError => e
  [e.message]
end
def seen
  40.times { all }
  p all
end
seen
P.prepend(X)
seen
p I.constants.sort, P.constants.sort, I.const_source_location(:K)[1] == X.const_source_location(:K)[1]
P.prepend(Y)
seen
G.prepend(Z)
seen
I.prepend(Module.new { const_set(:K, :own) })
seen
I.const_set(:K, :i)
seen
X.const_set(:LATE, 1)
class I; def late = LATE; end
40.times { I.new.late }
p I.new.late
Y.const_set(:LATE, 2)
p I.new.late
P.const_set(:LATE, 3)
p I.new.late, P::LATE
# prepended to a module that is included
module M; MK = :m; end
class C1; include M; def r = MK; end
class C2 < C1; def r = MK; end
c = [C1.new, C2.new]
40.times { c.each(&:r) }
module N; MK = :n; end
M.prepend(N)
p c.map(&:r), C1::MK, C2::MK, M::MK
# Integer#next is succ
p 1.next, -1.next, (2**62 - 1).next, (2**64).next, 5.method(:next).name, Integer.instance_method(:next).arity
def nx(i) = i.next
40.times { |i| nx(i) }
p nx(7), nx(2**62 - 1), nx("az")
