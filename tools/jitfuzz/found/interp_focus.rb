# The interpreter (no --jit) differs from CRuby master: found with the focused programs
# (focus.rb, 2026-12-23), garuby 860b1bd.  The generator avoids 1, 2 and 3 in what it compares with
# CRuby.  Each line: actual (garuby) / expected (CRuby master).

# 1. a member of a Struct is read through a redefined reader, and `each` / `[*s]` through `to_a`
S1 = Struct.new(:a, :b)
s = S1.new(1, 2)
class S1; def a = :redef; end
p s.to_a, s[0], s == S1.new(3, 2), s.inspect
#   actual:   [:redef, 2] / :redef / true / "#<struct S1 a=:redef, b=2>"
#   expected: [1, 2] / 1 / false / "#<struct S1 a=1, b=2>"
S2 = Struct.new(:a, :b)
class S2; def to_a = [:own]; end
S2.new(1, 2).each { |v| p v }
p S2.new(1, 2) == S2.new(1, 3)
#   actual:   :own / true
#   expected: 1 / 2 / false

# 2. Hash#delete does not call its block
p({}.delete(5) { |k| [:no, k] })
#   actual:   nil
#   expected: [:no, 5]

# 3. Hash#dig calls a redefined `[]`
h = { 1 => 2 }
def h.[](k) = 7
p h.dig(1)
#   actual:   7
#   expected: 2

# 4. the class made by Struct.new has no `new` of its own: `super` in one defined later
S4 = Struct.new(:a)
def S4.new(*) = super
p((S4.new(1) rescue $!.class))
S5 = Struct.new(:a)
S5.extend(Module.new { def new(*) = [:ext, super] })
p S5.new(1)
#   actual:   #<struct S4 a=1> / [:ext, #<struct S5 a=1>]
#   expected: TypeError / #<struct S5 a=1>

# 5. the label of a method of a module without a name
class L; def m = caller_locations(0, 2).map(&:label); end
L.prepend(Module.new { def m = super })
p L.new.m
#   actual:   ["L#m", "#m"]
#   expected: ["L#m", "m"]
