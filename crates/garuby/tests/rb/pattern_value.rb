# case/in with value patterns, ranges, alternatives, pins and bindings; `=>` and `in`
def kind(x)
  case x
  in 0 then :zero
  in 1..9 then :digit
  in 10.. then :big
  in String | Symbol then :name
  in nil then :nil
  in true | false then :bool
  in Integer then :negative
  else :other
  end
end
p [0, 5, 10, 123, -3, "s", :s, nil, true, false, [1]].map { |x| kind(x) }

case 7
in Integer => n
  p [:captured, n]
end

case 5
in x
  p [:bound, x]
end

v = 5
p(case 5; in ^v then :pin; else :no; end)
p(case 6; in ^v then :pin; else :no; end)
expected = [1, 2]
p(case [1, 2]; in ^expected then :arr; else :no; end)
@iv = 42
p(case 42; in ^@iv then :ivar; else :no; end)
$gv = 7
p(case 7; in ^$gv then :gvar; else :no; end)
p(case 9; in ^(v + 4) then :expr; in ^(v * 2 - 1) then :expr2; else :no; end)
p(case :a; in :b | :c then :bc; in :a | :d then :ad; end)
p(case 3; in (1..2) then :low; in (3..) then :high; end)

# the value of a case/in without a matching body is nil
p(case 1; in 1; end)

# `=>` binds and is nil; `in` is true or false
def bind = (42 => answer; answer)
p bind
p((5 in Integer))
p((5 in String))
t = ("x" in String => s)
p [t, s]
p((1 in 0 | 1 | 2))

# bindings in a block go to the outer variables
a = nil
1.times { 3 => a }
p a
b = 0
[1, 2].each { |e| case e; in 2 => b; end rescue nil }
p b
