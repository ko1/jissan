# shareable_constant_value: literal
# X op= v, X ||= v, X &&= v and the same of A::X; under `# shareable_constant_value:` (garuby does not freeze the values).
A ||= 1
A ||= 2
p A
N = nil
N ||= :set
p N
F = false
F &&= :no
p F
T = 1
T &&= 5
p T
module M
  C ||= [1]
  C2 = 10
end
p M::C
M::C ||= :again
M::C2 += 5
M::D ||= 3
M::D &&= M::D * 2
p M::C, M::C2, M::D
$n = 0
def scope; $n += 1; M; end
scope::E ||= 1
scope::E ||= 2
scope::E += 1
p M::E, $n
class K
  X ||= :in_class
  def self.x = X
end
p K.x
begin; Missing += 1; rescue NameError => e; p [e.class, e.message]; end
begin; M::Missing2 &&= 1; rescue NameError => e; p [e.class, e.message]; end
