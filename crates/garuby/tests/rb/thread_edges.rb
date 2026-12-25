# The edges of Thread, Mutex, Monitor, Queue: errors, masks, who owns what.
def try
  yield
rescue Exception => e
  puts "#{e.class}: #{e.message.lines.first&.chomp.to_s.gsub(__FILE__, File.basename(__FILE__))}"
end
Thread.report_on_exception = false
# value from several Threads at once
t = Thread.new { sleep 0.02; [1] }
vs = 3.times.map { Thread.new { t.value } }.map(&:value)
p vs.all? { |v| v.equal?(t.value) }
e = Thread.new { sleep 0.01; raise "boom" }
p 3.times.map { Thread.new { begin; e.value; rescue => x; x.message; end } }.map(&:value)
# killed / raised before it ran
t = Thread.new { p :never }
t.kill
p t.join.equal?(t), t.value
t = Thread.new { p :never2 }
t.raise("early")
try { t.join }
# kill in ensure, in handle_interrupt
t = Thread.new { begin; begin; sleep; ensure; Thread.current.kill; p :no; end; ensure; p :outer; end }
Thread.pass until t.stop?; t.kill; t.join; p t.status
log = []
t = Thread.new { Thread.handle_interrupt(Object => :never) { log << :in; sleep 0.05; log << :still }; log << :not_reached }
Thread.pass until t.stop?; t.kill; p t.pending_interrupt?; t.join; p log
log = []
t = Thread.new do
  Thread.handle_interrupt(RuntimeError => :on_blocking) do
    begin
      Thread.pass
      sleep 1
    rescue => x
      log << x.message
    end
  end
