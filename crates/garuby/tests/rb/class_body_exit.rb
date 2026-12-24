# break / next / redo (and return in `class << self`) out of a class body (docs/frames.md 4.1).
def t(n) = (r = begin; yield; rescue Exception => e; [e.class, e.message]; end; puts "#{n}: #{r.inspect}")
$l = []
t(:break) { [1,2,3].each { |x| $l << x; class Foo; break; end } }
t(:breakv) { while true; class Foo; break 5; end; end }
t(:next) { [1,2,3].map { |x| class Foo; next 7; end; 1 } }
t(:nextcond) { [1,2,3].map { |x| $x = x; class Foo; next $x if $x == 2; :v; end } }
t(:redo) { n = 0; [1,2].each { |x| $n = (n += 1); class Foo; redo if $n < 4; end }; n }
t(:redow) { $n = 0; i = 0; while i < 3; i += 1; $n += 1; class Foo; redo if $n == 2; end; end; [i, $n] }
t(:ens) { $l = []; r = [1,2].each { |x| begin; class Foo; begin; $l << :a; break 9; ensure; $l << :b; end; $l << :no; end; ensure $l << :c; end }; [r, $l] }
t(:ensw) { $l = []; r = while true; begin; class Foo; begin; $l << :a; break 9; ensure; $l << :b; end; $l << :no; end; ensure $l << :c; end; end; [r, $l, $!] }
t(:nest) { [1,2].each { |x| class Foo; module Bar; break [self, Module.nesting]; end; end } }
t(:cref) { [1].each { class Foo; break; end }; class ::Object; Module.nesting; end }
t(:cref2) { while true; class Foo; ZZ=1; break; end; end; (ZZ rescue :nope) }
t(:lambda) { -> { class Foo; break 5; end; 6 }.call }
t(:proc) { proc { class Foo; next 5; end; 6 }.call }
t(:procb) { pr = proc { class Foo; break 5; end; 6 }; pr.call }
t(:value) { [1].map { class Foo; next if false; :val; end } }
t(:own) { [1].map { class Foo; x = while true; break 3; end; y = [1].each { break 4 }; [x, y]; end } }
t(:mixed) { [1,2,3,4].map { |i| $i = i; module Mx; next :n if $i == 1; break $l2 = :b if $i == 3; self; end } }
t(:for) { for q in [1,2,3]; class Foo; break 8; end; end }
t(:forn) { a = []; for q in [1,2,3]; $q = q; class Foo; next if $q == 2; end; a << q; end; a }
def sret; class << self; return 1; end; 2; end
t(:sret) { sret }
def sret2; begin; class << self; begin; return 1; ensure; $l << :s; end; end; ensure; $l << :t; end; 2; end
t(:sret2) { $l = []; [sret2, $l] }
def sret3; [1].each { class << self; return 11; end }; 2; end
t(:sret3) { sret3 }
def sret4; class << self; [1].each { return 12 }; 5; end; end
t(:sret4) { sret4 }
def sret5; while true; class << self; return 13; end; end; end
t(:sret5) { sret5 }
t(:rescue) { [1].each { class Foo; begin; raise "x"; rescue; break $!.message; end; end }.then { |x| [x, $!] } }
t(:vis) { [1].each { class Foo; private; break; end }; class Foo; def zz = 1; end; Foo.new.zz }
t(:until) { i = 0; until i > 5; i += 1; $i = i; class Foo; next if $i < 3; break $i; end; end }
t(:beginw) { i = 0; begin; i += 1; $i = i; class Foo; next if $i < 3; break $i * 2; end; end while true }
t(:args) { [1].each { class Foo; break 1, 2; end } }
t(:argsn) { [1].map { class Foo; next 1, *[2, 3]; end } }
begin; eval("class Foo; break; end"); rescue SyntaxError; p :syntax; end
t(:loop) { loop { class Foo; break :lp; end } }
t(:super) { [1].each { class Foo2 < (break 3 if $l; Object); end } }
t(:hot) { s = 0; i = 0; while i < 5000; i += 1; $i = i; module Hot; next if $i.odd?; break if $i == 4000; end; s += i; end; [s, i] }
t(:hot2) { (1..300).map { |k| [1,2,3].each { |x| $x = x; class Foo; break $x if $x == 2; end } }.uniq }
t(:redef) { class Array; alias o_ []; def [](*) = raise("no"); end; r = [5].each { class Foo; break 1; end }; class Array; alias [] o_; end; r }
t(:mm) { catch(:x) { [1].each { class Foo; throw :x, 3; end } } }
t(:opt) { [1,2].each_with_object([]) { |x, a| class Foo; next; end; a << 1 } }
t(:meth) { define_singleton_method(:dm) { class Foo; next 3; end; 4 }; dm }
t(:dfn) { [1].each { defined?(class Foo; break 3; end) } }
