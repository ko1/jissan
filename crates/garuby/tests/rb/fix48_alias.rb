class Zq
  def a = 1
  x = "k"
  alias :"b#{1}" a
  alias :"#{x}x" :"b1"
  alias c :"#{x}x"
  def m
    alias :"in#{1}" a
  end
end
p Zq.new.b1, Zq.new.kx, Zq.new.c
Zq.new.m
p Zq.new.in1
p Zq.instance_method(:b1).name, Zq.instance_method(:b1).original_name
begin
  class Zq; alias :"n#{1}" nonexist; end
rescue NameError => e
  p e.message, e.name
end
o = Object.new
class << o; def z = 5; alias :"zz#{1}" z; end
p o.zz1
