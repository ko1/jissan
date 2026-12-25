# (expected: not from CRuby)
# An `eql?` that changes the Hash every time it is asked: the search ends (CRuby's starts again for ever, so what is
# expected is not from CRuby).  Then: `eql?` makes the Hash compare_by_identity; every key is found after it (in CRuby not).
class A
  attr_reader :x
  def initialize(x) = @x = x
  def hash = 3
  def eql?(o) = ($h.delete(:t); $h[:t] = 1; o.x == x)
end
$h = {}
(1..12).each { $h[A.new(_1)] = _1 }
p $h[A.new(12)], $h[A.new(99)], $h.size, $h.keys.last, $h.keys.all? { |k| $h.key?(k) }
class K
  attr_reader :n
  def initialize(n, f = nil) = (@n, @f = n, f)
  def hash = 5
  def eql?(o) = (f = @f; @f = nil; f&.call; o.n == @n)
end
[1, 12].each do |pad|
  [1, 7].each do |w|
    h = {}
    pad.times { h[_1] = _1 }
    h[K.new(0)] = 0
    h[K.new(1)] = 1
    h[K.new(w, -> { h.compare_by_identity })] = :s
    p [h.size, h.keys.all? { |k| h.key?(k) }, h.compare_by_identity?]
  end
end
