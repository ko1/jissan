class E
  include Enumerable
  def each; yield 1; yield 2; yield 3; end
end
e = E.new
p e.collect { |x| x * 2 }, e.filter { |x| x > 1 }, e.detect { |x| x > 1 }, e.detect(-> { :none }) { |x| x > 5 }
p e.collect.class, e.filter.class, e.detect.class
p e.collect.inspect.split(":").last, e.filter.inspect.split(":").last, e.detect.inspect.split(":").last
p e.collect.size, e.filter.size, e.detect.size
p e.collect { |x| break :b if x == 2; x }
p e.filter { |x| break :b2 if x == 2; true }
p e.detect { |x| break :b3 if x == 2; false }
p e.collect.with_index { |x, i| x * i }
h = { a: 1, b: 2 }
p h.filter { |k, v| v > 1 }, h.filter.inspect, h.filter.size
p h.filter { |k, v| break :hb }
def m(e) = e.detect { |x| return :ret if x == 2 }
p m(e)
