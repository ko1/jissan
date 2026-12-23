# A Fixnum and a Float in one op (docs/jit-opt.md 9): the Fixnum's double, where a double
# holds it exactly (|n| <= 2^53); the method otherwise.
def fi_add(x, n) = x + n
def if_add(n, x) = n + x
def fi_sub(x, n) = x - n
def if_sub(n, x) = n - x
def fi_mul(x, n) = x * n
def if_mul(n, x) = n * x
def fi_div(x, n) = x / n
def if_div(n, x) = n / x
def fi_cmp(x, n) = [x < n, x <= n, x > n, x >= n, x == n, x != n]
def if_cmp(n, x) = [n < x, n <= x, n > x, n >= x, n == x, n != x]
def consts(x) = [x + 1, x - 1, x * 2, 2 * x, x / 2, 1 - x, 3 + x, 1 / x, x < 1, 1 < x, x >= 0, 0 >= x, x + 0, 0 * x, x * 9007199254740993, 9007199254740993 + x, x < 9007199254740993, 4611686018427387904 * x]
def chain(x, n) = (x * n + n) * 2 - n / x
def loop_sum(x, n)
  s = 0.0
  i = 0
  while i < n
    s = s + x * i
    s = s - i if i > 1.5
    i += 1
  end
  s
end
def loop_int(x, n)
  s = 0
  i = 1
  while i < n
    s = s + i * x
    i = i * 3
  end
  [s, i]
end
def loop_lim(lim)
  i = 0
  s = 0.0
  while i < lim
    s = s + i / 2.0
    i += 1
  end
  [i, s]
end
def loop_grow(x, n)
  k = 1
  i = 0
  s = x
  while i < n
    k = k * 1024
    s = s + k * x
    i += 1
  end
  [k, s]
end

FS = [1.5, -2.25, 0.0, -0.0, 1.0e40, 3.0e-40, 1.0e300, -1.0e-300, Float::INFINITY, -Float::INFINITY, Float::NAN, 9007199254740992.0, 9007199254740994.0, 4611686018427387904.0, 0.125]
NS = [0, 1, -1, 3, 1000, 9007199254740991, 9007199254740992, 9007199254740993, -9007199254740992, -9007199254740993, 4611686018427387903, -4611686018427387904, 4611686018427387904, 2**64, -(2**70)]
show = ->(v) { v.is_a?(Float) ? [v, 1.0 / v > 0] : v }

# the plain cases first: each op sees a Fixnum and a flonum only
3.times do
  [1.5, -2.25, 0.5].each do |x|
    [1, 3, -7].each do |n|
      p [fi_add(x, n), if_add(n, x), fi_sub(x, n), if_sub(n, x), fi_mul(x, n), if_mul(n, x), fi_div(x, n), if_div(n, x), fi_cmp(x, n), if_cmp(n, x), chain(x, n)]
    end
    p consts(x), loop_sum(x, 5), loop_int(x, 30), loop_lim(x + 4), loop_grow(x, 3)
  end
end
# bodies that have seen a flonum and a small Fixnum only, at the edge of what a double holds:
# the doubles of 2^53 and 2^53 + 1 are equal, the numbers are not
def e_lt(x, n) = x < n
def e_le(n, x) = n <= x
def e_gt(x, n) = x > n
def e_ge(n, x) = n >= x
def e_add(x, n) = x + n
def e_loop(x, n, lim)
  c = 0
  while n < lim
    c += 1 if x < n
    c += 2 if n <= x
    n += 1
  end
  c
end
40.times { e_lt(1.5, 3); e_le(3, 1.5); e_gt(1.5, 3); e_ge(3, 1.5); e_add(1.5, 3); e_loop(1.5, 0, 4) }
[9007199254740992.0, -9007199254740992.0, 9007199254740994.0, 4611686018427387904.0].each do |x|
  [9007199254740991, 9007199254740992, 9007199254740993, -9007199254740992, -9007199254740993, 4611686018427387903, -4611686018427387904].each do |n|
    p [e_lt(x, n), e_le(n, x), e_gt(x, n), e_ge(n, x), e_add(x, n), e_loop(x, n - 2, n + 3)]
  end
end
# then everything
FS.each do |x|
  NS.each do |n|
    p [fi_add(x, n), if_add(n, x), fi_sub(x, n), if_sub(n, x), fi_mul(x, n), if_mul(n, x), fi_div(x, n), if_div(n, x)].map(&show), fi_cmp(x, n), if_cmp(n, x), show[chain(x, n)]
  end
  p consts(x).map(&show), show[loop_sum(x, 6)], loop_int(x, 40), loop_grow(x, 7)
end
p loop_lim(7.5), loop_lim(0.0), loop_lim(-1.5), loop_lim(1.0e3), loop_lim(Float::NAN), loop_lim(3), loop_grow(1.5, 8), loop_grow(2, 5)
# other classes at the same sites
p fi_add(1, 2), fi_add(2**70, 1.5), fi_add(1.5, 2r), if_add(3, 2), (fi_add(1.5, nil) rescue :e), (if_add(nil, 1.5) rescue :e), fi_cmp(1, 2), if_cmp(2, 2), fi_mul("ab", 2), loop_sum(2, 4), loop_sum(1r, 3), loop_int(2, 30), loop_lim(4)
p fi_add(1.5, 2), if_mul(3, 2.5), loop_sum(0.5, 5), consts(2.5)

# fresh bodies, then the operators redefined
def r_add(n, x) = n + x
def r_mul(x, n) = x * n
def r_lt(n, x) = n < x
def r_loop(x, n)
  s = 0.0
  i = 0
  while i < n
    s = s + i * x
    i += 1
  end
  s
end
5.times { p [r_add(1, 2.5), r_mul(2.5, 3), r_lt(1, 2.5), r_loop(1.5, 4)] }
class Float
  def coerce(o) = [o.to_s, self]
end
p [r_add(1, 2.5), r_mul(2.5, 3), r_lt(1, 2.5), r_loop(1.5, 4), ((2**70) * 1.5 rescue :e)]
class Integer
  alias add_ +
  def +(o) = o.is_a?(Float) ? :int_plus : add_(o)
end
p [r_add(1, 2.5), r_mul(2.5, 3), r_lt(1, 2.5), r_loop(1.5, 4)]
class Float
  alias mul_ *
  def *(o) = o.is_a?(Integer) ? mul_(o) + 100.0 : mul_(o)
end
p [r_add(1, 2.5), r_mul(2.5, 3), r_lt(1, 2.5), r_loop(1.5, 4), fi_mul(1.5, 2), if_mul(2, 1.5)]
class Integer
  alias lt_ <
  def <(o) = o.is_a?(Float) ? :int_lt : lt_(o)
  alias mul_ *
  def *(o) = o.is_a?(Float) ? -1.0 : mul_(o)
end
p [r_add(1, 2.5), r_mul(2.5, 3), r_lt(1, 2.5), r_loop(1.5, 4), fi_mul(1.5, 2), if_mul(2, 1.5), if_cmp(1, 2.5)]
