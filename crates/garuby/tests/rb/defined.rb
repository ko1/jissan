# defined?: a String naming what the expression is, or nil; it is not evaluated
x = 1
p defined?(x)
p defined?(@iv)
@iv = nil
p defined?(@iv)
p defined?($gv)
$gv = nil
p defined?($gv)
p defined?($stdout)
p defined?(String)
p defined?(NoSuchConstant)
p defined?(nil), defined?(true), defined?(false), defined?(self)
p defined?(1), defined?("s"), defined?(:sym), defined?(1..2), defined?(-> {}), defined?(__LINE__)
p defined?("#{no_such_method}")

# assignments are not done
p defined?(y = 2)
p y
p defined?(@iv2 = 1)
p @iv2
p defined?(x += 1), defined?(x ||= 1), defined?(x &&= 1), defined?(@iv += 1), defined?(Z = 1)
p x

# calls: the method is looked up; the arguments are checked but not evaluated
def m(*) = :m
p defined?(puts), defined?(m), defined?(m()), defined?(m(x)), defined?(m(no_such_method))
p defined?(no_such_method), defined?(no_such_method())
p defined?(x.succ), defined?(x.no_such), defined?(1 + 1), defined?(x.succ(no_such_method))
p defined?(m { 1 })
p defined?([1, x]), defined?([1, no_such_method]), defined?({a: x}), defined?({a: no_such_method})
p defined?(x && no_such_method), defined?(x or no_such_method)
p defined?((x)), defined?(()), defined?((no_such_method)), defined?((x; no_such_method))
p defined?(begin; x; end), defined?(begin; end)

# the receiver is evaluated (after it is found defined)
def noisy
  puts "noisy"
  1
end
p defined?(noisy.succ)
p defined?(noisy.no_such)
p defined?(no_such_method.succ)
p defined?(noisy.succ.succ)
p defined?(noisy.succ.no_such)
p defined?(noisy(no_such_method).succ)

# an exception while evaluating it: nil
def raises = raise("boom")
p defined?(raises.foo)
def raises_exception = raise(Exception, "boom")
p defined?(raises_exception.foo)
p defined?(raises)

# constants
module Outer
  Inner = 1
  class K; end
end
p defined?(Outer), defined?(Outer::Inner), defined?(Outer::K), defined?(Outer::Nope), defined?(::Outer)
p defined?(Nope::Inner), defined?(Outer::String), defined?(x::Inner)
module Outer
  p defined?(Inner), defined?(K), defined?(String)
end

# yield, super
def has_block = defined?(yield)
p has_block, has_block {}
def in_block = [1].map { defined?(yield) }
p in_block, in_block {}
class Base
  def a = defined?(super)
  def b = :b
end
class Derived < Base
  def a = [defined?(super), defined?(super(1)), defined?(super())]
  def b = [defined?(super), defined?(super { })]
  def c = defined?(super)
end
p Base.new.a, Derived.new.a, Derived.new.b, Derived.new.c

# block parameters
p [1].map { |i| defined?(i) }
p [1].map { defined?(it) }
p [1].map { defined?(_1) }

# in conditions
p(defined?(x) ? :yes : :no)
p(defined?(@nope) ? :yes : :no)
p defined?(defined?(no_such_method))

# a loop around: the value of defined? each time
r = []
[1, 2].each do |i|
  @set = 1 if i == 2
  r << defined?(@set)
end
p r

# break and return in a block go through defined? (they are not exceptions)
def f
  [1, 2].each { |i| p defined?([1].each { return i }.foo) }
  :not
end
p f
r = [1, 2].each { |i| p defined?([1].each { break i * 10 }.foo) }
p defined?([1].each { break 7 }.succ)
p r
begin
  p defined?(raise.foo)
  raise "after"
rescue => e
  p e.message
end
x = begin
  defined?(String.new.foo)
ensure
  p :ensure
end
p x
def g = defined?(@a.b.c)
p g
