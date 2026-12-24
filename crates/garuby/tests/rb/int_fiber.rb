# A signal's handler and Fibers: the handler runs in the fiber that is running; a fiber left from
# inside a handler does not hold the signals of the others back.
$log = []
def usr1 = Process.kill(:USR1, $$)
trap(:USR1) { $log << :h }
f = Fiber.new { usr1; Fiber.yield 1; i = 0; while i < 100; usr1 if i == 50; i += 1; end; 2 }
p f.resume, $log
p f.resume, $log
$log = []
g = nil
trap(:USR1) { $log << :in; Fiber.yield(:from_handler) if Fiber.current == g; $log << :out }
g = Fiber.new { usr1; $log << :after; :end }
p g.resume
usr1
p $log
p g.resume, $log
e = Enumerator.new { |y| 200.times { |k| usr1 if k == 150; y << k } }
$log = []
p e.next, e.next, e.take(180).sum, $log
h = Fiber.new { begin; loop { Fiber.yield }; ensure; $log << :ensure; end }
trap(:USR2) { raise "x" }
h.resume
begin
  100.times { |k| h.resume; Process.kill(:USR2, $$) if k == 60 }
rescue => x
  p x.message
end
