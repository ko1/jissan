# Captured variables read and written in line (docs/jit.md 5.14).
def counter
  n = 0
  inc = -> { n += 1 }
  get = -> { n }
  [inc, get]
end
inc, get = counter
5.times { inc.call }
p get.call
inc2, get2 = counter
inc2.call
p get.call, get2.call
def nested
  a = 1
  r = []
  3.times { |i| b = i; 2.times { |j| c = j; 2.times { |k| a += b + c + k; r << a } } }
  [a, r]
end
p nested
x = 10
[1, 2, 3].each { |v| x += v }
p x
def sum_to(n)
  s = 0
  i = 0
  n.times { |k| s += k; i = k }
  [s, i]
end
p sum_to(1000)
def each3; yield 1; yield 2; yield 3; end
def with_yield
  t = []
  u = 0
  each3 { |v| u += v; t << u }
  [t, u]
end
p with_yield
def bind
  y = 1
  b = binding
  blk = -> { y += 1 }
  blk.call
  b.local_variable_set(:y, 40)
  blk.call
  b.local_variable_set(:fresh, 5)
  [y, b.local_variable_get(:y), b.local_variable_get(:fresh), eval("y + 1", b)]
end
p bind
def later
  v = [1]
  [-> { v << v.size; v }, -> (w) { v = w }]
end
add, put = later
GC.start
p add.call, add.call
put.call([:new])
GC.start
p add.call
f = Fiber.new do
  z = 0
  w = []
  loop { z += 1; w << z; Fiber.yield [z, w.size] }
end
p f.resume, f.resume, f.resume
# the environments move while the loop runs
def gc_env(n)
  acc = []
  cnt = 0
  n.times { |i| acc = [i, acc.size]; cnt += acc[0]; 1.times { cnt += 1; acc = acc + [i.to_s] } }
  [acc, cnt]
end
p gc_env(200)
def while_env(n)
  i = 0
  s = 0
  blk = -> { s }
  while i < n
    s += i
    i += 1
  end
  [blk.call, s, i]
end
p while_env(100)
def shadow
  q = 1
  [1, 2].each { |q| q += 1 }
  [1, 2].map { |e; q| q = e; q }
  q
end
p shadow
gen = [1, 2, 3].map { |i| -> { i * 2 } }
p gen.map(&:call)
def args_in_env(a, b = a + 1, *r, k: 3)
  -> { a += 1; b += k; r << a; [a, b, r, k] }
end
l = args_in_env(1, k: 4)
p l.call, l.call
p args_in_env(1, 5, 6).call
