# `Proc#binding` (docs/eval.md 8 E4): the scope the block was made in.  The locals the block uses
# are readable and writable; the others are in the frame's registers (garuby: NotImplementedError,
# docs/eval.md 7 question 2 (b); CRuby reads them; tests/run.rs `errors` has the message).  `reg`
# is true for either.
def reg(expected)
  yield == expected
rescue NotImplementedError
  true
end

def mk
  a = 1
  q = 2
  proc { a }
end
pr = mk
b = pr.binding
p b.class, b.local_variables, b.local_variable_get(:a), reg(2) { b.local_variable_get(:q) }, b.receiver
b.local_variable_set(:a, 10)
p pr.call, b.eval("a + 1")
b.local_variable_set(:fresh, 3)
p b.local_variable_get(:fresh), b.local_variable_defined?(:fresh), pr.binding.local_variable_defined?(:fresh)

class C
  def initialize; @iv = 7; end
  def blk(&b) = b
  def mk2
    x = 5
    blk { |y| x + y }
  end
end
pb = C.new.mk2.binding
p pb.receiver.class, pb.eval("@iv"), pb.eval("x * 2"), pb.local_variable_defined?(:y)

# Nested blocks: the scope of the inner block is the outer block (and the method around).
def nest
  a = 1
  [2].map { |b| -> { a + b } }.first
end
nb = nest.binding
p nb.local_variables.sort, nb.local_variable_get(:a), nb.local_variable_get(:b), nb.eval("a + b")

# A lambda and a block of a method with a block: `yield` in its binding.
def with_blk
  -> { 1 }
end
p with_blk { :given }.binding.eval("yield")
p lambda { |z| z }.binding.class

begin
  :upcase.to_proc.binding
rescue ArgumentError => e
  p e.message
end
p method(:mk).to_proc.binding.class

# A Proc made in an eval: its binding has the eval's scope.  `Kernel#local_variables`.
def t
  a, = 0, a
  b = binding
  pr = b.eval "Proc.new { String(a) }"
  [pr.binding.eval("local_variables"), pr.binding.eval("a"), pr.call, local_variables]
end
p t
p [1].map { |x| y = x; local_variables }
