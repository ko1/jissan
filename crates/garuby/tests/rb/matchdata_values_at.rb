m = /(\d)(\d)(?<x>z)?/.match("a12 b")
m = /(\d)(\d)(x)?/.match("a12 b")
p m.values_at(0, 2, 1..2, -1, 7)
p m.values_at
m2 = /(?<a>\d)(?<b>\d)/.match("12")
p m2.values_at(:a, "b", 0)
p [1,2,3].values_at(1..5)
