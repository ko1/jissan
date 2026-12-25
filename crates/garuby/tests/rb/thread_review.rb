# What a review of the Threads found (2026-12-25): one IO for several, the timer after the others ended, handlers that
# wait, what a Thread that ended leaves.
require "timeout"
def now = Process.clock_gettime(Process::CLOCK_MONOTONIC)
def spin(s) = (t = now; nil while now - t < s)

# two read one pipe, a part of a line there already
r, w = IO.pipe
w.syswrite "a\nbcdef"
got = []
ts = 2.times.map { Thread.new { while (l = r.gets); got << l; end } }
sleep 0.05
w.syswrite "gh\n"; w.close
ts.each(&:join)
p got.join.size
# one waits with a part of the buffer in hand
r, w = IO.pipe
w.sync = true
w.write "a" * 100
r.getc
t = Thread.new { r.read(200) }
Thread.pass until t.stop?
p !!r.wait_readable(0.01), !!IO.select([r], nil, nil, 0.01)
r.ungetbyte "Z"
w.write "b" * 101
p t.value.size
w.close; r.close
# close, while another writes to a full pipe or reads
[true, false].each do |sync|
  r, w = IO.pipe
  w.sync = sync
  t = Thread.new { begin; w.write("x" * 300_000); :written; rescue IOError => e; e.message; end }
  Thread.pass until t.stop?
  p Thread.new { w.close; :closed }.value, t.value, w.closed?
end
# a tick that came while one Thread lived
Thread.new { }.join
spin 0.25
flag = false
Thread.new { flag = true }
s = now
nil until flag || now - s > 5
p flag
begin; Timeout.timeout(0.1) { nil while now - s < 10 }; p :no; rescue Timeout::Error => e; p e.class; end
# a handler that raises where a tick is due
trap(:USR1) { raise "sig" }
r, w = IO.pipe
Thread.new { r.read(1) }
begin; spawn("sleep 0.05; kill -USR1 #{$$}"); spin 5; rescue => e; p e.message; end
flag = false
w << "x"; w.flush
Thread.new { flag = true }
s = now
nil until flag || now - s > 5
p flag
# the signal of a condition variable, while a handler sleeps in the middle of the wait
m = Mutex.new; cv = ConditionVariable.new
trap(:USR1) { sleep 0.1 }
Thread.new { sleep 0.05; Process.kill(:USR1, $$); sleep 0.03; m.synchronize { cv.signal } }
s = now
m.synchronize { cv.wait(m, 5) }
p now - s < 3
trap(:USR1, "DEFAULT")
# a Fiber of a Thread that ended, for a new one that has its place
f = nil
Thread.new { f = Fiber.new { Fiber.yield; m.lock; Fiber.yield }; f.resume }.join
p Thread.new { begin; f.resume; rescue FiberError => e; e.message; end }.value, m.locked?
# killed where Rust code asks a class for its name
class N; def self.name = (sleep 0.05; "Nn"); end
log = []
t = Thread.new { begin; N.new.zork; rescue NoMethodError; log << :rescued; end; sleep 0.01; log << :alive }
Thread.pass until t.stop?
t.kill; t.join
p log - [:rescued] # (before the kill or not)
class A; def self.name = (sleep 0.03; "Slow"); end
class B; def self.name = "Bee"; end
t = Thread.new { begin; A.new.foo; rescue NoMethodError => e; e.message; end }
Thread.pass until t.stop?
begin; B.new.foo; rescue NoMethodError => e; p e.message; end
p t.value
# the signal that ends a worker is the program's after it
require "tmpdir"
trap(64) { puts "got 64" }
Dir.mktmpdir { |d| File.mkfifo("#{d}/f"); t = Thread.new { File.open("#{d}/f") { |x| x.read } }; Thread.pass until t.stop?; File.write("#{d}/f", "x"); p t.value }
Process.kill(64, $$)
sleep 0.01
