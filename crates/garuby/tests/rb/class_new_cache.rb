# Class#new after its caches (the instance kind per class, `initialize` found through the send
# cache) are warm: each case makes instances a few times, changes something, then makes more.

def try
  r = yield
  puts r.inspect
rescue Exception => e
  puts "#{e.class}: #{e.message}"
end

def warm(c, *args)
  3.times { c.new(*args) }
  c.new(*args)
end

class Pt
  def initialize(x, y)
    @x = x
    @y = y
  end
  def to_s = "Pt(#{@x}, #{@y})"
end
puts warm(Pt, 1, 2)

# reopen: initialize redefined
class Pt
  def initialize(x, y)
    @x = x * 10
    @y = y * 10
  end
end
puts warm(Pt, 1, 2)

# reopen with another superclass
class Base0; end
class Sub0 < Base0; end
warm(Sub0)
try { eval("class Sub0 < String; end") }
try { Sub0.new.class }

# initialize defined later, then removed, then undef
class Late; end
try { warm(Late).instance_variables }
class Late
  def initialize = @a = 1
end
try { warm(Late).instance_variables }
class Late
  remove_method :initialize
end
try { warm(Late).instance_variables }
class Late
  def initialize = @b = 2
end
try { warm(Late).instance_variables }
class Late
  undef_method :initialize
end
try { Late.new }
try { Late.new }

# initialize from a superclass, then overridden in the subclass
class Par
  def initialize = @who = :par
end
class Chi < Par; end
try { warm(Chi).instance_variable_get(:@who) }
class Chi
  def initialize
    super
    @who2 = :chi
  end
end
try { warm(Chi).instance_variables }

# visibility of initialize
class Vis
  def initialize(v = 0) = @v = v
end
try { warm(Vis, 1).instance_variable_get(:@v) }
class Vis
  public :initialize
end
try { warm(Vis, 2).instance_variable_get(:@v) }
try { Vis.new.initialize(5) }
class Vis
  protected :initialize
end
try { warm(Vis, 3).instance_variable_get(:@v) }
class Vis
  private :initialize
end
try { warm(Vis, 4).instance_variable_get(:@v) }
try { Vis.new.initialize(5) }

# method_missing does not take initialize (BasicObject#initialize is there)
class MM
  def method_missing(n, *a) = (puts "mm #{n}"; super)
  def respond_to_missing?(*) = true
end
try { warm(MM).class }
class MM2 < BasicObject
  def initialize(a) = @a = a
end
try { warm(MM2, 1).__id__.class }

# allocate redefined: Class#new does not call it (CRuby calls the allocator)
class Al
  def self.allocate
    puts "my allocate"
    super
  end
  def initialize = @al = 1
end
try { warm(Al).instance_variables }
try { Al.allocate.instance_variables }
class Class
  alias __orig_allocate allocate
  def allocate
    puts "Class#allocate"
    __orig_allocate
  end
end
try { warm(Al).class }
class Class
  alias allocate __orig_allocate
end

# new redefined, on the class, then removed
class Nw
  def initialize(a = nil) = @a = a
end
warm(Nw, 1)
class Nw
  def self.new(*a)
    puts "my new #{a.inspect}"
    super
  end
end
try { Nw.new(7).instance_variable_get(:@a) }
class << Nw
  remove_method :new
end
try { warm(Nw, 8).instance_variable_get(:@a) }

# initialize from a module, included then prepended
module InitM
  def initialize(*a)
    @m = :m
    super()
  end
end
class Inc
  def initialize = @i = :inc
end
try { warm(Inc).instance_variables }
class Inc
  prepend InitM
end
try { warm(Inc).instance_variables }
class Inc2; end
try { warm(Inc2).instance_variables }
class Inc2
  include InitM
end
try { warm(Inc2).instance_variables }

# singleton classes
o = Object.new
try { o.singleton_class.new }
try { o.singleton_class.allocate }
class << o
  def initialize = @s = 1
end
try { o.send(:initialize); o.instance_variables }
class Sng
  def initialize = @n = :plain
end
class << Sng
  def new(*)
    puts "singleton new"
    super
  end
end
try { warm(Sng).instance_variable_get(:@n) }
s = Pt.new(1, 2)
try { s.singleton_class.new(1, 2) }

# subclasses of the builtins
class MyStr < String
  def initialize(s = "") = super(s + "!")
end
try { warm(MyStr, "a") }
try { warm(MyStr, "b").class }
class MyArr < Array; end
try { warm(MyArr, 2, 0) }
try { warm(MyArr).class }
class MyArr
  def initialize(*) = super(1, :x)
end
try { warm(MyArr, 2, 0) }
class MyHash < Hash; end
try { h = warm(MyHash, 5); [h.class, h[:nope]] }
class MyErr < StandardError
  def initialize(m = "default") = super("my: #{m}")
end
try { warm(MyErr).message }
try { raise MyErr, "x" }
try { warm(Class.new(MyErr)).message }

# anonymous classes from Class.new(Super)
anon = Class.new(Pt)
try { warm(anon, 3, 4).to_s }
anon2 = Class.new(String) { def initialize(s) = super(s * 2) }
try { warm(anon2, "ab") }
anon3 = Class.new(Array)
try { warm(anon3, 2) }
anon.class_eval { def initialize(*) = @x = :anon }
try { warm(anon, 3, 4).to_s }

# a copy of a class (dup) makes instances like the original's
SDup = String.dup
try { warm(SDup, "dup").upcase }
ADup = Array.dup
try { warm(ADup, 2, 1) }

# Integer etc. have no new
try { Integer.new }
try { Symbol.new }
begin
  Class.new(Integer).new
rescue NoMethodError => e
  puts e.message.sub(/0x\h+/, "0x")
end

# Struct
St = Struct.new(:a, :b)
try { warm(St, 1, 2) }
St.class_eval { def initialize(*) = super(9, 9) }
try { warm(St, 1, 2) }
St2 = Struct.new(:a, keyword_init: true)
try { warm(St2, a: 1) }

# keywords and blocks pass through to initialize
class Kw
  def initialize(a, b: 2, &blk) = @v = [a, b, blk&.call]
  attr_reader :v
end
try { warm(Kw, 1, b: 3) { :blk }.v }
try { warm(Kw, 1).v }

# initialize returns are ignored, an exception in it propagates
class Rz
  def initialize(n) = (raise ArgumentError, "bad #{n}" if n > 2)
end
try { 3.times.map { |i| Rz.new(i).class } }
try { Rz.new(3) }

# a loop that changes the class in the middle
class Loop
  def initialize = @k = 1
end
r = []
6.times do |i|
  if i == 3
    Loop.class_eval { def initialize = @k = 2 }
  end
  r << Loop.new.instance_variable_get(:@k)
end
p r
