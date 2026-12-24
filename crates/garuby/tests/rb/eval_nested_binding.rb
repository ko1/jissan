# An eval in an eval with the same Binding sees, and adds to, its new locals.
b = binding
b.eval("x = 1; b.eval(%q(x = 2)); p x")
b.eval("y = 1; b.eval(%q(z = 3; y = 5)); p y, (z rescue :noz)")
p b.local_variables, b.eval("[x, y, (z rescue :noz)]")
begin; b.eval("w = 7; raise 'a'"); rescue; end
p b.local_variables, b.eval("w")
c = binding
c.eval("q = 1; $pr = proc { q += 1 }; c.eval(%q(r = 2; $pr.call)); p q; p c.local_variables")
p c.eval("[q, r]")
eval("s = 1; eval(%q(s = 2)); p s")
eval("s = 1; eval(%q(s = 2), binding); p s")
def m(b2) = b2.eval("t = 1; m2($b); t")
def m2(b) = b.eval("t = 10; u = 11")
$b = binding
p m($b)
d = binding
d.eval("m = 1; d.local_variable_set(:m, 5); p m; d.local_variable_set(:n, 6); p((n rescue :non))")
p d.local_variables.first(3)
f = binding
f.eval("i = 0; while i < 3; f.eval(%q(i += 1)); end; p i")
3.times { f.eval("acc = (defined?(acc) && acc || 0) + 1; p acc") }
g = binding
200.times { |k| g.eval("v#{k % 10} = #{k}; g.eval(%q(v#{k % 10} += 1; 'a' * 100)); raise unless v#{k % 10} == #{k + 1}") }
p g.eval("[v0, v9]")
