# Float results that machine code keeps as doubles, with no word (docs/jit-opt.md 8): a side
# exit makes the Floats, as flonums or as objects.  What each function prints is what CRuby
# prints: the values, the signs of zeros, NaN, infinities, the doubles that have no flonum.

# x * y of two flonums: NaN, infinities, -0.0, 2**-255 (the double whose word would be
# 0.0's), subnormals, the ends of the flonums' exponents, and plain ones
PAIRS = [
  [1.5, 2.0], [-2.5, 0.5], [0.0, 3.0], [0.0, -1.0], [-0.0 + 0.0, -3.0],
  [1.0e200, 1.0e200], [-1.0e200, 1.0e200], [1.0e-160, 1.0e-160], [-1.0e-200, 1.0e-200],
  [2.0**-128, 2.0**-127], [-(2.0**-128), 2.0**-127], [2.0**-127, 2.0**-127], [2.0**-128, 2.0**-128],
  [2.0**128, 2.0**128], [2.0**128, 2.0**129], [2.0**128, 2.0**127], [1.0e150, 1.0e150],
  [1.0e-150, 1.0e-150], [3.0, 1.0e-77], [1.0e77, 2.4], [0.1, 0.2], [123456.789, -1.0e-5],
].freeze

# (a Float that has a flonum is one whoever makes it: `equal?`)
def show(v) = v.is_a?(Float) ? [v, 1.0 / v, v.nan?, v.equal?(v * 1.0)].inspect : v.inspect

# t and u are read by float ops only; `k + 1` leaves for a k that is no Fixnum, and `t * 1.0`
# leaves when t has no flonum.
def chain(x, y, k)
  t = x * y
  u = t * t
  c = k + 1
  r = t * 1.0
  s = u - t
  [r, s, c]
end

# the same with a heap value alive over the exit, and a call between (the doubles are in
# the native frame at the exits after it)
def mid(k) = k
def over_call(x, y, k)
  str = "s#{k}"
  t = x * y
  u = x - y
  m = mid(k)
  c = m + 1
  r = t * 1.0
  s = u * 1.0
  [r, s, c, str]
end

# more doubles than float registers
def many(x, y, k)
  a0 = x * y; a1 = x + y; a2 = x - y; a3 = y - x; a4 = x * x; a5 = y * y
  a6 = a0 * a1; a7 = a2 * a3; a8 = a4 * a5; a9 = a0 + a5; a10 = a1 - a4; a11 = a2 + a2
  a12 = a6 * a7; a13 = a8 - a9; a14 = a10 * a11; a15 = a12 + a13; a16 = a14 * a0; a17 = a15 - a16
  c = k + 1
  r = a0 * 1.0 + a1 * 1.0 + a2 * 1.0 + a3 * 1.0 + a4 * 1.0 + a5 * 1.0 + a6 * 1.0 + a7 * 1.0 + a8 * 1.0
  s = a9 * 1.0 - a10 * 1.0 - a11 * 1.0 - a12 * 1.0 - a13 * 1.0 - a14 * 1.0 - a15 * 1.0 - a16 * 1.0 - a17 * 1.0
  [r, s, a17 * 1.0, a12 * 1.0, c]
end

# one double in two registers; a comparison that reads doubles
def twice(x, y, k)
  a = b = x * y
  c = k + 1
  d = a * 1.0
  e = b * 1.0
  [d, e, a < b, a == b, c]
end

# a loop: the doubles of a turn are alive at the exits of the turn, and a double made
# before an inner loop at the exits in it
def turns(x, y, n, k)
  i = 0
  zr = x
  zi = y
  while i < n
    q = zr * zi
    j = 0
    acc = 0
    while j < 3
      acc = acc + k
      j = j + 1
    end
    tr = zr * zr - zi * zi + x
    zi = 2.0 * zr * zi + y + q * 0.0
    zr = tr
    break if zr * zr + zi * zi > 4.0
    i = i + 1
  end
  [zr, zi, i, acc]
end

# n guards run between the double's op and its reader: under exit stress (an exit at every
# N-th guard run) some n puts the exit where the double is alive, in the native frame
def phase(x, y, n)
  t = x * y
  u = x - y
  j = 0
  while j < n
    j = j + 1
  end
  [t * 1.0, u < t, j]
end

# a heap value that is in a machine register at the exit of `k + 1` (it is stored before
# the Float object of t is made: that allocation may collect)
def reg_root(a, x, k)
  s = a[0]
  t = x * 2.5
  c = k + 1
  [s, t * 1.0, c]
end

def run(name, i)
  r = yield
  puts "#{name} #{i} #{r.map { |v| show(v) }.join(' ')}"
rescue => e
  puts "#{name} #{i} #{e.class}: #{e.message}"
end

