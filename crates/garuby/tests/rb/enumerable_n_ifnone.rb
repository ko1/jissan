a = [3, 1, 4, 5, 9, 2, 6]
p a.min(2), a.max(2), a.min(0), a.min(20).size
p a.min(2) { |x, y| y <=> x }, a.max(3) { |x, y| y <=> x }
p a.min_by(2) { |x| -x }, a.max_by(2) { |x| -x }
p a.min, a.max, a.min_by { |x| -x }
p (1..6).min(2), (1..6).max(2)
class C
  include Enumerable
  def each = [7, 3, 8, 1].each { |x| yield x }
end
p C.new.min(2), C.new.max(2), C.new.min_by(2) { |x| x % 5 }
p a.find(-> { :none }) { |x| x > 100 }, a.find(-> { :none }) { |x| x > 4 }
p a.detect(proc { 0 }) { |x| x > 100 }
p a.find { |x| x > 100 }
h = { a: 1, b: 9 }
p h.find(proc { :none }) { |k, v| v == 9 }, h.find(proc { :none }) { |k, v| v == 5 }
p %w[foo foo bar baz].tally, %w[foo bar].tally({ "foo" => 10 })
t = Hash.new(5)
p %w[x x].tally(t), t.equal?(t)
