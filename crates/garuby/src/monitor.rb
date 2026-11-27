# Loaded by `require "monitor"` (require.rs) instead of the oracle's monitor.rb, which needs the
# C extension.  garuby has Fibers and no Threads: the owner is the current Fiber (as CRuby's
# Monitor), and nothing can signal a waiting condition.
class ThreadError < StandardError; end unless defined?(ThreadError)

class Monitor
  def initialize
    @owner = nil
    @count = 0
  end

  def try_enter
    me = Fiber.current
    if @owner.equal?(me)
      @count += 1
    elsif @owner.nil?
      @owner = me
      @count = 1
    else
      return false
    end
    true
  end

  def enter
    try_enter or raise ThreadError, "deadlock; recursive locking"
    nil
  end

  def exit
    mon_check_owner
    @count -= 1
    @owner = nil if @count == 0
    nil
  end

  def synchronize
    enter
    begin
      yield
    ensure
      self.exit
    end
  end

  def mon_locked? = !@owner.nil?
  def mon_owned? = @owner.equal?(Fiber.current)

  def mon_check_owner
    @owner.equal?(Fiber.current) or raise ThreadError, "current fiber not owner"
    nil
  end

  # Fully releases, waits, re-enters (no other thread can signal: only a timeout returns).
  def wait_for_cond(cond, timeout)
    count = @count
    @owner = nil
    @count = 0
    begin
      raise ThreadError, "deadlock; no other thread can signal" if timeout.nil?
    ensure
      @owner = Fiber.current
      @count = count
    end
    false
  end

  def new_cond = ::MonitorMixin::ConditionVariable.new(self)
  alias try_mon_enter try_enter
  alias mon_try_enter try_enter
  alias mon_enter enter
  alias mon_exit exit
end

module MonitorMixin
  class ConditionVariable
    def initialize(monitor)
      @monitor = monitor
    end

    def wait(timeout = nil)
      @monitor.mon_check_owner
      @monitor.wait_for_cond(self, timeout)
    end

    def wait_while
      wait while yield
    end

    def wait_until
      wait until yield
    end

    def signal
      @monitor.mon_check_owner
      nil
    end

    def broadcast
      @monitor.mon_check_owner
      nil
    end
  end

  def self.extend_object(obj)
    super(obj)
    obj.__send__(:mon_initialize)
  end

  def mon_try_enter = @mon_data.try_enter
  alias try_mon_enter mon_try_enter
  def mon_enter = @mon_data.enter
  def mon_exit
    mon_check_owner
    @mon_data.exit
  end
  def mon_locked? = @mon_data.mon_locked?
  def mon_owned? = @mon_data.mon_owned?
  def mon_synchronize(&b) = @mon_data.synchronize(&b)
  alias synchronize mon_synchronize
  def new_cond = ::MonitorMixin::ConditionVariable.new(@mon_data)

  def initialize(...)
    super
    mon_initialize
  end

  def mon_initialize
    @mon_data = ::Monitor.new
    @mon_data_owner_object_id = self.object_id
  end

  def mon_check_owner = @mon_data.mon_check_owner
end
