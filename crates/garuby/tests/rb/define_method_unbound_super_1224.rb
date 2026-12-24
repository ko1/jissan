# A method that define_method takes from a module's UnboundMethod: its super goes on from the new class.
#   actual (garuby 8554ab9): NoMethodError (super: no superclass method 'greet')   expected: [:m, :P]
module M
  def greet(*a) = [:m, super]
  def to_s = "m" + super[0, 2]
end
class P
  def greet(*a) = [:P, a]
end
class Q < P
  define_method(:greet, M.instance_method(:greet))
  define_method(:to_s, M.instance_method(:to_s))
end
class R < Q
  def greet(*a) = [:r, super]
end
p Q.new.greet(1), R.new.greet(2), Q.new.to_s
p Q.instance_method(:greet).owner, Q.instance_method(:greet).name
def f(q) = q.greet(3)
q = Q.new
p 1000.times.map { f(q) }.uniq
# an anonymous class in the messages:  actual: for class ''   expected: for class '#<Class:0x...>'
c = Class.new
[-> { c.instance_method(:zork) }, -> { c.new.method(:zork) }, -> { c.send(:undef_method, :zork) }, -> { c.send(:remove_method, :zork) }, -> { c.send(:alias_method, :a, :zork) }].each do |x|
  x.call
rescue NameError => e
  puts e.message.gsub(/0x\h+/, "0x")
end
