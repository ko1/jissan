# An exception out of a native `yield` goes to a `rescue` / `ensure` of the frame, which the
# interpreter runs: the locals it reads must be in their registers, constants too.
def count(n)
  h = Hash.new(0)
  n.times { |k| h[yield(k)] += 1 }
  h
end

# a constant that only the handler reads
def lit(n)
  x = 77
  begin
    yield n
  rescue
    return x
  end
  0
end
p count(300) { |k| lit(k) { |v| raise "a" if v % 5 == 4; v } }

# another value in the same variable before, and one after
def assigned(n)
  x = 0
  y = 5
  x = 10 if n.odd?
  begin
    yield n
    x = 20
    yield n + 1
  rescue
    return [x, y]
  end
  1
end
p count(300) { |k| assigned(k) { |v| raise "a" if v % 5 == 4; v } }

# in a block
def in_block(a)
  z = 3
  a.each do |v|
    w = 9
    begin
      yield v
    rescue
      z += w
    end
  end
  z
end
p in_block([1, 2, 3, 4] * 60) { |v| raise "a" if v == 3; v }

# in a loop that is compiled while it runs, with `ensure`
def in_loop(n)
  i = 0
  r = 0
  while i < n
    st = 1
    begin
      yield i
      st = 2
      yield i + 1
      st = 3
    rescue
      r += st * 1000
    ensure
      r += st
    end
    i += 1
  end
  r
end
p in_loop(300) { |v| raise "a" if v % 7 == 4; v }

# computed values, and one from outside the loop
def computed(n, a)
  i = 0
  bad = 0
  out = a + 1
  while i < n
    x = i * 2
    begin
      yield i
    rescue
      bad += 1 if x != i * 2 || out != a + 1
      $x = [x, out]
    end
    i += 1
  end
  bad
end
p computed(200, 7) { |v| v + 1 }
p computed(200, 7) { |v| raise "a" if v % 3 == 2; v }
p $x

# Floats: a constant, a result that no machine word was made of, one that is no flonum
def floats(n)
  c = 1.5
  z = -0.0
  i = 0
  s = 0.0
  while i < n
    d = c * i + 0.25
    e = d * 1.0e300
    begin
      yield i
    rescue
      s = s + d
      $f = [c, z, d, e]
    end
    i += 1
  end
  s
end
p floats(200) { |v| raise "a" if v % 3 == 2; v }
p $f

# `else`, `retry`, several clauses, nil, a Symbol, a heap value
def a1(n); x = :lit; y = nil; begin; yield n; y = 1; ensure; $r << x << y; end; end
def a2(n); s = 0; [1, 2].each { |q| z = 40; begin; yield n; rescue; s += z; end }; s; end
def a3(n); m = 7; begin; yield n; rescue ArgumentError; m = 8; rescue; m; else; m = 9; ensure; $r << m; end; end
def a4(n); t = true; c = 3; begin; yield n; rescue; if t && c == 3 then c -= 1; retry; end; c; end; end
def a5(n); a = [n, "s"]; begin; yield n; rescue; $r << a.size << a[1]; a[0]; end; end
$r = []
200.times { |i| [:a1, :a2, :a3, :a4, :a5].each { |m| $r << (send(m, i) { |v| raise "q" if v % 3 == 0; v } rescue :out) } }
p $r.reject { |x| x.is_a?(Integer) && x > 40 }.tally

# `break`, `throw` and a `return` of the block's method through an `ensure`
def ens(n); k = 6; begin; yield n; ensure; $r << k; end; end
def leaves(i)
  ens(i) { |v| break :b if v % 4 == 0; throw :t, :th if v % 4 == 1; return :ret if v % 4 == 2; v }
  :end
end
$r = []
p count(200) { |i| catch(:t) { leaves(i) } }
p $r.tally

# blocks of several functions (not the one the body was made for), other calls in the `begin`
def two(n)
  k = 5
  begin
    yield n, k
  rescue
    return k
  end
  0
end
bs = [proc { |a, b| raise "a" if a % 2 == 0; b }, proc { |a| raise "b" if a % 3 == 0; a }, proc { raise "c" }]
p count(300) { |i| two(i, &bs[i % 3]) }
def die(n) = n % 4 == 3 ? raise("d") : n
def calls(n, m)
  k = 11
  begin
    die(n)
    send(m, n)
    [n].each { |x| die(x + 1) }
    k = 12
    die(n + 2)
  rescue
    return k
  end
  0
end
p count(300) { |i| calls(i, :die) }
