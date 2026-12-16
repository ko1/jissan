def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message[0, 80]}"; end
r = Random.new(42)
p r.rand(2**100), r.rand(2**64), r.rand(2**32 + 1), r.rand(2**33..2**70), r.rand(2**70...2**70 + 5)
srand(5)
p rand(2**80), rand(-(2**64)), rand(2**64 + 0.5).class, rand(2**62)
p Random.rand(2**70).class, Random.new(1).rand(2**64).class
t { Random.new(1).rand(-(2**64)) }
t { p Random.new(1).rand((2**64)..(2**64 - 1)) }
t { p Random.new(3).rand(2**100) < 2**100 }
p (0...20).all? { rand(2**70) < 2**70 }
