class A; def to_a; [1, 2]; end; end
class B; end
class C; def to_a; nil; end; end
class D; def to_a; 5; end; end
a, b = *A.new
p [a, b]
p [*A.new]
def f(*r) = r
p f(*A.new)
p [*B.new].size
p [*C.new].size
begin; [*D.new]; rescue TypeError => e; puts e.message; end
begin; f(*D.new); rescue TypeError => e; puts e.message; end
p [*nil, *{a: 1}, *(1..3)]
x = *A.new
p x
case 2 when *A.new then p :hit end
