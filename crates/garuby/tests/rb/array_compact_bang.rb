a = [1, nil, 2, nil, false, 3]
r = a.compact!
p a, r.equal?(a)
b = [1, 2]
p b.compact!, b
p [].compact!
p [nil, nil].tap { |x| x.compact! }
