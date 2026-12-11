# Inputs that made garuby panic (Rust) instead of raising what CRuby raises.
def ex; yield; rescue Exception => e; [e.class, e.message]; end
# sleep with NaN or too large
p ex { sleep(Float::NAN) }
p ex { sleep(Float::INFINITY) }
# a huge precision in format (only the length is shown)
p format("%.70000d", 1).size
p format("%.70000x", 255).size
p format("%.70000f", 1.5).size
p format("%.70000e", 1.5).size
# a default that reads a parameter not given yet
f = ->(a = a) { a }
p f.()
def m(x, a = a.to_a, b = [b]) = [x, a, b]
p m(1)
p m(1, 2, 3)
# String.dup / Float.dup
S = String.dup
s = S.new("new")
p s.class == S, s + "!", s.size, S.allocate.class == S
A = Array.dup
p A.new([1, 2]).map { _1 * 2 }
p ex { Float.dup.new }.first
p ex { Integer.dup.new }.first
# uninitialized Random
p Random.allocate.dup.rand.class
p Random.allocate.seed.class
