# as h_stale, for either side whose eql? is asked
class K
  attr_accessor :n, :f
  def initialize(n, f = nil) = (@n, @f = n, f)
  def hash = 5
  def eql?(o) = (r = K === o && @n == o.n; (@f || (K === o && o.f))&.call; r)
  def inspect = "K#{@n}"
end
n = 20
mk = -> { h = {K.new(0) => :zero}; n.times { |i| h[i] = i }; h[K.new(1)] = :one; h }
f = ->(h) { d = false; -> { next if d; d = true; n.times { |i| h.delete(i) }; 300.times { |i| h[:"s#{i}"] = i } } }
h = mk.()
p h[K.new(1, f.(h))], h.key?(K.new(1)), h.size
h = mk.()
h[K.new(1, f.(h))] = :new
p h.keys.grep(K), h[K.new(1)], h.size
h = mk.()
p h.delete(K.new(1, f.(h))), h.size
