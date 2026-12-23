module CloneMix
  def answer = "mix"
end

class CloneClass
  def self.dup = :intercepted
  def self.initialize_clone(original)
    @copied = original
  end
  def self.copied = @copied
end

copy = CloneClass.clone
p [copy.copied.equal?(CloneClass), copy.dup]

def clone_only
  original = Object.new
  captured = ["captured"]
  original.define_singleton_method(:capture) { captured }
  meta = original.singleton_class
  def meta.marker = :meta
  original.clone
end

copy = clone_only
GC.start
p [copy.capture, copy.singleton_class.marker]

[Object.new, +"s", ["a"], {a: "b"}].each do |x|
  x.extend(CloneMix)
  def x.answer = super + ":method"
  def x.private_value = "private"
  def x.initialize_clone(original, freeze: nil)
    @info = [original.answer, freeze]
  end
  x.singleton_class.send(:private, :private_value)
  x.singleton_class.const_set(:DATA, ["constant"])
  x.freeze
  c = x.clone(freeze: false)
  p [c.class, c.answer, c.method(:answer).owner == c.singleton_class]
  p [c.frozen?, c.respond_to?(:private_value), c.send(:private_value)]
  p c.instance_variable_get(:@info)
  p c.singleton_class.const_get(:DATA)
  def c.answer = "changed"
  p [x.answer, c.answer, x.dup.respond_to?(:answer)]
end
