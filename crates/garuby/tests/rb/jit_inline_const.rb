# Constants read in an inlined block or in a method that yields to it (docs/jit-inline.md 8):
# found in the scope of the block's own `class` or `module`, not in the yielder's or at the top
# level, and followed when they change while the clone runs.

V = :top
N = 1000
class Y
  V = :yielder
  N = 500
  def up(n)
    i = 0
    while i < n
      yield i
      i += 1
    end
    V
  end
  def one(x) = yield(x + N)
end
Y0 = Y.new

module A
  V = :a
  N = 1
  class In
    def ti(n) = (r = 0; n.times { |i| r += N }; r)
    def ea(l) = (r = nil; l.each { |x| r = V }; r)
    def ma(l) = l.map { |x| [x + N, V] }
    def mn(l) = l.map { |x| x + N }
    def yi(n) = (r = 0; t = Y0.up(n) { |i| r += N }; [r, t])
    def ys(n) = (r = nil; t = Y0.up(n) { |i| r = V }; [r, t])
    def yo(x) = Y0.one(x) { |y| y + N }
    def ne(l) = l.map { |x| Y0.one(x) { |y| y + N } + N }
    def lo(k)
      s = 0
      i = 0
      while i < k
        3.times { |j| s += N }
        s += N
        i += 1
      end
      s
    end
  end
end
class B
  V = :b
  N = 2
  def ti(n) = (r = 0; n.times { |i| r += N }; r)
  def ea(l) = (r = nil; l.each { |x| r = V }; r)
  def ma(l) = l.map { |x| [x + N, V] }
  def mn(l) = l.map { |x| x + N }
  def yi(n) = (r = 0; t = Y0.up(n) { |i| r += N }; [r, t])
  def ys(n) = (r = nil; t = Y0.up(n) { |i| r = V }; [r, t])
  def yo(x) = Y0.one(x) { |y| y + N }
  def ne(l) = l.map { |x| Y0.one(x) { |y| y + N } + N }
  def lo(k)
    s = 0
    k.times { |i| s += N; 2.times { |j| s += N } }
    s
  end
end
def tops(l) = [l.map { |x| x + N }, Y0.one(1) { |y| y + N }, l.map { V }]
def all(o) = [o.ti(3), o.ea([1, 2]), o.ma([1]), o.mn([1, 2]), o.yi(2), o.ys(2), o.yo(1), o.ne([1, 2]), o.lo(40)]
a, b = A::In.new, B.new
100.times { |i| all(a); all(b); tops([1]) }
p all(a), all(b), tops([1, 2])

# one function in several lexical scopes
module M1; class C; V = :one; N = 1; end; end
module M2; class C; V = :two; N = 2; end; end
module M3; class C; V = 3.5; N = 3; end; end
[M1, M2, M3].each do |m|
  class m::C
    def e(l) = l.map { |x| [V, x + N] }
    def t(n) = (r = []; n.times { |i| r << V if i == 1 }; r)
    def y(x) = Y0.one(x) { |v| [v + N, V] }
    def s(n) = (r = 0; n.times { |i| r += N }; r)
  end
end
os = [M1, M2, M3].map { |m| m::C.new }
def each1(o) = [o.e([1]), o.t(2), o.y(1), o.s(4)]
os.each { |o| 100.times { each1(o) }; p each1(o) }
p os.map { |o| each1(o) }
100.times { os.each { |o| each1(o) } }
p os.map { |o| each1(o) }

# instance_eval, class_eval, define_method: the block's own scope
class Host; V = :host; N = 7; end
module E
  V = :e
  N = 70
  def self.ie(o, l) = o.instance_eval { l.map { |x| [x + N, V] } }
  def self.ce(l) = Host.class_eval { l.map { |x| [x + N, V] } }
  Host.define_method(:dm) { |l| l.map { |x| [x + N, V] } }
  Host.class_eval { define_method(:dn) { |n| r = 0; n.times { r += N }; r } }
  def self.str(l) = Host.class_eval("[#{l.join(',')}].map { |x| [x + N, V] }")
end
h = Host.new
100.times { E.ie(h, [1]); E.ce([1]); h.dm([1]); h.dn(2) }
p E.ie(h, [1, 2]), E.ce([1]), h.dm([1]), h.dn(5), E.str([1])

# the constant changes: between two calls, and in a turn of the loop that reads it
$VERBOSE = nil
class R
  K = 1
  S = "s"
  def m(l, at) = l.map { |x| R.const_set(:K, K + 10) if x == at; K }
  def t(n, at) = (r = []; n.times { |i| R.const_set(:S, S + "+") if i == at; r << S }; r)
  def y(n, at) = (r = 0; Y0.up(n) { |i| R.const_set(:K, 100) if i == at; r += K }; r)
  def g(l) = l.map { |x| x + K }
  def d(l) = l.map { |x| R.send(:remove_const, :K) if x == 3; K }
end
o = R.new
100.times { o.m([1, 2], 9); o.t(3, 9); o.y(3, 9); o.g([1]); o.d([1]) }
p o.m([1, 2, 3], 2), o.g([1]), o.t(4, 1), o.y(4, 2), o.g([1, 2])
R::K = 5
p o.g([1, 2]), o.m([1], 9)
p (o.d([1, 3, 4]) rescue [$!.class, $!.message])
N2 = 8
class R; K = N2; end
100.times { o.g([1]) }
p o.g([1])
class Late
  def f(l) = l.map { |x| x > 1 ? LATE : x }
end
100.times { Late.new.f([1]) }
p (Late.new.f([2]) rescue $!.class)
LATE = :here
p Late.new.f([1, 2])
class Late; LATE = :inner; end
100.times { Late.new.f([2]) }
p Late.new.f([1, 2])
