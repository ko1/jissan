# chomp / chop / strip family (no frozen strings, no character selectors)
p "abc\r\r".chomp("\n")
p "abc\r\n".chomp("\n")
p "abc\n".chomp("\n")
p "abc\r".chomp("\n")
p "abc\r\n\r".chomp("\n")
p "abc\r\n".chomp
p "abc\n\n".chomp
p "abc\r\n\r\n".chomp("")
p "abc\n\r\n\n".chomp("")
p "abc\r".chomp("")
p "hello".chomp("lo")
p "abcabc".chomp("abc")
p "abc".chomp("")
p "abc".chomp(nil)
p "abc".chomp("x")
p "abc".chomp("\r\n")
p "abc\r\n".chomp("\r\n")
p "".chomp
p "日本語".chomp("語")
s = "abc\n".dup
p s.chomp!
p s
p s.chomp!
p s.chomp!("c")
p s
p "ab\r\n".dup.chomp!(nil)
p "abc".chop
p "ab\r\n".chop
p "ab\n".chop
p "ab\r".chop
p "".chop
p "日本語".chop
s = "abc".dup
p s.chop!
p s
p "".dup.chop!
p "  hi  ".strip
p "\t\n\v\f\r hi \0".strip
p "\0 hi".lstrip
p "hi \0 ".rstrip
p "   ".strip
p "".strip
p "  x ".lstrip
p "  x ".rstrip
s = "  x ".dup
p s.strip!
p s
p s.strip!
p s.lstrip!
p s.rstrip!
s = " y ".dup
p s.lstrip!
p s
p s.rstrip!
p s
begin; "abc".chomp("a", "b"); rescue ArgumentError => e; p e.message; end
begin; "abc".chomp(1); rescue TypeError => e; p e.message; end
begin; "abc".chop(1); rescue ArgumentError => e; p e.message; end
class ToStr; def to_str = "bc"; end
p "abc".chomp(ToStr.new)
class BadStr; def to_str = 1; end
begin; "abc".chomp(BadStr.new); rescue TypeError => e; p e.message; end
