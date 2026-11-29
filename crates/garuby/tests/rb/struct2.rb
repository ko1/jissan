# Struct: class body block, Struct.new("Name"), subclass form, [] / []=, values_at, hash/eql?, deconstruct(_keys), to_h block
S = Struct.new(:a, :b) do
  def sum = a + b
end
p S.new(1, 2).sum
Struct.new("Animal", :name)
p Struct::Animal.new("dog")
class SS < Struct; end
K = SS.new(:x)
p K.new(5), K.members
p S[3, 4]
s = S.new(10, 20)
p s[0], s[-1], s[:a], s["b"]
s[:a] = 7; s[1] = 8
p s
def t; yield; rescue => e; p [e.class, e.message]; end
t { s[2] }
t { s[-3] }
t { s[:zz] }
t { s[Object.new] }
p s.values_at(0, 1, -1)
t { s.values_at(5) }
p({ S.new(1, 2) => :x }[S.new(1, 2)])
p [S.new(1, 2), S.new(1, 2), S.new(2, 3)].uniq
p S.new(1, 2).eql?(S.new(1, 2)), S.new(1, 2).eql?(S.new(1, 2.0)), S.new(1, 2) == S.new(1, 2.0)
case S.new(1, 2)
in [a, b] then p [a, b]
end
case S.new(1, 2)
in { a:, b: } then p [a, b]
end
p s.deconstruct_keys([:a]), s.deconstruct_keys(nil), s.deconstruct_keys([:a, :zz]), s.deconstruct_keys(["a"])
class P2; def initialize(k, v) = (@k = k; @v = v); def to_ary = [@k, @v]; end
p s.to_h { |k, v| P2.new(k.to_s, v * 2) }
t { s.to_h { |k, v| 1 } }
t { s.to_h { |k, v| [1] } }
D = Data.define(:x, :y)
p D.new(1, 2).to_h { |k, v| P2.new(k, v + 1) }
r = S.new(1, nil); r.b = r
p r
KI = Struct.new(:a, keyword_init: true)
p KI, KI.keyword_init?
t { Struct.new(:a, b: 1) }
t { Struct.new(:a, :a) }
t { Struct.new(1) }
KJ = Struct.new(:a, :b, keyword_init: true)
p KJ.new({ a: 1, b: 2 })
t { KJ.new(1, b: 2) }
t { KJ.new(1) }
t { KJ.new(c: 1) }
