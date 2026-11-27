# In a block, the receiver of `def o.x` and the scope of `class m::C` are variables of the
# scope outside of the block.
o = Object.new
[1].each { def o.hi = :hi }
p o.hi
[2].each { |i| def o.twice(x) = x * 2 }
p o.twice(4)
module Box; end
m = Box
[3].each do
  class m::Inner
    def v = 7
  end
  module m::Mod
  end
end
p Box::Inner.new.v, Box::Mod
def mk
  r = Object.new
  1.times { def r.k = :k }
  r
end
p mk.k
