# String literals next to each other, some of them interpolated: one String.
x, n = 1, nil
p "a#{x}" "b"
p "a" "b#{x}" "c"
p "#{x}-"\
  "#{n ? %[-#{n}] : ''}#{x + 1}"
p "a#{x}" 'b' "c#{x}#{x}"
p :"s#{x}" if true
p "p" "#{"q" "#{x}"}"
s = "k#{x}" "v"
p s.size
