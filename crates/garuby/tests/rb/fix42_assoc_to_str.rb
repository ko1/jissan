p [[1, 2], [3, 4]].assoc(3)
p [[1, 2], [3, 4]].rassoc(4)
class TA; def to_ary; [2, 3]; end; end
p [[1, 5], TA.new].assoc(2)
p [[1, 5], TA.new].rassoc(3)
p [[1, 2], "notarray", [3, 4]].assoc(3)
p [[1, 2]].assoc(9)
class TS; def to_str; "abc"; end; end
p ("abc" <=> "abc")
p ("b" <=> "a")
p ("zzz" <=> TS.new)
p ("abc" <=> TS.new)
p ("x" <=> 5)
class S; def to_str; "ABC"; end; end
p "abc".casecmp(S.new)
p "abc".casecmp?(S.new)
p "abc".casecmp("ABC")
p "abc".casecmp(123)
p "abc".casecmp?(456)
p "abD".casecmp("abc")
h = { 1.0 => :value, "a" => :b }
p h.assoc(1)
p h.assoc(1.0)
p h.assoc("a")
p h.assoc(:missing)
class O; def ==(o); o == 99; end; def hash; 1; end; def eql?(x); false; end; end
g = { O.new => :found, 2 => :two }
pair = g.assoc(99)
p pair[1]
p pair[0].is_a?(O)
p({ a: 1, b: 2 }.assoc(:b))
