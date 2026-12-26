# Threads: new, join, value, Queue, Mutex, sleep, kill, raise, a loop that computes, a deadlock, Timeout.
t = Thread.new(3) { |x| x + 1 }
p t.value, t.value, t.status, t.alive?
q = Queue.new
r = []
c = Thread.new { while (x = q.pop) != :end; r << x; end; :done }
5.times { |i| q << i }
q << :end
p c.value, r
m = Mutex.new
n = 0
ths = 10.times.map { Thread.new { 100.times { m.synchronize { v = n; Thread.pass; n = v + 1 } } } }
ths.each(&:join)
p n
t0 = Process.clock_gettime(Process::CLOCK_MONOTONIC)
s = 5.times.map { |i| Thread.new { sleep 0.05 * (5 - i); r << i } }
s.each(&:join)
# (that they slept side by side is in the order)
p r, Process.clock_gettime(Process::CLOCK_MONOTONIC) - t0 >= 0.24
t = Thread.new { begin; sleep; ensure; p :ensure; end }
Thread.pass until t.stop?
p t.status
t.kill
p t.join.equal?(t), t.status, t.value
t = Thread.new { Thread.current.report_on_exception = false; raise "x" }
begin; t.join; rescue => e; p e; end
p t.status
begin; t.value; rescue => e; p e; end
t = Thread.new { begin; sleep; rescue => e; [:got, e.class, e.message]; end }
Thread.pass until t.stop?
t.raise(ArgumentError, "hey")
p t.value
begin; Thread.current.join; rescue ThreadError => e; p e; end
begin; Thread.new { Thread.main.join }.tap { |x| x.report_on_exception = false }.join; rescue ThreadError => e; p e; end
flag = false
a = Thread.new { sleep 0.05; flag = true }
i = 0
i += 1 until flag
p flag
begin
  Queue.new.pop
rescue Exception => e
  p e.class, e.message.lines.first
end
sq = SizedQueue.new(2)
pr = Thread.new { 6.times { |i| sq << i }; sq.close }
o = []
while (x = sq.pop); o << x; end
p o
cv = ConditionVariable.new
ready = false
w = Thread.new { m.synchronize { cv.wait(m) until ready; :woke } }
Thread.pass until w.stop?
m.synchronize { ready = true; cv.signal }
p w.value
p m.synchronize { cv.wait(m, 0.01) }
require "timeout"
begin; Timeout.timeout(0.05) { loop { } }; rescue Timeout::Error => e; p e.class, e.message; end
begin; Timeout.timeout(0.05) { sleep }; rescue Timeout::Error => e; p e.class, e.message; end
p Timeout.timeout(1) { :ok }
t = Thread.new { begin; sleep; ensure; puts "end ensure"; end }
Thread.pass until t.stop?