# warm: Integer k; then the k that make `k + 1` leave
KS = [1, 2, 3, 4611686018427387903, 2.5, nil, 1, "s", 2**70, 1, 7].freeze
3.times do |round|
  PAIRS.each_with_index do |(x, y), i|
    k = round == 0 ? i : KS[(i + round) % KS.size]
    run(:chain, i) { chain(x, y, k) }
    run(:over_call, i) { over_call(x, y, k) }
    run(:many, i) { many(x, y, k) }
    run(:twice, i) { twice(x, y, k) }
    run(:turns, i) { turns(x / 1.0e3, y / 1.0e3, 40, k) } if i < 6 || round > 0
    run(:phase, i) { phase(x, y, (i + round) % 7) }
    run(:reg_root, i) { reg_root(["a#{i}" * 3], i.odd? ? 1.0e77 : x, k) }
  end
end

# Under exit stress an exit is taken within the first N guard runs of a body: a double is
# alive there if its op needs two guards at most (one operand a constant).  A function of
# its own for each pair: a site that saw a Float with no flonum makes no doubles any more.
PAIRS.each_with_index do |(x, y), i|
  eval <<~RUBY
    def first#{i}(x, k)
      t = x * #{y.inspect}
      u = t - x
      c = k + 1
      [t * 1.0, u * 1.0, u < t, t == u, c]
    end
  RUBY
  7.times { |j| run(:first, i) { send(:"first#{i}", x, j == 5 ? nil : j) } }
end

# 18 doubles alive at the exit of `k + 1`, each another value: some are in the native frame.
# The Float objects of an exit are made one after the other: u's and v's are made (a
# collection each, under GC stress) while t's is only in its register; then other Floats
# are made before t is read.
[1.5, -0.25, 1.0e76, -1.0e-76, -2.0e76].each_with_index do |x, i|
  eval <<~RUBY
    def frame#{i}(x, k)
      a0 = x * 15.0; a1 = x * 25.0; a2 = x * 35.0; a3 = x * 45.0; a4 = x * 55.0; a5 = x * 65.0
      a6 = x * 75.0; a7 = x * 85.0; a8 = x * 95.0; a9 = x * 105.0; a10 = x * 115.0; a11 = x * 125.0
      a12 = x * 135.0; a13 = x * 145.0; a14 = x * 155.0; a15 = x * 165.0; a16 = x * 175.0; a17 = x * 185.0
      c = k + 1
      [a17 * 1.0, a16 * 1.0, a15 * 1.0, a14 * 1.0, a13 * 1.0, a12 * 1.0, a11 * 1.0, a10 * 1.0, a9 * 1.0,
       a8 * 1.0, a7 * 1.0, a6 * 1.0, a5 * 1.0, a4 * 1.0, a3 * 1.0, a2 * 1.0, a1 * 1.0, a0 * 1.0, c]
    end
    def order#{i}(x, k)
      t = x * 1.0e70
      u = t * 3.0
      v = u * 3.0
      c = k + 1
      [v * 0.5, u * 0.5, v * 0.25, u * 0.25, t * 1.0, t * 0.5, c]
    end
  RUBY
  4.times do |j|
    run(:frame, i) { send(:"frame#{i}", x, j == 2 ? nil : j) }
    run(:order, i) { send(:"order#{i}", x, j == 2 ? nil : j) }
  end
end

# exceptions, `binding`, blocks and backtraces that read Float locals: what they see is the
# Float the op made
def seen(x, y, k)
  t = x * y
  u = t + x
  b = binding
  blk = -> { [t, u] }
  w = t - u
  raise ArgumentError, "t=#{t} u=#{u}" if k == 3
  c = k + 1
  [b.local_variable_get(:t), blk.call, w * 1.0, c]
rescue TypeError, NoMethodError => e
  [e.class, t, u, (w * 1.0 rescue :none), b.local_variable_get(:u), e.backtrace.size > 0]
end

def ensured(x, y, k)
  t = x * y
  u = t * 2.0
  c = 0
  begin
    c = k + 1
    v = u - t
  ensure
    $seen << [t, u * 1.0, (v || 0.0) * 1.0, c]
  end
  v * 1.0
end

$seen = []
2.times do |round|
  PAIRS.each_with_index do |(x, y), i|
    k = round == 0 ? i % 5 : KS[i % KS.size]
    run(:seen, i) { seen(x, y, k) }
    run(:ensured, i) { [ensured(x, y, k)] }
  end
end
puts $seen.map { |a| a.map { |v| show(v) }.join(' ') }

# an operator redefined while doubles are alive: the patch point leaves with them
def redef(x, y, k)
  t = x * y
  u = t - x
  Integer.class_eval { def +(o) = 42 } if k == 5
  c = k + 1
  r = t * 1.0 + u
  [r, u * 1.0, c]
end
8.times { |k| run(:redef, k) { redef(1.0e200, 1.0e200, k) } }
class Integer
  def +(o) = self - (-o)
end
8.times { |k| run(:redef2, k) { redef(2.0**-128, 2.0**-127, k) } }
class Float
  alias_method :old_mul, :*
  def *(o) = old_mul(o).old_mul(2.0)
end
4.times { |k| run(:redef3, k) { redef(1.5, 0.0, k) + chain(1.0e200, 1.0e200, k) } }
