module Mix; def mixed = :mixed; end
class Base; def base = :base; end
class A < Base
  include Mix
  X = 1
  @civ = 5
  @@cv = 7
  attr_accessor :v
  def cv = @@cv
  def hello = [:hello, super_m]
  def super_m = :orig
  def base = [:a, super]
  private def priv = :p
  def self.make = new
  class << self
    attr_reader :civ
  end
end
B = A.dup
p B.name, B.superclass
b = B.new
p b.hello, b.mixed, b.base
p B::X, B.civ, B.new.cv
b.v = 3
p b.v
begin; b.priv; rescue NoMethodError => e; p e.class; end
p B.make.class.equal?(B)
p B.new.is_a?(A), A.new.is_a?(B)
class B; def hello = :changed; end
p A.new.hello, B.new.hello
p B.instance_method(:hello).owner.equal?(B)
m = Mix.dup
p m.instance_methods, m.name
D = Class.new(String) { def foo = 1 }.dup
p D.new("x").foo, D.superclass
p A.clone.superclass
begin; A.singleton_class.dup; rescue TypeError => e; p e.message; end
class A; def self.initialize_copy(o) = (@copied = o); end
p A.dup.instance_variable_get(:@copied)
GC.start
p B.new.hello
def Warning.warn(m, **) = print(m.lines.map { |l| l.sub(/\A[^:]*:/, "") }.join)
B.const_set(:X, 2)
p B::X, A::X
