# send_op's fast call fills a frame of up to 8 registers, or up to 16, with nil before the
# callee runs: a local that is read before it is set must be nil, whatever the frame before
# it at the same place left there.
def dirty(a, b, c, d, e, f, g, h, i, j, k, l, m, n)
  x = [a, b, c, d, e, f, g, h, i, j, k, l, m, n]
  x.size
end

def small(c)
  if c
    v = 1
  end
  [v, defined?(w) ? w : :none]
end

def medium(c)
  a = b = d = e = 0 if c
  f = g = 1 if c
  h = 2 if c
  i = 3 if c
  [a, b, d, e, f, g, h, i]
end

def large(c)
  a = b = d = e = f = g = 0 if c
  h = i = j = k = l = 1 if c
  [a, b, d, e, f, g, h, i, j, k, l]
end

def one(c, x)
  y = x if c
  [x, y]
end

3.times do |t|
  p dirty(*(1..14).to_a)
  p small(t == 1), small(false)
  p dirty(*(1..14).to_a)
  p medium(t == 1), medium(false)
  p dirty(*(1..14).to_a)
  p large(t == 1), large(false)
  p dirty(*(1..14).to_a)
  p one(t == 1, :x), one(false, :z)
end
# The same for a block's frame (enter_block_fast: yield and builtin block calls).
def y2(a, b) = yield(a, b)
3.times do |t|
  p y2(1, 2) { |x, y| a = b = c = 0 if t == 1; [x, y, a, b, c] }
  p y2(1, 2) { |x, y| a = b = c = d = e = f = g = h = 0 if t == 1; [x, y, a, b, c, d, e, f, g, h] }
  p [3, 4].map { |x| a = b = c = d = e = f = g = h = 0 if t == 2; [x, a, h] }
  p dirty(*(1..14).to_a)
end
