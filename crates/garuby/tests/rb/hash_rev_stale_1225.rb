# eql? answers false but closes the column up: the entry looked for has moved
class K
  attr_accessor :n, :on_eql
  def initialize(n, e: nil) = (@n, @on_eql = n, e)
  def hash = 5
  def eql?(o) = (@on_eql&.call(o); K === o && @n == o.n)
  def inspect = "K#{@n}"
end
[12, 20, 60, 100].each do |n|
  mk = -> { h = {K.new(0) => :zero}; n.times { |i| h[i] = i }; h[K.new(1)] = :one; h }
  f = ->(h) { d = false; ->(_) { next if d; d = true; n.times { |i| h.delete(i) }; 300.times { |i| h[:"s#{i}"] = i } } }
  h = mk.()
  p [n, h[K.new(1, e: f.(h))], h.key?(K.new(1)), h.size]
  h = mk.()
  h[K.new(1, e: f.(h))] = :new
  p [n, h.keys.grep(K), h[K.new(1)], h.size]
  h = mk.()
  p [n, h.delete(K.new(1, e: f.(h))), h.size]
end
