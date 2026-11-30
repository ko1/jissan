h = { a: 1, b: [2], "c" => 3 }
p h.shift, h, h.shift, h.shift, h.shift, h, h.size
d = Hash.new(5)
p d.shift
d[:x] = 1
p d.shift, d
class K
  def initialize; @a = 1; @b = [2]; end
  def more; @c = 3; self; end
end
p K.new.instance_variables, K.new.more.instance_variables, Object.new.instance_variables
class K; @civ = 1; end
p K.instance_variables
p 1.instance_variables, nil.instance_variables
o = Object.new
o.instance_variable_set(:@z, 1)
o.instance_variable_set(:@y, 2)
p o.instance_variables
p o.instance_variable_defined?(:@z), o.instance_variable_defined?("@q"), o.instance_variable_defined?(:@y)
class H; def hash = ($c += 1; 1); def eql?(o) = equal?(o); end
$c = 0
g = { H.new => 1 }
c = $c
p g.shift.size, $c - c
