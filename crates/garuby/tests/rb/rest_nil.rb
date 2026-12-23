# More arguments than parameters, for `*rest`: the registers they were passed in are not nil,
# and a `nil` of the method had none written for it (jitfuzz 130401).
def f(a, *rest)
  $g = nil
  $a = a
  [$g, rest]
end
p f(0, 1, 2, 3, 4, 5, 6), f(0), f(0, 1)
def g(a, *rest, z)
  x = nil
  $a = a
  $x = nil
  [x, $x, rest, z]
end
p g(0, 1, 2, 3, 4, 5, 6), g(0, 1)
def h(a, b = 7, *rest, k: 1)
  $x = nil
  [$x, b, rest, k]
end
p h(0), h(0, 1, 2, 3, 4, 5), h(0, 1, 2, 3, 4, 5, k: 6)
class C
  attr_reader :v, :w
  def initialize(a, *rest)
    @v = nil
    @a = a
    @w = nil
  end
end
def make(i) = C.new(i, "s", :s, 0.5, 7, 8)
3.times { |i| o = make(i); p [o.v, o.w] }
b = proc { |a, *rest| $x = nil; $a = a; [$x, rest] }
p b.call(0, 1, 2, 3, 4, 5, 6), b.call([0, 1, 2, 3, 4, 5])
l = lambda { |a, *rest, z| $x = nil; $a = a; [$x, rest, z] }
p l.call(0, 1, 2, 3, 4, 5, 6)
def y = yield(0, 1, 2, 3, 4, 5, 6)
p y { |a, *rest| $x = nil; $a = a; [$x, rest] }
C.define_method(:dm) { |a, *rest| $x = nil; $a = a; [$x, rest] }
p C.new(1).dm(0, 1, 2, 3, 4, 5, 6)
p send(:f, 0, 1, 2, 3, 4, 5), method(:f).call(0, 1, 2, 3, 4, 5), f(*[0, 1, 2, 3, 4, 5])
