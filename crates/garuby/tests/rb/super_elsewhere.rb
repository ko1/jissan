# `super` in a lambda called while another occurrence of its module runs, in a module's method given to
# `define_method`, and in a block run with another self.  (No refinement here.)
module LL
  def foo(l = nil) = l == :end ? [:LL_end] : l ? [:inner, l.call] : super(-> { [:lam, super(:end)] })
end
class Q0; def foo(l = nil) = [:Q0, l]; end
class Q1 < Q0; include LL; end
class Q2 < Q1; def foo(l = nil) = [:Q2, l == :end ? l : super]; end
class Q3 < Q2; prepend LL; end
p Q3.new.foo
module DM; def foo(x) = [:M, x, super]; end
class DO; def foo(x) = [:O, x]; end
class C1 < DO; define_method(:foo, DM.instance_method(:foo)); end
begin; p C1.new.foo(3); rescue SystemStackError, NoMethodError => e; p e.class; end
class C2 < DO; define_method(:foo, DM.instance_method(:foo).bind(Class.new(DO) { include DM }.new)); end
begin; p C2.new.foo(3); rescue SystemStackError, NoMethodError => e; p e.class; end
class C3 < DO; end
C3.send(:define_method, :foo, DM.instance_method(:foo))
class C4 < C3; def foo(x) = [:C4, super]; end
begin; p C4.new.foo(3); rescue SystemStackError, NoMethodError => e; p e.class; end
C3.include DM
begin; p C4.new.foo(3); rescue SystemStackError, NoMethodError => e; p e.class; end
p C1.instance_method(:foo).owner, C1.new.method(:foo).super_method&.owner
module IM; def foo(o = nil) = o ? o.instance_exec { super(nil) } : [:M, self.class]; end
class IA; def foo(o = nil) = [:A, self.class]; end
class IB < IA; include IM; end
class Z; def foo(o = nil) = [:Z, o]; end
p((IB.new.foo(Z.new) rescue $!.message))
module LD; define_method(:bar) { |x, &b| $n = $n + 1; raise "loop" if $n > 5; [:DD, super(x, &x)] }; end
class J0; def bar(x, &b) = [:J0, b.call]; end
class J1 < J0; include LD; end
class J2 < J1; prepend LD; end
class LT; define_method(:to_proc) { proc { 1 } }; end
$n = 0; p J2.new.bar(proc { 2 })
$n = 0; p((J2.new.bar(LT.new) rescue $!.message))
module D6; define_method(:foo) { [:D, super()] }; end
class I0; def foo = [:I0]; end
class I1 < I0; include D6; end
class I2 < I1; prepend D6; def foo = [:I2, super(&$b)]; end
class T6; def to_proc = raise("to_proc"); end
o = I2.new
p o.foo
$b = T6.new
p((o.foo rescue $!.message))
$b = nil
p o.foo
class Sub < Array; def first(s) = s.instance_exec { super() }; end
p((Sub.new.first(3) rescue $!.message), (Sub.new.first([1]) rescue $!.message), Sub.new.first(Sub.new.push(7)))
module W; def w = -> { [:W, super()] }; end
class W0; def w = :w0; end
class W1 < W0; include W; end
class W2 < W1; prepend W; def w = [:W2, super.call]; end
l = W2.new.w                                  # the method has returned
p l.call
1_000.times { l.call }
def deep(n, l) = n == 0 ? l.call : deep(n - 1, l)
p deep(500, l)
