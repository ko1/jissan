s = +""
s[0] = "Z"
p s
s = +"ab"
s[2] = "Z"
p s
s = +"éλ"
s[2] = "あ"
s[-1] = "β"
p s
begin
  s[4] = "!"
rescue IndexError => e
  puts e.message
end
