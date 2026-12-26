# Loaded by `require "monitor"` (require.rs) instead of the oracle's monitor.rb, which may need the C extension (4.0).
# Monitor itself is thread.rs's and thread.rb's.
class Monitor
  alias try_mon_enter try_enter
  alias mon_try_enter try_enter
  alias mon_enter enter
  alias mon_exit exit
  alias mon_synchronize synchronize
end

module MonitorMixin
  ConditionVariable = Monitor::ConditionVariable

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

  def new_cond
    unless defined?(@mon_data)
      mon_initialize
      @mon_initialized_by_new_cond = true
    end
    ConditionVariable.new(@mon_data)
  end

  private

  def initialize(...)
    super
    mon_initialize
  end

  def mon_initialize
    if defined?(@mon_data)
      return if defined?(@mon_initialized_by_new_cond)
      raise ThreadError, "already initialized" if @mon_data_owner_object_id.equal?(self)
    end
    @mon_data = ::Monitor.new
    @mon_data_owner_object_id = self
  end

  def mon_check_owner = @mon_data.mon_check_owner
end
