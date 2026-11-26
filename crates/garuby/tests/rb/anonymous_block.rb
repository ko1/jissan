# The anonymous block parameter: def f(&) passes the block on with g(&).
def g = block_given? ? yield(1) : :none
def f(&) = g(&)
p f { |x| x + 1 }
p f
def each2(a, &) = a.each(&)
each2([1, 2]) { |x| p x }
def h(x, &)
  [x].map(&)
end
p h(3) { |v| v * 2 }
p h(4, &:to_s)
def k(&) = proc(&)
p k { 5 }.call
