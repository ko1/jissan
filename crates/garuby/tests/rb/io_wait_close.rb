# A handler closes the IO that is waited for; copy_stream gives what is there, not only full blocks.
def late(sig) = spawn("sleep 0.2; kill -#{sig} #{$$}")
r, w = IO.pipe
trap("USR1") { r.close }
pid = late("USR1")
begin
  p r.wait_readable(3)
rescue StandardError # (CRuby: a ThreadError, as the thread waits for itself)
  puts "closed"
end
Process.wait(pid)
r, w = IO.pipe
pid = late("USR1")
begin
  p IO.select([r], nil, nil, 3)
rescue StandardError
  puts "closed"
end
Process.wait(pid)

# (the child goes on only when it was given an answer to the first part)
back_r, back_w = IO.pipe
c = IO.popen("echo one; read x; echo two $x", in: back_r)
sink = Object.new
sink.define_singleton_method(:write) { |s| (back_w.puts "go"; back_w.close) unless back_w.closed?; print s; s.bytesize }
p IO.copy_stream(c, sink)
c.close
c = IO.popen("cat", "r+")
c.write "to cat"
c.close_write
p c.read
