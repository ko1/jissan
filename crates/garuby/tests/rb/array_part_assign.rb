# rotate, rotate!, a[i, n] = b and a[range] = b, in place.
def s
  r = begin; yield.inspect; rescue Exception => e; "#{e.class}: #{e.message}"; end
  $k = ($k || 0) + 1
  puts "#{$k} #{r}"
end
class I; def initialize(n) = @n = n; def to_int = @n; end
big = (0...600).to_a
arys = [[], [1, 2, 3], (1..8).to_a, big]
arys.each do |a0|
  [nil, 0, 1, -1, 2, 5, 8, -8, 100, -100, 599, 600, 601, 2**40, -2**40, 2**61, 2**62, -2**63, 2**63, 2**70, -2**70, 1.9, -1.9, "x", I.new(3), I.new(-2), I.new("a"), Float::NAN].each do |k|
    s { b = a0.dup; r = k.nil? ? b.rotate : b.rotate(k); [r.hash == r.dup.hash, r.size, r.first(5), r.last(3), b == a0] }
    s { b = a0.dup; r = k.nil? ? b.rotate! : b.rotate!(k); [r.equal?(b), b.size, b.first(5), b.last(3)] }
  end
end
s { [1, 2].freeze.rotate! }; s { [1, 2].freeze.rotate!("x") }; s { [].freeze.rotate! }; s { [1, 2].rotate!(1, 2) }; s { [1].rotate(1, 2) }
arys.each do |a0|
  [[], [:a], [:a, :b], (100..107).to_a, (0..700).to_a, nil, 5, {a: 1}].each do |b|
    [0, 1, 3, -1, -3, a0.size, a0.size + 4, -a0.size, -a0.size - 1].each do |i|
      [0, 1, 2, 3, 8, 1000, -1, 2**62 - 1].each do |n|
        s { a = a0.dup; r = (a[i, n] = b); [r.equal?(b), a.size, a.first(12), a.last(6), a.sum { |x| x.is_a?(Integer) ? x : 1 }] }
      end
      [i..i, i..., i...i, i..i + 3, i...-1, i..-1].each { |rg| s { a = a0.dup; a[rg] = b; [a.size, a.first(12), a.last(6)] } }
    end
  end
  [0, 1, -1, 3, a0.size, a0.size + 3].each { |i| [0, 1, 2, 100].each { |n| s { a = a0.dup; a[i, n] = a; [a.size, a.first(12), a.last(6)] } } }
end
s { a = [1, 2, 3].freeze; a[0, 1] = [9] }; s { a = [1, 2, 3].freeze; a[0, 0] = [] }; s { a = [1, 2, 3].freeze; a["x", 1] = [9] }
s { a = [1, 2, 3]; a[I.new(1), I.new(1)] = [9, 9]; a }; s { a = [1, 2, 3]; a[1.7, 1.2] = 9; a }; s { a = [1, 2, 3]; a["x", 1] = 9; a }; s { a = [1, 2]; a[2**62, 1] = 1 }; s { a = [1, 2]; a[2**64, 1] = 1 }
class TA; def to_ary = [7, 8]; end
s { a = [1, 2, 3]; a[1, 1] = TA.new; a }
class SA < Array; end
s { a = SA.new([1, 2, 3]); a[1, 1] = SA.new([8, 9]); [a.class, a] }
# grows to a large block and on
s { a = []; 200.times { |i| a[a.size, 0] = [i] * 7 }; [a.size, a.sum] }
s { a = []; 200.times { |i| a[0, 0] = [i] * 7 }; [a.size, a.sum, a.first(8)] }
s { a = (0...600).to_a; b = (0...600).to_a; 5.times { a[300, 100] = b; b[10, 5] = a }; [a.size, b.size, a.sum, b.sum] }
s { a = (0...600).to_a; a[10, 580] = [1]; a << 5; [a.size, a.sum] }
