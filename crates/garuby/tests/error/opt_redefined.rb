# The backtrace through an operator that an opt_* instruction sends: a frame of its own, as a send.
class Vec
  def initialize(x) = @x = x
  def +(o)
    check(o)
  end

  def check(o)
    o < 0
  end
end

def total(v)
  v + nil
end

total(Vec.new(1))
