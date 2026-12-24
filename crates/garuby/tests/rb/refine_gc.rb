# What holds refinements lives across collections: the class of an object refined, Procs, Methods, bmethods
class C; def f = "C"; end
def many = 200.times.map { |i| "#{i}" * 5 }.size
holder = Object.new
def holder.x = "x"
module R; end
R.module_exec(holder) { |h| refine(h.singleton_class) { def x = "Rx(#{super})"; def y = "y#{many}" } }
using R
p holder.x
200.times { o = Object.new; def o.z = 1; o.z }
many; GC.start if defined?(GC.start)
p holder.x, holder.y
module S; refine(C) { define_method(:f) { "S#{many}(#{super()})" }; def g(*a, **k, &b) = [a, k, b.call(self)] }; end
using S
c = C.new
m = c.method(:f); u = C.instance_method(:g); pr = :f.to_proc; q = proc { |x| x.f }.refined(S)
50.times { many }
p m.call, u.bind(c).call(1, a: 2) { |x| x.f }, pr.call(c), q.call(c), "#{c.f}#{c.g(3) { many }}"
p [c, c].map(&:f), [c].each_with_index.map { |x, i| x.g(i) { |z| z.f } }
1.upto(30) { |i| Module.new { refine(C) { def f = "T#{super}" } } }
p c.f
