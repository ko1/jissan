# Exception#backtrace: nil until raised, then the frames where it was raised.
def short(l) = l.split("exception_backtrace.rb:", 2).last
def inner = raise(ArgumentError, "bad")
def outer = [1].each { inner }

p RuntimeError.new("x").backtrace
begin
  outer
rescue => e
  p e.backtrace.map { |l| short(l) }
  p e.backtrace.class, e.backtrace.size
end

class Thing
  def go = 1 / 0
  def self.make = new.go
end
begin
  Thing.make
rescue ZeroDivisionError => e
  p e.backtrace.map { |l| short(l) }
end

# raised again elsewhere: keeps where it was first raised
saved = begin; inner; rescue => e; e; end
def again(e) = raise(e)
begin
  again(saved)
rescue => e
  p short(e.backtrace.first), e.equal?(saved)
end

# built-in raises from a block in a method made by define_method
class Thing
  define_method(:dm) { |h| h.fetch(:nope) }
end
begin
  Thing.new.dm({})
rescue KeyError => e
  p e.backtrace.map { |l| short(l) }
end

x = begin; raise "s"; rescue => e; e; end
100.times { "g" * 100 }
p x.backtrace.map { |l| short(l) }
