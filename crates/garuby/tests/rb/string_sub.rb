# String#sub / gsub / sub! / gsub!: String or Regexp pattern; String, Hash or block replacement
def t(tag)
  r = yield
  puts "#{tag}: #{r.inspect}"
rescue Exception => e
  puts "#{tag}: #{e.class}: #{e.message}"
end

t(1) { "hello".sub("l", "L") }
t(2) { "hello".gsub("l", "L") }
t(3) { "hello".gsub(/l/, "<\\0>") }
t(4) { "hello".gsub(/(l)(l)?/, "[\\2\\1\\&]") }
t(5) { "hello".sub(/(?<x>l)/, "<\\k<x>>") }
t(6) { "hello".sub("l", "\\\\") }
t(7) { "hello".gsub("l", "\\`|\\'") }
t(8) { "hello".sub(/(h)|(z)/, "\\+") }
t(9) { "abc".sub(/b/, "\\k<oops>") }
t(10) { "abc".sub(/b/, "\\k<x") }
t(11) { "ab".gsub(/b/, "\\k") }
t(12) { "hello".gsub(/l/, "l" => "1") }
t(13) { "hello".gsub("l", "l" => nil) }
t(14) { "hello".gsub("l", Hash.new { |h, k| k.upcase }) }
t(15) { "hello".gsub("l") { |m| m.bytes[0].to_s } }
t(16) { "hello".sub("l") { $~[0] + "!" } }
t(17) { "hello".gsub(/(l)/) { $1.upcase + $~.begin(0).to_s } }
t(18) { "hello".gsub("") { "-" } }
t(19) { "hello".gsub("", "-") }
t(20) { "héllo".gsub(//, "-") }
t(21) { "abc".gsub(/x*/, "-") }
t(22) { "abc".gsub(/b*/, "-") }
t(23) { "aaa".gsub(/\Aa|a\z/, "-") }
t(24) { "a.b.c".gsub(".", "-") }
t(25) { "hello".gsub("(l)", "x") }
t(26) { "hello".gsub(42, "L") }
t(27) { "hello".gsub("l", 42) }
t(28) { "hello".gsub }
t(29) { "hello".gsub("l", "x", "y") }
t(30) { "hello".sub("l") }
t(31) { "hello".gsub("l").to_a }
t(32) { "hello".gsub(/l/).map { |m| m.upcase } }
t(33) { "aaa".gsub(/a/).with_index { |m, i| i.to_s } }
t(34) { s = +"hello"; [s.sub!(/l/) { |m| m.upcase }, s] }
t(35) { s = +"hello"; [s.gsub!("l", "L"), s] }
t(36) { s = +"hello"; [s.sub!("z", "y"), s, $~] }
t(37) { s = +"hello"; [s.gsub!(/z/) { "q" }, s] }
t(38) { s = +"hello"; s.gsub!(/l/) { "L" }; [s, $~[0], $~.pre_match] }
t(39) { "hello".gsub(/l/, "L"); $~ }
t(40) { "xyz".gsub(/q/, "L"); $~ }
t(41) { "hello".gsub("l") { 7 } }
t(42) { "a1b2c3".gsub(/\d/) { |d| (d.to_i * 2).to_s } }
t(43) { "hello world".gsub(/o/) { break :broke } }
t(44) { "あいう".gsub("い") { |m| m * 2 } }
t(45) { "a-b".sub(/(?<x>-)|(?<y>z)/, "[\\k<y>]") }

# a block that allocates a lot (the collector moves things meanwhile)
t(50) {
  junk = []
  r = ("abc" * 30).gsub(/b/) { |m| junk << Array.new(200) { |i| "x#{i}" }; m.upcase + junk.size.to_s }
  [r.size, r[0, 12], junk.size]
}
t(51) {
  h = Hash.new { |hh, k| Array.new(100) { |i| "s#{i}" }; k * 2 }
  ("a-" * 40).gsub(/a/, h).size
}
t(52) {
  s = +("ab" * 50)
  s.gsub!(/a/) { Array.new(50) { |i| "y#{i}" }; "Z" }
  s[0, 8]
}
