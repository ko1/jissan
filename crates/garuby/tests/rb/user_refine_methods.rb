# A program's own methods `refine` and `using`, and the String: no refinements at all
class Scope
  def initialize = @a = []
  def refine(x, &b) = (@a << x; r = b ? instance_exec(x, &b) : nil; @a << r; self)
  def using(x) = (@a << [:using, x]; x)
  def res = @a
end
def self.using(x) = [:myusing, x]
def refine(x) = yield(x)
p Scope.new.refine(1) { |x| [using(x + 1), 2] }.refine(3).res
p using(5), refine(6) { |x| "#{x}" + x.to_s }
def m(x) = (r = using(x); s = 0; 10.times { |i| s += i }; [r, s, [1, 2].map { |y| next 5 if y == 1; break y if y == 2 }])
p m(3)
p [1, 2, 3].each_with_index.map { |x, i| refine(x) { |y| y * i } }
class Foo; def self.using(x) = @u = x; using :db1; def self.u = @u; end
p Foo.u
%w[using index].each { |w| p w == "using" ? "U#{w}" : "I" }
def lb = -> { refine(3) { |x| return x } }
p lb.call
def nr = refine(3) { |x| return x * 2 }
p nr
p caller(0).size, (refine(1) { |x| caller(0).map { |l| l[/in .*/] } })
class BO < BasicObject; def refine(x) = yield(x); def t = refine(1) { |x| "v#{x}" }; end
p((BO.new.t rescue $!.class))
