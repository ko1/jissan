# `lit nil`s share one register that nothing else writes (code.rs `allocate`): nil values
# reach returns, joins, loops, rescue and binding as before.
class P
  def initialize; @h = 0; @t = 3; @n = 0; end
  def tick
    @h += 1
    @n += 1 if @t <= @h
  end
  def pick(a)
    pixel = nil
    sprite = nil
    if a
      sprite = a[0]
      pixel = 3 if sprite
    end
    [pixel, sprite]
  end
  attr_reader :n
end
o = P.new
p 5.times.map { o.tick }, o.n
p o.pick(nil), o.pick([1]), o.pick([nil]), o.pick([false])

def loop_nil(n)
  x = nil
  r = []
  i = 0
  while i < n
    r << x
    x = i.even? ? nil : i
    i += 1
  end
  [r, x]
end
p loop_nil(5)

def ternary(c) = c ? nil : [c, nil]
p ternary(true), ternary(false)

def rescued(f)
  v = nil
  begin
    v = f ? raise("x") : 1
  rescue
    w = nil
    return [v, w]
  end
  [v, nil]
end
p rescued(true), rescued(false)

def bound
  a = nil
  b = 1
  binding.local_variable_get(:a).inspect + binding.local_variable_get(:b).inspect
end
p bound

def blk
  y = nil
  [1, 2].map { |e| z = nil; [e, y, z] }
end
p blk

def many(a, b, c, d, e, f, g, h, i)
  j = nil
  k = a ? nil : b
  [j, k, a, b, c, d, e, f, g, h, i]
end
p many(1, 2, 3, 4, 5, 6, 7, 8, 9), many(nil, 2, 3, 4, 5, 6, 7, 8, 9)
