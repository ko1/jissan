# (re-1) Regexp objects: errors, warnings, to_s, union, encodings, options
def Warning.warn(m, category: nil) = print(m.sub(/\A.*?:(?=\d+: )/, ''))
def tr = (yield rescue "#{$!.class}: #{$!.message}")
$VERBOSE = nil
E = ["(", ")", "[", "[]", "[a", "a**", "*", "+", "?", "a{2,1}", "a{100001}", "\\", "(?", "(?<", "(?<>a)", "(?<1>a)", "(?<a", "(?<a>", "(?<a-b>x)", "\\k<a>", "\\k<1>", "(a)\\k<2>", "\\k<-1>", "(a)\\k<-1>", "\\g<a>", "\\g<1>", "(?<a>a)\\1", "(?<a>a)(b)\\k<a>",
 "(?<a>\\g<a>)", "(?<a>x)(?<a>y)\\g<a>", "(?<=a*)b", "(?<=a|bc)d", "(?<=(?:a|bc))d", "(?<!(a))b", "(?<=(a))b", "(?<=a(?=b))", "[b-a]", "[a-\\d]", "[\\d-a]", "[a-c-e]", "[a&&]", "[&&a]", "[[:foo:]]", "[[:alpha]]", "[[:alpha:]", "\\p{foo}", "\\p{", "\\pL", "\\p{^Alpha}",
 "(?i", "(?z)", "(?i-m", "(?i-a:x)", "(?(1)a|b)", "(a)(?(1)b|c|d)", "(?(x)a)", "(?<n>a)(?(1)b)", "(?~", "(?#", "(?#a)b", "a]", "[a]]", "[]a]", "[^]a]", "[-a]", "[a-]", "[a[b]c]", "[a&&&b]", "[aa]", "[a-ca]", "[\\w\\d]", "[a--]", "[[a]-b]", "\\x", "\\xg", "\\u12", "\\u{}", "\\u{110000}", "\\u{41 42}", "\\u{d800}", "\\M", "\\M-", "\\M-a", "\\C-a", "\\ca", "\\c", "\\xff", "é\\xff", "\\377", "\\400", "\\8", "\\18", "\\0", "\\q", "\\y", "a{,3}", "a{,}", "a{1", "{", "a{1,2}{3}", "(?:a+)+", "(?:a?)*", "(?:a*)?", "(?:a+)?", "(?:a??)*", "(?:a*?)+", "a+*", "\\z*", "^*", "\\b+", "(?=a)*", "(?:)*", "\\R", "\\X", "\\K", "a\\Kb", "/", "a/b", "\\/", "\n", "\t", "\e", "é", "日", "(?a)\\w", "(?u)\\w", "(?d)\\w", "(?au)x", "(?<é>a)\\k<é>", "x #c", "(?x) a #c", "(?x: a b #c\n)", "\\p{Script=Greek}", "\\p{Greek}", "\\p{Age=6.0}", "\\p{In_Basic_Latin}", "\\p{InBasicLatin}", "\\p{Block=Basic_Latin}", "\\p{Emoji}", "\\p{L}", "\\p{Letter}", "\\p{Lu}", "\\p{scx=Grek}", "\\p{Script_Extensions=Greek}", "\\p{ASCII}", "\\p{Any}", "\\p{Assigned}", "\\p{word}", "\\p{punct}", "\\p{Grapheme_Cluster_Break=Extend}", "(((((((((((a)))))))))))\\11", "(a)\\2", "\\1(a)", "(?<x>.)\\k<x+0>", "\\k<x+>", "(?>a", "(?'a'b)", "(?'a", "(?&a)", "(?P<a>b)", "(?R)", "a{0}", "(a){0}\\g<1>", "a|*", "a|", "|", "(|)", "()", "(?:)", "(?i:a)b", "(?m-ix:a)", "(?mix)a", "(?-mix:a)(b)"]
E.each_with_index do |s, i|
  [0, 7].each { |o| puts "#{i} #{s.inspect} #{o} #{tr { r = Regexp.new(s, o); [r, r.to_s, r.source, r.options, r.encoding, r.fixed_encoding?, r.names, r.named_captures, Regexp.linear_time?(r), r.casefold?, r == Regexp.new(s, o), r.hash == Regexp.new(s, o).hash, Regexp.new(r.to_s) == r].inspect }}" }
  puts "#{i} lit #{tr { eval("/#{s}/").inspect }.sub(/\A(SyntaxError).*/m, '\1') rescue $!.class}"
  puts "#{i} n #{tr { Regexp.new(s, Regexp::NOENCODING).inspect }} #{tr { Regexp.new(s.b).inspect }} #{tr { Regexp.new(s, Regexp::FIXEDENCODING).encoding }}"
