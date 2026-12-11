p Thread::Queue, Mutex, Queue.equal?(Thread::Queue)
p Thread::SizedQueue.new(1).max
q = SizedQueue.new(1)
q << 1
p((q.push(2, true) rescue [$!.class, $!.message]))
m = Thread::Mutex.new
m.lock
p((m.lock rescue [$!.class, $!.message]))
p m.owned?, m.try_lock
m.unlock
p((m.unlock rescue [$!.class, $!.message]))
q.close
p q.pop, q.pop, q.closed?
p((q << 1 rescue $!.class))
