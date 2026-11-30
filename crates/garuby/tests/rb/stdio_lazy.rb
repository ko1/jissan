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
p $stdout.equal?(STDERR)
$stdout = STDOUT
GC.start
$stdout.puts "gc ok"
