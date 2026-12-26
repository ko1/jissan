# A Hash that several Threads use while `hash`, `eql?` and blocks of the program switch between them.
class K
  attr_reader :n
  def initialize(n) = @n = n
  def hash = (Thread.pass if @n % 3 == 0; @n % 7)
  def eql?(o) = (Thread.pass; K === o && @n == o.n)
end
h = {}
ks = Array.new(40) { |i| K.new(i) }
ts = 4.times.map do |w|
  Thread.new do
    # (each has keys of its own; the buckets are common)
    mine = ks.each_slice(10).to_a[w]
    6.times do |r|
      mine.each { |k| h[k] = [w, r] }
      mine.each { |k| h[K.new(k.n)] == [w, r] or puts "lost #{k.n}" }
      mine.first(5).each { |k| h.delete(K.new(k.n)) == [w, r] or puts "not there #{k.n}" }
      h.key?(mine[0]) and puts "still there #{mine[0].n}"
      h.size
    end
    mine.first(5).each { |k| h[k] = :end }
  end
end
ts.each(&:join)
p h.size, h.keys.map(&:n).sort == (0...40).to_a, h.values.count(:end), ks.all? { |k| h.key?(k) }

# iteration in one Thread, changes in others: an error of CRuby's kind or none, and nothing is broken after
g = (0...50).to_h { |i| [K.new(i), i] }
errors = []
readers = 3.times.map { Thread.new { 10.times { s = 0; g.each { |k, v| s += v; Thread.pass if v % 10 == 0 }; g.map { |k, v| v }.sum; g.select { |k, v| Thread.pass; v > 25 }.size; g.min_by { |k, v| v } } } }
writer = Thread.new { 200.times { |i| begin; g[K.new(100 + i)] = 0; rescue => e; errors << e.message; Thread.pass; end; g.delete(K.new(100 + i)) } }
(readers << writer).each(&:join)
p errors.uniq - ["can't add a new key into hash during iteration"], g.size, g.values.sum
t = Thread.new { Thread.current[:a] = 1; Thread.current["b"] = 2; [Thread.current[:a], Thread.current[:b], Thread.current[:c]] }
p t.value, t[:a], Thread.current[:a]
z = { a: nil, b: 1 }
p z.compact!, z.compact!, z.to_hash.equal?(z)
