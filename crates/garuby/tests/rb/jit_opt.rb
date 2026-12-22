# The passes over KASSAN (docs/jit-opt.md, bundle O1): guards a pass removed, then the value
# changes class, an operator is redefined, an exception is raised, a result is no Fixnum.
M = 2**62 - 1

# 1. a loop counter: entered with a constant, stepped by +, with a call in the loop
def note(x) = x
def count(n, step)
  i = 0
  s = 0
  while i < n
    note(i)
    s = s + i
    i = i + step
  end
  [i, s]
end
3.times { p count(5, 1), count(5, 2) }
p count(5, 1.5), count(3.5, 1), count(M, M / 2), count(2**64, 2**63), count(4, 2**64)
begin
  count(3, nil)
rescue TypeError => e
  p e.class
end
p count(5, 1)

# the counter starts near the largest Fixnum and passes it
def past(i, n)
  k = 0
  while k < n
    note(k)
    i = i + 1
    k = k + 1
  end
  [i, i.class]
end
3.times { p past(M - 2, 5), past(1, 3), past(1.5, 3) }

# 2. a parameter of a loop typed by a guard before the back edge
def chain(seq)
  z = 0.0
  k = 0
  acc = []
  while k < seq.size
    z = z * z + 0.5
    z = seq[k]
    acc << z * 2.0
    k = k + 1
  end
  acc
end
3.times { p chain([1.5, 2.5, 0.25]) }
p chain([1.5, 2, 0.25]), chain([1.5, 1e300, -0.0, 0.25]), chain([3, 4]), chain([Rational(1, 2), 1.5])
begin
  chain([1.5, nil, 2.5])
rescue NoMethodError, TypeError => e
  p e.class
end
p chain([1.5, 2.5])

# a Float that leaves the flonums inside the loop, and comes back
def grow(x, n)
  i = 0
  while i < n
    note(i)
    x = x * x
    i = i + 1
  end
  x
end
3.times { p grow(1.5, 3), grow(1.0e10, 6), grow(1.0e-10, 6), grow(3, 3), grow(-1.5, 2) }

# 3. guards on every way in
def join(c, x)
  if c
    y = x + 1
  else
    y = x - 1
  end
  note(y)
  x * 2 + y
end
3.times { p join(true, 5), join(false, 5) }
p join(true, 1.5), join(false, 2**70), join(true, M), join(false, -M - 1), join(nil, "ab") rescue p $!.class

# 4. redefinition: the guard of an op is covered by an earlier guard of another op
def hook(f) = (f.call if f)
def cover(a, f)
  t = a - 1
  hook(f)
  u = t - 1
  v = u + 10
  w = v * 2
  [t, u, v, w, w < 30]
end
def cover_loop(n, at, f)
  i = 0
  s = 0
  out = []
  while i < n
    s = s + i
    hook(i == at ? f : nil)
    out << (s - i)
    i = i + 1
  end
  out << s << i
end
40.times { cover(10, nil) }
40.times { cover_loop(3, 99, nil) }
OPS = { :+ => 1000, :- => 2000, :* => 3000 }
def on(op) = proc { Integer.class_eval { alias_method :__orig, op; define_method(op) { |o| __orig(o).__orig(OPS[op]) } } }
def off(op) = Integer.class_eval { alias_method op, :__orig; remove_method :__orig }
[:+, :-, :*].each do |op|
  3.times do
    r = cover(10, on(op))
    off(op)
    r2 = cover_loop(4, 1, on(op))
    off(op)
    p [op, r, r2, cover(10, nil), cover_loop(4, 99, nil)]
  end
end
lt = proc { Integer.class_eval { alias_method :__lt, :<; define_method(:<) { |o| !__lt(o) } } }
3.times do
  r = cover(10, lt)
  Integer.class_eval { alias_method :<, :__lt; remove_method :__lt }
  p r, cover(10, nil)
end
# the loop's condition is redefined in the loop: it ends at once
r = cover_loop(6, 2, lt)
Integer.class_eval { alias_method :<, :__lt; remove_method :__lt }
p r, cover_loop(4, 99, nil)

# a body made while one of its operators is redefined: its guards are tests, each of its own
def mixed(a, m, f)
  x = a + 1
  y = x - 1
  hook(f)
  w = y + 1
  v = w - x
  m ? v / 2 : v
