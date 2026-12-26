# What Thread and its family have besides thread.rs: loaded with it, at the first reference to one of their names.
class Thread
  class << self
    def kill(thread)
      raise TypeError, "wrong argument type #{thread.nil? ? "nil" : thread.class} (expected VM/thread)" unless Thread === thread
      thread.kill
    end
    def exit = current.kill
    def pending_interrupt?(...) = current.pending_interrupt?(...)
    def report_on_exception = __default(0)
    def report_on_exception=(v)
      __default(0, v ? true : false)
    end
    def abort_on_exception = __default(1)
    def abort_on_exception=(v)
      __default(1, v ? true : false)
    end
    def ignore_deadlock = __default(2)
    def ignore_deadlock=(v)
      __default(2, v ? true : false)
    end

    def each_caller_location(*, **nil)
      raise LocalJumpError, "no block given" unless block_given?
      caller_locations(2).each { |l| yield l }
      nil
    end
  end

  # (`raise` in these methods is Thread#raise: Kernel.raise raises here)
  def run
    wakeup
    Thread.pass
    self
  end

  def report_on_exception = @__report ? true : false
  def report_on_exception=(v)
    @__report = v ? true : false
  end
  def abort_on_exception = @__abort ? true : false
  def abort_on_exception=(v)
    @__abort = v ? true : false
  end

  def name = @__name
  def name=(name)
    unless name.nil?
      s = String === name ? name : (name.respond_to?(:to_str) ? name.to_str : Kernel.raise(TypeError, "no implicit conversion of #{name.class} into String"))
      Kernel.raise ArgumentError, "ASCII incompatible encoding (#{s.encoding})" unless s.encoding.ascii_compatible?
      Kernel.raise ArgumentError, "string contains null byte" if s.include?("\0")
      s = s.dup.freeze
    end
    @__name = s
  end

  def priority = @__priority || 0
  def priority=(n)
    Kernel.raise TypeError, "no implicit conversion of #{n.nil? ? "nil" : n.class} into Integer" unless n.respond_to?(:to_int)
    @__priority = n.to_int.clamp(-3, 3)
  end

  def dup = Kernel.raise(TypeError, "allocator undefined for #{self.class}")
  def clone(freeze: nil)
    Kernel.raise ArgumentError, "unexpected value for freeze: #{freeze.class}" unless freeze.nil? || freeze == true || freeze == false
    dup
  end

  def group = @__group || ThreadGroup::Default
  def native_thread_id = alive? ? Process.pid : nil

  def fetch(key, *default)
    Kernel.raise ArgumentError, "wrong number of arguments (given #{default.size + 1}, expected 1..2)" if default.size > 1
    warn("block supersedes default value argument", uplevel: 0) if block_given? && !default.empty?
    k = __key(key)
    h = __locals
    return h[k] if h&.key?(k)
    return yield(key) if block_given?
    return default[0] unless default.empty?
    Kernel.raise KeyError, "key not found: #{key.inspect}"
  end

  def key?(key)
    key = __key(key)
    __locals&.key?(key) ? true : false
  end
  def keys = __locals&.keys || []

  def thread_variable_get(key)
    key = __key(key)
    @__vars && @__vars[key]
  end

  def thread_variable_set(key, value)
    Kernel.raise FrozenError, "can't modify frozen thread locals" if frozen?
    key = __key(key)
    if value.nil?
      @__vars&.delete(key)
      nil
    else
      (@__vars ||= {})[key] = value
    end
  end

  def thread_variable?(key)
    key = __key(key)
    @__vars&.key?(key) ? true : false
  end
  def thread_variables = @__vars&.keys || []

  private def __key(key)
    return key if Symbol === key
    return key.to_sym if String === key
    return key.to_str.to_sym if key.respond_to?(:to_str)
    Kernel.raise TypeError, "#{key.inspect} is not a symbol nor a string"
  end

  def to_s
    s = "#{Kernel.instance_method(:to_s).bind_call(self).chop}"
    # (BINARY until something that is not ASCII comes in, whose encoding it takes)
    s.force_encoding(Encoding::BINARY) if s.ascii_only?
    s << "@" << @__name if @__name
    s << " " << @__at[0] << ":" << @__at[1].to_s if @__at
    st = status || "dead"
    st = "sleep_forever" if st == "sleep" && __forever?
    s << " #{st}>"
  end
  alias inspect to_s

  class Mutex
    private def initialize = nil
  end

  class ConditionVariable
    private def initialize = nil
    undef_method :initialize_copy
    def marshal_dump = raise(TypeError, "can't dump #{self.class}")
  end

  class Queue
    undef_method :initialize_copy
    def marshal_dump = raise(TypeError, "can't dump #{self.class}")
    def freeze = raise(TypeError, "cannot freeze #{self}")
  end

  class Monitor
    def new_cond = ConditionVariable.new(self)

    class ConditionVariable
      def initialize(monitor)
        @monitor = monitor
        @cond = Thread::ConditionVariable.new
      end

      def wait(timeout = nil)
        @monitor.mon_check_owner
        @monitor.wait_for_cond(@cond, timeout)
      end

      def wait_while
        wait while yield
      end

      def wait_until
        wait until yield
      end

      def signal
        @monitor.mon_check_owner
        @cond.signal
      end

      def broadcast
        @monitor.mon_check_owner
        @cond.broadcast
      end
    end
  end
end

# What `Process.detach` gives.
class Process::Waiter < Thread
  def pid = self[:pid]
end

class ThreadGroup
  # (nobody but those that live)
  def list = Thread.list.select { |t| t.group.equal?(self) }

  def enclose
    @__enclosed = true
    self
  end
  def enclosed? = @__enclosed ? true : false

  def add(thread)
    raise ThreadError, "can't move to the frozen thread group" if frozen?
    raise ThreadError, "can't move to the enclosed thread group" if enclosed?
    raise TypeError, "wrong argument type #{thread.nil? ? "nil" : thread.class} (expected VM/thread)" unless Thread === thread
    from = thread.group
    raise ThreadError, "can't move from the frozen thread group" if from.frozen?
    raise ThreadError, "can't move from the enclosed thread group" if from&.enclosed?
    thread.instance_variable_set(:@__group, self)
    self
  end

  Default = new
end
