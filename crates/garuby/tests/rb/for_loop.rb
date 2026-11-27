# for x in c: c.each with x and the body's variables in the scope around.
o = Object.new
def o.each; yield 1, 2; yield [3, 4]; yield 5; end
for a in o; p a; end
for a, b in o; p [a, b]; end
for a, *r in o; p [a, r]; end
for @x in [1]; end
p @x
for $g in [2]; end
p $g
h = {}
for h[:k] in [3]; end
p h
for q in []; end
p q
r = for z in [1, 2]; inner = z * 10; end
p r, z, inner
p(for w in [1, 2]; break 9; end)
for i in 1..4
  next if i == 2
  break if i == 4
  p i
end
s = 0
for i in [1, 2, 3]
  [10].each { |t| s += i * t }
end
p s
def m(list)
  for e in list
    return e if e > 1
  end
  :none
end
p m([1, 2, 3]), m([0])
def nested
  acc = []
  [1, 2].each do |x|
    for y in [x, x * 10]
      acc << [x, y]
      for k in [y]; acc << k; end
    end
  end
  acc
end
p nested
x = 0
pr = nil
for v in [5]
  pr = -> { v + x }
end
x = 1
p pr.call
def with_yield
  for e in [1, 2]; yield e; end
end
with_yield { |e| p e }
begin
  for i in [1]; raise "boom #{i}"; end
rescue => e
  p e.message
end
for k, v in {a: 1, b: 2}; p [k, v]; end
class T; attr_accessor :x; end
t, n = T.new, nil
for t&.x in [7, 8]; end
p t.x
for n&.x in [7]; end
class E; def each; yield 1; yield; yield 2, 3; end; end
for z in E.new; p z; end
for z1, z2 in E.new; p [z1, z2]; end
