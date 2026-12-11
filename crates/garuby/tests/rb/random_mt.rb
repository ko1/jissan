# Random / srand / rand / shuffle / sample give CRuby's sequences for a given seed (MT19937).
[0, 1, 42, 2**31 - 1, 2**32 - 1, 2**32 + 5, 2**40, -7, 2**61].each do |seed|
  r = Random.new(seed)
  p [seed, r.seed]
  p r.rand
  p r.rand(10)
  p r.rand(1000000)
  p r.rand(2**33)
  p r.rand(2**40 + 3)
  p r.rand(1.5)
  p r.rand(3..9)
  p r.rand(3...9)
  p r.rand(1.0..2.0)
  p r.rand(1.0...2.0)
  p r.rand(1..2.5)
  p r.rand(-5..-1)
  p r.bytes(7).bytes
  p r.bytes(0)
  p r.bytes(4).bytes
  p((1..20).to_a.shuffle(random: Random.new(seed)))
  [1, 2, 3, 4, 7, 10, 11].each { |n| p (1..30).to_a.sample(n, random: Random.new(seed)) }
  p (1..30).to_a.sample(random: Random.new(seed))
  p (1..3000).to_a.sample(15, random: Random.new(seed))
  p (1..40).to_a.sample(30, random: Random.new(seed))
  p (1..10000).to_a.sample(40, random: Random.new(seed))
  p (1..10000).to_a.sample(200, random: Random.new(seed)).sum
  a = (1..9).to_a
  a.shuffle!(random: Random.new(seed))
  p a
  srand(seed)
  p [rand, rand(10), rand(5..7), rand(2.5), rand(0), rand(-4), rand(nil), rand(1.9)]
  p [Random.rand, Random.rand(10), Random.rand(1.5), Random.rand(2..4)]
  p Random.seed
  p srand(5)
  p Random.bytes(3).bytes
  srand(seed)
  p [1, 2, 3, 4, 5].shuffle, [1, 2, 3, 4, 5].sample, [1, 2, 3, 4, 5].sample(2), [1, 2, 3].shuffle(random: Random)
end
r = Random.new(3)
q = r.dup
p [r.rand(100), q.rand(100), r.rand(100), q.rand(100)]
p Random.new_seed.class
p Random.new.seed.class
[0, -1, nil, 0.0, -1.0, 5..1, Float::INFINITY, "x"].each do |bad|
  begin
    Random.new(1).rand(bad)
  rescue => e
    p [bad, e.class, e.message]
  end
end
p rand(5..1)
begin
  rand(1..)
rescue => e
  p [e.class, e.message]
end
class MyRng; def rand(n) = n - 1; end
p [1, 2, 3, 4].shuffle(random: MyRng.new), [1, 2, 3, 4].sample(random: MyRng.new)
p [].sample, [].shuffle, [1].sample, [1].sample(3)
begin; [1].sample(-1); rescue => e; p [e.class, e.message]; end
