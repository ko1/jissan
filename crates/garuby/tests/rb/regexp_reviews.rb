# (re-1) What two reviews and rubyharness found in the methods of Regexp, MatchData and String.
$VERBOSE = nil
def t = p((yield rescue [$!.class, $!.message]))
def m0 = /x/ =~ "x"
[[:index,10],[:index,-10],[:rindex,-10],[:rindex,10],[:byteindex,10],[:byteindex,-10],[:byterindex,-10],[:byterindex,10],[:match,10],[:match,-10],[:match?,10],[:index,1],[:rindex,0]].each { |m,i| /x/ =~ "x"; t { ["ab".send(m, /b/, i), $~&.to_a] } }
[[:index,10],[:rindex,-10]].each { |m,i| /x/ =~ "x"; t { ["ab".send(m, "b", i), $~&.to_a] } }
/x/=~"x"; t { ["ab"[/b/,5], $~&.to_a] }
/x/=~"x"; t { ["ab".slice!(/q/) , $~&.to_a] }
u=Regexp.allocate
t{u==u}; t{u==Regexp.allocate}; t{u==/a/}; t{/a/==u}; t{u.eql?(1)}; t{u===1}; t{u==="a"}; t{u===nil}; t{u=~nil}; t{u=~"a"};t{u=~1}; t{$_=nil; ~u}; t{$_="a"; ~u}; t{u.match?(nil)}; t{u.match(nil)}; t{u.match("a")}; t{u.hash}
class R2<Regexp; def match(*a,&b) = [:mine,a,b&.call]; def match?(*a)=[:m,a]; def =~(o)=[:eq,o]; end
r=R2.new("a"); t{"a".match(r)}; t{"a".match(r,1){3}}; t{"a".match?(r)}; t{"a"=~r}; t{"a".index(r)}; t{"a"[r]}; t{"a".match("a",0){|m|m.regexp}}
t{:a.match(r)}
a="ab".match(/a/); h={a=>1}; t{h["ab".match(/a/)]}; t{a.hash=="ab".match(/a/).hash}; t{[a,"ab".match(/a/)].uniq.size}
t{MatchData.allocate}; t{MatchData.new}; t{MatchData.respond_to?(:allocate)}
t{Regexp.new('(a)\g<+0>')}; t{Regexp.new('(a)\g<-0>')};t{Regexp.new('(a)\k<-0>')};t{Regexp.new('(a)\k<0>')}
[1.0 / 3, 1e-10, 1e-9, 2**70, 0.5, Rational(1, 3)].each { |x| t { Regexp.new("a", timeout: x).timeout } }
# `/o` of an eval is of that eval
t { 3.times.map { |i| eval('/e#{i}/o') } }
class A; X = "a"; end
class B; X = "b"; end
[A, B].each { |k| k.class_eval('def self.re = /\A#{self::X}\z/o') }
t { [A.re, B.re, A.re.equal?(A.re)] }
# a literal of an eval is of that eval too, and the same object each time that code runs
t { a, b = 2.times.map { eval("-> { /lit/ }") }; [a.call.equal?(a.call), a.call.equal?(b.call), eval("/x/").equal?(eval("/x/"))] }
# `=~` is where the match was tried, `\K` moves its start
t { ["xfoobar" =~ /foo\Kbar/, /a*\Kb/ =~ "aaaab", "aaaab".index(/a*\Kb/), $~.begin(0)] }
# foldings to several characters in UTF-16 and UTF-32
%w[UTF-16LE UTF-32BE].each { |e| u = ->(x) { x.encode(e) }; t { [Regexp.new(u["ﬃ"], true).match?(u["ﬃ"]), Regexp.new(u["ssss"], true).match?(u["ßß"]), Regexp.new(u["ﬃ"], true).match?(u["ffi"])] } }
# replacements, blocks that change the String
t { "abc".gsub(/(b)/, '[\k<1>]') }
o = Object.new
def o.to_hash = { "b" => "H" }
t { "abc".gsub(/b/, o) }
t { s = +"abcabc"; s.scan(/b/) { s.replace("zz") } }
t { s = +"a,b,c"; s.split(/,/) { s.clear } }
t { "ab".sub(/a/) { "zz" =~ /z/; "q" }; $~ }
t { "ab".gsub(/a/) { "zz" =~ /z/; "q" }; $~ }
t { "a".sub }; t { "a".gsub }; t { "a".sub(/a/) }; t { "a".sub(1, 2, 3) }
t { Regexp.new("a", 2**40) }; t { Regexp.new("a", "i\0") }
t { m = /a/.match("a"); m.singleton_class; m.inspect }
t { /a/.match("a").end(2.5) }
t { s = "abc".freeze; m = s.match(/b/); [m.string.equal?(s), m.pre_match, m.post_match, $`, m.to_a, m.offset(0), m == "abc".match(/b/)] }
t { s = "é" * 3 + "b"; s.freeze; s =~ /b/; GC.start; [$~.begin(0), $~.pre_match, $~.string] }
require "strscan"
s = StringScanner.new("Fri Dec 12 1975")
t { [s.scan(/(\w+) (\w+)/), s.values_at(0, -1, 5, -4), s[-3], s[-4]] }
t { s.scan(1) }; t { s.scan_until(nil) }; t { StringScanner.new(1) }; t { s.peek(-1) }
# a String is looked for by bytes, from the middle of a character too
%w[scan_until skip_until exist? check_until].each do |m|
  t { x = StringScanner.new("éaéb"); x.get_byte; [x.send(m, "b"), x.pos, x.matched, x.pre_match, x.send(m, "é"), x.send(m, "q")] }
end
x = StringScanner.new("abc")
x.scan(/(a)(b)/)
[nil, "a", -1, 0, 1.7, 5].each { |n| t { x.peek(n) } }
[0..1, "a", :a, nil, 1.9, -1, -9, 7].each { |i| t { x.values_at(i) } }
t { StringScanner.new("é").scan("\xff".b) }
t { s = StringScanner.new("ab"); s.scan(/(?<x>q)/); s.named_captures }
t { StringScanner.new("a\x00\xffあ") }; t { s = StringScanner.new("abcdefgh"); s.pos = 6; s }
# a long list of words is compiled in proportion to its length
t { words = (1..30_000).map { |i| "w#{i}x" }; r = Regexp.new(words.join("|")); [r.match("  w29999x")[0], r.match?("nothing")] }
class << Regexp; def new(*a) = [:mine, *a]; end
t { Regexp.new("a") }
class << Regexp; remove_method :new; end
t { [Regexp.new("a"), Regexp.new("a").frozen?] }
class Regexp; def match(*) = :redefined; end
t { "a".match(/a/) }
