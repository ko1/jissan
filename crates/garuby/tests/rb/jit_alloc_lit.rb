# Array and String literals made in machine code, the set of an instance variable that adds
# it, and a native call's test of its receiver's class in the header (docs/jit.md 5.15).

# Array literals of 0 to 9 elements (more than 8: the interpreter's)
def a0 = []
def a1(x) = [x]
def a2(x, y) = [x, y]
def a3(x) = [x, x + 1, x + 2]
def a8(x) = [x, 1, x, 2, x, 3, x, 4]
def a9(x) = [x, 1, x, 2, x, 3, x, 4, x]
def mixed(x) = [x, nil, true, :s, 1.5, "s#{x}", [x], x.to_s]
r = (0...200).map { |i| [a0, a1(i), a2(i, i), a3(i), a8(i), a9(i)] }
p r[0], r[199], r.sum { |a| a.sum(&:size) }, r.sum { |a| a.flatten.sum }
p (0...100).map { |i| mixed(i) }.last
p a0.equal?(a0), a0.frozen?, a1(1).class
r = nil # (a variable keeps its object: GC stress would copy it each time)

# a literal is a new Array each time; pushes, growth and writes do not reach another
def grow(n)
  a = [n, n]
  a << n << n << n
  b = [a, a.size]
  a[7] = 1
  b << a.size
  b
end
p grow(1), (0...100).sum { |i| grow(i)[1] + grow(i)[2] }
def keep(i)
  a = [i, i * 2]
  b = [a[0], a[1], a]
  a[0] = :changed
  b
end
p keep(3), (0...100).map { |i| keep(i)[0] }.sum

# elements that are heap objects, across collections
def pair(a, b) = [a, b]
def chain(n)
  l = nil
  i = 0
  while i < n
    l = [i, l, "v#{i}"]
    i += 1
  end
  l
end
def walk(l)
  n = 0
  s = 0
  while l
    n += 1
    s += l[2].size
    l = l[1]
  end
  [n, s]
end
p walk(chain(3000))
ps = (0...300).map { |i| pair("a#{i}", [i]) }
GC.start
p ps[0], ps[299], ps.sum { |x| x[1][0] }
big = (0...50).map { |i| [i] * 600 }
p (0...300).map { |i| a3(i) }.then { |x| GC.start; x.sum(&:sum) }, big.sum(&:size)
ps = big = nil

# String literals of 0 to 25 bytes (more than 24: the interpreter's), bytes of every kind
def s0 = ""
def s1 = "a"
def s7 = "abcdefg"
def s8 = "abcdefgh"
def s9 = "abcdefghi"
def s16 = "0123456789abcdef"
def s24 = "0123456789abcdef01234567"
def s25 = "0123456789abcdef012345678"
def sbin = "\x00\xff\x80\x01"
def sutf = "日本語 é"
def sesc = "a\nb\t\\"
strs = (0...100).map { [s0, s1, s7, s8, s9, s16, s24, s25, sbin, sutf, sesc] }
p strs[0].first(8), strs[0].last(2), strs[50][8].bytes, strs[99].map(&:size), strs[99].map(&:bytesize), strs.flatten.sum(&:bytesize)
p sbin.bytes, sutf.encoding, sbin.encoding, s0.empty?, s8 == "abcdefgh", s9.hash == "abcdefghi".hash
strs = nil

# a literal is a new String each time: a change does not reach the next
def lit = "abc"
def change
  s = lit
  s << "def"
  s[0] = "X"
  t = "0123456789abcdef"
  t << t
  u = "k"
  u.upcase!
  [s, t.size, u, lit]
end
p change, (0...100).map { change[0] }.uniq, lit.equal?(lit), lit.frozen?
def dupped
  a = "orig"
  b = a.dup
  b << "+"
  c = a + "-"
  [a, b, c]
