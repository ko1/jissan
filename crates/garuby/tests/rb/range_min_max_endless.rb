# Range#min / #max: endless and beginless ranges raise or answer without iterating
def t(l) = (begin; r = yield; p([l, r]); rescue Exception => e; p [l, e.class, e.message]; end)
t(1) { (1..).min }
t(2) { (1..).min(2) }
t(3) { (1..).max }
t(4) { (1..).min { |a, b| a <=> b } }
t(5) { (1..).max { |a, b| a <=> b } }
t(6) { (1..).max(2) { |a, b| a <=> b } }
t(7) { (1..).min(2) { |a, b| a <=> b } }
t(8) { (..5).max }
t(9) { (..5).min }
t(10) { (..5).min { } }
t(11) { (..5).max { } }
t(12) { (1..).minmax }
t(13) { (1...).max }
t(14) { (1..5).min(2) }
t(15) { (1..5).max(2) }
t(16) { (1..2**40).max }
t(17) { (1..2**40).min(2) }
t(18) { (1..5).max { |a, b| b <=> a } }
t(19) { (1..5).min { |a, b| b <=> a } }
t(20) { (1..5).minmax { |a, b| b <=> a } }
t(21) { (1...5).max }
t(22) { (5..1).max }
t(23) { (5..1).min }
t(24) { (1...1).min }
t(28) { (1..2**40).first(3) }
t(29) { (1..).first(2) }
t(30) { (1...4).first(10) }
t(31) { (5..1).first(2) }
t(32) { (1..3).first(-1) }
t(33) { (1..2**40).last(2) }
