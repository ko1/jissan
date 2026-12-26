# Finalizers and weak maps: what the collector lets go, and when the program hears of it.
require "tempfile"
def deep(n) = n == 0 ? 0 : deep(n - 1) + 1
log = []
fin = ->(t) { proc { |id| log << [t, id.class] } }
mk = lambda { |n, *ps| n.times { o = Object.new; ps.each { |x| ObjectSpace.define_finalizer(o, x) } }; nil }
mk.(50, fin[:a], fin[:b]); deep(200); GC.start
p log.size >= 80, log.each_slice(2).all? { |x, y| x[0] == :a && y[0] == :b }
log.clear; mk.(50, fin[:c]); deep(200)
i = 0
i += 1 while log.empty? && "x#{i}" && i < 5_000_000
p log.size > 0
# in a Thread, with others; a finalizer that raises
log.clear
Thread.new { mk.(20, fin[:t], proc { raise "no" }, fin[:u]); deep(200) }.join
v, $VERBOSE = $VERBOSE, nil
GC.start
$VERBOSE = v
p log.map(&:first).uniq - [:c] # (one of the first may come late)
o = Object.new; ObjectSpace.define_finalizer(o, fin[:never]); ObjectSpace.undefine_finalizer(o); o = nil
begin; ObjectSpace.define_finalizer("x".freeze, fin[:x]); rescue FrozenError => e; p e.class; end
begin; ObjectSpace.define_finalizer(1, fin[:x]); rescue ArgumentError => e; p e.message; end
begin; ObjectSpace.define_finalizer(Object.new, 1); rescue ArgumentError => e; p e.message; end
# a Tempfile that nobody holds is removed
paths = 30.times.map { Tempfile.new("fin").path }
deep(200); 3.times { GC.start }
p paths.count { |x| File.exist?(x) } < 10
# weak maps
wm = ObjectSpace::WeakMap.new
keep = 100.times.map { |j| "k#{j}" }
keep.each { |k| wm[k] = k }
500.times { |j| wm[Object.new] = "v"; wm["d#{j}"] = keep[0] }
deep(200); 3.times { GC.start }
p wm.size < 500, keep.all? { |k| wm[k].equal?(k) }, wm.key?("k1"), wm.keys.first
wm[1] = 2; wm[:s] = nil
p wm[1], wm.key?(:s), wm[:s], wm.delete(1), wm.delete(1), wm.delete(5) { |x| x + 1 }
wk = ObjectSpace::WeakKeyMap.new
keep.each_with_index { |k, j| wk[k] = [j] }
500.times { |j| wk["d#{j}"] = "big" * 10 }
deep(200); 3.times { GC.start }
p wk["k7"], wk.getkey("k7").equal?(keep[7]), wk.key?("d3".dup) && wk.inspect[/size=(\d+)/, 1].to_i > 400
wk["k7"] = :new; p wk[keep[7]], wk.getkey("k7").equal?(keep[7]), wk.delete("k7"), wk["k7"]
p wk.dup.key?("k1"), wm.dup.size
maps = 200.times.map { ObjectSpace::WeakMap.new.tap { |x| x[keep[0]] = keep[1] } }.last(3)
GC.start; p maps.map { |x| x[keep[0]] }
ts = 4.times.map { |t| Thread.new { m = ObjectSpace::WeakKeyMap.new; 300.times { |j| m["#{t}#{j}"] = j; Thread.pass if j % 50 == 0 }; m[x = "z"] = t; GC.start; m["z"] } }
p ts.map(&:value)
at_exit { puts "at_exit" }
a = "a"; b = "b"; HELD = [a, b]   # (held: else a collection between the end of the body and at_exit may end them first)
ObjectSpace.define_finalizer(a, proc { puts "end a" }); ObjectSpace.define_finalizer(b, proc { puts "end b" })
