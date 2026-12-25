# `[7].index(o)`: 7 == o, which asks o (it is no number).
class O; def ==(x) = (puts "== #{x.inspect}"; true); end
o = O.new
p [7].index(o), [7].include?(o), [7].count(o), [:a].index(o), ["s"].index(o), [nil].index(o), [1.5].index(o), [7].rindex(o), [7].delete(o), [7] - [o], [7].find_index(o)
