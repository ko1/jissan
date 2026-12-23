# doubles that went round a loop (docs/jit-opt.md 9) as arguments of a `new` and elements of an
# Array made in line (docs/jit.md 5.15): their words are made before the object
class V
  attr_reader :x, :y
  def initialize(x, y) = (@x = x; @y = y)
end
def go(n, d)
  s = 0.5
  t = 1.5
  i = 0
  while i < n
    s = s * d + 1.25
    t = t * 1e-60 if i % 3 == 0
    i += 1
  end
  v = V.new(s, t)
  [v.x, v.y, s.class]
end
def lit(n)
  s = 0.5
  i = 0
  while i < n
    s = s * 1e30
    i += 1
  end
  [s, 1, s]
end
def each_turn(n)
  r = nil
  s = 0.5
  i = 0
  while i < n
    s = s * 1e7
    r = V.new(s, i)
    i += 1
  end
  [r.x, r.y, s]
end
40.times { |k| p go(k, 1.5), lit(k % 12), each_turn(k + 1) }
