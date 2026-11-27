# Hash#compare_by_identity and #compare_by_identity?
h = {}
p h.compare_by_identity?
p h.compare_by_identity.equal?(h)
p h.compare_by_identity?
a = [0xff] * 4
b = [0xff] * 4
h[a] = 0
h[b] = 1
p h.size, h[a], h[b], h[[0xff] * 4]
p h.key?(a), h.key?([0xff] * 4)
s = "k"
h[s] = 2
h["k"] = 3
p h.size, h[s], h["k"]
p h.keys.any? { |k| k.equal?(s) }
h[1] = :one
h[:sym] = :sym
h[nil] = :nil
p h[1], h[:sym], h[nil], h[2]
p h.delete(a), h.size, h[a]
h[b] = 10
p h[b], h.size

# On a Hash with entries already: they are found by identity from then on.
x = "x"
g = { x => 1, "y" => 2, 3 => 4 }
g.compare_by_identity
p g[x], g["x"], g[3], g.size
g.compare_by_identity
p g[x]
p g.dup.compare_by_identity?

# Many keys (a collection in between moves them; ids do not change).
lut = {}.compare_by_identity
banks = (0...200).map { |i| [i] }
banks.each_with_index { |k, i| (lut[k] ||= []) << i }
p lut.size, lut[banks[0]], lut[banks[199]], lut[[0]]
same = [[1]] * 3
same.each { |k| (lut[k] ||= []) << :same }
p lut[same[0]]

# The default Hash compares by eql? still.
e = {}
e[[1]] = 1
e[[1]] = 2
p e.size, e.compare_by_identity?
