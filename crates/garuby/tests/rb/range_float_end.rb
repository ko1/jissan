def t(l)
  p [l, yield]
rescue Exception => e
  p [l, e.class, e.message]
end
I = Float::INFINITY
t(1) { (0..I).step(2).first(4) }
t(2) { (1..3.5).to_a }
t(3) { (1...3.0).to_a }
t(4) { (1..3.5).size }
t(5) { (1...3.0).size }
t(6) { (1..I).size }
t(8) { (1..3.5).first(2) }
t(9) { (1..3.5).first(10) }
t(10) { (1..I).first(3) }
t(11) { r = []; (1..2.5).each { |x| r << x }; r }
t(12) { (1..I).include?(5) }
t(13) { (1..3.5).include?(3.2) }
t(14) { (1..I).inspect }
t(15) { (1..3.5).step(1).to_a }
t(16) { (1..I).step(2).first(3) }
t(17) { (1.0..3).size }
t(18) { (1..-I).to_a }
t(19) { (1..Float::NAN).to_a }
t(20) { (1..3.5).sum }
t(21) { (1..3.5).count }
t(22) { (1..I).each.size }
t(23) { (1..I).lazy.map { |x| x * 2 }.first(3) }
t(24) { (1..3.5).last }
t(25) { (1..3.5).last(2) }
t(26) { (1..3.5).max }
t(27) { (1..3.5).min }
t(28) { (1.5..3).to_a }
t(29) { (1.5..3).each {} }
t(30) { (1..3.5).reverse_each.to_a }
t(31) { (1..I).take(2) }
t(32) { (1..I).each_slice(2).first(2) }
t(34) { (1..I).step(0.5).first(2) }
