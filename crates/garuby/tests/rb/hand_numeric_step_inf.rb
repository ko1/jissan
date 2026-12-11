# Numeric#step: an infinite Float step yields self once; a non-Numeric step makes a plain Enumerator
def t
  p yield
rescue => e
  p [e.class, e.message]
end
t { a = []; 42.0.step(100, Float::INFINITY) { |x| a << x }; a }
t { a = []; 42.0.step(1, -Float::INFINITY) { |x| a << x }; a }
t { a = []; 42.0.step(1, Float::INFINITY) { |x| a << x }; a }
t { a = []; Float::INFINITY.step(Float::INFINITY, Float::INFINITY) { |x| a << x }; a }
t { a = []; 1.0.step(2.0, 0.5) { |x| a << x }; a }
t { 1.step(5, "foo").class }
t { 1.1.step(5.1, "1") {} }
t { 1.step(5, "1") {} }
t { [1.step(3).class, 1.0.step(by: 2, to: 5).to_a] }
