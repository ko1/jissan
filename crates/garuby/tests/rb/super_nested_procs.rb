# Procs made far below blocks of methods of a module that is in the ancestors twice: each keeps its own place.
# (Making one costs in proportion to the depth, not to its square: `deep`.)
module M
  def keep(&b) = ($k << b; b.call)
  def two = -> { keep { -> { [:M, super()] } } }
  def nest(&b) = b ? keep { [1].map { keep { [:n, super()] } } } : nest { 1 }
end
class A; def two = [:At]; def nest(&b) = [:An]; end
class B < A; include M; def two = [:B, super]; def nest(&b) = [:B, super { 1 }]; end
class C < B; prepend M; end
$k = []
t = C.new.two
puts t.call.call.inspect.gsub(/#<[^>]*>/, "P")
$k.each { |b| puts b.call.call.inspect.gsub(/#<[^>]*>/, "P") }
$k = []
p C.new.nest
A.prepend M
p $k.map(&:call)
module N; def deep(n) = n == 0 ? pr { 1 } : deep(n - 1) { yield }; def pr(&b) = b; end
class D; include N; end
class E < D; prepend N; end
5.times { E.new.deep(300) }
p E.new.deep(300).call
