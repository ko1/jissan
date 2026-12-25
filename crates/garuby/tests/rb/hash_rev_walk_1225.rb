# what a walk asks (inspect, ==, hash) deletes and adds: deletion only first, then with adding
def t = (yield rescue [$!.class, $!.message])
class K
  attr_accessor :f
  def initialize(n) = @n = n
  def inspect = (@f&.call; "K#{@n}")
  def ==(o) = (@f&.call; true)
  def hash = (@f&.call; @n)
  def eql?(o) = true
end
def mk(del, add)
  h = {}
  24.times { |i| h[i] = i }
  h[:k] = k = K.new(1)
  8.times { |i| h[:"t#{i}"] = i }
  once = false
  k.f = -> { next if once; once = true; 24.times { |i| h.delete(i) } if del; 80.times { |i| h[:"a#{i % 3}"] = i; h.delete(:"a#{i % 3}") } if add }
  h
end
h = mk(true, false); p t { h.inspect }
h = mk(true, false); g = h.dup; p t { h == g }
h = mk(true, false); p t { h.hash; 1 }, h.size
h = mk(true, true); r = t { h.inspect }; p Array === r ? r : (0..7).map { |i| r.include?("t#{i}:") }
h = mk(true, true); g = h.dup; g[:t5] = 99; p t { h == g }
