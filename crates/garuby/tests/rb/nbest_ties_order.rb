# min(n) / max(n) / min_by(n) / max_by(n): the order among equal keys is CRuby's (enum.c nmin_run)
S = Struct.new(:k, :id)
a = [S.new(1, :a), S.new(2, :b), S.new(1, :c), S.new(2, :d), S.new(1, :e), S.new(3, :f), S.new(3, :g), S.new(2, :h)]
[1, 2, 3, 5, 8, 9].each do |n|
  p [n, a.min_by(n) { |s| s.k }.map(&:id), a.max_by(n) { |s| s.k }.map(&:id),
     a.min(n) { |x, y| x.k <=> y.k }.map(&:id), a.max(n) { |x, y| x.k <=> y.k }.map(&:id)]
end
p (1..12).min_by(3) { |x| x % 3 }, (1..12).max_by(3) { |x| x % 3 }
p (1..12).max(3) { |x, y| (x % 3) <=> (y % 3) }, (1..12).min(3) { |x, y| (x % 3) <=> (y % 3) }
p({ a: 1, b: 1, c: 2, d: 1, e: 2 }.min_by(3) { |k, v| v })
p({ a: 1, b: 1, c: 2, d: 1, e: 2 }.max_by(3) { |k, v| v })

# many candidates, so that the filter runs several times
seed = 12345
rnd = ->(m) { seed = (seed * 1103515245 + 12345) % 2147483648; (seed >> 8) % m }
25.times do
  len = rnd.(70)
  arr = Array.new(len) { |i| [rnd.(1 + rnd.(8)), i] }
  [1, 2, 3, 5, 9, 20].each do |n|
    p arr.min_by(n) { |x| x[0] }.map(&:last), arr.max_by(n) { |x| x[0] }.map(&:last)
    p arr.min(n) { |x, y| x[0] <=> y[0] }.map(&:last), arr.max(n) { |x, y| x[0] <=> y[0] }.map(&:last)
    p (0...len).max_by(n) { |x| arr[x][0] }, (0...len).min(n) { |x, y| arr[x][0] <=> arr[y][0] }
  end
end
