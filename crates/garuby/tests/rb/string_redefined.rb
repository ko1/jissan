# String's operators and the hooks of `dup` redefined while the code that uses them runs
# (the ops' String cases and `Kernel#dup` without its hooks must see it).
def plus(a, b) = a + b
def ltlt(a, b) = a << b
def eq(a, b) = [a == b, a != b]
def size(a) = [a.size, a.length]
def copy(a) = a.dup
def interp(a) = "[#{a}]"
def all(s = "ab", o = "c")
  [plus(s, o), ltlt(+"xy", o), eq(s, o), eq(s, +"ab"), size(s), copy(s), interp(s), interp(12), interp(:y)]
end
def err
  yield
rescue => e
  "#{e.class}: #{e.message}"
end
def twice(what)
  r = nil
  40.times { r = all }
  puts "#{what}: #{r.inspect}"
end
twice "builtin"

# the methods of a subclass and of one object, with String's own as they are
class Own < String
  def +(o) = "own+#{o}"
  def <<(o) = "own<<#{o}"
  def ==(o) = :own
  def dup = "own dup"
end
ONE = +"one"
def ONE.+(o) = "one+#{o}"
def ONE.<<(o) = "one<<#{o}"
def ONE.==(o) = :one
r = nil
40.times { r = [Own.new("x"), ONE, +"s"].map { |s| [plus(s, "a"), ltlt(s, "b"), eq(s, "c"), copy(s), interp(s)] } }
p r, ONE, plus("a", Own.new("x")), eq("x", Own.new("x")), ltlt(+"a", ONE)

# The hooks: a String of the class itself without instance variables has none called.
class Sub < String; end
class Iv
  attr_accessor :v
end
IVS = +"iv"
IVS.instance_variable_set(:@a, 1)
PLAIN = Iv.new.tap { |x| x.v = [1] }
def copies = [copy("ab"), copy(Sub.new("sub")), copy(IVS), copy([1]), copy({ 1 => 2 }), copy(PLAIN).v]
def hooks(what)
  r = nil
  40.times { $copied = []; r = copies }
  puts "#{what}: #{r.inspect} #{$copied.inspect}"
end
hooks "builtin hooks"
module Copy
  def initialize_copy(o) = ($copied << [:copy, o.class]; super)
end
module Dup
  def initialize_dup(o) = ($copied << [:dup, o.class]; super)
end
# (Kernel#dup itself does call them)
KDUP = Kernel.instance_method(:dup)
def kdup = ($copied = []; [KDUP.bind_call("ab"), $copied])
class Object
  def initialize_copy(o) = ($copied << [:object, o.class]; super)
end
hooks "Object#initialize_copy (String has its own)"
class Object
  remove_method :initialize_copy
end
class String
  prepend Copy
end
class Iv
  prepend Copy
end
hooks "initialize_copy"
p kdup
class Sup < String
  def dup = super
end
$copied = []
p copy(Sup.new("s")), $copied
module Copy
  remove_method :initialize_copy
end
hooks "initialize_copy removed"
class String
  prepend Dup
end
class Iv
  prepend Dup
end
hooks "initialize_dup"
module Dup
  remove_method :initialize_dup
end
hooks "initialize_dup removed"

class String
  alias old_plus +
  def +(o) = "plus(#{self},#{o})"
end
twice "+"
class String
  alias + old_plus
end
twice "+ again"

class String
  alias old_ltlt <<
  def <<(o) = old_ltlt("!").old_ltlt(o)
end
twice "<<"
class String
  alias << old_ltlt
end
twice "<< again"

class String
  alias old_eq ==
  def ==(o) = !old_eq(o)
end
r = nil
40.times { r = eq("a", "a") + eq("a", "b") }
puts "==: #{r.inspect}"
class String
  alias == old_eq
end
p eq("a", "a"), eq("a", "b")

class String
  alias old_size size
  def size = 1000 + old_size
end
twice "size"
class String
  alias size old_size
end

class Integer
  alias old_to_s to_s
  def to_s(*a) = "int" + old_to_s(*a)
end
twice "Integer#to_s"
class Integer
  alias to_s old_to_s
end
class String
  alias old_to_s to_s
  def to_s = "never asked by an interpolation"
end
twice "String#to_s"
class String
  alias to_s old_to_s
end
twice "again"

module Loud
  def +(o) = [:loud, super]
  def <<(o) = super(o * 2)
end
class String
  prepend Loud
end
twice "prepended"

# on one object only
class String
  private :succ
end
o = +"one"
def o.+(x) = "single"
def o.<<(x) = :shifted
def o.==(x) = :same
p plus(o, "x"), ltlt(o, "x"), eq(o, "x"), copy(o), interp(o)
p plus("x", o), eq("one", o), ltlt(+"x", o)

class String
  private :+
  private :<<
end
p err { plus("a", "b") }, err { ltlt(+"a", "b") }, "a".send(:+, "b")
class String
  public :+
  public :<<
end
class String
  undef_method :+
  def method_missing(m, *a) = [m, a]
end
p plus("a", "b")
