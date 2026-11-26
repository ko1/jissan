# yield with keyword arguments: they go to the block's keyword parameters.
def y1 = yield(1, k: 2)
def y2 = yield({k: 2})
def y3 = yield(1, {k: 2})
def y4(h) = yield(1, **h)
y1 { |a, k: 0| p [a, k] }
y2 { |k: 0| p [k] }
y3 { |a, k: 0| p [a, k] }
y1 { |a, b| p [a, b] }
y1 { |a, **kw| p [a, kw] }
y1 { |a, k:| p [a, k] }
y1 { |*a| p a }
y4({k: 3}) { |a, k: 0| p [a, k] }
y4({k: 3, z: 4}) { |a, **r| p [a, r] }
begin; y1 { |a, z: 1| }; rescue ArgumentError => e; p e.message; end
l = ->(a, k: 0) { [a, k] }
def yl(&b) = yield(5, k: 6)
p yl(&l)
