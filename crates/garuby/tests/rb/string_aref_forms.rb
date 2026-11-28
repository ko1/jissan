s = "hello world"
p s[0], s[-1], s[11], s[-12], s[4]
p s[1, 3], s[-5, 3], s[11, 2], s[12, 2], s[0, 0], s[3, -1], s[-20, 2], s[6, 100]
p s[1..3], s[1...3], s[-5..], s[..2], s[...2], s[2..-2], s[5..1], s[11..], s[12..], s[-3..-1], s[0..100]
p s["wor"], s["zzz"], s[""]
p s.slice(1, 2), s.slice(2..3), s.slice(0)
u = "héllo→x"
p u[1], u[1, 3], u[2..4], u[-2, 2]
p "".[](0), ""[0, 1], ""[0..], ""[1..]
begin
  s[1, 2, 3]
rescue ArgumentError => e
  puts e.message
end
begin
  s[:a]
rescue TypeError => e
  puts e.message
end
begin
  s[1, "x"]
rescue TypeError => e
  puts e.message
end
