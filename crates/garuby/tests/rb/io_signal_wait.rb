r, w = IO.pipe
trap("USR1") { puts "got"; w.puts "x" }
IO.popen(["sh", "-c", "sleep 0.3; kill -USR1 #{$$}"]) { }
p r.gets
trap("USR1") { puts "got2"; w.write "abc"; w.close }
system("sh -c 'sleep 0.3; kill -USR1 #{$$}' &")
p r.read
r2, w2 = IO.pipe
trap("USR1") { puts "got3"; raise "boom" }
system("sh -c 'sleep 0.3; kill -USR1 #{$$}' &")
begin; r2.readpartial(5); rescue => e; p e.message; end
trap("USR1") { puts "got4" }
system("sh -c 'sleep 0.3; kill -USR1 #{$$}' &")
p IO.select([r2], nil, nil, 1)
system("sh -c 'sleep 0.3; kill -USR1 #{$$}' &")
p r2.wait_readable(0.6)
require "tmpdir"; lockdir = Dir.mktmpdir; f = File.open(File.join(lockdir, "lockf"), "w")
f.flock(File::LOCK_EX)
trap("USR1") { puts "got5" }
system("sh -c 'sleep 0.2; kill -USR1 #{$$}' &")
p IO.popen("sleep 0.5; echo hi") { |io| io.read }
trap("USR1") { puts "got6"; raise "boom6" }
system("sh -c 'sleep 0.2; kill -USR1 #{$$}' &")
begin; IO.popen("sleep 0.6; echo hi") { |io| io.read }; rescue => e; p e.message; end
f.close
File.delete(File.join(lockdir, "lockf")); Dir.rmdir(lockdir)
w2.close; r2.close
