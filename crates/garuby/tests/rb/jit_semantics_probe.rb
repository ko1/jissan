def gcd(a, b)
  while b != 0
    a, b = b, a % b
  end
  a
end

def sum(n, x)
  s = 0
  i = 0
  while i < n
    s += x
    i += 1
  end
  s
end

# warm up with Fixnums so the JIT compiles both
5000.times { gcd(1071, 462) }
p gcd(1071, 462)
p sum(3000, 2)

# 1. overflow into Bignum inside compiled code
p sum(5000, 2**61)
p sum(10, 4611686018427387903)

# 2. other types through the same compiled code
p sum(5, 1.5)
p((sum(3, "ab") rescue $!.message))
p gcd(2**70, 2**65 + 2**64)
p gcd(10.5, 3.5)
p gcd(-7, 3), gcd(7, -3)

# 3. division by zero raises from compiled code, with a backtrace
def md(a, b) = a % b
5000.times { md(7, 3) }
begin
  md(7, 0)
rescue ZeroDivisionError => e
  p e.class, e.message, e.backtrace.first[/\w+\.rb:\d+/]
end

# 4. redefinition after compilation
class Integer
  alias_method :orig_mod, :%
  def %(o) = 42
end
p gcd(1071, 0), md(7, 3), 7 % 3
class Integer
  alias_method :%, :orig_mod
end
p md(7, 3), gcd(1071, 462)

class Integer
  alias_method :orig_plus, :+
  def +(o) = orig_plus(o).orig_plus(1)
end
p sum(3, 2)
class Integer
  alias_method :+, :orig_plus
end
p sum(3, 2)

# 5. redefinition in the middle of a running loop
def late(n)
  s = 0
  i = 0
  while i < n
    if i == 4000
      Integer.class_eval { alias_method :orig_minus, :-; def -(o) = 1000 }
    end
    s += (i - 1 == 1000 ? 1 : 0)
    i += 1
  end
  s
end
p late(4010)
Integer.class_eval { alias_method :-, :orig_minus }

# 6. coercion and method_missing through opt ops
class Money
  def initialize(v) = @v = v
  def coerce(o) = [Money.new(o), self]
  def +(o) = Money.new(@v + (o.is_a?(Money) ? o.v : o))
  def v = @v
  def inspect = "M#{@v}"
end
p sum(3, Money.new(5)) rescue p $!.class
o = Object.new
def o.method_missing(n, *a) = [n, a]
def use(x) = x + 1
5000.times { use(1) }
p use(o)
p (use(nil) rescue $!.class)
