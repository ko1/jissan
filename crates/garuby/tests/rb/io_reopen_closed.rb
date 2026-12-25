# actual (garuby 45e93b3): Errno::EPIPE.new(nil, "f").message is "Broken pipe @ f"; IO#reopen(io) of a closed IO opens it, and
# reopen(path) makes it readable; `Binding` before any use of `binding` is a NameError; IO#wait(4) of a hung up pipe is 4
# expected (CRuby): "Broken pipe"; IOError; Binding; 1
klass = Binding
p klass
def t
  p yield
rescue IOError => e
  p [e.class, e.message]
end
t { Errno::EPIPE.new(nil, "f").message }
t { Errno::EPIPE.new("m", "f").message }
t { SystemCallError.new(nil, 32, "f").message }
t { SystemCallError.new("m", 99999, "f").message }
t { SystemCallError.new(nil, 99999, "f").message }
t { f = File.open("/dev/null"); f.close; f.reopen("/dev/zero"); [f.closed?, f.read(1)] }
t { f = File.open("/dev/null"); f.close; File.open("/dev/zero") { |z| f.reopen(z) } }
t { f = File.open("/dev/null"); f.close; f.reopen("/dev/zero", "r"); [f.closed?, f.read(1)] }
t { f = File.open("/dev/zero"); g = File.open("/dev/null"); g.close; f.reopen(g) }
r, w = IO.pipe
w.close
t { r.wait(IO::WRITABLE, 0) }
t { r.wait(IO::READABLE | IO::PRIORITY, 0) }
t { r.wait_readable(0).equal?(r) }
r2, w2 = IO.pipe
r2.close
t { w2.wait(IO::WRITABLE, 0) }
t { binding.instance_of?(klass) }
n = 0
1000.times { |i| n += Errno::ENOENT.new(i.even? ? nil : "x", "f").message.size }
p n
