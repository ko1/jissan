# A jump to a short tail (lit / move / get_instance_variable, then a branch, return or jump)
# is replaced by a copy of the tail (code.rs copy_tails): the copies keep their own caches.
class P
  def initialize(a, b, c) = (@a, @b, @c = a, b, c)
  def run(x)
    v = x ? @b : 0
    if @a && v
      [v, @c]
    else
      [:no, v]
    end
  end
  def set(a) = @a = a
  def twice(x)
    r = x > 1 ? 1 : 2
    r2 = @c
    while r < 4
      r += 1
    end
    [r, r2]
  end
end
ps = [P.new(1, 2, 3), P.new(nil, 5, 6)]
3.times do |i|
  ps.each { |pp| p pp.run(i.odd?), pp.twice(i) }
  ps[0].set(i.even? ? nil : 1)
  ps[1].instance_variable_set(:@z, i)
end
def ret(c) = c ? 1 : nil
p ret(true), ret(false)
def inrescue(c)
  v = c ? 1 : 2
  begin
    raise "x" if v == 1
    v
  rescue
    :rescued
  end
end
p inrescue(true), inrescue(false)
