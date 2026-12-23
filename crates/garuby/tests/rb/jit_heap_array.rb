# Array#[], []=, <<, size and length in line (docs/jit.md 5.14).
def at(a, i); a[i]; end
def set(a, i, v); a[i] = v; end
def push(a, v); a << v; end
def sz(a); a.size + a.length; end
def at0(a); a[0]; end
def at2(a); a[2]; end
def set1(a, v); a[1] = v; end
a = [1, 2, 3]
5.times { p [at(a, 0), at(a, 2), at(a, 3), at(a, -1), at(a, -3), at(a, -4), at(a, 2**40), at(a, -2**40), at0(a), at2(a), sz(a)] }
p at([], 0), at0([]), at2([1, 2]), sz([])
set(a, 1, :x)
set(a, 5, :y)
set(a, -1, :z)
set1(a, :w)
p a, sz(a)
begin; set(a, -10, 1); rescue IndexError => e; p e.message; end
set1(e = [], 1)
p e
# growth, past the size of a large block
b = []
2000.times { |i| push(b, i) }
p b.size, at(b, 0), at(b, 1999), at(b, 2000), b.sum
set(b, 1500, :big)
p at(b, 1500), sz(b)
c = [0] * 600
push(c, 1)
set(c, 599, 2)
p c[598, 3], sz(c)
d = Array.new(3)
4.times { |i| push(d, i) }
p d, push([], 1), push(push([], 1), 2)
# frozen
f = [1, 2].freeze
p at(f, 0), at(f, 5), sz(f)
begin; set(f, 0, 9); rescue => e; p e.class, e.message; end
begin; push(f, 9); rescue => e; p e.class, e.message; end
begin; set1(f, 9); rescue => e; p e.class; end
p f
# a copy is its own
g = a.dup
set(g, 0, :dup)
push(g, :more)
p a, g
h = [[1, 2], [3]]
p at(at(h, 0), 1), at(at(h, 1), 1)
# a subclass, a singleton class, an Array with an instance variable
class MyA < Array; def [](i); [:sub, i]; end; def <<(x); super(x); super(x); end; def size; -1; end; end
class MyB < Array; end
m = MyA.new([1, 2])
p at(m, 0), push(m, 3), m.to_a, sz(m)
n = MyB.new([1, 2])
p at(n, 0), push(n, 3), sz(n), set(n, 0, 5), n
s = [1, 2]
def s.[](i); :single; end
def s.[]=(i, v); super(i, [v]); end
p at(s, 0), set(s, 0, 4), s.first, at0(s)
t = [1, 2]
t.instance_variable_set(:@q, 1)
p at(t, 1), push(t, 3), set(t, 0, 0), sz(t), t, t.instance_variable_get(:@q)
t.freeze
begin; push(t, 9); rescue => e; p e.class; end
begin; set(t, 0, 9); rescue => e; p e.class; end
p at(t, 0)
# other receivers and indexes
p at("abc", 1), at({ 1 => 2 }, 1), at(5, 0), at(5, 1), sz("abc"), sz({ a: 1 }), push("a", "b"), push(1, 2), at0("xyz"), at0({ 0 => :h })
p at(a, 1.0), at(a, 0..1), at(a, 1.9)
begin; at(a, nil); rescue TypeError => e; p e.class; end
begin; at(nil, 0); rescue NoMethodError => e; p e.class; end
begin; set(a, :s, 0); rescue TypeError => e; p e.class; end
begin; sz(nil); rescue NoMethodError => e; p e.class; end
hh = {}
set(hh, 1, 2)
p hh
# the length changes in the loop
def scan(a)
  i = 0
  r = []
  while i < a.size
    r << a[i]
    a.clear if i == 2
    i += 1
  end
  r
end
p scan([1, 2, 3, 4, 5])
def fill(a)
  i = 0
  while i < 40
    a << a[i]
    a[i] = a.length
    i += 1
  end
  a
end
p fill([7])
l = [1, 2, 3]
l.each { |x| l.push(x + 10) if l.size < 8 }
p l
[1, 2, 3].each_with_index { |x, i| p [x, at(l, i)]; l.clear if i == 1 }
# the Array moves while the loop runs
def gc_loop(n)
  a = [1, 2, 3]
  i = 0
  s = 0
  while i < n
    a[1] = [i]
    a << i.to_s if i < 20
    s += a[1][0] + a[0] + a.size
    i += 1
  end
  [s, a.size, a[-1]]
end
p gc_loop(300)
# redefinitions, each undone
class Array
  alias old_aref []
  def [](i); :redef; end
end
r = [at(a, 0), at0(a)]
class Array; alias [] old_aref; end
p r, at(a, 0)
class Array
  alias old_aset []=
  def []=(i, v); old_aset(i, [:redef, v]); end
end
set(a, 0, 1)
set1(a, 2)
class Array; alias []= old_aset; end
p a
set(a, 0, 1)
p a
class Array
  alias old_push <<
  def <<(v); old_push(v); old_push(v); end
end
push(a, :twice)
class Array; alias << old_push; end
p a
push(a, :once)
p a
class Array
  alias old_size size
  def size; -5; end
end
r = sz(a)
class Array; alias size old_size; end
p r, sz(a)
class Array
  alias old_length length
  def length; -7; end
end
r = sz(a)
class Array; alias length old_length; end
p r, sz(a)
# false is the word 0: not a reference
def fa(a); a[0]; rescue NoMethodError; :nm; end
def fs(a); a.size; rescue NoMethodError; :nm; end
def fl(a); a << 1; rescue NoMethodError; :nm; end
def fset(a); a[0] = 1; rescue NoMethodError; :nm; end
def fm(a); x, y = a; [x, y]; end
3.times { p fa([1]), fa(false), fs([1]), fs(false), fl([1]), fl(false), fset([1]), fset(false), fm([1, 2]), fm(false) }
