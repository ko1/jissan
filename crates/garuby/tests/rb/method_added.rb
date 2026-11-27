# method_added / singleton_method_added: when CRuby calls them.
class Base
  def foo = 1
end
class C < Base
  def self.method_added(m) = puts("added #{m} to #{self}")
  def self.singleton_method_added(m) = puts("singleton added #{m} to #{self}")
  def a; end
  define_method(:b) { }
  attr_accessor :c
  attr_reader :d, :e
  attr_writer :f
  alias g a
  alias_method :h, :a
  private def i; end
  private :foo
  public
  def self.k; end
  class << self
    def l; end
    attr_reader :m
  end
  define_singleton_method(:n) { }
end
def C.o; end
class D < C
  def p0; end
end
C.class_eval { def q; end }

module M
  def self.method_added(m) = puts("M added #{m}")
  def self.singleton_method_added(m) = puts("M singleton added #{m}")
  def r; end
  module_function
  def s; end
end
module M
  def t; end
  module_function :t
end

obj = Object.new
def obj.singleton_method_added(m) = puts("obj singleton added #{m}")
def obj.u; end
class << obj
  def v; end
end
obj.define_singleton_method(:w) { }
obj.instance_eval { def x; end }

class E
  def self.method_added(m)
    puts "E added #{m}"
    raise "stop" if m == :bad
  end
end
begin
  class E; def bad; end; end
rescue => e
  p e.message, E.method_defined?(:bad)
end

# The top level defines in Object.
class Object
  def self.method_added(m) = (puts "Object added #{m}" if m == :top)
end
def top; end
class << Object
  remove_method :method_added
end
def top2; end
p :done
