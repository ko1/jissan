# The registers of a block's frame that machine code makes start nil: what a deeper frame
# left there is no root, and may be a reference that no collection has kept up to date.
def junk(n); a = [n]; b = [a]; c = [b]; d = [c]; e = [d]; f = [e]; g = [f]; h = [g]; i = [h]; j = [i]; n > 0 ? junk(n - 1) : [a, b, c, d, e, f, g, h, i, j].size; end
def fill(n)
  [1, 2].each { |x| a = [x]; b = [a]; c = [b]; d = [c]; e = [d]; f = [e]; g = [f]; h = [g]; i = [h]; junk(2); $k = [a, b, c, d, e, f, g, h, i] }
  n
end

# a block of more than 8 registers, called by a builtin's loop
def big(ary)
  s = 0
  ary.each do |x|
    z = Array.new(20) { |q| q }
    GC.start if x % 5 == 0
    a = x + 1; b = [a]; c = b + [2]; d = c + [3]; e = d.size; f = [e, a]; g = f + b; h = g + d; i = [h, g]; j = i.size
    s += a + e + j + h.sum + z.size
  end
  s
end
r = 0
40.times { |k| fill(k); junk(3); r += big((1..10).to_a) }
p r

# a block called by a native `yield`
def small_junk(n); a = [n]; b = [a]; c = [b]; d = [c]; e = [d]; f = [e]; g = [f]; n > 0 ? small_junk(n - 1) : [a, b, c, d, e, f, g].size; end
def y(n); i = 0; while i < n; yield i; i += 1; end; end
def t
  s = 0
  y(20) { |x| z = [x, [x]]; GC.start if x % 7 == 0; a = z + [1]; b = a + z; c = [b]; d = c + b; s += d.size + a[0]; small_junk(1) }
  s
end
r = 0
40.times { small_junk(4); r += t }
p r
