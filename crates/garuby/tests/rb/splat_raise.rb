# A splat that raises (an endless Range) is caught by the rescue around it.
begin
  [*(1..)]
rescue => e
  p e.class, e.message
end
def f(*a) = a
begin
  f(*(3..))
rescue RangeError => e
  p e.message
end
r = 1..3
p [*r], [0, *r, 4]
x = [*nil, *[1]]
p x
p((1..).to_a) rescue p $!
