# The first CompatibilityError loads encoding.rb in the middle of a method: what the program has
# is there after it (enc-1, 2026-12-24).
x = "é" + "a"
y = ("\xff" + "b").b
r = [1, 2].map do |i|
  "#{x}#{i}#{y}"
rescue => e
  [e.class, e.message, x + i.to_s, y.bytes]
end
p r, x, y, [x, y].each { |s| s << "z" }
p ([x, y].join rescue $!.message), (x.sub("a", y) rescue $!.message), (x.index(y) rescue $!.message), ("%s%s" % [x, y] rescue $!.message)
