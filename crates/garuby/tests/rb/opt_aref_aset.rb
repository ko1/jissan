# opt_aref / opt_aset / opt_ltlt / opt_and / opt_or give what their sends give.

def get(a, i) = a[i]
def set(a, i, v) = (a[i] = v)
def push(a, v) = a << v
def band(x, y) = x & y
def bor(x, y) = x | y

a = [10, 20, 30]
p get(a, 0), get(a, 2), get(a, 3), get(a, -1), get(a, -3), get(a, -4)
p get(a, 1..2), get(a, -2..), get(a, 1.9), get(a, 4611686018427387903), get(a, -4611686018427387904)
begin
  get(a, "x")
rescue TypeError => e
  p e.message
end
p set(a, 1, :b), a
p set(a, -1, :c), a
p set(a, 5, :f), a
begin
  set(a, -10, :x)
rescue IndexError => e
  p e.message
end
p set(a, 1.5, :g), a
b = [1, 2]
b[0] += 5
b[1] ||= 7
b[2] ||= 8
b[0] &&= 9
p b
x, b[3] = 1, 4
p b
p(b[0] = 42)
p push([1], 2), push(push([], 1), [2])
p band(6, 3), bor(6, 3), band(-1, 12), bor(-8, 1), band(4611686018427387903, -2), bor(-4611686018427387904, 1)
begin
  band(1, "x")
rescue TypeError => e
  p e.message
end
n = nil
p n&.[](1)
h = { 1 => :one }
p h[1], h[2], (h[3] = :three), h
s = "abc"
p s[1], s << "d"

# A subclass and a singleton method do not take the fast path.
class MyArray < Array
  def [](i) = "my[#{i}]"
  def []=(i, v)
    puts("my[#{i}]=#{v}")
  end
  def <<(v) = "my<<#{v}"
end
m = MyArray.new
p get(m, 1), set(m, 1, 2), push(m, 3)
c = [1, 2]
def c.[](i) = "single #{i}"
p get(c, 0), get([1, 2], 0)

# Redefinition after the call sites have run.
p get(a, 0), set(a, 0, 1), push([], 1), band(5, 4), bor(5, 4)
class Array
  alias orig_aref []
  alias orig_aset []=
  alias orig_ltlt <<
  def [](i) = "aref #{i}"
  def []=(i, v)
    puts "aset #{i} #{v}"
    :ignored
  end
  def <<(v) = "ltlt #{v}"
end
class Integer
  alias orig_and &
  alias orig_or |
  def &(o) = "and #{o}"
  def |(o) = "or #{o}"
end
p get(a, 0), set(a, 0, 1), push([], 1), band(5, 4), bor(5, 4)
p [1][0], ([2][0] = 3), [] << 4, 5 & 6, 5 | 6
class Array
  alias [] orig_aref
  alias []= orig_aset
  alias << orig_ltlt
end
class Integer
  alias & orig_and
  alias | orig_or
end
p get(a, 0), set(a, 0, 1), push([], 1), band(5, 4), bor(5, 4)

# A module prepended to Array.
module Spy
  def [](i) = "spy #{super}"
end
Array.prepend(Spy)
p get([7], 0)

# Private methods: an explicit receiver is a NoMethodError, self is fine.
class Priv
  private def [](i) = "priv #{i}"
  private def <<(v) = "priv<< #{v}"
  def own = [self[1], self << 2]
end
p Priv.new.own
begin
  get(Priv.new, 1)
rescue NoMethodError => e
  p e.message
end

# method_missing
class Ghost
  def method_missing(name, *args) = "mm #{name} #{args}"
  def respond_to_missing?(*) = true
end
g = Ghost.new
p get(g, 1), set(g, 1, 2), push(g, 3), band(g, 4)

# The backtrace goes through the call site.
def bad(o) = o[0]
begin
  bad(Object.new)
rescue NoMethodError => e
  p e.message, e.backtrace[0].split("rb:", 2)[1]
end
