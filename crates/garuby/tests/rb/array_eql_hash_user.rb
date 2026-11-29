def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
class V; def initialize(x); @x = x; end; def eql?(o); o.is_a?(V) && o.instance_variable_get(:@x) == @x; end; def hash; @x.hash; end; end
t { p [V.new(1)].hash == [V.new(1)].hash }
t { p [V.new(1)].hash == [V.new(2)].hash }
t { p [V.new(1)].eql?([V.new(1)]) }
t { p [V.new(1)].eql?([V.new(2)]) }
t { p [[V.new(1)]].eql?([[V.new(1)]]) }
t { p [1].eql?([1.0]) }
t { p [1].eql?(1) }
t { p [1,2].eql?([1]) }
class W; def hash; "x"; end; end
t { p [W.new].hash }
class X; def hash; raise "boom"; end; end
t { p [X.new].hash }
class E; def eql?(o); raise "eqboom"; end; end
e = E.new
t { p [e].eql?([e]) }
t { p [E.new].eql?([E.new]) }
a = []; a << a
t { p a.eql?(a) }
b = []; b << b
t { p a.eql?(b) }
t { p a.hash == b.hash }
t { p [1, 2].hash == [1, 2].hash }
t { p [1, 2].hash == [2, 1].hash }
t { p [].hash == [].hash }
