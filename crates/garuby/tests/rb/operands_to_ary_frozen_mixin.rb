# range_init's <=>, to_ary of an Array's operands, include / extend of what is frozen.
def t(n) = (r = begin; yield; rescue Exception => e; [e.class, e.message.gsub(/0x\h+/, "XX")]; end; puts "#{n}: #{r.inspect}".gsub(/0x\h+/, "XX"))
class N; def <=>(o) = nil; def inspect = "N"; end
class Z; def <=>(o) = $z; def inspect = "Z"; def succ = self; end
class R; def <=>(o) = raise("cmp"); end
$z = 0
t(1) { n = N.new; (n..n).class }
t(2) { z = Z.new; (z..z) }
$z = :x; t(3) { z = Z.new; (z..z) }
$z = false; t(4) { z = Z.new; (z..z) }
t(5) { r = R.new; (r..r) }
t(6) { o = Object.new; (o..o).class }
t(7) { (Object.new..Object.new) }
t(8) { a = 1; b = "x"; (a..b) }
t(9) { a = 1; b = nil; [(a..b), (b..a), (b...b)] }
t(10) { n = N.new; [(n..nil).class, (nil..n).class] }
t(11) { a = [1]; (a..a) }
t(12) { (:a..:b) }
t(13) { a = {}; (a..a).class }
t(14) { (1..2.5) }
t(15) { (nil..nil).class }
t(16) { a = nil; (true..true) }
t(17) { a = false; b = 1; (a..b) }
t(18) { a = Float::NAN; (a..1) }
t(19) { a = 2**70; (a..1.5) }
t(20) { a = N.new; Range.new(a, a) }
class T1; def to_ary = [2]; end
class T2; def to_ary = 5; end
class T3; def to_ary = nil; end
class T4; def respond_to?(*) = true; def method_missing(n, *) = n == :to_ary ? [7] : super; end
class T5; def method_missing(n, *) = n == :to_ary ? [8] : super; end
class T6; private def to_ary = [6]; end
class T7; def to_ary = raise("ta"); end
class SA < Array; end
[T1.new, T2.new, T3.new, T4.new, T5.new, T6.new, T7.new, nil, 1, SA[9], "s", {a: 1}].each_with_index do |x, i|
  t("+#{i}") { [1] + x }
  t("concat#{i}") { [1].concat(x) }
  t("&#{i}") { [6, 7, 8, 9, 2] & x }
  t("|#{i}") { [1] | x }
  t("-#{i}") { [1, 2, 6, 7, 8, 9] - x }
  t("==#{i}") { [1] == x }
  t("replace#{i}") { [1].replace(x) }
  t("union#{i}") { [1].union(x) }
  t("diff#{i}") { [1, 2].difference(x) }
  t("inter#{i}") { [1, 2].intersection(x) }
  t("inter?#{i}") { [1, 2].intersect?(x) }
  t("Array#{i}") { Array(x).size }
end
module M; end
module FM; end
FM.freeze
class FC; end
FC.freeze
t(:e1) { Object.new.freeze.extend(M) }
t(:e2) { o = Object.new; o.extend(M); o.freeze; o.extend(M) }
t(:e3) { Object.new.freeze.singleton_class.include(M) }
t(:e4) { Object.new.freeze.singleton_class.prepend(M) }
t(:e5) { FM.include(M) }
t(:e6) { FC.include(M) }
t(:e7) { FC.prepend(M) }
t(:e8) { FC.extend(M) }
t(:e9) { FM.extend(M) }
t(:e10) { "a".dup.freeze.extend(M) }
t(:e11) { Object.new.extend(FM).class }
module EO; def self.extend_object(o) = ($eo = o); def self.extended(o) = ($ed = 1); end
module AF; def self.append_features(o) = ($af = o); def self.included(o) = ($inc = 1); end
t(:e14) { Object.new.freeze.extend(3) }
t(:e15) { Object.new.freeze.extend(M, 3) }
t(:e16) { Object.new.freeze.extend(Class.new) }
t(:e17) { nil.extend(M); nil.singleton_class.include?(M) }
t(:e18) { :a.extend(M) }
t(:e19) { 1.extend(M) }
t(:e20) { FC.singleton_class.include(M) }
t(:e21) { main = self; main.extend(M).equal?(main) }
def lit(a, b) = (a..b)
t(:lit) { lit("a", "c") }
class String; def <=>(o) = ($cmp = [self, o]; super); end
t(:lit2) { [lit("a", "c"), $cmp] }
