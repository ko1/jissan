# Mutex, ConditionVariable, Queue, SizedQueue (also Thread::*), made at the first reference (vm.rs lazy_const).
# garuby has Fibers and no Threads (as monitor.rb): the owner is the current Fiber, and a wait that nothing can end raises.
class ThreadError < StandardError; end
class ClosedQueueError < StopIteration; end

class Thread; end
class Thread::Mutex
  # (nothing wakes it before its time: nil)
  def sleep(timeout = nil)
    unless timeout.nil?
      raise TypeError, "can't convert #{timeout.class} into time interval" unless timeout.is_a?(Numeric)
      raise ArgumentError, "time interval must not be negative" if timeout < 0
    end
    unlock
    begin
      Kernel.sleep(*timeout)
      nil
    ensure
      lock
    end
  end

  def initialize
    @owner = nil
  end

  def lock
    raise ThreadError, "deadlock; recursive locking" if @owner.equal?(Fiber.current)
    raise ThreadError, "deadlock; lock already owned by another fiber belonging to the same thread" if @owner
    @owner = Fiber.current
    self
  end

  def try_lock
    return false if @owner
    @owner = Fiber.current
    true
  end

  def unlock
    raise ThreadError, "Attempt to unlock a mutex which is not locked" unless @owner
    raise ThreadError, "Attempt to unlock a mutex which is locked by another thread/fiber" unless @owner.equal?(Fiber.current)
    @owner = nil
    self
  end

  def locked? = !@owner.nil?
  def owned? = @owner.equal?(Fiber.current)

  def synchronize
    raise ThreadError, "must be called with a block" unless block_given?
    lock
    begin
      yield
    ensure
      unlock if owned?
    end
  end
end

class Thread::ConditionVariable
  def wait(mutex, timeout = nil) = self
  def signal = self
  def broadcast = self
end

class Thread::Queue
  def initialize(items = nil)
    @q = []
    @closed = false
    return if items.nil?
    raise TypeError, "can't convert #{items.class} into Array" unless items.respond_to?(:to_a)
    @q.concat(items.to_a)
  end

  def push(object)
    raise ClosedQueueError, "queue closed" if @closed
    @q.push(object)
    self
  end
  alias << push
  alias enq push

  def pop(non_block = false, timeout: nil)
    raise ArgumentError, "can't set a timeout if non_block is enabled" if non_block && timeout
    return @q.shift unless @q.empty?
    raise ThreadError, "queue empty" if non_block
    return nil if @closed || timeout
    raise ThreadError, "No live threads left. Deadlock?"
  end
  alias shift pop
  alias deq pop

  def size = @q.size
  alias length size
  def empty? = @q.empty?
  def clear = (@q.clear; self)
  def close = (@closed = true; self)
  def closed? = @closed
  def num_waiting = 0
  def freeze = raise(TypeError, "cannot freeze #{inspect}")
end

class Thread::SizedQueue < Thread::Queue
  attr_reader :max

  def initialize(max)
    raise ArgumentError, "queue size must be positive" unless max.is_a?(Integer) && max > 0
    super()
    @max = max
  end

  def max=(n)
    raise ArgumentError, "queue size must be positive" unless n.is_a?(Integer) && n > 0
    @max = n
  end

  def push(object, non_block = false, timeout: nil)
    raise ClosedQueueError, "queue closed" if @closed
    if @q.size >= @max
      raise ThreadError, "queue full" if non_block
      return nil if timeout
      raise ThreadError, "No live threads left. Deadlock?"
    end
    @q.push(object)
    self
  end
  alias << push
  alias enq push
end

Mutex = Thread::Mutex
ConditionVariable = Thread::ConditionVariable
Queue = Thread::Queue
SizedQueue = Thread::SizedQueue
