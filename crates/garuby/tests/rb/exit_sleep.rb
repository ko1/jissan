at_exit { puts "at_exit 1" }
at_exit { puts "at_exit 2"; $stdout.flush }
begin
  exit 3
rescue SystemExit => e
  p e.status, e.success?, e.message
end
begin
  exit
rescue SystemExit => e
  p e.status, e.success?
end
begin
  exit(false)
rescue SystemExit => e
  p e.status, e.success?
end
begin
  abort "bye"
rescue SystemExit => e
  p e.status, e.message
end
p SystemExit.new(2, "x").status
p SystemExit.new("m").message
p SystemExit.new.message
p sleep(0.01)
p sleep(0)
begin
  sleep(-1)
rescue ArgumentError => e
  p e.message
end
begin
  sleep("a")
rescue TypeError => e
  p e.message
end
p Object.new.respond_to?(:exit, true)
begin
  raise SystemExit
rescue SystemExit => e
  p e.status
end
exit
puts "not reached"
