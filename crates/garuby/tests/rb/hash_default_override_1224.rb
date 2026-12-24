# Hash#[] calls a `default` that the program defined.
#   class H < Hash; def default(k = nil) = [:d, k]; end; H.new[:x]
#   actual (garuby 8554ab9): nil   expected: [:d, :x]
class H < Hash
  def default(k = nil) = [:d, k]
end
h = H.new
h[1] = 2
p h[1], h[:x], h.fetch(1), h.dig(:y), h.to_proc.call(:z), h.values_at(1, :q)
s = {}
def s.default(k) = k
p s[3]
module D
  def default(k = nil) = super.inspect + k.to_s
end
class I < Hash
  include D
  prepend D
end
p I.new(7)[:k]
def get(h, k) = h[k]
r = 1000.times.map { |i| get(i.even? ? h : {}, i) }
p r.compact.size, r[2], r[3]
class Hash
  def default(k = nil) = :all
end
p({}[1], Hash.new(5)[1], Hash.new { 6 }[1], get({}, 1), h[:x])