rescue SyntaxError
  puts "#{i} lit SyntaxError"
end
$VERBOSE = true
%w<a] [a]] []a] [a-c-e] [aa] [a--z] (?:a*)* (?:a+)? \\q [a&&-b]>.each { |s| tr { Regexp.new(s) } }
eval("/[bb]/")
$VERBOSE = false
puts tr { Regexp.union }, tr { Regexp.union("a.b", /c/i) }.inspect, tr { Regexp.union(/a/) }.inspect, tr { Regexp.union(["é", /b/m]) }.inspect, tr { Regexp.union("é", "\xff".b) }, tr { Regexp.union(:a) }.inspect, tr { Regexp.union(1) }, tr { Regexp.union(["a", :b]) }, tr { Regexp.union("a\nb", "#") }.inspect
puts tr { Regexp.escape("a.b*c\n\t é#-[]{}()|^$\\?+ \v\f\r") }, tr { Regexp.escape(:"a b") }, tr { Regexp.escape(1) }
puts tr { Regexp.new("a", "imx").inspect }, tr { Regexp.new("a", "q") }, tr { Regexp.new("a", true).inspect }, tr { Regexp.new("a", nil).inspect }, tr { Regexp.new("a", :i).inspect }, tr { Regexp.new(/a/i, 0).inspect }, tr { Regexp.new }, tr { Regexp.new(1) }, tr { Regexp.new("a", 0, 1) }, tr { Regexp.new("a", 0, 1, 2) }
puts tr { Regexp.new("a", timeout: 1.5).timeout }, tr { Regexp.new("a", timeout: -1) }, tr { Regexp.new("a", timeout: 0) }, tr { Regexp.new("a", foo: 1) }, tr { Regexp.new("a").timeout.inspect }, tr { Regexp.timeout = 3; Regexp.timeout }, tr { Regexp.timeout = -1 }, tr { Regexp.timeout = nil; Regexp.timeout.inspect }, tr { Regexp.timeout = "x" }
puts tr { Regexp.new("(a*)*\\1b?c", timeout: 0.05) =~ "a" * 40 + "d" }
puts tr { Regexp.try_convert(/a/).inspect }, tr { Regexp.try_convert("a").inspect }, tr { /a/ =~ nil }.inspect, tr { /a/ =~ 1 }, tr { /a/ =~ :abc }, tr { /a/.match(nil).inspect }, tr { /a/.match }, tr { /a/.match?(nil) }, tr { /a/ === 1 }, tr { /a/ === :a }, tr { /a/.match("ba", -1).inspect }, tr { /a/.match("ba") { |m| m[0] * 2 } }.inspect, tr { "ba" =~ "a" }, tr { "ba".match("(") }, tr { "ba".match(1) }, tr { "a".sub(1, "") }, tr { "a" =~ Object.new }.inspect
$_ = "xay"; puts tr { ~/a/ }, $~.inspect
class R2 < Regexp; def initialize(a, b) = super(a + b); end
puts tr { R2.new("a", "b").inspect }, R2.new("a", "b").class, R2.new("a", "b").frozen?, /a/.frozen?, Regexp.new("a").frozen?, tr { /a/.dup.frozen? }, tr { /a/.clone.inspect }, tr { Regexp.allocate.source }, tr { /a/.send(:initialize, "b") }
puts tr { "a".b.force_encoding("UTF-16LE") =~ /a/ }, tr { "\xff" =~ /a/ }, tr { "\xff".b =~ /\xff/n }.inspect, tr { "é" =~ /\xff/n }.inspect, tr { "é".b =~ /é/ }, tr { "é".encode("ISO-8859-1") =~ /\w/ }.inspect, tr { "abc".encode("UTF-16LE") =~ Regexp.new("b".encode("UTF-16LE")) }.inspect
3.times { |i| p(/#{i}/o) }
x = "a.b"; p(/#{x}|#{Regexp.escape(x)}/, /#{x}/i, /\/#{x}/, /#{/a/i}b/, /a#{}b/, /(?<q>#{x})/)
if /(?<yr>\d+)-(?<mo>\d+)/ =~ "2024-06" then p yr, mo end
/(?<yr>\d+)/ =~ "zz"; p yr
"abcdefghijkl" =~ /(.)(.)(.)(.)(.)(.)(.)(.)(.)(.)(.)/; p $10, $11, $12, defined?($11), defined?($12)
case "foo42" when /(\d+)/ then p $1 end
p "x".then { |s| s =~ /x/; $~ }, $~&.begin(0)
