# Floats that go round loops as doubles and get their words late (docs/jit-opt.md 9): the
# object made of one double is one object, wherever it is read.
BIG = [1.5, 1.0e40, -2.5e39, 3.0e-40, 0.75]

def acc(x, y, n)
  s = 0.0
  i = 0
  while i < n
    s = s + x * y
    i += 1
  end
  s
end

def acc2(x, y, n)
  a = x
  b = y
  i = 0
  while i < n
    t = a * b - b
    b = a + t * 0.5
    a = t
    i += 1
  end
  [a, b, a.equal?(a), [a, a].uniq.size]
end

def same(x, y)
  a = x * y
  b = a
  c = [a, b, a]
  [a.equal?(b), c[0].equal?(c[2]), c[1].equal?(a), a.equal?(x * y), a.class]
end

def keep(x, y)
  a = x * y
  @kept = a
  h = { a => 1 }
  [@kept.equal?(a), h.key(1).equal?(a), a]
end

def pass(a, b) = [a.equal?(b), a]
def give(x, y)
  a = x * y + x
  pass(a, a)
end

def ret(x, y, n)
  s = x
  i = 0
  while i < n
    s = s * y
    i += 1
  end
  return s
end

def merge(x, y, n)
  i = 0
  s = x
  while i < n
    if i % 3 == 0
      s = s * y
    else
      s = s - x
    end
    i += 1
  end
  s
end

def mixed_merge(x, flag)
  s = flag ? x * x : 3
  t = flag ? 4 : x * x
  [s, t, s.class, t.class]
end

def raising(x, y, n, at)
  s = x
  i = 0
  while i < n
    s = s * y
    raise "at #{i}: #{s}" if i == at
    i += 1
  end
  s
rescue => e
  [e.message, s, i]
end

def bound(x, y, n, at)
  s = x
  i = 0
  r = nil
  while i < n
    s = s * y + x
    r = binding.local_variable_get(:s) if i == at
    i += 1
  end
  [s, r, r.equal?(s)]
end

def captured(x, y, n)
  s = x
  i = 0
  f = nil
  while i < n
    s = s * y
    f = -> { s } if i == 1
    i += 1
  end
  [s, f && f.call, f && f.call.equal?(s)]
end

def blk(x, y)
  s = x * y
  [1, 2, 3].each { |k| s = s * y + k }
  s
end

def cmp(x, y, n)
  s = x
  i = 0
  c = 0
  while i < n
    s = s * y
    c += 1 if s > x
    c += 2 if s == s
    c += 4 if s < y
    i += 1
  end
  [c, s]
end

def many(x, y, n)
  a = []
  i = 0
  s = x
  while i < n
    s = s * y
    a << s
    i += 1
  end
  [a.size, a.uniq.size, a[0], a[-1], a.sum, a[0].equal?(a[0])]
end

# one loop's Float into the next: read after the edge (s), or passed on as two locals (a, b);
# the second loop has an op of the interpreter's, so no guard stands before it
def two_loops(x, y, n, m)
  s = x
  i = 0
  while i < n
    s = s * y
    i += 1
  end
  u = s
  j = 0
  q = []
  while j < m
    u = u + x
    q << j
    j += 1
  end
  [s, u]
end

def twice(x, y, n, m)
  s = x
  i = 0
  while i < n
    s = s * y
    i += 1
  end
  a = s
  b = s
  j = 0
  q = []
  while j < m
    a = a + x
    b = b - x
    q << j
    j += 1
  end
  [a, b]
end

# the op of a `begin` reads the Float that the code after it reads too
def tried(x, y, n)
  s = x
  i = 0
  r = nil
  while i < n
    s = s * y
    begin
      r = binding.local_variable_get(:s)
    rescue
      r = 0
    end
    i += 1
  end
  [r.equal?(s), r, s]
end

same2 = ->(r) { [r[0].equal?(r[1]), r] }
# flonums only until the bodies are made (no site sees another Float), then Floats that are
# none, made of the loops' doubles after them: one object, if the second loop does not turn
40.times { |k| two_loops(1.0e30, 1.0e30, 1, k % 2); twice(1.0e30, 1.0e30, 1, k % 2) }
[[1.0e30, 1.0e30], [-1.0e30, 1.0e-30], [3.0e-30, 1.0e-30], [1.5, 2.5]].each do |x, y|
  4.times { |k| p same2[two_loops(x, y, 3, k % 2)], same2[twice(x, y, 3, k % 2)], same2[two_loops(x, y, 4, 0)], same2[twice(x, y, 4, 0)], tried(x, y, 3) }
