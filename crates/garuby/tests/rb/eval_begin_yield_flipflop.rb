# BEGIN { }, a yield outside of a method, and flip-flops in the code of an eval.
def t(n) = (r = begin; yield; rescue Exception => e; [e.class, e.message.lines.last.chomp]; end; puts "#{n}: #{r.inspect}".gsub(%r{/\S*/(?=eval_begin)}, ""))
t(1) { eval("BEGIN { $x = 1 }; $x") }
t(2) { eval("$x = 5; BEGIN { $x = 1 }; $x") }
t(3) { eval("y = $x; BEGIN { zz = 3 }; [zz, y]") }
t(4) { a = 7; eval("BEGIN { b = a }; b") }
t(5) { eval("BEGIN { $l = [1] }; BEGIN { $l << 2 }; $l << 3; BEGIN { $l << 4 }; $l") }
t(6) { eval("BEGIN { self }; self").inspect }
t(7) { eval("BEGIN { 3 }") }
t(8) { eval("1; BEGIN { 3 }") }
t(9) { eval("BEGIN { $f = [__FILE__, __LINE__] }; $f") }
t(10) { eval("class Yy; yield; end") }
t(11) { eval("module Yy2; yield; end") }
t(12) { eval("class << self; yield; end") }
t(13) { eval("class Yy; [1].each { yield }; end") }
t(14) { eval("class Yy; define_method(:x) { yield }; end") }
t(15) { eval("yield") }
def m = eval("yield")
t(16) { m { 3 } }
def m2 = eval("[1].map { yield }")
t(17) { m2 { 3 } }
def m3 = eval("class << self; yield; end")
t(18) { m3 { 3 } }
t(19) { eval("class Yy; defined?(yield); end").inspect }
t(20) { Class.new { eval("yield") } }
t(21) { eval("def q = yield; q { 4 }") }
t(22) { (1..6).select { |i| eval("true if (i==2)..(i==4)") } }
t(23) { eval("(1..6).select { |i| true if (i==2)..(i==4) }") }
t(24) { eval("(1..6).select { |i| true if (i==2)...(i==2) }") }
class Yt; def self.x = eval("yield"); end
t(25) { Yt.x { 9 } }
