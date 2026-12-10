class C
  def initialize; @hclk = 0; @hclk_target = 3; @n = 0; end
  def wait_one_clock
    @hclk += 1
    @n += 1 if @hclk_target <= @hclk
  end
  def run; 5.times { wait_one_clock }; [@hclk, @n]; end

  # read of a not-yet-set ivar, twice, then set and read
  def unset; a = @u; b = @u; @u = 5; [a, b, @u]; end

  # a call between may change the ivar
  def bump; @v = (@v || 0) + 10; end
  def across_call; @v = 1; bump; @v; end
  def across_set_via_send; @w = 1; instance_variable_set(:@w, 2); @w; end
  def across_binary(o); @x = 1; t = o + 1; [@x, t]; end
  def across_yield; @y = 1; yield; @y; end
  def across_block_call; @z = 1; [1].each { @z = 7 }; @z; end
  def read_read; a = @hclk; b = @hclk; a.equal?(b); end
  def set_two; @p = 1; @q = 2; @p = 3; [@p, @q]; end
end
class P; def +(x); $c.instance_variable_set(:@x, 99); 5; end; end
$c = C.new
p $c.run
p $c.unset
p $c.across_call
p $c.across_set_via_send
p $c.across_binary(P.new)
p $c.across_binary(1)
p($c.across_yield { $c.instance_variable_set(:@y, 42) })
p $c.across_block_call
p $c.read_read
p $c.set_two
begin
  def f2; @a = 1; @a; end
  p f2
end
class D
  def r; begin; @e = 1; x = @e; raise "x"; rescue; [x, @e]; end; end
end
p D.new.r
