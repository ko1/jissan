# A block called by a builtin's loop (Array#each, Array#map, Integer#times, Range#each,
# Integer#step): with machine code the builtin calls the block's body at once
# (docs/jit.md 5.13).  The Arrays are long enough for the block to get its body within one
# loop at every threshold.

A = (1..50).to_a
ONE = [1]

# 1. values, captured variables
def sum_each(a) = (s = 0; a.each { |x| s += x }; s)
def map2(a) = a.map { |x| x * 2 }
def times_sum(n) = (s = 0; n.times { |i| s += i }; s)
def range_sum(a, b) = (s = 0; (a..b).each { |i| s += i }; s)
def range_sum_x(a, b) = (s = 0; (a...b).each { |i| s += i }; s)
def step_sum(a, b, st) = (s = 0; a.step(b, st) { |i| s += i }; s)
5.times { p [sum_each(A), map2(A).last, times_sum(50), range_sum(1, 50), range_sum_x(1, 50), step_sum(1, 50, 3), step_sum(50, 1, -7)] }

# 2. the block's parameters: none, two, an optional one, a rest, a nested one, |x,|
def forms(a)
  r = []
  n = 0
  a.each { n += 1 }
  a.each { |x, y| r << [x, y] if x == 3 || y }
  a.each { |x, y = 5| r << y if x == 2 }
  a.each { |*z| r << z if z[0] == 4 }
  a.each { |(q, w), v| r << [q, w, v] if q == 7 }
  r << a.map { |x,| x }.last
  [n, r]
end
B = A + [[7, 8], [9, [10]]]
3.times { p forms(B) }

# 3. break, next, return, redo, throw
def brk(a) = a.each { |x| break x * 100 if x == 31 }
def nxt(a) = a.map { |x| next -x if x.odd?; x }
def ret(a) = (a.each { |x| return x if x == 33 }; :none)
def redo1(a) = (n = 0; a.each { |x| n += 1; redo if n == 35 }; n)
def thr(a) = catch(:t) { a.each { |x| throw :t, x if x == 40 } }
def brk_times = 100.times { |i| break i if i == 45 }
def brk_range = (1..100).each { |i| break i if i == 47 }
def brk_step = 1.step(100, 2) { |i| break i if i > 60 }
3.times { p [brk(A), nxt(A).first(4), ret(A), redo1(A), thr(A), brk_times, brk_range, brk_step] }

# 4. exceptions: the backtrace's lines, rescue and ensure in the block
def lines(e) = e.backtrace.map { |l| l[/:(\d+):in/, 1].to_i }.first(3)
def boom(a) = a.each { |x| raise ArgumentError, "at #{x}" if x == 37 }
3.times do
  begin
    boom(A)
  rescue => e
    p [e.class, e.message, lines(e)]
  end
end
def ens(a)
  log = []
  a.each do |x|
    begin
      raise "x" if x % 20 == 0
    rescue
      log << x
    ensure
      log << -x if x % 25 == 0
    end
  end
  log
end
3.times { p ens(A) }
def zero(a) = a.map { |x| 100 / (x - 42) }
3.times do
  begin
    zero(A)
  rescue ZeroDivisionError => e
    p [e.message, lines(e)]
  end
end

# 5. the receiver changes in the block
def grow = (a = [1, 2, 3]; a.each { |x| a << x + 10 if a.size < 60 }; a.size)
def shrink = (a = (1..60).to_a; seen = []; a.each { |x| seen << x; a.pop }; seen.size)
def clear_map = (a = (1..40).to_a; a.map { |x| a.clear if x == 35; x }.size)
3.times { p [grow, shrink, clear_map] }

# 6. GC in the block
def gc_each(a) = (r = []; a.each { |x| r << "s#{x}" * 3; GC.start if x % 17 == 0 }; r.last)
def gc_map(a) = a.map { |x| GC.start if x == 20; [x, x.to_s] }.last
3.times { p [gc_each(A), gc_map(A)] }

# 7. the iterator is redefined in the block; what the block calls is redefined after its body is made
def redef_each(a)
  s = 0
  a.each do |x|
    s += x
    Array.class_eval { alias_method :each_before, :each; def each = :mine } if x == 36
  end
  [s, a.each { }]
ensure
  Array.class_eval { alias_method :each, :each_before; remove_method :each_before }
end
3.times { p redef_each(A) }
def helper(x) = x + 1
def use_helper(a) = a.map { |x| helper(x) }.sum
p use_helper(A), use_helper(A)
def helper(x) = x - 1
p use_helper(A)
def helper3(x) = x
def redef_in_loop(a)
  a.map do |x|
    Object.class_eval { def helper3(x) = -x } if x == 36
    helper3(x)
  end.last(16)
end
p redef_in_loop(A)
def redef_block_op(a)
  a.map do |x|
    Integer.class_eval { alias_method :minus_before, :-; def -(o) = minus_before(o).minus_before(1000) } if x == 40
    x - 1
  end.last(12)
ensure
  Integer.class_eval { alias_method :-, :minus_before; remove_method :minus_before }
end
p redef_block_op(A), redef_block_op(A).last
class Integer
  alias_method :plus_before, :+
  def +(o) = plus_before(o).plus_before(1)
end
r = sum_each(A)
class Integer
  alias_method :+, :plus_before
  remove_method :plus_before
end
p r, sum_each(A)

