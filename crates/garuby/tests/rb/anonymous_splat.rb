# The anonymous `*` and `**` parameters, passed on with `g(*)` and `g(**)`.

def target(*a, **k) = [a, k]

def r(*) = target(*)
def r2(a, *) = target(0, *, a)
def k(**) = target(**)
def k2(x: 1, **) = target(x, **, y: 2)
def both(*, **) = target(*, **)
def arr(*) = [*]
def h(**) = { **, z: 0 }

p r, r(1, 2), r2(1, 2, 3)
p k, k(a: 1), k2(a: 1), k2(x: 5)
p both(1, b: 2), both
p arr(1, 2), h(q: 1)
