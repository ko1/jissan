a = [1, [2], 3]
b = Array.new(a)
p b, b.equal?(a), b[1].equal?(a[1])
p Array.new(2) { |i| i * 2 }, Array.new(2, :x), Array.new, Array.new(0)
class MyArr < Array; end
m = MyArr.new([1, 2])
p m, m.class
p Array.new([1, 2]) { |x| x }
p (begin; Array.new(-1); rescue ArgumentError => e; e.message; end)
p (begin; Array.new("x"); rescue TypeError => e; e.message; end)
class TI; def to_int; 2; end; end
p Array.new(TI.new, 0)
p Array(nil), Array([1]), Array(1), Array("a\nb"), Array({ a: 1 }), Array(1..3), Array(:s)
class TA; def to_ary; [7, 8]; end; end
class TB; def to_a; [9]; end; end
p Array(TA.new), Array(TB.new)
x = [1]
p Array(x).equal?(x)
class TC; def to_ary; 5; end; end
p (begin; Array(TC.new); rescue TypeError => e; e.message; end)
p Array.new(TA.new)
