# A module that gets a prepend / include later passes it on to what mixes it in: a singleton's
# ancestors keep a module its superclass has too (CRuby does not look at the superclasses then),
# and a later prepend goes before the earlier ones.
def anc(o) = o.ancestors.map { |c| c.singleton_class? ? "sc" : c.name }.join(" ")
module X; end; module Y; end; module W; end
class S; end
s = S.new
s.extend(Y); s.extend(X)
S.prepend(W)
puts anc(s.singleton_class)
X.prepend(W)
puts anc(s.singleton_class)
puts anc(S), anc(X)
class T; end
t = T.new
t.extend(X)
puts anc(t.singleton_class)
module X2; end; module N; end; module W2; end
class C; include X2; end
class D; prepend X2; end
X2.include(N)
puts anc(C), anc(D)
X2.prepend(W2)
puts anc(C), anc(D)
o = Object.new; o.extend(X2)
module V; end
X2.include(V)
puts anc(o.singleton_class)
module U; end
X2.prepend(U)
puts anc(o.singleton_class), anc(C), anc(D)
class E; include X2; end
puts anc(E)
