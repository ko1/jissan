# $~ is the method frame's: blocks, lambdas, define_method, eval and escaped procs share it; a fiber has its own.
# $~ per frame probes
$~ = nil
def set(s) = s =~ /../
def show = $~
"qq" =~ /q/; set("zz"); p 1, $~
p show
p 2, [1].map { "bb" =~ /b/; $~ }, $~
l = -> { "ll" =~ /l/ }; l.call; p 3, $~
define_method(:bm) { "bm" =~ /bm/; $~ } rescue self.class.send(:define_method, :bm) { "bm" =~ /bm/; set("xx"); $~ }
p 4, bm, $~
"aa" =~ /a/
Fiber.new { p 5, $~; "ff" =~ /f/; p $~ }.resume
p $~
def pr = ("pp" =~ /p/; proc { $~ })
x = pr
set("yy"); GC.start
p 6, x.call
"oo" =~ /o/
p 7, "a-b".split(/-/), $~
"a-b".partition(/-/); p 8, $~
"a-b".rpartition(/b/); p $~
"a-b".index(/a/); p $~
"a-b".slice(/-/); p $~
"a-b".start_with?(/a/); p $~
"a-b".start_with?(/b/); p $~
"zz" =~ /z/
p 9, %w[ab c].grep(/a(b)/), $~
p %w[ab c].grep(/a(b)/) { $1 }, $~
"zz" =~ /z/
p 10, %w[ab c].any?(/a(b)/), $~
p %w[ab c].all?(/a(b)/), $~
case "xy"; when /x/ then p $~; end
p 11, "abc".gsub(/b/) { set("hh"); $~[0] * 2 }, $~
eval('"ev" =~ /ev/'); p 12, $~
p eval("$~")
b = binding; b.eval('"bi" =~ /bi/'); p $~
"sy" =~ /sy/
p 13, Regexp.last_match, Regexp.last_match(0)
[/a/, /b/].each { |r| "ab" =~ r }; p $~
$~ = nil; p 14, $~, $1; "aa" =~ /a/; p $~
def kw(a = ("dd" =~ /d/; $~)) = [a, $~]
p 15, kw, $~
class Foo; "cc" =~ /c/; p 16, $~; end
p $~
x = "nn" =~ /n/ ? [$~, set("mm"), $~] : 0; p 17, x
p "abc".scan(/./) { set("kk") }, $~
"aa" =~ /a/
p 18, "x".match?(/x/), $~
Time.at(0).strftime("%Y"); "12".hex; p $~
def rec(n) = (n.to_s =~ /\d/; rec(n - 1) if n > 0; $~[0])
p 19, rec(3)
def yy = ("in" =~ /in/; yield; $~)
"out" =~ /out/
p 20, yy { p $~; "blk" =~ /blk/ }, $~
p 21, [3].each_with_index.map { |a, i| "ei" =~ /ei/ }, $~
"a" =~ /a/; ->{ [1].each { "ne" =~ /ne/ } }.call; p 22, $~
"a" =~ /a/; instance_eval { "ie" =~ /ie/ }; p $~
"a" =~ /a/; instance_eval '"is" =~ /is/'; p $~
"a" =~ /a/; Fiber.new { [1].each { "fi" =~ /fi/ }; p $~ }.resume; p 23, $~
"a" =~ /a/; e = Enumerator.new { |y| "en" =~ /en/; y << 1; p $~ }; e.next; p 24, $~
def lm = ->{ $~ }
"a" =~ /a/; p 25, lm.call
p 26, (->{1} == ->{1}), "s".then { |s| s =~ /s/; $~ }
alias $m $~
"al" =~ /al/; p 27, $m; $m = nil; p $~
p defined?($~), defined?($1), defined?($&)
"al" =~ /a(l)/; p defined?($1), defined?($2)
"a" =~ /a/;"b".tap { _1 =~ /b/ }; p 28, $~
"a" =~ /a/; "b".sub(/b/, "c"); p $~; "b".sub(/x/, "c"); p $~
"a" =~ /a/; "b" =~ /(?<nm>b)/; if /(?<nm>b)/ =~ "b"; p nm, $~; end
"a" =~ /a/; (p :x if "zz".=~(/q/)); p $~
"a" =~ /a/; "b".send(:=~, /b/); p 29, $~
"a" =~ /a/; "b".method(:=~).call(/b/); p $~
"a" =~ /a/; %w[b].each(&"b".method(:match)) rescue p $!; p $~
"a" =~ /a/; [/b/].map(&"b".method(:match)); p $~
"a" =~ /a/; p "b".to_sym.match(/b/), $~
"a" =~ /a/; "abc"[/b/]; p $~; s = +"abc"; s[/c/] = "d"; p $~; s.slice!(/a/); p $~
# more
p 30
def helper(s) = s =~ /(.)(.)/
define_method(:dm) { |s| s =~ /(..)/; helper("zz"); GC.start; $1 }
p dm("abc"), dm("def")
def mkp = ("mk" =~ /mk/; [proc { $~ }, -> { $~ }, binding])
a = 20.times.map { mkp }; GC.start; 200.times { helper("qq") }; GC.start
p a.map { |x, y, z| [x.call, y.call, z.eval("$~")].map(&:to_a) }.uniq
def nest = ("ne" =~ /ne/; -> { -> { "in" =~ /in/ }.call; $~ }.call.then { |m| [m, $~] })
p nest
l2 = ->(s) { [1].each { s =~ /./ }; [$~, [2].map { $~ }] }
"top" =~ /top/; p l2.call("x"), $~
f = Fiber.new { |x| x =~ /./; y = Fiber.yield($~); p $~; [1].each { y =~ /./ }; $~ }
"top" =~ /top/; p f.resume("a"), $~; p f.resume("b"), $~
def rec2(n, &b) = n == 0 ? b.call : rec2(n - 1, &b)
"top" =~ /top/; rec2(50) { "deep" =~ /deep/ }; p $~
p %w[a b].each_with_object([]) { |s, m| s =~ /./; m << $~[0] }, $~
p %w[ab cd].grep(/(.)$/) { [$~, $1] }, $~
p %w[ab cd].grep_v(/a/) { $~ }, $~
p [:ab, 1, nil].grep(/a/), { a: 1 }.grep(Array), (1..5).grep(2..3), (1..5).grep(2..3) { _1 * 2 }, (1..5).grep_v(2..3) { _1 * 2 }
p [[1, 2], [3, 4]].grep(Array) { |x, y| y }, [[1, 2]].each_with_index.grep(Array) { |x, y| [x, y] }
"a" =~ /a/; p "b".then { it =~ /b/; $~ }, $~
class MM; def method_missing(n, *) = n.to_s =~ /(f)/ ? $1 : super; def respond_to_missing?(*) = true; end
"a" =~ /a/; p MM.new.foo, $~
def opt(s, a = s =~ /x/, b = $~) = b
p opt("x")
def ens(s) = (begin; s =~ /e/; ensure; helper("qq"); end; $~)
p ens("e")

begin; $~ = 1; rescue TypeError => e; p e.message; end
def swap = ($~ = "sw".match(/s/); [$~, $&, $', $`])
"a" =~ /a/; p swap, $~
p [1, 2].sum { |i| i.to_s =~ /\d/; $~[0].to_i }
p "x1y2".gsub(/\d/) { ($& .to_i + 1).to_s }, "x1".sub(/(?<d>\d)/) { $~[:d] * 2 }, "a-b".tr("-", "+").sub(/\+/) { helper("mm"); $& }
Struct.new(:a).new(1).instance_eval { "st" =~ /st/ }; p $~
o = Object.new; def o.each = (yield "e1"; yield "e2"); o.extend(Enumerable)
p o.grep(/(\d)/) { $1 }, o.map { |x| x[/\d/] }, $~, o.any?(/2/), $~
