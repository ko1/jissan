# Float::INFINITY.step(Float::INFINITY, 1) { } yields nothing (CRuby: (end - beg) is NaN, the count is 0)
#   actual (garuby 766e19c): NoMethodError '__fstep_size' once enumx.rb was loaded by Enumerator::Chain; after that, an endless loop
#   expected: []
i = Float::INFINITY
r = nil
1000.times do |k|
  got = []
  i.step(i, 1) { |x| got << x }
  (-i).step(-i, -1) { |x| got << x }
  r = [got, 1.step(i, 2).first(2), 1.0.step(by: -1, to: -i).first(2)]
end
p r
