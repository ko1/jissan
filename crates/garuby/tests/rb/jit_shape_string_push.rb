# `<<` to a String between two uses of instance variables: the usual case changes no shape, so the
# second use has no test of its own; a `<<` of the program's that changes the shape must be seen.
class Log
  def initialize = (@n = 1; @buf = +""; @m = 2)
  attr_reader :buf
  def add(s, x)
    a = @n + @m
    s << x
    b = @n + @m
    @n += 1
    @buf << x
    @m = b - a + 2
    @n * 1000 + @m
  end
  def grow(x) = (@n; @buf << x << @buf; @m)
end
def run(o, s, x, k)
  r = nil
  k.times { r = o.add(s, x) }
  r
end
o = Log.new
s = +""
p run(o, s, "xy", 200), s.size, o.buf.size
g = Log.new
12.times { g.grow("a") }
p g.buf.size, g.buf == "a" * g.buf.size

# receivers of other kinds at the same site
p run(Log.new, [], "q", 100), (o.add(Class.new(String).new("sub"), "z"))
p((o.add("frozen".freeze, "z") rescue $!.class), o.add(+"", "z"))
iv = +"iv"
iv.instance_variable_set(:@a, 1)
100.times { o.add(iv, "k") }
p iv.size, iv.instance_variable_get(:@a)

# a `<<` that adds a variable to the object in use, freezes it, or removes one
class Adds < String
  def initialize(o) = (super(""); @o = o)
  def <<(x) = (@o.instance_variable_set(:"@v#{size}", x); super)
end
o = Log.new
p run(o, Adds.new(o), "p", 30), o.instance_variables.size
class Removes < Adds
  def <<(x) = (@o.remove_instance_variable(:@m) if @o.instance_variable_defined?(:@m) && size.zero?; self)
end
p((run(Log.new.tap { |l| o = l }, Removes.new(o), "p", 1) rescue $!.class))
o = Log.new
p run(o, +"", "p", 50)
class String
  alias old_push <<
  def <<(x) = ($target&.freeze; old_push(x))
end
$target = nil
p run(o, +"", "p", 50)
$target = o
p((run(o, +"", "p", 1) rescue $!.class), o.frozen?)
