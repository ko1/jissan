# Array#sum / Range#sum: the native Integer / Float prefix hands over to the Ruby loop at the first other value
def t; r = yield; p r; rescue Exception => e; p [e.class, e.message]; end
t { [1, 2, 3].sum }
t { [1, 2, 3].sum(10) }
t { [1, 2, 3].sum(0.5) }
t { [1, 2.5, 3].sum }
t { [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0].sum }
t { [0.1] * 10 }
t { ([0.1] * 10).sum }
t { ([0.1] * 10).sum(0.0) }
t { [3, 0.1, 0.2, 1r, 5].sum }
t { [1, 2, 3r, 4].sum }
t { [1, 2, 3.0, 4r].sum }
t { [1, 2, "a"].sum }
t { [1, 2, "a"].sum("") }
t { ["a", "b"].sum("") }
t { [[1], [2]].sum([]) }
t { [1, 2, 3].sum(1r) }
t { [1.5, 2, Float::INFINITY, 3].sum }
t { [1.5, Float::INFINITY, -Float::INFINITY].sum }
t { [Float::NAN, 1, 2.0].sum }
t { [1, 2.0, Float::NAN, Float::INFINITY].sum }
t { [Float::INFINITY, 1, 2].sum(0.0) }
t { [1e308, 1e308, -1e308].sum }
t { [1e308, 1e308].sum }
t { [2.0, 1, 2.0, 3r, Complex(1, 2)].sum }
t { [1, 2, 3].sum { |x| x * 2 } }
t { [1, 2, 3].sum { |x| x * 0.5 } }
t { [1, 2, 3].sum(0.0) { |x| x * 2 } }
t { [1, 2, 3].sum { |x| x == 2 ? 0.25 : x } }
t { [1, 2, 3].sum { |x| x == 3 ? "s" : x } }
t { [1, 2, 3].sum("") { |x| x.to_s } }
t { [1, 2, 3].sum { |x| x == 2 ? 1r : x } }
t { [1, 2, 3, 4].sum { |x| break x * 10 if x == 3; x } }
t { [1, 2, 3].sum { |x| raise "boom" if x == 2; x } }
t { [[1, 2], [3, 4]].sum { |a, b| a * b } }
t { [[1, 2], [3, 4]].sum { |a| a.sum } }
t { [].sum }
t { [].sum(0.0) }
t { [].sum(2r) }
t { (1..10).sum }
t { (1..10).sum { |x| x * 2 } }
t { (1..10).sum(0.5) { |x| x } }
t { (1..10).sum { |x| x == 4 ? 0.5 : x } }
t { (1...1).sum }
t { (1..3).each_slice(2).sum { |a| a.size } }
t { {a: 1, b: 2}.sum { |k, v| v } }
t { {a: 1, b: 2}.sum([]) { |k, v| [k] } }
class Foo; include Enumerable; def each; yield 1; yield 2.5; yield 3r; yield 4; end; end
t { Foo.new.sum }
a = [1, 2, 3]
t { a.sum { |x| a << 9 if a.size < 5; x } }
t { [].sum(-0.0) }
t { [-0.0].sum(-0.0) }
t { [1, 2].sum(-0.0) }
e = Object.new; class << e; include Enumerable; attr_reader :block; def each(&b) = (@block = b; nil); end
e.sum; t { e.block.call(1) }
[1].each { }; kept = nil; o = Object.new; def o.each(&b) = (@b = b; nil); o.extend(Enumerable); o.sum; t { o.instance_variable_get(:@b).call(2.5) }
