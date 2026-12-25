# eql? deletes the key that is looked for and puts it again (the last entry goes, its position is another's)
class K
  attr_accessor :n, :f
  def initialize(n, f = nil) = (@n, @f = n, f)
  def hash = 5
  def eql?(o) = (r = K === o && @n == o.n; f = @f; @f = nil; f&.call; r)
  def inspect = "K#{@n}"
end
[1, 12].each do |pad|
  mk = -> { h = {}; pad.times { h[_1] = _1 }; h[K.new(0)] = 0; h[K.new(1)] = 1; h }
  { again: ->(h) { h.delete(K.new(1)); h[K.new(1)] = 2 }, moved: ->(h) { h.delete(K.new(1)); h[:z] = 1; h[K.new(1)] = 2 }, first: ->(h) { h.delete(K.new(0)); h[K.new(0)] = 3 },
    ins: ->(h) { h[K.new(7)] = 7 }, repl: ->(h) { h.replace({K.new(1) => 9}) }, shift: ->(h) { h.shift while h.size > 1; h[:q] = 1 } }.each do |nm, f|
    [1, 7].each do |w|
      h = mk.(); a = h[K.new(w, -> { f.(h) })]
      h2 = mk.(); (h2[K.new(w, -> { f.(h2) })] = :s) rescue p $!.class
      h3 = mk.(); d = h3.delete(K.new(w, -> { f.(h3) }))
      p [pad, nm, w, a, h.size, h2.keys.grep(K), h2.size, h2.keys.size, h2.to_a.last, d, h3.size, h3.keys.grep(K)]
      [h, h2, h3].each { |x| k = x.keys; puts "BROKEN" if k.size != x.size || k.any? { |q| !x.key?(q) } || (k.each { |q| x.delete(q) }; !x.empty?) }
    end
  end
end
