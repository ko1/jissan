# **nil: no keywords are accepted.
def m(a, **nil); [a]; end
p method(:m).parameters, method(:m).arity
p m(1), m({x: 1})
def e; yield; rescue ArgumentError => x; puts "#{x.class}: #{x.message}"; end
e { m(1, x: 2) }
e { m(1, **{y: 1}) }
p m(1, **{})
def n(**nil); :n; end
p method(:n).parameters, method(:n).arity, n
e { n(k: 1) }
e { n(1) }
def o(a = 1, *r, b, **nil, &blk); [a, r, b]; end
p method(:o).parameters, method(:o).arity
p o(1, 2), o(1, 2, 3, 4)
e { o(1, 2, z: 3) }
p proc { |**nil| }.parameters, lambda { |x, **nil| }.parameters
p proc { |x, **nil| x }.call(1, 2)
l = ->(x, **nil) { x }
p l.arity, l.(5)
e { l.(5, k: 1) }
class C; define_method(:d) { |**nil| :d }; end
p C.instance_method(:d).parameters, C.new.d
e { C.new.d(a: 1) }
p method(:m).inspect.sub(/ \S+:\d+/, "")
