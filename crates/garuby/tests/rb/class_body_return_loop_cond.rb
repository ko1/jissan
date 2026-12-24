# return in a block inside `class << self`, jumps in the condition of a loop, defined?(break), $! in a rescue class, flip-flops left by a jump.
def t(n) = (r = begin; yield; rescue Exception => e; [e.class, e.message]; end; puts "#{n}: #{r.inspect}".gsub(/:0x\h+/, ""))
def a1; class << self; return 1 if false; [1].each { return 2 }; end; :no; end
def a2; class << self; [2].each { return 1 }; p :no; end; p :no; end
def a3; class << self; return 1 if false; [1].each { return [7, nil, nil, nil, true] }; end; :no; end
def a4; class << self; class << self; [1].each { return 4 }; end; :no; end; :no; end
def a5; [1].each { class << self; [1].each { return 5 }; end; :no }; :no; end
def a6; -> { class << self; [1].each { return 6 }; end; :no }.call; end
def a7; class << self; -> { return 1 }.call; 7; end; end
def a8; class << self; eval("return 8"); end; :no; end
def a9; class << self; proc { return 9 }.call; end; :no; end
def a10; begin; class << self; begin; [1].each { return 10 }; ensure; $l << :i; end; end; ensure; $l << :o; end; end
def a11; class << self; private; [1].each { return 11 }; end; end
def a12; class << self; def zz = 1; [1].each { return zz }; end; end
def a13; class << self; binding.eval("return 13"); end; :no; end
def a14; class << self; $pr = proc { return 14 }; end; $pr.call; :no; end
def a15; class << self; $pr = proc { return 15 }; end; :ok; end
def a16; class << self; class_eval { return 16 }; end; :no; end
def a17; class << self; loop { return 17 }; end; :no; end
def a18; class << self; for i in [1]; return 18; end; end; :no; end
def a19; class << self; define_method(:qq) { return 19 }; new_ = 3; end; qq; end
$l = []
%i[a1 a2 a3 a4 a5 a6 a7 a8 a9 a10 a11 a12 a13 a14 a15 a16 a17 a18 a19].each { |m| t(m) { send(m) } }
p $l
t(:late) { $pr.call }
class Vv; def pub = 1; end
t(:vis) { Vv.new.pub }
t(:cls) { eval("class Foo; [1].each { return 3 }; end") }
t(:clsp) { class Foo; pr = proc { return 3 }; pr.call; end }
def cl = eval("class Foo2; [1].each { return 3 }; 5; end")
t(:clm) { cl }
class Foo; $r = begin; [1].each { return }; rescue LocalJumpError => e; e.message; end; end
p $r
$r = class << self; begin; [1].each { return }; rescue LocalJumpError => e; e.message; end; end
p $r
# conditions
t(:w1) { i = 0; r = []; while i < 3; i += 1; while (class Foo; break; end; true); r << :in; end; r << i; end; r }
t(:w2) { i = 0; r = []; while i < 3; i += 1; x = while (break 9 if i == 2; false); r << :in; end; r << x; end; r }
t(:w3) { i = 0; n = 0; while (n += 1; next if n < 3; i < 2); i += 1; end; [i, n] }
t(:w4) { i = 0; r = []; begin; i += 1; r << i; end while (break :c if i == 3; true); r }
t(:w5) { i = 0; r = []; x = begin; i += 1; r << i; end until (break :c if i == 3; false); [x, r] }
t(:w6) { i = 0; r = []; while (i += 1; redo if i == 1; i < 3); r << i; end; r }
t(:w8) { i = 0; r = []; while (begin; break 5 if i == 2; ensure; r << :e; end; i < 5); i += 1; end.then { |x| [x, r] } }
t(:w9) { [1, 2].map { |x| while (class Foo; next; end if (x += 1) < 4; false); end; x } }
class Foo; defined?(break); end; p 1
class Foo; defined?(redo); defined?(next); end; p 2
t(:d1) { i = 0; [1].map { i += 1; def ((redo if i < 3) || self).foo; end; i } }
class Err < StandardError; end
t(:e2) { r = []; begin; raise "a"; rescue ((r << $!); Err), ((r << $!); StandardError); r << 1; end; [r, $!] }
t(:e3) { begin; raise "a"; rescue (raise "b"; Err); end }
t(:e4) { begin; begin; raise "a"; rescue (raise "b"; Err); end; rescue => e; [e.message, e.cause&.message]; end }
t(:e5) { r = []; begin; raise "a"; rescue *(r << $!; [StandardError]); end; r }
n = 0
t(:f1) { [1, 2, 3, 4].map { |x| (x == 1)..((next :n if x < 3); x == 4) ? :ff : :no } }
t(:f2) { [1, 2, 3].map { |x| (begin; ((x == 1)..(raise "a" if x == 1; false)) ? :ff : :no; rescue; :r; end) } }
t(:f3) { [1, 2, 3, 4].map { |x| (x == 1)...(x == 1 || x == 3) ? :ff : :no } }
t(:f4) { [1, 2, 3, 4].map { |x| (x == 1)..(x == 1 || x == 3) ? :ff : :no } }
t(:rc1) { begin; begin; raise "a"; rescue Nope; end; rescue NameError => e; e.cause; end }
class CmQ; def self.const_missing(n) = ($l << $!; StandardError); end
t(:rc2) { $l = []; begin; raise "a"; rescue CmQ::Zork; end; $l }
class Q < StandardError; def self.===(e) = ($l << $!; $l.size > 1); end
t(:rc3) { $l = []; begin; raise "a"; rescue Q; 0; rescue Q => x; [$l, x, $!]; end }
class Q2 < StandardError; def self.===(e) = raise("z"); end
t(:rc4) { begin; begin; raise "a"; rescue Q2; end; rescue => e; [e, e.cause]; end }
t(:rc5) { begin; begin; raise "a"; rescue TypeError; end; rescue => e; [e, e.cause, $!]; end + [$!] }
t(:rc6) { i = 0; begin; i += 1; raise "a#{i}" if i < 3; [i, $!]; rescue RuntimeError; retry; end }
t(:rc7) { [1, 2].map { |k| begin; raise "a"; rescue (next k if k == 1; StandardError); $!; end } + [$!] }
t(:rc8) { begin; raise "a"; rescue TypeError; 1; ensure; $l = [$!]; end rescue [$l, $!] }
h = {}
t(:ks) { [[**{}], [1, **{}], [**h], [**nil], [1, *[2], **h], [**{a: 1}], [1, **h, **{b: 2}], [h], [1, a: 2, **h]] }
