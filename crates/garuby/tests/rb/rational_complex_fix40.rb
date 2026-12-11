def t
  yield
rescue => e
  [e.class, e.message]
end
c = Complex(1, 2)
p c.respond_to?(:i), c.respond_to?(:<), c.respond_to?(:clamp), c.respond_to?(:between?)
p t { c.i }
p t { c < 1 }
p c.inspect, c.integer?
p 3.i, (1/2r).i
p c.fdiv(Complex(1, 1)), c.fdiv(2)
p t { c.fdiv(nil) }
r = 1/3r
p t { r.floor(nil) }, t { r.ceil(nil) }, t { r.round(nil) }, t { r.truncate(nil) }
p r.floor, r.ceil, r.round, r.truncate, r.floor(2), r.round(half: :even)
p r.coerce(Complex(1, 1))
p t { r.fdiv(nil) }
p r.fdiv(2), r.fdiv(0.5)
p t { r.fdiv(Complex(1, 1)) }
