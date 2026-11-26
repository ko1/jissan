# Blocks with optional parameters and *rest: when one Array argument is spread.
[[1, 2]].each { |a = 5| p a }
[[1, 2]].each { |a = 5, b = 6| p [a, b] }
[[1, 2]].each { |a = 5, *r| p [a, r] }
[[1, 2]].each { |*a| p a }
[[1, 2]].each { |a, *r| p [a, r] }
[[1, 2]].each { |a, | p a }
proc { |a, b = (a * 2)| p [a, b] }.call(3)
proc { |a = 1, *r| p [a, r] }.call
proc { |a = 1, *r| p [a, r] }.call(7, 8, 9)
p proc { |a = 1, *r| }.arity
p lambda { |a = 1, *r| }.arity
