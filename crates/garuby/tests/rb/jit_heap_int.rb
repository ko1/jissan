# Integer#<< and Integer#[] next to Array's in line; to_array and array_element (docs/jit.md 5.14).
def shl(a, b); a << b; end
def shl3(a); a << 3; end
def one_shl(n); 1 << n; end
def bit(a, i); a[i]; end
def bit0(a); a[0]; end
def bit70(a); a[70]; end
3.times do
  p [shl(1, 0), shl(1, 61), shl(1, 62), shl(1, 63), shl(1, 64), shl(-1, 61), shl(-1, 62), shl(-1, 63), shl(3, 60), shl(3, 61), shl(-3, 60), shl(-3, 61)]
  p [shl(5, -1), shl(-5, -1), shl(1, 100), shl(0, 62), shl(0, 200), shl(2**70, 1), shl(7, 1), shl(-7, 2)]
  p [shl3(1), shl3(2**59), shl3(2**60), shl3(-2**59), shl3(-2**60), shl3(-2**61), shl3(2**61 - 1), shl3(2**64), shl3([1]), shl3(0), shl3(-1)]
  p [one_shl(0), one_shl(61), one_shl(62), one_shl(63), one_shl(-1), one_shl(64), one_shl(1)]
  p [bit(5, 0), bit(5, 1), bit(5, 2), bit(5, 62), bit(5, 63), bit(5, 100), bit(-1, 62), bit(-1, 63), bit(-1, 200), bit(5, -1), bit(-1, -1), bit(-2, 0), bit(-2, 1)]
  p [bit(4611686018427387903, 61), bit(4611686018427387903, 62), bit(-4611686018427387904, 61), bit(-4611686018427387904, 62), bit(-4611686018427387904, 63), bit(2**64, 64), bit(2**64, 63), bit(5, 2**70), bit(-5, 2**70)]
  p [bit0(5), bit0(4), bit0(-1), bit70(5), bit70(-1), bit0([:a]), bit70([1]), bit0("xy"), bit0(2**70), bit70(2**70)]
end
p shl([1], [2]), shl("a", "b"), shl([], 1)
begin; shl(1, nil); rescue TypeError => e; p e.class; end
begin; shl(nil, 1); rescue NoMethodError => e; p e.class; end
begin; bit(nil, 1); rescue NoMethodError => e; p e.class; end
begin; shl([1].freeze, 1); rescue => e; p e.class; end
class Integer
  alias old_shl <<
  def <<(n); [:shl, self, n]; end
end
r = [shl(1, 2), shl3(1), one_shl(2), shl([0], 1)]
class Integer; alias << old_shl; end
p r, shl(1, 2), shl3(1), one_shl(2)
class Integer
  alias old_bit []
  def [](n); [:bit, self, n]; end
end
r = [bit(5, 0), bit0(5), bit70(5), bit([7], 0)]
class Integer; alias [] old_bit; end
p r, bit(5, 0), bit0(5), bit70(5)
# to_array, array_element
def ma(x); a, b, c = x; [a, b, c]; end
def sp(x); [0, *x]; end
def rest(x); a, *b = x; [a, b]; end
class MyB < Array; end
class Ary; def to_ary; [:t, :o]; end; def to_a; [:a]; end; end
3.times do
  p ma([1, 2]), ma([1, 2, 3, 4]), ma([]), ma(nil), ma(5), ma(MyB.new([7, 8])), ma(Ary.new), ma("s"), ma([[1], nil, false])
  p sp([1, 2]), sp(nil), sp(5), sp(MyB.new([7])), sp(Ary.new), sp(1..3), sp([])
  p rest([1, 2, 3]), rest([]), rest(4), rest(MyB.new([5, 6]))
end
def swap(n)
  a = [1, [2, 3]]
  i = 0
  while i < n
    x, (y, z) = a
    a = [y, [z, x + i.to_s.size]]
    i += 1
  end
  a
end
p swap(200)
[[1, 2], [3, 4], [5]].each { |a, b| p [a, b] }
{ a: 1, b: 2 }.each { |k, v| p [k, v] }