# 8. a lambda, &:sym, &method, a proc of two parameters, a literal block at one site
def with(a, &b) = a.map(&b)
l = ->(x) { x * 3 }
pr = proc { |x, y| [x, y] }
def meth1(x) = x.to_s
4.times do
  p [with(A, &l).last, with(A, &:succ).last, with(A, &method(:meth1)).last, with([[1, 2]] * 40, &pr).last, with(A) { |x| x - 1 }.last]
end
begin
  [[1, 2]].each(&->(x, y) { p [x, y] })
rescue ArgumentError => e
  p e.message
end
def ret_lambda(a) = (a.each(&->(x) { return x }); :after)
p ret_lambda(A)

# 9. no block: an Enumerator, next; a Fiber in and around the block
e = A.each
p e.next, e.next, e.size
e2 = 40.times
p 35.times.map { e2.next }.last
f = Fiber.new { A.each { |x| Fiber.yield x * 2 }; :done }
p 51.times.map { f.resume }.last(2)
def fib_in(a) = a.map { |x| g = Fiber.new { Fiber.yield x; x + 1 }; g.resume + g.resume }.last
p fib_in(A), fib_in(A)

# 10. binding, eval, block_given?, self and instance variables in the block
def bind(a) = (v = 5; a.map { |x| binding.local_variable_get(:v) + eval("x") }.last)
class K
  def initialize = @iv = 7
  def run(a) = a.map { |x| @iv + x + (block_given? ? 1 : 0) + helper2 }.last
  def helper2 = 1
  def inst(a) = (a.each { |x| instance_variable_set(:@iv, x) }; @iv)
end
3.times { p [bind(A), K.new.run(A), K.new.run(A) { }, K.new.inst(A)] }
o = Object.new
p A.map { |x| o.instance_eval { self.class } }.uniq, A.each { |x| }.equal?(A)

# 11. recursion through the block; a deep nest; too deep
def walk(t) = t.is_a?(Array) ? t.map { |x| walk(x) }.sum : t
tree = [1, [2, [3, [4, [5] * 40]]], [6] * 40]
3.times { p walk(tree) }
def deep(n) = n == 0 ? 0 : [n].each { |x| return 1 + deep(x - 1) }
p deep(80)
def forever = ONE.each { forever }
begin
  forever
rescue SystemStackError => e
  p e.class
end
p sum_each(A)
fb = Fiber.new do
  forever
rescue SystemStackError => e
  e.class
end
p fb.resume, sum_each(A)

# 12. other iterators (their paths are as before)
h = { a: 1, b: 2 }
3.times { p [A.each_with_index.map { |x, i| x * i }.last, h.each { |k, v| }.size, h.map { |k, v| [k, v] }, A.each_slice(20).map { |s| s.size }, (1..40).each_with_index.map { |x, i| x - i }.uniq] }

# 13. one block function with selfs of two classes; a frame of more than 8 registers
class P1
  def go(a) = a.map { |x| tag + x.to_s }.last
  def tag = "p1"
end
class P2 < P1
  def tag = "p2"
end
3.times { p [P1.new.go(A), P2.new.go(A)] }
def big(a) = a.map { |x| a1 = x; a2 = a1 + 1; a3 = a2 + 1; a4 = a3 + 1; a5 = a4 + 1; a6 = a5 + 1; a7 = a6 + 1; a8 = a7 + 1; a9 = a8 + 1; [a1, a9, a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9] }.last
3.times { p big(A) }

# 14. the forms of step and of ranges
3.times { p [(1..40).step(3).map { |x| x }.last, 1.step(40, 3).to_a.last, 40.step(1, -3).to_a.last, 1.0.step(2.0, 0.5).to_a, (1..).each { |x| break x if x > 44 }, (5..1).each { }, 0.times { }, (-3).times { |i| p i }] }
s = 0
1.step(by: 2, to: 80) { |i| s += i }
10.step(1, -1) { |i| s += i }
p s

# 15. GC in the block while the receiver grows / shrinks (its block moves; the elements are
# objects made in the loop); the block's self, its captured variables and the argument after a GC
def gc_grow
  a = %w[a b c]
  seen = []
  a.each { |x| seen << x.dup; a << "#{x}#{a.size}" if a.size < 70; GC.start if a.size % 9 == 0; seen << x }
  [a.size, seen.size, seen.last, a.last, seen.each_slice(2).all? { |u, v| u == v }]
end
def gc_shrink
  a = (1..70).map { |i| "e#{i}" }
  seen = []
  a.each { |x| a.pop; a.shift if a.size % 7 == 0; GC.start if a.size % 5 == 0; seen << x + "!" }
  [a.size, seen.size, seen.first, seen.last]
end
def gc_map_grow
  a = (1..40).map { |i| [i, "m#{i}"] }
  r = a.map { |x| a << [0, "x"] if a.size < 80; a.replace(a.map(&:dup)) if x[0] == 20; GC.start if x[0] % 11 == 0; x[1] + x[0].to_s }
  [a.size, r.size, r[19], r[39], r.last]
end
class GcSelf
  def initialize = @log = []
  def run(n)
    k = "k"
    n.times { |i| @log << "#{k}#{i}"; GC.start if i % 13 == 0; k = k.dup if i % 10 == 0 }
    (1..n).each { |i| @log << [i, k]; GC.start if i % 17 == 0 }
    1.step(n, 3) { |i| @log << i.to_s; GC.start if i % 19 == 0 }
    [@log.size, @log[n - 1], @log[n], @log.last]
  end
end
3.times { p gc_grow, gc_shrink, gc_map_grow, GcSelf.new.run(45) }
