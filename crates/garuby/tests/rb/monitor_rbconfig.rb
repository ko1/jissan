require "monitor"
require "rbconfig"
p require("monitor"), require("rbconfig")
p RbConfig::CONFIG.values_at("MAJOR", "host_os", "EXEEXT", "PATH_SEPARATOR")
p RbConfig::CONFIG["bindir"].is_a?(String), RbConfig.ruby.is_a?(String)
class Q
  include MonitorMixin
  def initialize; super(); @n = 0; end
  def inc = synchronize { synchronize { @n += 1 } }
end
q = Q.new
p q.inc, q.mon_locked?
m = Monitor.new
p m.try_enter, m.try_enter, m.mon_owned?
m.exit; m.exit
p m.mon_locked?
begin; m.exit; rescue ThreadError => e; p e.class, e.message; end
p m.synchronize { :ok }
c = m.new_cond
m.synchronize { p c.wait(0.01) }
begin; m.synchronize { raise "x" }; rescue => e; p e.message, m.mon_locked?; end
