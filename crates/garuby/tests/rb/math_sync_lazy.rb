p Math.sqrt(4), Math::PI, Math.sin(1), Math.log(8,2), Math.hypot(3,4), Math.atan2(1,1)
p((Math.sqrt(-1) rescue [$!.class, $!.message]))
p((Math.sqrt("x") rescue [$!.class, $!.message]))
p((Math.sqrt(nil) rescue [$!.class, $!.message]))
p Math.frexp(1234.0), Math.ldexp(0.6025390625, 11), Math.cbrt(27), Math.log(0)
m = Thread::Mutex.new
p m.synchronize { m.locked? }, m.locked?
q = Queue.new
q << 1
p q.pop, (q.pop(true) rescue $!.message)
