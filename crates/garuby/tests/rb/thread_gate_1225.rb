# What rubyharness found when Threads came: things beside them that had changed.
def t = (p yield) rescue p([$!.class, $!.message, $!.cause&.message])
class E < StandardError; def initialize(a = nil, k: 0) = super("#{a} #{k}"); end
hide = ->(s) { s.gsub(/0x\h+/, "X") }

# the state of a lock is not an instance variable that is shown, and a copy is not locked
m = Mutex.new
m.lock
q = Queue.new
q << 1
puts hide[m.inspect], hide[q.inspect], m.instance_variables.inspect
p m.dup.locked?, m.clone.locked?, m.dup.try_lock, m.locked?
m.instance_variable_set(:@a, 1)
puts hide[m.inspect]
p Mutex.private_instance_methods(false)
t { m.sleep(2**70) }

# keywords of raise besides cause:, the cause of one that says there is none
t { raise a: 1 }
t { raise "m", a: 1 }
t { raise E, k: 2 }
t { raise E, "x", k: 2 }
t { raise E, k: 2, cause: IOError.new("c") }
t { raise E, "x", ["bt"], k: 3 }
t { raise E, "x", **{} }
f = Fiber.new { Fiber.yield rescue $!.message }
f.resume
p f.raise(E, data: 1)
begin
  begin; raise "a"; rescue; Fiber.new { raise "in", cause: nil }.resume; end
rescue => e
  p e.message, e.cause&.message
end
th = Thread.new { begin; raise "own"; rescue; begin; sleep; rescue IOError => e; [e.message, e.cause&.message]; end; end }
Thread.pass until th.stop?
th.raise(IOError.new("sent"), cause: nil)
p th.value

# what waited comes before the block, and before what is written
Thread.handle_interrupt(RuntimeError => :never) do
  cur = Thread.current
  Thread.new { cur.raise "deferred" }.join
  Thread.handle_interrupt(RuntimeError => :immediate) { p :not_reached }
end rescue p $!.message
%i[puts print write].each do |how|
  Thread.handle_interrupt(RuntimeError => :on_blocking) do
    cur = Thread.current
    Thread.new { cur.raise "before #{how}" }.join
    $stdout.__send__(how, "not written\n")
  end rescue p $!.message
end

t { Thread.new { }.clone(freeze: 1) }
other = Queue.new
th = Thread.new { other.pop; Dir.chdir(Dir.pwd) rescue [$!.class, $!.message] }
Dir.chdir("/") { other << 1; p th.value }
w = ObjectSpace::WeakKeyMap.new
c = Class.new { attr_accessor :h; def hash = @h }
["x", 1.5, 2**80, -3].each { |h| k = c.new; k.h = h; t { w[k] = 1; w[k] } }
p Process.constants.size > 5, Process.constants.include?(:CLOCK_REALTIME)
def e(t) = (s = t.inspect; p [s.encoding, s.sub(/0x\h+/, "X").sub(/ [^ ]*\.rb:\d+/, " F").sub("sleep_forever", "run")])
class Cス < Thread; end
class Ca < Thread; end
q = Queue.new
[Ca, Cス].each { |c| e(c.new { q.pop }); ["名", "abc"].each { |n| t = c.new { q.pop }; t.name = n; e(t) } }
