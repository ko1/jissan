[SystemCallError.new(2), SystemCallError.new("foo", 9), SystemCallError.new("x", 32), SystemCallError.new(nil, 39)].each do |e|
  p e.class, e.message, e.errno
end
e = SystemCallError.new("foo", 99999)
p e.class, e.message, e.errno
e = SystemCallError.new("plain")
p e.class, e.message, e.errno
p Errno::EBADF.new("a").message
p Errno::EBADF::Errno
p SystemCallError.new("f", 2, "func").message
p SystemCallError.new("f", 2).is_a?(Errno::ENOENT)
