# What the second review found.
# a write that went on when the closer looked: it ends before its next piece
r, w = IO.pipe
t = Thread.new { begin; w.write("x" * 300_000); :written; rescue IOError; $!.message; end }
sleep 0.03
r.readpartial(8192)
e = Process.clock_gettime(Process::CLOCK_MONOTONIC) + 0.03
nil while Process.clock_gettime(Process::CLOCK_MONOTONIC) < e
c = Thread.new { w.close; :closed }
p c.join(5)&.value, t.join(5)&.value
# the handler lets another Thread close what is written
r, w = IO.pipe
trap(:USR1) { c = Thread.new { w.close; :closed }; sleep 0.02 }
Thread.new { sleep 0.02; Process.kill(:USR1, $$) }
begin; w.write("x" * 300_000); rescue IOError; p $!.message; end
p c.join(5)&.value

# wrong arguments of raise are an error where it is called
def t = (yield; :nothing) rescue "#{$!.class}: #{$!.message}"
a = Thread.new { sleep }
p t { a.raise(3) }, t { a.raise(Object.new) }, t { a.raise(cause: nil) }, a.alive?
b = Thread.new { begin; sleep; rescue => x; [x.class, x.message, x.cause&.message]; end }
Thread.pass until b.stop?
begin; raise "x"; rescue; b.raise; end
p b.value
f = Fiber.new { begin; Fiber.yield; rescue => x; [x.class, x.message]; end }
f.resume
p t { f.raise(3) }, f.raise
p t { a.dup }, t { a.clone }, t { ThreadGroup.new.add(3) }, t { a.fetch("a b") }

# weak maps whose subclass does not call super
c = Class.new(ObjectSpace::WeakMap) { def initialize = nil; def initialize_copy(o) = nil }
key = "k"
m = c.new
m[key] = 1
d = m.dup
p m.size, d.size, d[key]
d[key] = 2
p m[key], d[key]
k2 = Class.new(ObjectSpace::WeakKeyMap) { def initialize_copy(o) = nil }.new
k2[key] = [1]
p k2.dup[key], k2["k"]
