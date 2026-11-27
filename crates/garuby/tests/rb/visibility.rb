# private / public / protected, private_class_method, module_function
def try
  yield
rescue NoMethodError, NameError => e
  "#{e.class}: #{e.message}"
end

class D
  private

  def a = :a

  public

  def b = a
  def c = self.a
  protected def pr = :pr
  def cmp(o) = o.pr
  def w=(v)
    @w = v
  end
  private :w=
  def setw
    self.w = 3
    @w
  end
  def da = defined?(self.a)
  def dpr(o) = defined?(o.pr)
  def fa = defined?(a)
end
d = D.new
p d.b, d.c, d.cmp(D.new), d.setw
p try { d.a }
p try { d.pr }
p(try { d.w = 1 })
p defined?(d.a), defined?(d.b), defined?(d.pr)
p d.da, d.dpr(d), d.fa
p d.respond_to?(:a), d.respond_to?(:a, true), d.respond_to?(:b)
p D.method_defined?(:a), D.method_defined?(:pr), D.method_defined?(:b)
p try { d.public_send(:a) }, try { d.public_send(:pr) }, d.public_send(:b), d.send(:a)

# The values of private and the others.
class Q
  p private
  def x = 1
  def y = 2
  p private(:x)
  p private(:x, :y)
  p private([:x, :y])
  p public
  p protected(:y)
end
p try { Q.new.x }, try { Q.new.y }
p try { Q.private(:x) }
p try { class Q; private :nope; end }

# Top-level methods are private; initialize is.
def top = :top
p try { 1.top }, top
p try { D.new.initialize }
p try { 1.puts }
class Init
  public
  def initialize = (@v = 1)
end
p try { Init.new.initialize }

# The default visibility is the class body's, from where it is set on.
class Z
  private
  class Inner
    def i = 1
  end
  def after = 2
  [1].each { def inblock = 3 }
  def self.sm = 4
  class << self
    def sm2 = 5
  end
  attr_reader :r
end
p Z::Inner.new.i, try { Z.new.after }, try { Z.new.inblock }, Z.sm, Z.sm2, try { Z.new.r }
class Z
  def reopened = 6
end
p Z.new.reopened

# An inherited method made private in a subclass.
class P1; def pp1 = 1; end
class P2 < P1; private :pp1; end
p try { P2.new.pp1 }, P1.new.pp1
class P1; def pp1 = :redef; end
p try { P2.new.pp1 }, P2.new.send(:pp1)
class P3 < P1; private def pp1 = super; end
p try { P3.new.pp1 }, P3.new.send(:pp1)
class P4 < P2; public :pp1; end
p P4.new.pp1

# protected: from an instance of the class.
class Prot
  def initialize(v) = @v = v
  protected def v = @v
  def eq(o) = v == o.v
end
class SubProt < Prot; def peek(o) = o.v; end
p Prot.new(1).eq(Prot.new(1)), try { Prot.new(1).v }, SubProt.new(1).peek(Prot.new(7))

# self.x op= v and self[i] op= v may call private methods.
class Opw
  def run
    self.c += 1
    self.c ||= 5
    self[0] += 1
    [self.c, @set]
  end

  private

  attr_accessor :c
  def [](i) = 10
  def []=(i, v)
    @set = v
  end
  def initialize = (@c = 0)
end
p Opw.new.run
p(try { Opw.new.c += 1 })

# private_class_method
class F
  def self.k = :k
  p private_class_method(:k)
  def self.k2 = k
end
p try { F.k }, F.k2
class F; public_class_method :k; end
p F.k
class G2
  private_class_method :new
  def self.make = new
end
p try { G2.new }, G2.make.class

# module_function
module MF
  module_function

  def f = :f

  public

  def g = :g
end
p MF.f, try { MF.g }
module MF2
  def h = :h
  p module_function(:h)
end
p MF2.h
class UsesMF
  include MF2
  def call_h = h
end
p UsesMF.new.call_h, try { UsesMF.new.h }

# alias keeps the visibility.
class Al
  private def pv = 1
  alias_method :pv2, :pv
  alias pv3 pv
end
p try { Al.new.pv2 }, try { Al.new.pv3 }