end
Thread.pass until t.stop?; t.raise("blk"); t.join; p log
try { Thread.handle_interrupt(1 => :foo) { } }
try { Thread.handle_interrupt(1) { } }
try { Thread.handle_interrupt(RuntimeError => :never) }
r = Thread.handle_interrupt(RuntimeError => :never) { begin; Thread.current.raise "self"; :after; end } rescue p($!.message)
p r
# deadlock is not seen where something can come
main = Thread.current
q = Queue.new
w = 3.times.map { Thread.new { q.pop } }
x = 0; 200_000.times { x += 1 }; p x
Thread.pass until w.all?(&:stop?)
p q.num_waiting, q.pop(timeout: 0.01)
3.times { q << 1 }; w.each(&:join)
rd, wr = IO.pipe
t = Thread.new { rd.gets }
u = Thread.new { sleep 0.01; wr.puts "hi" }
p t.value
s = Thread.new { IO.select([rd], nil, nil, 0.01) }
p s.value
pid = spawn("exit 3")
d = Process.detach(pid)
p d.class, d.pid == pid, d.value.exitstatus, d.is_a?(Thread)
# fatal
t = Thread.new { Mutex.new.tap { |m| m.lock; Queue.new.pop } }
try { t.join }
t.kill; t.join
# mutex
m = Mutex.new
m.lock
try { m.lock }
try { Fiber.new { m.lock }.resume }
try { Fiber.new { m.unlock }.resume }
p m.owned?, Fiber.new { m.owned? }.resume, Thread.new { m.owned? }.value, Thread.new { m.try_lock }.value
try { Thread.new { m.unlock }.join }
m.unlock
try { m.unlock }
try { m.synchronize }
try { m.synchronize { m.unlock } }
Thread.new { m.lock }.join
p m.locked?
f = Fiber.new { m.lock; Fiber.yield; m.unlock; :u }
f.resume; p m.locked?, m.owned?; p f.resume, m.locked?
try { m.synchronize { m.sleep(-1) } }
try { m.synchronize { m.sleep("x") } }
try { m.sleep(0) }
p m.synchronize { m.sleep(0.001) }
t = Thread.new { m.synchronize { m.sleep } }
Thread.pass until t.stop?; t.wakeup; p t.value
# monitor
mon = Monitor.new
mon.synchronize { mon.synchronize { p mon.mon_owned?, mon.mon_locked? } }
p mon.mon_locked?
try { mon.exit }
p Thread.new { mon.enter; Thread.new { mon.try_enter }.value }.value
c = mon.new_cond
ok = false
t = Thread.new { mon.synchronize { mon.synchronize { c.wait_until { ok }; p mon.mon_owned?; :mon } } }
Thread.pass until t.stop?
mon.synchronize { ok = true; c.signal }
p t.value
p mon.synchronize { c.wait(0.001) }
# fibers across threads
f = Fiber.new { 1 }
try { Thread.new { f.resume }.join }
t = Thread.new { Fiber.new { Thread.current[:a] = 1; Thread.current[:a] }.resume.then { |v| [v, Thread.current[:a]] } }
p t.value
t = Thread.new { Thread.current[:z] = 5; Thread.current["y"] = 6; Thread.current.thread_variable_set(:v, 7); 1 }
t.join; p t[:z], t.key?(:y), t.keys.sort, t.thread_variable_get("v"), t.thread_variables, t.thread_variable?(:q)
Fiber[:st] = 1
p Thread.new { a = Fiber[:st]; Fiber[:st] = 2; a }.value, Fiber[:st]
# things of a frame and of a Thread
"abc" =~ /b/
Thread.new { "xyz" =~ /z/; $~ }.join
p $~[0]
`exit 2`; Thread.new { `exit 1`; $?.exitstatus }.value.then { |v| p v }
p $?.exitstatus
begin; raise "a"; rescue; p Thread.new { $! }.value; end
try { Thread.new }
try { Thread.start }
class Th2 < Thread; def initialize; end; end
try { Th2.new { } }
class Th3 < Thread; def initialize(x); super() { x * 2 }; end; end
p Th3.new(4).value
try { Th3.new(1).send(:initialize, 2) }
try { Thread.new { break }.join }
try { Thread.new { return }.join }
try { Thread.new { throw :x }.join }
p Thread.new { Thread.exit; 1 }.value
p Thread.new { Thread.stop; 3 }.tap { |t| Thread.pass until t.stop?; t.run }.value
try { Thread.stop }
t = Thread.new { }; t.join
try { t.wakeup }
p t.raise("x"), t.kill.equal?(t), t.backtrace
p Thread.main.equal?(Thread.current), Thread.list.size
p Thread.new { sleep 0.01 }.join(0.0001), Thread.new { sleep 0.01 }.join(5).class
try { Thread.new { }.join("a") }
try { trap(:VTALRM) { } }
trap(:USR1) { try { m.lock }; p Thread.current.equal?(Thread.main) }
Thread.new { Process.kill(:USR1, $$); sleep 0.01 }.join
trap(:USR1, "DEFAULT")
q = Queue.new([1, 2]); p q.size, q.pop, q.empty?; q.close; p q.closed?, q.pop, q.pop
try { q << 1 }; try { Queue.new(3) }; try { q.pop(1) ; Queue.new.pop(true) }; try { q.pop(true, timeout: 1) }; try { q.dup }
s = SizedQueue.new(1); s << 1; try { s.push(2, true) }; p s.push(2, timeout: 0.001), s.max; s.max = 3; s << 2; p s.size; try { SizedQueue.new(0) }; try { s.max = -1 }
try { ConditionVariable.new.dup }
p Thread.new { Thread.current.name = "nm"; Thread.current.name }.value
try { Thread.current.name = "a\0" }
p Thread.current.priority, Thread.new { Thread.current.priority = 9; Thread.current.priority }.value
g = ThreadGroup.new; t = Thread.new { sleep }; g.add(t); p g.list == [t], t.group == g; t.kill
try { g.enclose; g.add(Thread.new { }) }
p Thread.current.inspect.sub(/0x\h+/, "X"), Thread.new { Thread.current.to_s.sub(/0x\h+/, "X").sub(__FILE__, File.basename(__FILE__)) }.value
p Thread.abort_on_exception, Thread.report_on_exception
try { Thread.current.fetch(:nokey) }
p Thread.current.fetch(:nokey, 1), Thread.current.fetch(:nokey) { |k| k }
t = Thread.new { raise SystemExit }
try { t.join; sleep 0.1 }