end
Integer.class_eval { alias_method :__div, :/; define_method(:/) { |o| __div(o).succ } }
5.times { p mixed(10, false, nil), mixed(10, true, nil) }
3.times do
  r = mixed(10, false, on(:-))
  off(:-)
  r2 = mixed(10, false, on(:+))
  off(:+)
  p r, r2, mixed(10, false, nil)
end
Integer.class_eval { alias_method :/, :__div; remove_method :__div }
p mixed(10, true, nil)

# 5. constants
def c1 = 1 + 2
def c2 = 3 * 4 - 5
def c3 = 4611686018427387903 + 1
def c4 = 1.5 + 2.25
def c5 = 0.0 * -1.0
def c6 = (1 + 2) < (2 * 2)
def c7 = (1 + 2 ? :t : :f)
def c8 = -4611686018427387904 - 1
def c9 = 3037000500 * 3037000500
def c10 = [6 & 3, 6 | 3, 2.5 - 2.5, 1.0e200 * 1.0e200, 2.0 * 0.5]
def c11 = [4294967296 * 4294967296, 4294967296 * -8589934592]
3.times { p c1, c2, c3, c4, c5, c6, c7, c8, c9, c10, c11 }
r = on(:+).call && [c1, c2, c3]
off(:+)
p r, c1, c3
Float.class_eval { alias_method :__fplus, :+; define_method(:+) { |o| __fplus(o) * 2.0 } }
r = c4
Float.class_eval { alias_method :+, :__fplus; remove_method :__fplus }
p r, c4

# 6. a value nothing reads
def unread(a, b)
  a + b
  a < b
  a * b
  :done
end
3.times { p unread(1, 2), unread(M, M), unread(1.5, 2.5), unread(1.0e200, 1.0e200) }
begin
  unread(1, nil)
rescue TypeError => e
  p e.class
end
begin
  unread(nil, 1)
rescue NoMethodError => e
  p e.class
end
o = Object.new
def o.+(x) = (puts "plus #{x}"; self)
def o.<(x) = (puts "lt #{x}"; self)
def o.*(x) = (puts "mult #{x}"; self)
p unread(o, 3)
# a division nothing reads raises as one that is read (jitfuzz 700155)
def unread_div(a, b)
  a / b
  a % b
  :done
end
def unread_div2(d)
  t0 = -7
  t1 = 5
  t1 >>= 3
  t0 /= (t1 % (-1))
  t0 = d
  t0
end
def unread_mod(a, b)
  a % b
  a.fdiv(b)
end
4.times do |i|
  [[7, 2], [7, 0], [M, 0], [7.5, 0.0], [7.5, 0], [0, 0], [-M - 1, -1], [7, nil]].each do |a, b|
    r = begin; unread_div(a, b); rescue ZeroDivisionError, TypeError => e; [e.class, e.message]; end
    p [a, b, r] if i == 0 || i == 3
    r = begin; unread_mod(a, b); rescue ZeroDivisionError, TypeError => e; [e.class, e.message]; end
    p [a, b, r.to_s] if i == 0 || i == 3
  end
  p((unread_div2(i) rescue $!.class))
end
i = 0
while i < 5
  begin
    q = 10 / (2 - i)
    10 % (3 - i)
  rescue ZeroDivisionError => e
    p [i, e.message]
  end
  i += 1
end

# 7. exceptions in a loop whose counter needs no guard
def risky(n, bad)
  i = 0
  log = []
  while i < n
    begin
      raise ArgumentError, "at #{i}" if i == bad
      log << i * 2
    rescue ArgumentError => e
      log << e.message
    ensure
      i = i + 1
    end
  end
  log << i
end
3.times { p risky(4, 2), risky(3, 99) }
def thrower(n)
  i = 0
  while i < n
    note(i)
    i = i + 1
    raise "stop at #{i}" if i == 3
  end
  i
end
3.times do
  p thrower(2)
  p((thrower(5) rescue $!.message))
end

# 8. the same after the garbage collector ran in the loop
def gc_loop(n)
  i = 0
  x = 0.5
  a = []
  while i < n
    a << "s#{i}" * 3
    GC.start if i == 2
    x = x * 1.5 + 0.25
    i = i + 1
  end
  [i, x, a.size, a.last]
end
3.times { p gc_loop(5) }
