# The code of an eval is compiled once for the same source, file, line and scope (docs/eval.md
# 3.5, E5): reusing it must not change what it does.

# A string literal is a new String each time, even mutated in between.
r = 3.times.map { eval("s = 'ab'; s << 'c'; s") }
p r, r.map(&:object_id).uniq.size
# The same string in two methods, two blocks and two Bindings: each sees its own locals.
def m1(x) = eval("x * 2")
def m2(y, x) = eval("x * 2")
p m1(1), m2(0, 5), m1(3)
x = 10
p [1, 2].map { |i| eval("x + i") }
p [1, 2].map { |j| i = j * 100; eval("x + i") }
def mk(v) = binding
b1, b2 = mk(1), mk(2)
p b1.eval("v"), b2.eval("v"), b1.eval("v")
# New locals of an explicit Binding: the second eval of the same string sees the first's.
b = mk(0)
p b.eval("n = (n || 0) + 1"), b.eval("n = (n || 0) + 1"), b.eval("n")
# A fresh Binding each time: the new local does not stay.
p 3.times.map { mk(0).eval("w = (w || 0) + 1") }
# __FILE__ / __LINE__: the same source at another line or file is another code.
p eval("[__FILE__, __LINE__]", nil, "a.rb", 5), eval("[__FILE__, __LINE__]", nil, "a.rb", 6), eval("[__FILE__, __LINE__]", nil, "b.rb", 5)
p 2.times.map { eval("__LINE__") }
# A method redefined and a constant set between evals of the same code.
def hello = :one
C1 = 1
r = []
2.times do |i|
  r << eval("[hello, defined?(C2) ? C2 : nil]")
  def hello = :two
  C2 = 2 if i == 0
end
p r
# local_variable_set of a new name on fresh Bindings (one layer each time).
p 3.times.map { |i| bb = mk(i); bb.local_variable_set(:fresh, i * 10); [bb.local_variable_get(:fresh), bb.local_variable_get(:v), bb.local_variables] }
# String class_eval / instance_eval of the same code on other receivers.
class A; def initialize = @iv = :a; end
class B; def initialize = @iv = :b; end
p [A, B].map { |k| k.class_eval("def who = [self.class, @iv]"); k.new.who }
p [A.new, B.new].map { |o| o.instance_eval("@iv") }
# A SyntaxError is not kept: the next eval raises again.
p 2.times.map { begin; eval("1 +"); rescue SyntaxError; :syntax; end }
# Many evals of the same code and a collection between.
acc = 0
2000.times { |i| acc = eval("acc + i") }
GC.start
p acc, eval("acc")
# The default file name is the place of the eval, also with a Binding.
p [b.eval("__FILE__"), eval("__FILE__", b1)].map { [it.start_with?("(eval at "), it.end_with?("eval_cache.rb:50)")] }
