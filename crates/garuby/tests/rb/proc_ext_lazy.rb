f = proc { |x| x + 1 }
g = proc { |x| x * 2 }
p((f >> g).call(3))
p((f << g).call(3))
m = 1.method(:+)
p((m >> g).call(3))
p((m << g).call(3))
p m.curry[2]
add = ->(a, b) { a + b }
p add.curry[1][2]
begin
  f.nosuch
rescue NoMethodError => e
  puts e.class
end
