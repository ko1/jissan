# `k: v` at the end of an Array literal is a Hash element.
a = [1, "x", err: [:child, :out]]
p a
p [k: 1, j: 2]
h = {z: 0}
p [1, **h, y: 2]
p [*[1, 2], w: 3]
def kw(*a) = a
p kw([1, k: 2])
