def pos = caller_locations(0)
def short(a) = a&.map { _1.to_s.split("/").last }
e = RuntimeError.new("x")
p e.backtrace_locations
e.set_backtrace(pos)
p e.backtrace.map(&:class).uniq, e.backtrace_locations.map(&:class).uniq
p e.backtrace == e.backtrace_locations.map(&:to_s)
p e.backtrace.equal?(e.backtrace)
p e.backtrace_locations.equal?(e.backtrace_locations)
e.set_backtrace(["a:1"])
p e.backtrace, short(e.backtrace_locations)
e.set_backtrace(pos)
e.set_backtrace(nil)
p e.backtrace, short(e.backtrace_locations)
begin
  e.set_backtrace([1])
rescue TypeError => t
  puts t.message
end
begin
  e.set_backtrace(pos + ["s"])
rescue TypeError => t
  puts t.message
end
