# Interpolated Symbols: :"a#{x}", %I[], and keys of Hash literals.

x = 1
p :"a#{x}", :"#{x}#{x}", :"plain", :"a b#{x}"
p :"a#{x}".equal?(:a1), :"a#{x}" == :a1
p :"#{:sym}", :"#{nil}", :"#{[1, 2]}"
p %I[a#{x} b c#{x + 1}]
h = { "k#{x}": 1, "j": 2 }
p h, h[:k1]
p :"a#{x}".to_s, :"x#{x}".class
class Q
  def to_s = "q"
end
p :"#{Q.new}!"
def m(k1: 0) = k1
p m("k#{x}": 5)
