def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
D = Data.define(:a, :b)
t { Data.new }
t { Data.members }
t { D.new(1,2).to_s }
t { D.instance_methods(false).sort }
t { D.new(1,2).hash == D.new(1,2).hash }
t { D.new(1,2).eql?(D.new(1,2)) }
t { D.new(1,2).eql?(D.new(1.0,2)) }
t { D.new(1,2) == D.new(1.0,2) }
t { D.new(1,2) == [1, 2] }
t { D.new(1,2).to_h }
t { D.new(1,2).to_h { |k, v| [k.to_s, v * 2] } }
t { D.new(1,2).with }
t { D.new(1,2).with(a: 5) }
t { D.new(1,2).with(5) }
t { D.new(1,2).with(c: 5) }
t { D.members }
t { Class.new(D).members }
t { Class.new(D).new(1,2) }
t { Data.define(:a).new(1).inspect }
t { Data.define.new }
t { Data.define.new.inspect }
t { Data.define("a").members }
t { Data.define(:a, "a") }
t { Data.define(:a?).new(1) }
t { Data.define(:a?).new(1).a? }
t { D.new(1,2).deconstruct }
t { D.new(1,2).deconstruct_keys(nil) }
t { D.new(1,2).deconstruct_keys([:a]) }
t { D.new(1,2).deconstruct_keys([:a, :zz]) }
t { D.new(1,2).deconstruct_keys([:a, :b, :c]) }
t { D.new(1,2).deconstruct_keys(1) }
t { D.new(1,2).respond_to?(:a=) }
t { Data.define(:a) { def hi = a + 1 }.new(1).hi }
t { D.ancestors.take(3) }
t { D.new([1],2).inspect }
t { case D.new(1,2); in {a:, b:} then [a,b]; end }
t { case D.new(1,2); in D[a:, b:] then [a,b]; end }
t { case D.new(1,2); in D(a:, b:) then [a,b]; end }
t { case D.new(1,2); in [a, b] then [a,b]; end }
t { case D.new(1,2); in {a: 2} then :no; else :else; end }
t { D.new(1,2,3) }
t { D.new(1) }
t { D.new }
t { D.new(a: 1) }
t { D.new(1, b: 2) }
t { D.new(a: 1, b: 2, c: 3) }
t { D.new(a: 1, c: 3, d: 4) }
t { D.new(a: 1, b: 2, "zz" => 3) }
t { D.new(1, 2, a: 3) }
t { D.new("a" => 1, "b" => 2) }
t { D.new(1, {b: 2}) }
t { D[1, 2] }
t { D[a: 1, b: 2] }
t { D.new(1,2).members }
t { D.new(1,2).method(:a).arity }
class E < Data.define(:x); def y = x * 2; end
t { E.new(3).y }
t { E.new(3) }
t { E.members }
t { Data.define(:a).new(1).to_s }
t { Data.define(:a, :b).name }
t { Data.define(1) }
t { Data.define(:a=) }
t { Data.define(:end).new(1).end }
t { Data.define(:a).new(1).a(2) }
t { Data.define.new(1) }
V = Data.define(:uids, :earlier) do
  def initialize(uids:, earlier:) = super(uids: uids.to_s, earlier: !!earlier)
end
t { V["1234", earlier: true] }
t { V["1", true] }
t { V[uids: 1, earlier: nil] }
t { V["x"] }
W = Data.define(:a, :b) { def initialize(a:, b: 9) = super }
t { [W[1], W[1, 2]] }
t { W[1, 2, 3] }
t { W[1, b: 2] }
class CS < Data
  def self.define(sym, *a) = super(*a).tap { |k| k.const_set(:NAME, sym) }
  def hi = self.class::NAME
end
A = CS.define(:auth, :x)
t { [A.superclass, A.new(1).hi, A.ancestors.take(3), A.members] }
class DD < Data; end
C = DD.define(:z)
t { [C.superclass, C.new(z: 1)] }
