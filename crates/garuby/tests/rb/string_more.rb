# String#split (no Regexp), #tr, #bytes, #sum
def t
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end

# split
t { "one two  three".split }
t { "  one two  three  ".split }
t { "  one two  three  ".split(" ") }
t { "  one two  three  ".split(nil) }
t { "  one two  three  ".split(" ", 2) }
t { "  one two  three  ".split(" ", 3) }
t { "  one two  three  ".split(" ", 4) }
t { "  one two  three  ".split(" ", 5) }
t { "  one two  three  ".split(" ", 1) }
t { "  one two  three  ".split(" ", -1) }
t { "  one two  three  ".split(nil, 3) }
t { "a\tb\nc\vd\fe\rf\0g".split.map { |x| x.bytes } }
t { " \t\n ".split }
t { " \t\n ".split(" ", -1) }
t { "a,b,,c,,".split(",") }
t { "a,b,,c,,".split(",", -1) }
t { "a,b,,c,,".split(",", 2) }
t { "a,b,,c,,".split(",", 3) }
t { "a,b,,c,,".split(",", 1) }
t { "a,b,,c,,".split(",", 0) }
t { "a,b,,c,,".split(",", 100) }
t { ",a".split(",") }
t { "a=b=c".split("=", 2) }
t { "abc".split("") }
t { "abc".split("", 2) }
t { "abc".split("", -1) }
t { "abc".split("", 10) }
t { "".split(",") }
t { "".split(",", -1) }
t { "".split(",", 1) }
t { "".split }
t { "".split("") }
t { ",".split(",") }
t { ",".split(",", -1) }
t { "a::b::c".split("::") }
t { "Optcarrot::NES".split("::").last }
t { "aaa".split("a") }
t { "aaa".split("aa") }
t { "aaa".split("aa", -1) }
t { "héllo wörld".split("") }
t { "héllo wörld".split("ö") }
t { "abc".split(1) }
t { "abc".split(",", "a") }
t { "abc".split(",", 1, 2) }
arg, operand = "--frames=180".split("=", 2)
p arg, operand
p "a,b,c".split(",").map { |s| s.to_sym }

# tr
t { "aa".tr("aa", "xy") }
t { "abc".tr("ab", "") }
t { "abc".tr("", "x") }
t { "hello".tr("a-y", "b-z") }
t { "hello".tr("z-a", "x") }
t { "hello".tr("a", "z-a") }
t { "hello".tr("^l", "*") }
t { "hello".tr("^l", "") }
t { "hello".tr("^", "*") }
t { "a^b".tr("^^", "*") }
t { "a-b".tr("-", "_") }
t { "a-b".tr("a-", "_") }
t { "a-b".tr("\\-", "_") }
t { "a\\b".tr("\\\\", "/") }
t { "hello".tr("el", "ip") }
t { "hello".tr("a-z", "A-Z") }
t { "hello".tr("lo", "x-z") }
t { "héllo".tr("é", "e") }
t { "hello".tr("l", "ł") }
t { "hello".tr(1, "x") }
t { "hello".tr("l", 1) }
t { "abc".tr("a-c", "AB") }
t { "abc".tr("^b-c", "AB") }
t { "x-y-z".tr("-", "") }
t { "".tr("a", "b") }
t { :sprite_limit.to_s.tr("_", "-") }
s = "abc"
p s.tr("a", "b").equal?(s), s

# bytes
t { "abc".bytes }
t { "NES\x1a".bytes }
t { "é".bytes }
t { "".bytes }
t { [1, 2, 255, 256, -1].pack("C*").bytes }

# sum
t { "abc".sum }
t { "".sum }
t { "abc".sum(8) }
t { "abc".sum(1) }
t { "abc".sum(0) }
t { "abc".sum(-1) }
t { "abc".sum(100) }
t { ("\xff" * 1000).sum }
t { ("\xff" * 1000).sum(1) }
t { ("\xff" * 1000).sum(62) }
t { "abc".sum("a") }
t { "abc".sum(1, 2) }
p [65, 66].pack("C*").sum
p (0...300).map { |i| i * 7 }.pack("C*").sum
p ([15] * 61440).pack("C*").sum
