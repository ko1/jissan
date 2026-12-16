def t; yield; rescue => e; [e.class, e.message]; end
a = [1, 2, 3]
p a.fetch_values(0, 2), a.fetch_values(0, 44) { |i| "missing:#{i}" }, t { a.fetch_values(0, 44) }
class N < Numeric
  def initialize(v) = @v = v
  def <(o) = @v < o
  def -@ = N.new(-@v)
  def to_s = "N(#{@v})"
end
p N.new(-5).abs.to_s, N.new(5).magnitude.to_s
p [1, 2, 3].fill { |i| i * i }, [1, 2, 3].fill(1) { |i| i + 10 }, [1, 2, 3].fill(1, 1) { |i| 0 }, [1, 2].fill(1..3) { |i| i }
p t { [1].fill(1, 2, 3) { 0 } }, t { [1].fill }, t { [1].fill(1, 2, 3, 4) }
h = Hash.new(99)
h[:a] = 1; h[:b] = nil
c = h.compact
p c, c[:zz]
hp = Hash.new { |_, k| "dp-#{k}" }
hp[:x] = nil
p hp.compact[:z], hp.reject { true }[:z]
h2 = {a: 1, b: 2}
p h2.find { |x| x.is_a?(Array) }, h2.find { |k, v| v == 2 }
p t { h2.each { h2.replace({}) } }, h2.each { h2.replace(h2) }
p t { Range.new("a", 1) }, t { Range.new(1, "z") }, t { Range.new(Object.new, Object.new) }, t { eval('("a"..5)') }
p Range.new(1, 5), Range.new(1.5, 3), Range.new(nil, 5), Range.new("a", "c")
p Float.instance_method(:modulo) == Float.instance_method(:%), Integer.instance_method(:modulo) == Integer.instance_method(:%)
class A; def f() = 1; alias g f; def h() = 1; end
p A.instance_method(:f) == A.instance_method(:g), A.instance_method(:f) == A.instance_method(:h), A.new.method(:f) == A.new.method(:g)
class EqTrue; def ==(o) = true; end
p 1 == EqTrue.new, 1.0 == EqTrue.new, {a: 1}.rassoc(EqTrue.new), 1 == Object.new, 1 == nil, 1 == "1"
