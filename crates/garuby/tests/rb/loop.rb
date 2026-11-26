i = 0
s = 0
while i < 10
  i += 1
  next if i == 3
  break if i > 8
  s = s + i * 2
end
p s
p i

a = 1
b = 2
n = 0
until n >= 5
  t = a
  a = b
  b = t
  n += 1
end
p a
p b
