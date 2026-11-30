# flip-flop: `if a..b` / `if a...b`, the state per method call, shared by the blocks in it
p (1..12).select { |i| true if (i % 4 == 0)..(i % 3 == 0) }
p (1..12).select { |i| true if (i % 4 == 0)...(i % 3 == 0) }
p (1..12).select { |i| true if (i == 3)..(i == 3) }
p (1..12).select { |i| true if (i == 3)...(i == 3) }
p (1..12).reject { |i| true unless (i == 2)..(i == 5) }
p (1..8).map { |i| (i == 2)..(i == 4) ? i : nil }
p (1..8).select { |i| true if ((i == 2)..(i == 4)) && i.even? }
def m(a)
  r = []
  a.each { |x| r << x if (x == :b)..(x == :d) }
  r
end
# the state is new at each call, and each flip-flop has its own
p m(%i[a b c d e]), m(%i[a b c]), m(%i[a b c d e])
def two(a)
  r = []
  a.each { |x| r << [x, ((x == 1)..(x == 3) ? :f : :n), ((x == 2)..(x == 5) ? :g : :n)] }
  r
end
p two([0, 1, 2, 3, 4, 5, 6])
# at the top level, in a while loop, in a class body
i = 0
w = []
while i < 10
  i += 1
  w << i if (i == 3)..(i == 6)
end
p w
class C
  r = []
  (1..6).each { |x| r << x if (x == 2)..(x == 3) }
  p r
end
# an Integer literal is compared with $.
$. = 0
p (1..10).select { |i| true if 4..5 }
$. = 4
p (1..3).map { |i| (4..5) ? i : nil }
$. = 5
p (1..3).map { |i| (4..5) ? i : nil }
