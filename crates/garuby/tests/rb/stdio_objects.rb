$stdout.sync = true
p $stdout.sync, $stderr.sync
$stdout.sync = false
p $stdout.sync
p $stdout.fileno, STDERR.fileno
p $stdout.class, STDOUT.equal?($stdout), $stderr.equal?(STDERR)
p $stdout.inspect, $stderr.inspect
p $stdout.write("a", 1, :b, "\n")
$stdout.print "x", "y", "\n"
$stdout.puts "one", ["two", ["three"]], nil, 4
$stdout.puts
$stdout.puts []
$stdout << "lt" << 1 << "\n"
p($stdout.flush.equal?($stdout))
$, = nil
$stderr.sync = false
p $stderr.sync
$stdout.puts "after"
puts "kernel"
p defined?($stdout), $stdout.respond_to?(:sync=)
p $stdout.instance_variables
