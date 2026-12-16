class Foo
  include Enumerable
  def each; yield 1; yield 2; yield 3; yield 4; end
end
class Bar
  include Enumerable
  def each; yield 3; yield 1; end
  def each_cons(n)
    super.to_a
  end
  def tally = super
end
p Bar.new.each_cons(1)
p Bar.new.tally
class Baz
  include Comparable
  attr_reader :v
  def initialize(v) = @v = v
  def <=>(o) = v <=> o.v
  def clamp(a, b) = super
  def between?(a, b) = super
end
p Baz.new(3).clamp(Baz.new(1), Baz.new(2)).v
p Baz.new(3).between?(Baz.new(1), Baz.new(5))
class MyHash < Hash
  alias_method :vat, :values_at
  alias cmp compact
end
h = MyHash[1, 2, 3, nil]
p h.vat(1, 3), h.cmp
p Hash.instance_method(:fetch_values).class
p Enumerable.instance_method(:one?).class
p Comparable.instance_methods.sort
p Foo.new.respond_to?(:each_cons)
p Foo.new.method(:tally).owner
f = Foo.new
p f.one?, f.none?, f.each_cons(2).to_a, f.tally, f.minmax_by { |x| -x }, f.group_by(&:odd?), f.partition(&:even?)
p f.take_while { |x| x < 3 }, f.drop_while { |x| x < 3 }, f.reverse_each.to_a, f.find_index(3), f.entries, f.member?(2), f.grep_v(2..3)
p f.each_entry.to_a
p 5.clamp(1, 3), 5.clamp(..3), "b".between?("a", "c"), 2.5.clamp(1, 2)
h = {a: 1, b: nil, c: 3}
p h.transform_keys(&:to_s), h.values_at(:a, :z), h.fetch_values(:a, :c), h.compact
h.delete_if { |k, v| v.nil? }
p h
h.keep_if { |k, v| v > 1 }
p h
p((1..4).each_cons(2).size, (1..4).one? { |x| x > 3 })
p Struct.new(:a, :b).new(1, 2).each_cons(1).to_a
