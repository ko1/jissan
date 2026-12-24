# Fiber: storage, keyword arguments of the first resume, `initialize` of a subclass.
$VERBOSE = nil
Fiber[:a] = 1
h = {b: 2}
f = Fiber.new(storage: h) { Fiber[:b] = 3; [h, Fiber[:b], Fiber[:a]] }
p f.resume, Fiber[:b]
g = Fiber.new { Fiber.yield Fiber[:a]; Fiber[:a] }
p g.resume
Fiber[:a] = 2
p g.resume, Fiber.new { Fiber.new { Fiber[:a] = 9; Fiber[:a] }.resume + Fiber[:a] }.resume
"xyz" =~ /y/
Fiber.new { "abc" =~ /b/ }.resume
p $~[0]
p Fiber.new { |k: 0| k }.resume(k: 3), Fiber.new { |a, k: 0| [a, k] }.resume(1, k: 3), Fiber.new { |x| x }.resume({k: 1})
class FF < Fiber
  attr_reader :a
  def initialize(a, &b)
    @a = a
    super(&b)
  end
end
x = FF.new(3) { |y| [y, Fiber[:a]] }
p x.a, x.resume(4), x.class
class FG < Fiber; def initialize = nil; end
begin
  FG.new.resume
rescue FiberError => e
  p e.message
end
begin
  Fiber.new { raise "in it" }.resume
rescue => e
  p e.backtrace.size
end
p [3].to_enum(:each_slice, 1).inspect, "a\nb\n".to_enum(:each_line, chomp: true).to_a
