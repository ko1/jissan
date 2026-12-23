S1 = Struct.new(:a, :b)
s = S1.new(1, 2)
class S1; def a = :redef; end
p s.to_a, s[0], s == S1.new(3, 2), s.inspect
S2 = Struct.new(:a, :b)
class S2; def to_a = [:own]; end
S2.new(1, 2).each { |v| p v }
p S2.new(1, 2) == S2.new(1, 3)

S4 = Struct.new(:a)
def S4.new(*) = super
begin
  S4.new(1)
rescue TypeError => e
  p [e.class, e.message]
end
p S4[1]
S5 = Struct.new(:a)
S5.extend(Module.new { def new(*) = [:ext, super] })
p S5.new(1)
class S6 < S5
  def self.new(...) = [:subclass, super]
end
p S6.new(1)

p({}.delete(5) { |k| [:no, k] })
p({5 => nil}.delete(5) { :unexpected })
h = {1 => {2 => 3}}
def h.[](k) = 7
p h.dig(1, 2)
def h.default(k) = [k]
p h.dig(5, 0)
a = [[1]]
def a.at(k) = 7
p a.dig(0, 0)
