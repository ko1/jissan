# Constants read through the cache's helper, and `a, b = x` / `f(*x)` through the helpers for
# an Array (docs/jit.md 5.12): each case is compiled with its caches filled at thresholds
# above 1, then what the cache holds is changed.

def hot(n = 40) = n.times.map { |i| yield i }.last
def err
  yield
rescue Exception => e
  [e.class, e.message[0, 60]]
end

# 1. a constant: read, set again, removed, const_missing, set by const_set
K = 1
def k = K
p hot { k }
Object.send(:remove_const, :K)
p err { k }
K = 2
p k, hot { k }
Object.send(:remove_const, :K)
Object.const_set(:K, 3)
p k
class Object
  def self.const_missing(n) = [:missing, n]
end
Object.send(:remove_const, :K)
p k, hot { k }
class << Object
  remove_method :const_missing
end
K = [4]
p k, hot { k << 1 }.size

# 2. the lexical scope decides, not the receiver; one function under two scopes
module M1
  V = :m1
  def self.get = V
  class Inner
    def get = V
    def both = [V, W]
  end
  W = :w1
end
module M2
  V = :m2
  class Sub < M1::Inner
    V = :sub
  end
end
p hot { M1.get }, hot { M2::Sub.new.get }, M2::Sub.new.both
blk = proc { V rescue :none }
V = :top
p hot { blk.call }, hot { M1.module_eval(&blk) }, hot { M2.instance_eval(&blk) }
module M1
  remove_const :V
  V = :m1b
end
p M1.get, M2::Sub.new.get, hot { M1.get }

# 2b. one function under several scopes: the body of `class << o`, and a method defined in it
class P1; V = :p1; end
class P2; V = :p2; end
def sv(o) = class << o; V; end
def sdef(o)
  class << o
    def k = V
  end
  o.k
end
ps = [P1.new, P2.new, P1.new, Object.new, P2.new]
p hot(60) { |i| sv(ps[i % 5]) }, ps.map { |o| sv(o) }, hot(60) { |i| sdef(ps[i % 5]) }, ps.map { |o| sdef(o) }
def kk(o) = o.k
p hot(60) { |i| kk(ps[i % 5]) }, ps.map { |o| kk(o) }

# 3. a scope found by an outer one, then shadowed by a nearer one
module Out
  X = :outer
  module In
    def self.x = X
  end
end
p hot { Out::In.x }
module Out
  module In
    X = :inner
  end
end
p Out::In.x, hot { Out::In.x }

# 4. a constant in a method called natively (the frame's record is machine code's), in a
# block, in a loop's body
C1 = 10
def leaf(i) = i + C1
def caller_(n) = (s = 0; n.times { |i| s += leaf(i) }; s)
def loop_const(n)
  s = 0
  i = 0
  while i < n
    s += C1
    i += 1
  end
  s
end
p hot { caller_(50) }, loop_const(3000)
Object.send(:remove_const, :C1)
C1 = 20
p caller_(50), loop_const(3000), leaf(1)

# 5. `a, b = x`: an Array, shorter and longer ones, nil, a value, to_ary, nested, a rest
def two(x) = (a, b = x; [a, b])
def first_only(x) = (a, = x; a)
def nested(x) = (a, (b, c), d = x; [a, b, c, d])
def rest(x) = (a, *b, c = x; [a, b, c])
class Ary
  def initialize(*v) = @v = v
  def to_ary = @v
end
class BadAry
  def to_ary = 1
end
p hot { |i| two([i, i + 1]) }, two([1]), two([1, 2, 3]), two([]), two(nil), two(5), two(:s), two(1..2), two(Ary.new(7, 8)), two("ab")
p hot { |i| first_only([i]) }, first_only(nil), first_only(9), first_only(Ary.new)
p hot { |i| nested([i, [1, 2], 3]) }, nested([1, 2, 3]), nested([1, nil]), nested([1, Ary.new(5, 6), 7]), nested(Ary.new(1, [2, 3], 4))
p hot { |i| rest([i, 2, 3, 4]) }, rest([1]), rest(nil), rest(Ary.new(1, 2))
p err { two(BadAry.new) }
big = [1, 2]
def mutate(x) = (a, b = x; x << a; [a, b, x.size])
p hot { mutate(big) }
frozen = [1, 2].freeze
p hot { two(frozen) }, two(frozen).frozen?

# 6. `f(*x)`: an Array, nil, a Range, a value, to_a; the callee changes its arguments
def take(*a) = a
def take2(a, b = :d) = [a, b]
def sp(x) = take(*x)
def sp2(x) = take2(*x)
def sp_send(x) = send(*x)
class ToA
  def to_a = [:to_a]
end
src = [1, 2]
p hot { sp(src) }, sp([]), sp(nil), sp(1..3), sp(5), sp(ToA.new), sp("s"), sp({ a: 1 })
p hot { sp2(src) }, sp2([1]), err { sp2([]) }, err { sp2([1, 2, 3]) }
def grow(*a) = (a << 9; a)
def sp_grow(x) = grow(*x)
p hot { sp_grow(src) }, src
p hot { sp_send([:take2, 1, 2]) }, sp_send([:take, 3]), err { sp_send([]) }, err { sp_send(nil) }

# 7. `a[i] = v`: an Array and an index within it; past the end, negative, frozen, a Hash, a
# String, a Bignum index, an index that is no Integer; then `[]=` redefined
def set(a, i, v) = (a[i] = v)
def val(a, i, v) = [(a[i] = v), a[i]]
a = [0, 0, 0]
p hot { |i| set(a, i % 3, i) }, a, val(a, -1, :x), a, val(a, -3, :y), a
p set(a, 5, 1), a, err { set(a, -9, 1) }, err { set(a, 1 << 70, 1) }, err { set(a, :s, 1) }, set(a, 1.9, :f), a
fz = [1].freeze
p err { set(fz, 0, 2) }, fz
h = {}
p hot { |i| set(h, i % 2, i) }, h, val("abc", 0, "x"), err { set(nil, 0, 1) }
class SubAry < Array
  def []=(i, v)
    super(i, [v])
  end
end
sa = SubAry.new([1, 2])
p set(sa, 0, 7), sa, set(a, 0, 7), a[0]
class Array
  alias_method :old_aset, :[]=
  def []=(i, v)
    old_aset(i, [v])
  end
end
p set(a, 0, 8), a[0], hot { |i| set(a, 1, i) }, a[1]
class Array
  alias_method :[]=, :old_aset
end
p set(a, 0, 9), a[0]
