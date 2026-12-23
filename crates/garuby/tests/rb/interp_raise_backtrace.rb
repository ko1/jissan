def check(exception, trace)
  raise exception, "m", trace
rescue => e
  p [e.class, e.message, e.backtrace&.map { |line| line.split("/").last }]
end

check(TypeError, ["bt:1", "other:2"])
check(TypeError, "bt:1")
check(TypeError, [])
check(TypeError.new("original"), ["bt:1"])

begin
  raise TypeError, "m", nil
rescue TypeError => e
  p e.backtrace.first.split(":").first.end_with?("interp_raise_backtrace.rb")
end

begin
  raise TypeError, "m", [1]
rescue TypeError => e
  puts e.message
end

class TraceError < RuntimeError
  def set_backtrace(bt)
    super(bt.map { |line| line.dup })
  end
end
check(TraceError, ["custom:3"])

cause = RuntimeError.new("original cause")
begin
  raise TypeError, "m", caller_locations(0, 1), cause: cause
rescue TypeError => e
  p [e.cause.equal?(cause), e.backtrace_locations.first.path.end_with?("interp_raise_backtrace.rb")]
end
