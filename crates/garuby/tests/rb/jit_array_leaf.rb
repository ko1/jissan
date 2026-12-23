# Array#rotate!(n) and a[i, n] = b: their helpers in machine code (Leaf), and every case that
# is the send's.
def rot(a, n) = a.rotate!(n)
def part(a, i, n, b) = (a[i, n] = b)
def try
  yield.inspect
rescue Exception => e
  "#{e.class}: #{e.message}"
end
class I; def initialize(n) = @n = n; def to_int = @n; end
class SA < Array; end
class TA; def to_ary = [7, 8]; end
def show(a) = [a.size, a.first(5), a.last(3), a.sum { |x| x.is_a?(Integer) ? x : 1 }]
def round
  out = []
  [[], [1], [1, 2, 3], (1..8).to_a, (1..520).to_a].each do |src|
    [0, 1, -1, 3, 8, -9, 601, 2**61, -2**62, 2**64, 1.5, nil, "x", I.new(2)].each do |n|
      out << try { a = src.dup; r = rot(a, n); [r.equal?(a), show(a)] }
    end
    [[], [:a], [:x, :y, :z], (1..8).to_a, (1..520).to_a, 5, nil, TA.new, SA.new([1, 2])].each do |b|
      [0, 3, -1, src.size, src.size + 2, -src.size - 1].each do |i|
        [0, 1, 8, 1000, -1].each { |n| out << try { a = src.dup; r = part(a, i, n, b); [r.equal?(b), show(a)] } }
      end
    end
    [0, 1, src.size].each { |i| out << try { a = src.dup; part(a, i, 2, a); show(a) } }
  end
  out << try { rot([1, 2].freeze, 1) } << try { part([1, 2].freeze, 0, 1, [3]) } << try { part([1, 2].freeze, 0, 0, []) }
  out << try { rot(SA.new([1, 2, 3]), 1) } << try { a = SA.new([1, 2, 3]); part(a, 0, 1, [9, 9]); [a.class, a] }
  out << try { a = [1, 2, 3]; part(a, I.new(1), I.new(1), [9]); a } << try { part([1], "x", 1, [2]) } << try { part([1], 0, nil, [2]) }
  out << try { part("abc", 0, 1, "zz") } << try { rot("abc", 1) }
  # into a large block, by one part after another
  out << try { a = []; 180.times { |i| part(a, a.size, 0, [i, i, i]) }; show(a) }
  out << try { a = []; 180.times { |i| part(a, 1, 0, [i, i, i]) if part(a, 0, 1, [i]) }; show(a) }
  out
end
first = round
puts first
2.times { round == first or raise "changed" }
# 8 by 8, as a ring; new objects in it (a collection moves them)
ring = Array.new(16) { |i| "s#{i}" }
300.times { |i| part(ring, 8, 8, Array.new(8) { |k| "n#{i}_#{k}" }); rot(ring, 8) }
p ring
# a method of its own, and the builtin again
a = [1, 2, 3]
def a.rotate!(n) = "mine #{n}"
p rot(a, 1), rot([1, 2, 3], 1)
class Array
  alias old_rot rotate!
  alias old_set []=
  def rotate!(n) = [:new, n]
  def []=(*x)
    $last = x
    old_set(*x)
  end
end
p rot([1, 2, 3], 1)
b = [1, 2, 3]
p part(b, 0, 2, [9]), b, $last
class Array
  alias rotate! reverse!
  alias []= old_set
end
$last = nil
p try { rot([1, 2, 3], 1) }, part(b, 0, 1, [4, 5]), b, $last
class Array
  alias rotate! old_rot
end
p rot([1, 2, 3], 1)
