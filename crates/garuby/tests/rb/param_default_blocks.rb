# a block (or lambda) in a parameter default captures a variable that the default assigns
def f1(a: (b = 3; ->(x) { x + b }.call(1))) = a
p f1
p f1(a: 9)
def f2(a = (b = 3; [1, 2].map { |x| x + b })) = a
p f2
def f3(a: (z = 1; 1), c: -> { a + z }) = c.call
p f3
def f4(x, y = (w = x * 2; [1].map { w }), k: (v = 5; proc { v + w.to_i })) = [x, y, k.call]
p f4(2)
