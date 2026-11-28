# min/max/min_by/max_by(n) keep the n best while iterating (no full sort)
def t(l) = (begin; r = yield; p([l, r]); rescue Exception => e; p [l, e.class, e.message]; end)
R = (1..50_000)
t(1) { R.min(3) }
t(2) { R.max(3) }
t(3) { R.min(3) { |a, b| b <=> a } }
t(4) { R.max(3) { |a, b| b <=> a } }
t(5) { R.min_by(2) { |x| -x } }
t(6) { R.max_by(2) { |x| -x } }
t(7) { R.min(0) }
t(8) { R.min(-1) { |a, b| a <=> b } }
t(9) { R.max(2) { |a, b| (a - b).to_f } }
t(10) { [5, 3, 9, 1, 7].min(2) }
t(11) { [5, 3, 9, 1, 7].max(10) }
t(12) { %w[pear fig apple plums].min_by(2, &:size) }
t(13) { %w[pear fig apple plums].max_by(2, &:size) }
t(14) { [3, 1, 2].each_entry.min(2) }
t(15) { (1..2**40).max(2) { |a, b| break :broke } }
t(16) { R.min(2) { |a, b| nil }.class rescue $!.class }
t(17) { [1, 2, 3].minmax { |a, b| b <=> a } }
t(18) { [4, 2, 8].minmax }
