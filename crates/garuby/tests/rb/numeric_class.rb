p Numeric, Integer.superclass, Float.superclass, Numeric.superclass
p 1.is_a?(Numeric), 1.5.is_a?(Numeric), "a".is_a?(Numeric), Numeric === 3
class Numeric; def double; self * 2; end; end
p 3.double, 2.5.double
case 3 when Numeric then puts "num" end
