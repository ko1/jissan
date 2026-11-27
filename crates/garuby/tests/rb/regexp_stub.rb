# The stopgap Regexp (src/regexp_stub.rs): what Optcarrot needs and its straightforward neighbours.
p("-bf" =~ /\A-(\w{2,})\z/)
p($1)
p($~)
p("-f" =~ /\A-(\w{2,})\z/)
p($~)
p($1)
p("--benchmark" =~ /\A-(\w{2,})\z/)
p(/b+/ =~ "aabbbcc")
p($&, $`, $')
p(/(a)|(b)/.match("xb").to_a)
p(/(a)|(b)/.match("xb").captures)
m = /(?<y>\d+)-(?<m>\d+)/.match("on 2026-11 ok")
p(m[:y], m["m"], m[0], m.pre_match, m.post_match, m.names)
p(m.begin(0), m.end(:m))
p(m)
p(/x/ =~ "abc")
p(/x/.match("abc"))
p(/ab?c/.match?("ac"), /ab?c/.match?("adc"), "abc".match?(/b/))
p(/a.c/ === "abc", /a.c/ === "a\nc", /a.c/m === "a\nc", /a.c/ === 1)
p(/A/i =~ "xxa")
p(/^b$/ =~ "a\nb\nc")
p(/\Ab$/ =~ "a\nb\nc")
p(/c\z/ =~ "ab\nc", /b\Z/ =~ "ab\n", /b\z/ =~ "ab\n")
p(/\bfoo\b/ =~ "a foo b", /\bfoo\b/ =~ "afoob", /\Boo\B/ =~ "afoob")
p(/[a-c]+/.match("xxabcabcd")[0], /[^a-c]+/.match("abxyzc")[0], /[\d\s]+/.match("a1 2b")[0], /[[:upper:]]+/.match("abCDe")[0])
p(/a{2}/.match("aaaa")[0], /a{2,}/.match("aaaa")[0], /a{,2}/.match("aaaa")[0], /a{1,3}?/.match("aaaa")[0], /x{/.match("x{")[0])
p(/<.+>/.match("<a><b>")[0], /<.+?>/.match("<a><b>")[0], /<.*?>/.match("<a><b>")[0])
p(/(\w)\1/.match("abccd")[0], /(a|ab)(c|bcd)(d*)/.match("abcd").to_a)
p(/foo(?=bar)/.match("foobar foobaz")[0], /foo(?!bar)/.match("foobar foobaz").begin(0))
p(/(?:ab)+/.match("ababab")[0], /(a*)*b/.match("aaab")[0], /(a*)+$/.match("aaa")[0])
p(/a b # comment
   c/x.match("abc")[0], /(?i:a)b/.match("Ab")[0], /(?i)ab/.match("AB")[0], /(?i:a)b/.match("AB"))
p(/\//.source, /a\/b/.inspect, /a/mix.inspect, /a/i.to_s, /a/.to_s, /a/mix.to_s)
p(Regexp.new("a.c") =~ "xabc", Regexp.new("A", Regexp::IGNORECASE).match?("a"), Regexp.new(/ab/i).options)
p(Regexp.escape("a.b*c"))
x = "b+"
p(/a#{x}c/ =~ "xabbbc", /#{/a/i}b/ =~ "Ab", /#{/a/i}b/ =~ "AB")
p(/a/ == /a/, /a/ == /a/i)
p("é-é" =~ /-/, "日本語" =~ /本/, /./.match("日本語")[0], "日本語".match(/語/).begin(0))
p("abc" !~ /b/, "abc" !~ /x/)
case "hello world"
when /^bye/ then p(:bye)
when /o (w)or/ then p([:hi, $1])
end
p("abcabc".match(/b/, 3).begin(0), /b/.match("abcabc", 3).begin(0))
p("xyz".match("y")[0])
p(nil =~ /a/, /a/ =~ nil, $~)
p(Regexp.last_match(0), "q" =~ /q/, Regexp.last_match(0))
def m1(s)
  s =~ /(\d+)/
  $1
end
p(m1("a12b"))
f = Fiber.new do
  p($~)
  "zz" =~ /z/
  Fiber.yield($~[0])
end
"xx" =~ /x/
p(f.resume, $~[0])
begin
  Regexp.new("(a")
rescue RegexpError => e
  p(e.class)
end
begin
  "a" =~ "a"
rescue TypeError => e
  p(e.message)
end
