def probe
  p yield
rescue StandardError => e
  p [e.class, e.message]
end
class IntObj
  def to_int
    GC.start
    2
  end
end
class StrObj
  def initialize(s) = (@s = s)
  def to_str
    GC.start
    @s
  end
end
class Bound
  def initialize(n) = (@n = n)
  def <=>(other) = @n <=> other.instance_variable_get(:@n)
  def to_s = "b#{@n}"
end
probe { [1, 2].join(StrObj.new(", ")) }
probe { (1..9).first(IntObj.new) }
probe { (1..9).last(IntObj.new) }
probe { ("ax".."bc").include?(StrObj.new("ba")) }
probe { (1..10).step(IntObj.new).to_a }
probe { (Bound.new(1)..Bound.new(4)).to_s }
probe { [2, 1].sort { :bad } }
probe { 1.upto("3") { |_| } }
probe { 5.inspect(0) }
probe { 5.inspect(2) }
probe { "banana".scan(StrObj.new("an")) }
probe { Object.new.tap { |o| def o.to_hash = {a: 1} }.then { |o| Hash[o] } }
probe { Class.new.attr_accessor("xy", "z") }
class FrozenCvar; end
probe { FrozenCvar.freeze.class_variable_set(:@@foo, 1) }
probe { a = [1]; a.map! { a.freeze; 2 }; a }
probe { (..5).max(2.5) }
