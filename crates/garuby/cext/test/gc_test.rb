# Drives gc_test.c: under garuby the output must be CRuby's however often it collects.
$LOAD_PATH.unshift(ARGV[0])
require "cext_gc_test"
T = CextGCTest

def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message}"
end

t(:locals) { T.locals }
t(:array_on_stack) { T.array_on_stack }
t(:ensure) { r = []; [T.ensure { |x| r << x }, r] }
t(:ensure_raise) { T.ensure { raise "out" } }
t(:ensure_break) { T.ensure { |x| break [x, 1] } }
t(:rescue) { T.rescue { raise "in #{_1}" } }
t(:rescue_none) { T.rescue { 1 } }
t(:protect) { T.protect { raise KeyError, "k" } }
t(:protect_none) { T.protect { 1 } }
t(:leave_errinfo_in_rescue) { begin; raise "outer"; rescue; [T.leave_errinfo, $!, (begin; raise "next"; rescue => e; e.cause; end)]; end }
t(:block) { T.block(%w[a b c]) }
t(:foreach) { T.foreach({ a: "x", "b" => [1], 3 => nil }) }
h = { a: 1 }
t(:foreach_raise) { T.foreach_raise(h) }
t(:after_foreach_raise) { h[:new] = 2; h }
t(:tmp) { T.tmp }
t(:elements) { T.elements }
t(:pinned) { T.pinned }
c = T.chain(50)
GC.start
t(:chain) { T.chain_names(c).join(" ") }
t(:chain_of_ruby) { T.chain_names(c).last.equal?(T.chain_names(c).last) }
t(:args15) { T.args15(*("a".."o")) }

# the identity of an object is the same before and after C has seen it
t(:ids) do
  a, b = Object.new, Object.new
  ia = a.object_id
  byid = {}.compare_by_identity
  byid[a] = 1
  T.itself_of(a); T.itself_of(b)
  byid[b] = 2
  ib = b.object_id
  GC.start
  h = { a => :x, b => :y }
  [a.object_id == ia, b.object_id == ib, ia != ib, byid[a], byid[b], h[a], h[b], T.same(a, a), T.same(a, b), T.same(a, a.dup), T.itself_of(a).equal?(a)]
end
t(:frozen_dup) { s = "abc".freeze; T.itself_of(s); d = s.dup; T.itself_of(d); d << "d"; [s, d, T.same(s, d)] }

# across fibers: C frames that wait, others that run and collect meanwhile
t(:fibers) do
  fs = 5.times.map { |i| Fiber.new { T.ensure { |x| Fiber.yield([i, x]) } } }
  first = fs.map(&:resume)
  T.locals
  GC.start
  [first, fs.map(&:resume)]
end
t(:fiber_raise) do
  f = Fiber.new { T.ensure { Fiber.yield 1; raise "in the fiber" } }
  T.ensure { f.resume }
  T.rescue { f.resume }
end
t(:fibers_dropped) { 200.times { Fiber.new { T.ensure { Fiber.yield } }.resume }; GC.start; T.locals.size }
deep = ->(n) { T.raise_deep(n, &deep) }
t(:raise_deep) { deep.(60) }
t(:long) { T.long(2_000) }
puts "done"
