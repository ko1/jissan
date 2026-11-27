# method_missing: called when a call finds no method it may call (and the default's errors).
def try
  yield
rescue NoMethodError, NameError, ArgumentError => e
  puts "#{e.class}: #{e.message}"
end

class Ghost
  def method_missing(name, *args, &blk)
    if name.to_s.start_with?("g_")
      [name, args, blk ? blk.call : nil]
    else
      super
    end
  end

  def respond_to_missing?(name, priv = false) = name.to_s.start_with?("g_") || super

  private def secret = :secret
  protected def prot = :prot
end

g = Ghost.new
p g.g_one
p g.g_two(1, 2) { :blk }
p g.respond_to?(:g_x), g.respond_to?(:nope)
try { g.nope }
try { g.secret }
try { g.prot }
try { 1.method_missing(:foo) }
try { nope_vcall }
try { nope_fcall() }
try { self.nope_self }
try { nil.nope(1) }

# without respond_to_missing?, respond_to? does not see what method_missing answers
class Rec
  def method_missing(name, *args, **kw)
    [name, args, kw]
  end
end
r = Rec.new
p r.respond_to?(:foo)
p r.foo(1, a: 2)
p r.send(:bar, 3)
p r.__send__(:bar, k: 1)
p r.public_send(:baz, 4)
p r + 1
p r[1, 2]
p r.foo(*[1, 2])
p r.foo(*[], **{})
p [r].map(&:quux)

# super with no superclass method; and private ones called with a receiver
class Base
  def hello = :base_hello
end
class Sub < Base
  def method_missing(name, *args, &blk)
    [:mm, name, args, blk&.call]
  end
  def hello = super
  def nothing(x) = super(x, 2)
  def zsuper(a, b) = super
  def with_block = super { :b }
end
p Sub.new.hello
p Sub.new.nothing(1)
p Sub.new.zsuper(3, 4)
p Sub.new.with_block

class Priv
  def method_missing(name, *args) = [:priv_mm, name, args]
  private def priv = 1
  protected def prot = 2
  private def -(o) = 3
  def call_self = [priv, prot, self - 1]
end
p Priv.new.priv
p Priv.new.prot
p Priv.new - 1
p Priv.new.send(:priv)
p Priv.new.public_send(:priv)
p Priv.new.call_self

# a bare name and a call with arguments in a method
class Vc
  def method_missing(name, *args) = [:vc, name, args]
  def run = [undefined_thing, undefined_call(1)]
end
p Vc.new.run

# the default, reached by super, words the error by the call
class Q
  def method_missing(name, *args)
    super
  end
  def run = zzz
  def priv_call = self.class.new.hidden
  private def hidden = 1
  def sup = super
end
try { Q.new.foo }
try { Q.new.send(:bar) }
try { Q.new.run }
try { Q.new.priv_call }
try { Q.new.sup }

# a singleton method_missing
class Klass
  def self.method_missing(name, *args) = name == :made ? [:made, args] : super
end
p Klass.made(1)
try { Klass.other }

# delegation, with blocks; and method_missing defined after a call missed
class Del
  def initialize(t) = @t = t
  def method_missing(name, *args, &blk) = @t.send(name, *args, &blk)
end
d = Del.new([3, 1, 2])
p d.sort
p d.map { |x| x * 2 }
p d.size

class Late; end
def late_call(o) = o.later
try { late_call(Late.new) }
class Late
  def method_missing(name) = [:late, name]
end
p late_call(Late.new)

# many calls: the Array of *args and the block survive collections
acc = []
200.times do |i|
  acc << r.send(:x, i, [i] * 3, "s#{i}")[1][2]
  acc << g.g_loop(i) { "b#{i}" }[2]
end
p acc.size, acc.first(4), acc.last
