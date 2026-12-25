# Process.setsid: a child gets a session and a process group of its own, and its group can be sent a signal without the parent
bin = File.readlink("/proc/self/exe")
r, w = IO.pipe
pid = spawn(bin, "-e", "p Process.setsid == Process.pid, Process.getsid == Process.pid, Process.getpgrp == Process.pid
(Process.setsid rescue p $!.class)
trap(:TERM) { $stdout.syswrite(%q(signaled)); exit!(3) }
$stdout.flush
Process.kill(-15, Process.getpgrp); sleep", out: w)
w.close
puts r.read
Process.wait(pid)
p $?.exitstatus, Process.getsid(pid) rescue p $!.class
# the pid of Process.kill: to_int
class I; def to_int = $$; end
class B; def to_int = "x"; end
def t = (yield rescue [$!.class, $!.message])
p t { Process.kill(0, I.new) }, t { Process.kill(0, B.new) }, t { Process.kill(0, "1") }, t { Process.kill(0, nil) }, t { Process.kill(0, 2**70) }, t { Process.kill(0, $$, I.new) }
