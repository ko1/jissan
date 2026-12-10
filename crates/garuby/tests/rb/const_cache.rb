# The inline cache of get_constant (vm.rs `get_constant`): it must see every change.
$VERBOSE = nil
A = 1
def a = A
r = []
3.times { r << a }
A = 2
r << a
Object.send(:remove_const, :A)
begin
  a
rescue NameError => e
  r << e.class
end
A = "s" * 3
r << a
GC.start
r << a
p r

module M; X = :m; end
class K
  def x = X
end
begin
  K.new.x
rescue NameError => e
  p e.class
end
X = :top
p K.new.x
class K; include M; end
p K.new.x
class K; X = :k; end
p K.new.x
K.send(:remove_const, :X)
p K.new.x
module P2; X = :p; end
class K; prepend P2; end
p K.new.x

class Outer
  Y = :outer
  class Inner
    def y = Y
  end
end
p Outer::Inner.new.y
Outer::Inner.const_set(:Y, :inner)
p Outer::Inner.new.y

# the same code in two scopes
blk = proc { defined?(Z) ? Z : :none }
class S1; Z = 1; end
class S2; Z = 2; end
p S1.class_eval(&blk), S2.class_eval(&blk), blk.call
p S1.class_eval("Z"), S2.class_eval("Z")

def w = W
begin
  w
rescue NameError => e
  p e.class
end
W = :w
p w

D1 = 5
def d = D1
p d
Object.deprecate_constant(:D1)
p d
p d

class Base; V = :base; end
class Sub < Base
  def v = V
end
p Sub.new.v
class Sub; V = :sub; end
p Sub.new.v
