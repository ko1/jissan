# Fixnum ops as machine code (docs/jit.md stage 2): every way out of them.
def add(a, b) = a + b
def sub(a, b) = a - b
def mul(a, b) = a * b
def div(a, b) = a / b
def mod(a, b) = a % b
def cmp(a, b) = [a < b, a <= b, a > b, a >= b, a == b, a != b]
def bits(a, b) = [a & b, a | b]

M = 2**62 - 1
3.times do
  p add(1, 2), add(M, 1), add(M, M), add(-M - 1, -1), add(1.5, 2), add("a", "b"), add(2**70, 1)
  p sub(1, 2), sub(-M - 1, 1), sub(M, -1), sub(2.5, 1), sub(2**70, 1)
  p mul(3, 4), mul(M, 2), mul(-M - 1, -1), mul(2**31, 2**31), mul(2**31, 2**30), mul(-3, 5), mul("ab", 2)
  p div(7, 2), div(-7, 2), div(7, -2), div(-7, -2), div(-M - 1, -1), div(7.0, 2)
  p mod(7, 2), mod(-7, 2), mod(7, -2), mod(-7, -2), mod(6, 3), mod(-6, 3), mod(7.5, 2)
  p cmp(1, 2), cmp(2, 2), cmp(-1, -2), cmp(1.0, 2), cmp(M, -M - 1), cmp("a", "b")
  p bits(12, 10), bits(-1, 5), bits(2**70, 1)
  [[:div, 1, 0], [:mod, 1, 0], [:add, 1, nil], [:cmp, 1, nil]].each do |m, a, b|
    send(m, a, b)
  rescue => e
    p [m, e.class]
  end
end

# literals: the immediate forms, and one past 32 bits
def lits(a) = [a + 1, a - 1, a * 3, a % 7, a & 6, a | 8, a < 5, a == 5, a != 5, a + 10_000_000_000, a * 10_000_000_000]
p lits(5), lits(M), lits(-M - 1), lits(2**64)

# a comparison whose value is read, and one that only its branch reads
def pick(a, b)
  c = a < b
  x = a > b ? a : b
  [c, x]
end
p pick(1, 2), pick(2, 1), pick(1.5, 1)

# loops: the registers change places on the back edge
def gcd(a, b)
  while b != 0
    t = a % b
    a = b
    b = t
  end
  a
end
def fact(n)
  r = 1
  i = 1
  while i <= n
    r = r * i
    i = i + 1
  end
  r
end
p gcd(1071, 462), gcd(-1071, 462), gcd(10.0, 4), fact(20), fact(21), fact(25)

# an operator redefined while compiled code that uses it is running, and after it
def sum(n, hook)
  s = 0
  i = 0
  while i < n
    hook.call if i == 3
    s = s + i
    i = i + 1
  end
  s
end
p sum(6, proc {})
class Integer
  alias_method :plus, :+
end
p sum(6, proc { Integer.class_eval { def +(o) = plus(o).plus(100) } })
p sum(2, proc {})
class Integer
  alias_method :+, :plus
end
p sum(6, proc {})

# exceptions, ensure, break and return through compiled frames
def risky(a, b)
  x = a + 1
  begin
    y = div(x, b)
  rescue ZeroDivisionError
    y = -1
  ensure
    x = x + 1
  end
  [x, y]
end
p risky(1, 2), risky(1, 0), risky(M, 1)
def find(a, n)
  a.each { |x| return x * 2 if x > n }
  nil
end
p find([1, 5, 9], 4), find([1, 5, 9], 9), [1, 2, 3].each { |x| break x + 10 if x == 2 }
def deep(n) = n == 0 ? raise("bottom") : deep(n - 1) + 1
p((deep(50) rescue $!.message))

# division in line: every sign, the remainder 0, the bounds, a literal divisor
def divmod2(a, b) = [a / b, a % b]
def by_lit(a) = [a / 3, a % 3, a / -3, a % -3, a / 1, a % 1, a / -1, a % -1]
vals = [0, 1, -1, 2, -2, 3, -3, 7, -7, 12, -12, M, -M, -M - 1, M - 1, 2**40, -(2**40)]
vals.each do |a|
  p by_lit(a)
  vals.each { |b| p divmod2(a, b) unless b == 0 }
end
p((by_zero = ->(a) { a % 0 }).call(5)) rescue p $!.class
def mod0(a) = a % 0
def div0(a) = a / 0
p((mod0(4) rescue $!.class), (div0(4) rescue $!.class), (mod0(4.0).nan? rescue $!.class))

# guards run once before a loop of typed ops: every way they fail, and a loop in a loop
def count(n, step)
  i = 0
  c = 0
  while i < n
    i = i + step
    c = c + 1
  end
  [i, c]
end
p count(10, 3), count(10.5, 3), count(10, 2.5), count(2**64, 2**62), (count(3, nil) rescue $!.class), (count(nil, 1) rescue $!.class)
def nest(n)
  s = 0
  i = 0
  while i < n
    j = 0
    while j < i
      s = s + j * i
      j = j + 1
    end
    i = i + 1
  end
  s
end
p nest(10), nest(10.0), nest(0), nest(3_000_000_000 - 2_999_999_990)
class Integer
  alias_method :lt, :<
  def <(o) = lt(o)
end
p count(10, 3), nest(5)
class Integer
  alias_method :<, :lt
end
p count(10, 3), nest(5)
