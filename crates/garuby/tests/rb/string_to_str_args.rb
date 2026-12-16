class TS; def to_str; "he"; end; end
class TI; def to_int; 1; end; end
def t; yield; rescue TypeError; "TE"; rescue IndexError; "IE"; rescue FrozenError; "FE"; end
p "hello".delete_prefix(TS.new)
p "hello".delete_suffix(Class.new { def to_str = "lo" }.new)
p "hello".dup.delete_prefix!(TS.new)
p t { "x".delete_prefix(5) }
p "hello".index(TS.new), "hello".rindex(TS.new), "hello".index("l", TI.new)
p t { "x".index(5) }
p "hello".tr(TS.new, "H"), "hello".tr("l", TS.new), t { "x".tr(5, "y") }
p "hello".delete(TS.new)
p "x".rjust(5, TS.new), "hi".rjust(TI.new), t { "x".rjust(5, 99) }
p "ab" + TS.new, t { "ab" + 5 }
p "ab".dup << TS.new
p "ab".include?(TS.new), "hello".start_with?(TS.new), "hello".end_with?(Class.new { def to_str = "llo" }.new)
s = "hello".dup
s[0] = TS.new
p s
s = "abc".dup
s[TI.new] = "ZZ"
p s
p t { "x".dup[0] = 5 }, t { "abc".dup[20] = 5 }, t { "x".dup[10] = "y" }, t { "x".freeze[0] = "y" }
p "abcdef".dup.insert(TI.new, TS.new)
p "z".dup.prepend(TS.new), "z".dup.prepend("1", TS.new, "2"), t { "z".dup.prepend(5) }, t { "z".freeze.prepend("a") }
p "1,2,3".split(Class.new { def to_str = "," }.new)
p "1.2.3.4".split(".", Class.new { def to_int = 2 }.new)
p "a".upto("e").to_a, "a".upto(TS.new).to_a.size, "a".upto("e", true).to_a
p "1".upto("5").to_a, "08".upto("11").to_a, "9".upto("11").to_a
p "".upto("a").to_a, "".upto("").to_a, "az".upto("bc").to_a, "a".upto("c").size
p t { "a".upto(5).to_a }
