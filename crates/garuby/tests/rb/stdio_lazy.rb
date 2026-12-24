p $stdout.respond_to?(:puts), $stdout.respond_to?(:nope)
begin
  $stdout.nope
rescue NoMethodError => e
  p e.message
end
p $stdout.respond_to?(:puts)
p $stderr.sync
m = STDOUT.method(:puts)
m.call("via method")
STDOUT.public_send(:print, "ps\n")
begin
  STDERR.nope2(1)
rescue NoMethodError => e
  p e.message, e.name
end
p IO.instance_method(:puts).owner
$stdout = $stderr
$stderr = STDOUT
# (`p` would go to STDERR here: $stdout is STDERR; garuby's Kernel#p still writes to STDOUT, t/hand/garuby_stdout_is_stderr_1224.rb)
STDOUT.puts $stdout.equal?(STDERR)
$stdout = STDOUT
GC.start
$stdout.puts "gc ok"