end
p (0...100).map { dupped }.uniq
def frozen_lit = "fr".freeze
def sym_key = { "k" => 1 }
p frozen_lit.frozen?, (begin; frozen_lit << "x"; rescue FrozenError => e; e.class; end), (0...50).map { sym_key["k"] }.sum
def cmp(i) = ["a", "b", "c"][i % 3] == "b"
p (0...99).count { |i| cmp(i) }
def many_lits(n)
  a = []
  i = 0
  while i < n
    a << "x" << "yy" << "zzz"
    i += 1
  end
  a
end
m = many_lits(5000)
p m.size, m.sum(&:size), m.uniq
m = nil

# a set that adds an instance variable: in order, out of order, on some paths, past the room
class Ord
  def initialize(n, how)
    case how
    when 0 then @a = n; @b = n + 1; @c = n + 2
    when 1 then @c = n; @b = n + 1; @a = n + 2
    when 2 then @a = n
    else @b = n; @a = n; @b = n + 5
    end
  end
  def set_more(n)
    @d = n
    @e = n
    @f = n
    self
  end
  def vals = [@a, @b, @c, @d, @e, @f]
  def names = instance_variables
end
os = (0...400).map { |i| Ord.new(i, i % 4) }
p os[0].vals, os[1].vals, os[2].vals, os[3].vals, os[0].names, os[1].names, os[3].names
os.each_with_index { |o, i| o.set_more(i) if i % 3 == 0 }
p os[0].vals, os[3].vals, os[9].names, os.sum { |o| o.vals.compact.sum }
more = (0...400).map { |i| Ord.new(i, i % 4).set_more(1) }
p more[0].vals, more[399].vals, more.sum { |o| o.vals.compact.sum }
class Fz
  def initialize(n)
    @a = n
    freeze if n.odd?
  end
  def late(n) = @b = n
end
fs = (0...100).map { |i| Fz.new(i) }
p fs.count { |f| (f.late(1); true) rescue false }, fs[0].instance_variables, fs[1].instance_variables
def set_on(o, v) = o.instance_variable_set(:@z, v)
class Other
  def put(v) = @v = v
  def v = @v
end
oo = (0...100).map { Other.new }
oo.each_with_index { |o, i| o.put(i) }
oo.each_with_index { |o, i| o.put(i * 2) }
p oo.sum(&:v)
os = more = fs = oo = nil
s = "str"
class String; def put(v) = @v = v; def v = @v; end
p (0...50).map { |i| s.put(i); s.v }.sum
class Integer; def put(v) = @v = v; end
p (begin; 50.times { |i| i.put(1) }; rescue => e; e.class; end)

# a native call whose receiver's class is tested in its header
class A; def k(n) = n + 1; end
class B < A; end
class C; def k(n) = n + 2; end
def call_k(o, n) = o.k(n)
x = A.new
p (0...200).sum { |i| call_k(x, i) }
p call_k(B.new, 1), call_k(C.new, 1), (0...60).sum { |i| call_k([A.new, B.new, C.new][i % 3], i) }
p (begin; call_k(nil, 1); rescue NoMethodError => e; e.class; end)
p (begin; call_k(3, 1); rescue NoMethodError => e; e.class; end)
p (begin; call_k(false, 1); rescue NoMethodError => e; e.class; end)
p (begin; call_k(:sym, 1); rescue NoMethodError => e; e.class; end)
p (begin; call_k(1.5, 1); rescue NoMethodError => e; e.class; end)
p (begin; call_k("s", 1); rescue NoMethodError => e; e.class; end)
p (begin; call_k(A, 1); rescue NoMethodError => e; e.class; end)
y = A.new
def y.k(n) = n * 100
p call_k(y, 2), call_k(x, 2), call_k(A.new.freeze, 2)
class NilClass; def k(n) = :nil; end
class Integer; def k(n) = self + n; end
p call_k(nil, 1), call_k(5, 1), (0...60).map { |i| call_k([x, nil, 7][i % 3], i) }.last(3)
class A; def k(n) = n - 1; end
p call_k(x, 10), call_k(B.new, 10)

# literals made in line are collected
def churn_lit(n)
  i = 0
  s = 0
  while i < n
    a = [i, "ab", [i]]
    s += a[1].size + a[2][0]
    i += 1
  end
  s
end
before = GC.count
p churn_lit(200_000), GC.count > before
