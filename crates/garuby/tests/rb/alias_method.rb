# Module#alias_method
class G
  def o = :o
  p alias_method(:o2, :o)
  p alias_method("o3", "o")
end
p G.new.o2, G.new.o3
class G
  def o = :changed
end
p G.new.o, G.new.o2

module Greet
  alias_method :hi, :to_s
  def hello = :hello
  alias_method :hey, :hello
end
class UsesGreet
  include Greet
  def to_s = "uses"
end
p UsesGreet.new.hey

class Integer
  alias_method :plus, :+
end
p 3.plus(4)

begin
  G.alias_method(:zz, :nope)
rescue NameError => e
  p e.message
end
begin
  Greet.alias_method(:zz, :nope)
rescue NameError => e
  p e.message
end
