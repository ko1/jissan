# A signal's handler (63: interrupt stress sends it) that makes a Fiber and leaves it: signals wait in that Fiber too, or
# at every check a handler would start in the handler before, until there is no stack for another Fiber.
class V
  def initialize(n) = @n = n
  def each
    yield @n
    yield "b"
  end
end
trap(63) do
  Fiber.new { V.new(1).each { |z| Fiber.yield z } }.resume
  begin
    raise "x"
  rescue
  end
end
i = 0
begin
  i += 1 while i < 1500
rescue FiberError => e
  puts e.message
end
p i
