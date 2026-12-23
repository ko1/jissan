def show
  p yield
rescue StandardError => e
  p [e.class, e.message]
end

a = [1.0, 2, 1]
p [a.delete(1), a]
a = [1, 1.0, 2]
p [a.delete(1), a]
p a.delete("absent") { |x| x.upcase }
p [1].freeze.delete(2)
show { [1].freeze.delete(1) }

class DeleteComparison
  def initialize(name) = @name = name
  attr_reader :name
  def ==(other)
    @scratch = ["root", "me"]
    other == :match
  end
end

a = [DeleteComparison.new("first"), "keep", DeleteComparison.new("last")]
p [a.delete(:match).name, a]

a = []
element = Object.new
element.define_singleton_method(:==) { |_| a.clear; true }
a << element
p [a.delete(:match), a]

class TallyAsHash
  def initialize(value) = @value = value
  private def to_hash = @value
end

show { [1].tally([]) }
show { [1].tally(TallyAsHash.new(nil)) }
show { [].tally({}.freeze) }
h = {1 => 2}
p [[1, 2].tally(TallyAsHash.new(h)).equal?(h), h]
c = Class.new(StandardError)
p [c.new.message == c.to_s, c.new("").message]
