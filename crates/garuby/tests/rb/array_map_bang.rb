a = [1, 2, 3]
r = a.map! { |x| x * 2 }
p a, r.equal?(a)
p a.collect! { |x| x.to_s }
b = [1, 2, 3]
b.map! { |x| b.pop if x == 1; x + 1 }
p b
p [].map! { |x| x }
p [1, 2].map!.class
(tbl = [[:a, :b], [:c, :d]]).map! { |t, n| n }
p tbl
