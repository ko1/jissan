# `*a` outside of array literals and plain calls: super, yield, return, when, rescue, and
# keyword arguments after a splat.

class P
  def initialize(*a, &b)
    @a = a
    @b = b
  end

  def show = p([@a, @b && @b.call])

  def m(a, b = 2, *r, k: 0)
    p [a, b, r, k]
  end
end

class C < P
  def initialize(*args, &b) = super(*args, &b)

  def m(x, *rest)
    super(x, *rest)
    super(*rest, x)
    super(*rest, k: 9)
    super(x, *rest, **{})
  end
end

C.new(1, 2) { :blk }.show
C.new.show
C.new(*[3]).show
C.new.m(1, 5, 6)
C.new.m(1, 7)

def y(*a) = yield(*a)
p(y(1, 2) { |a, b| [a, b] })
p(y([1, 2]) { |a, b| [a, b] })
p(y { |*a| a })
p(y(1, 2, 3) { |a, *b| [a, b] })

def yk(*a, **k) = yield(*a, **k)
p(yk(1, z: 2) { |a, z: 0| [a, z] })
p(yk(1) { |*a, **k| [a, k] })
p(yk(1) { |*a| a })

def yy(a) = yield(1, *a, 4)
p(yy([2, 3]) { |*x| x })

def r1 = return *[1, 2]
def r2 = return 1, 2, 3
def r3 = return *nil
def r4
  return 1, *[2, 3]
end
p r1, r2, r3, r4
p [1].map { next 1, 2 }
p [1].each { break *[5, 6] }

def kind(x)
  ints = [1, 2, 3]
  strs = ["a", "b"]
  case x
  when *ints then :int
  when 0, *strs then :str_or_zero
  when String, *[] then :string
  else :other
  end
end
p kind(2), kind("a"), kind(0), kind("z"), kind(:s)

def first_true(a)
  case
  when *a then :yes
  else :no
  end
end
p first_true([nil, false]), first_true([nil, 1])

ERRS = [ArgumentError, TypeError]
def safely
  yield
rescue *ERRS => e
  [:listed, e.class]
rescue ZeroDivisionError, *[NameError] => e
  [:other, e.class]
end
p safely { raise ArgumentError }
p safely { raise TypeError }
p safely { 1 / 0 }
p safely { undefined_thing }
p safely { :fine }

class EqqAll
  def self.===(x) = true
end
begin
  raise "x"
rescue *[EqqAll] => e
  p [:eqq, e.message]
end

begin
  begin
    raise "x"
  rescue *[1]
    p :never
  end
rescue TypeError => e
  p e.message
end

def kw(a = nil, k: 0) = [a, k]
h = {}
p kw(*[], **h)
p kw(*[1], k: 2)
p kw(*[{ k: 3 }])