end

BIG.each do |x|
  BIG.each do |y|
    p acc(x, y, 3), acc2(x, y, 4), same(x, y), keep(x, y), give(x, y), ret(x, y, 5), merge(x, y, 7)
    p mixed_merge(x, true), mixed_merge(y, false), raising(x, y, 6, 2), raising(x, y, 3, 9)
    p bound(x, y, 5, 2), captured(x, y, 4), blk(x, y), cmp(x, y, 6), many(x, y, 9)
  end
end

# a body of its own for each pair: its first exits are taken with the loop's doubles alive
n = 0
BIG.each do |x|
  BIG.each do |y|
    n += 1
    eval <<~RUBY
      def flow#{n}(x, y, n, k)
        s = x * y
        t = s - x
        i = 0
        while i < n
          s = s * y + t
          t = t * x
          i += k[i % 2]
        end
        [s, t, s.equal?(s), i]
      end
    RUBY
    p send("flow#{n}", x, y, 4, [1, 1]), send("flow#{n}", x, y, 6, [1, 1]), send("flow#{n}", x, y, 4, [1, 1.5]), (send("flow#{n}", x, 2, 4, [1, 1]) rescue :e)
  end
end

# a loop entered while it runs (OSR), read after it; then the same with objects
def long(x, y, n)
  s = x
  t = y
  i = 0
  while i < n
    s = s * 1.0000001 + t
    t = t * 0.9999999
    i += 1
  end
  [s, t, i]
end
p long(1.5, 2.5, 400), long(1.0e40, 1.0e38, 400), long(-3.0e-40, 1.0e-42, 400), long(1.0e76, 1.0e75, 2000)

def grow(n)
  s = 1.0
  i = 0
  a = []
  while i < n
    s = s * 16.0
    a << s if i % 50 == 0
    i += 1
  end
  [s, a]
end
p grow(300)

# a loop's double stored by the paths in line (jit.md 5.14): an attr_writer, an instance
# variable, an element, `<<` and a captured variable get its word, one object
class Holder
  attr_accessor :v
  def put(x, y, n)
    s = x
    i = 0
    while i < n
      s = s * y
      i += 1
    end
    @w = s
    [@w, @w.equal?(@w)]
  end
end
def store(o, x, y, n)
  s = x
  i = 0
  while i < n
    s = s * y
    i += 1
  end
  o.v = s
  o.v
end
def store_all(o, ary, x, y, n)
  s = x
  t = y
  u = 1.0
  i = 0
  while i < n
    s = s * y
    t = t + x
    u = u * x
    i += 1
  end
  ary[0] = s
  o.v = t
  ary << u
  k = nil
  1.times { k = ary[0] }
  [ary[0], ary[0].equal?(k), ary.last, ary.last.equal?(ary[-1]), o.v]
end
class Odd
  def v=(x)
    @l = [x, x.class]
  end
  def v = @l
end
o = Holder.new
o.v = 0.0
40.times { store(o, 1.5, 1.01, 3); o.put(1.5, 1.01, 3); store_all(o, [0.0], 1.5, 1.01, 3) }
p store(o, 1.5, 2.0, 5), store(o, 1.0e40, 2.0, 5), o.put(1.5, 2.0, 5), o.put(-1.0e40, 2.0, 5)
p store_all(o, [0.0], 1.5, 2.0, 5), store_all(o, [0.0], 1.0e40, 2.0, 3), store_all(Odd.new, [0], 1.0e40, 2.0, 3)
p store(Odd.new, 1.0e-300, 0.5, 4), (store(o.dup.freeze, 1.5, 2.0, 5) rescue $!.class), (store_all(o, [0].freeze, 1.5, 2.0, 5) rescue $!.class)
p store(nil, 1.5, 2.0, 5) rescue p($!.class)

# not Floats in the end: the same code with Integers, Rationals, nil
p acc(2, 3, 4), acc(1.5, 2, 3), (acc(nil, 1.0, 2) rescue :err), ret(1.5, 2, 3), merge(3, 1.5, 5), same(2, 3), same(2**70, 1.5), acc(1r, 2.0, 2)

class Float
  alias mul_ *
  def *(o) = mul_(o) + 1.0
end
p acc(1.5, 2.5, 3), ret(1.5, 1.0e40, 3), same(1.5, 1.0e40), many(1.0e40, 2.5, 4)
