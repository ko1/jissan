# array patterns and find patterns
def shape(x)
  case x
  in [] then :empty
  in [a] then [:one, a]
  in [0, b] then [:zero_first, b]
  in [Integer => a, Integer => b] then [:ints, a, b]
  in [a, *rest] if rest.size > 2 then [:long, a, rest]
  in [a, *, z] then [:ends, a, z]
  else :other
  end
end
p shape([])
p shape([1])
p shape([0, 9])
p shape([3, 4])
p shape(["a", 1])
p shape([1, 2, 3])
p shape([1, 2, 3, 4])
p shape(5)

case [1, 2, 3, 4, 5]
in [first, *mid, last]
  p [first, mid, last]
end
case [1, 2, 3]
in [*init, last]
  p [init, last]
end
case [1, [2, [3, 4]]]
in [x, [y, [*z]]]
  p [x, y, z]
end
case [1, 2]
in [_, _]
  p :two
end
case [1, 2, 3]
in [a, ]
  p [:trailing_comma, a]
end rescue p $!.class
p(case [1, 2, 3]; in [Integer, *] then :int_first; end)

# find patterns
case [1, 2, 3, 4, 5]
in [*, 3, *post]
  p post
end
case [1, 2, 3, 4, 5]
in [*pre, 3, *post]
  p [pre, post]
end
case ["a", 1, "b", 2, "c"]
in [*, String => s, Integer => i, *]
  p [s, i]
end
p(case [1, 2, 3]; in [*, 9, *] then :found; else :no; end)
p(case []; in [*, 1, *] then :found; else :empty; end)
p(case [1]; in [*, 1, *] then :single; end)
# a guard does not make the find pattern look further
p(case [10, 20, 30]; in [*, Integer => x, *] if x > 15 then [:big, x]; else [:no_backtrack, x]; end)
case [[1, 2], [3, 4], [5, 6]]
in [*, [3, x], *]
  p x
end
[0, 1] => [a, b]
p [a, b]
