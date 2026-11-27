MethodDef = Struct.new(:params, :body)
m = MethodDef.new([1, 2], "x")
p m.params, m.body
m.body = :y
p m
p m.to_a, m.members, MethodDef.members
p m == MethodDef.new([1, 2], :y), m == MethodDef.new(1, 2)
p m[0], m[:body], m["params"], m[-1]
m[1] = 5
p m[:body]
puts m.inspect, m.to_s
p MethodDef.name
p MethodDef.new(1)
begin; MethodDef.new(1, 2, 3); rescue ArgumentError => e; puts e.message; end
begin; m[2]; rescue IndexError => e; puts e.message; end
begin; m[-3]; rescue IndexError => e; puts e.message; end
begin; m[:zz]; rescue NameError => e; puts e.message; end

P = Struct.new(:x, :y)
p P.new(x: 1, y: 2)
p P.new(1, 2).map { |v| v * 2 }
p P.new(1, 2).each.to_a

K = Struct.new(:a, :b, keyword_init: true)
p K.new(a: 1, b: 2)
begin; K.new(1); rescue ArgumentError => e; puts e.message; end
begin; K.new(c: 1); rescue ArgumentError => e; puts e.message; end

class Pt < Struct.new(:x, :y)
  def sum = x + y
end
pt = Pt.new(3, 4)
p pt, pt.sum, Pt.members
begin; Struct.new(:a, :a); rescue ArgumentError => e; puts e.message; end
module Outer; Inner = Struct.new(:q); end
p Outer::Inner.new(1)
p Struct.new(:z).new(1).inspect
