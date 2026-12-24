# undef, remove and alias in a refinement
class A; def m = :A; def n = :An; end
module R
  refine A do
    undef_method :m
    p((undef_method(:m) rescue $!.class), (alias_method(:q, :m) rescue $!.class), (undef_method(:nope) rescue $!.class))
    def n = [:Rn, super]
    alias n2 n
    def k = :k
  end
end
using R
a = A.new
p((a.m rescue $!.class), a.n, a.n2, a.k, a.respond_to?(:m), (a.method(:m).inspect[/.*\)/] rescue $!.class))
module R; refine(A) { remove_method :k; remove_method :n; undef k rescue p $!.class }; end
p((a.k rescue $!.class), a.n, a.n2)
module R; refine(A) { remove_method(:m) rescue puts $!.message; def m = :back }; end
p a.m
module R; refine(A) { p((remove_method(:zz) rescue $!.class)); private :n; public :n; protected :n } end
p((a.n rescue $!.class))
class U; def m = :U; def y = yield(self); end
module RU; refine(U) { undef_method :m }; end
using RU
u = U.new
p((u.m rescue $!.class), (u.send(:m) rescue $!.class), (u.public_send(:m) rescue $!.class), (u.__send__("m") rescue $!.class), (u.y(&:m) rescue $!.class), (defined?(u.m)))
