# Whose refinements the call of a `&:name` / Symbol#to_proc sees
class C; def f; "C"; end; end
module M; refine(C) { def f; "M"; end }; end
def y0(x) = yield(x)
def c0(b, x) = b.call(x)
$p0 = :f.to_proc
using M
c = C.new
def y1(x) = yield(x)
def c1(b, x) = b.call(x)
pr = :f.to_proc
p pr.call(c), pr.(c), pr[c], pr === c, pr.yield(c)
p $p0.call(c)
p [c].map(&pr), [c].each_entry.map(&pr), y0(c, &pr), y1(c, &pr), c0(pr, c), c1(pr, c)
p [c].map(&$p0), y0(c, &$p0), y1(c, &$p0), c0($p0, c), c1($p0, c)
p y0(c, &:f), y1(c, &:f)
def cap(&b) = b
q = cap(&:f)
p q.call(c), c0(q, c), [c].map(&q), q.lambda?, q == cap(&:f), pr == :f.to_proc, q == pr
p c0(cap(&:f), c)
