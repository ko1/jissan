# The value of while / until: nil, or what `break v` gives; `next v` evaluates v; `redo`
# runs the body again without the condition.
p(while true do break 5 end)
p(while true do break end)
p(while false do end)
i = 0
p(until i > 3 do i += 1; next 9 end)
p(while true do break 1, 2 end)
post = begin; break :post if true; end while true
p post
r = while true
  begin
    break :in_ensure
  ensure
    puts "ensure"
  end
end
p r
x = [1, 2].each do |e|
  i = 0
  v = while true
    i += 1
    break i * e if i > 2
  end
  p v
end
log = []
i = 0
while i < 3
  i += 1
  log << i
  if i == 2 && log.size < 4
    log << :redo
    redo
  end
end
p log
j = 0
begin
  j += 1
  redo if j < 3
end while false
p j
k = 0
until k >= 2
  k += 1
  next if k == 1
  p [:until, k]
end
count = 0
res = [1, 2].map do |v|
  count += 1
  redo if count == 1
  [v, count]
end
p res
n = 0
p((1..1).each { |v| n += 1; redo if n < 3; p [:block, n] })
