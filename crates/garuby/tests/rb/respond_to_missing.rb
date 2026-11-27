# respond_to? asks respond_to_missing? for a method it does not find (or that is not public).
class Ghost
  def respond_to_missing?(name, include_all)
    puts "respond_to_missing?(#{name.inspect}, #{include_all})"
    name.to_s.start_with?("ghost_") || super
  end

  def real = 1

  private def hidden = 2
end
g = Ghost.new
p g.respond_to?(:ghost_a)
p g.respond_to?(:other)
p g.respond_to?(:real)
p g.respond_to?(:hidden)
p g.respond_to?(:hidden, true)
p g.respond_to?("ghost_b", true)
p Object.new.respond_to?(:nope)
p Object.new.respond_to?(:respond_to_missing?)
p Object.new.respond_to?(:respond_to_missing?, true)

class Nilly
  def respond_to_missing?(name, _) = nil
end
p Nilly.new.respond_to?(:x)

# A pattern asks respond_to?(:deconstruct) too.
class Dec
  def respond_to_missing?(name, _)
    puts "asked #{name.inspect}"
    false
  end
end
case Dec.new
in [a, b] then p [a, b]
in _ then p :no
end
