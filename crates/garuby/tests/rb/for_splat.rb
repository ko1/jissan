# for *a in c: each element as `*a = x`; for * in c.
for *a in [[1, 2], [3], 5, nil, []]
  p a
end
p a
for * in [1, 2]
end
n = 0
for *@iv in [[7, 8]]
  n += 1
end
p @iv, n
for a, *b in [[1, 2, 3], 4]
  p [a, b]
end
