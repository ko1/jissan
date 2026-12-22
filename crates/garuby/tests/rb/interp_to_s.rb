# String interpolation: the literal parts and the to_s of each part, with and without
# redefinitions (CRuby's objtostring does Fixnum, Symbol, nil, true, false itself).
def show(x) = "<#{x}>"
def two(a, b) = "#{a}-#{b}"

p show(12), show(-0), show(-345), show(2**62 - 1), show(2**62), show(-2**64), show(1.5), show(-0.0)
p show(1e300 * 10), show(0.1 + 0.2), show(1e20), show(1e-5), show(:sym), show(:"a b"), show(nil), show(true), show(false)
p show("str"), show([1, "a", nil]), show({a: 1}), show(1..2), show(Object), show(Comparable)
p two(1, 2), two("", ""), "#{}", "#{nil}x#{}", "a" "b#{1}" "c", "#{1}#{2}#{3}"

# one part: a new String, also for a String
s = "abc"
t = "#{s}"
p t, t.equal?(s), t.frozen?, "#{1}".frozen?

# to_s that does not give a String
class NoStr
  def to_s = 42
end
p show(NoStr.new).sub(/:0x\h+/, "")

# a String subclass with its own to_s: not called (it is a String)
class MyStr < String
  def to_s = "never"
end
p show(MyStr.new("mine"))

# redefinitions
class Integer
  alias_method :orig_to_s, :to_s
  def to_s(*) = "I"
end
p show(5), show(2**70), 5.to_s
class Integer
  alias_method :to_s, :orig_to_s
end
p show(5)
class Symbol
  def to_s = "S"
end
p show(:x)
class NilClass
  def to_s = "N"
end
p show(nil), "#{}"
class Float
  def to_s = "F"
end
p show(2.5)
class TrueClass
  def to_s = "T"
end
p show(true), show(false)

# singleton to_s on an object
o = Object.new
def o.to_s = "single"
p show(o)

# symbols, regexps, heredocs, backticks with interpolation
n = 7
p :"s#{n}", :"#{n}", /a#{n}b/, /a#{n}b/.source
h = <<~EOS
  line #{n}
  #{n * 2} more
EOS
p h
p `echo x#{n}`

# frozen string literal does not freeze interpolations
p eval("# frozen_string_literal: true\n\"a\#{1}\".frozen?"), eval("# frozen_string_literal: true\n\"a\".frozen?")

# multibyte
p "あ#{1}い", "#{"う"}#{:え}", "#{"\xe3"}".bytesize

# hot (compiled with --jit)
r = nil
200.times { |i| r = two(i, :k) }
p r
