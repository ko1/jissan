class Cz
  def initialize(&b) = @b = b
  def coerce(o) = (puts "coerce #{o.class}"; @b.call(o))
end
fp = Cz.new { |o| [o.to_f, 2.0] }
ip = Cz.new { |o| [o.to_i, 5] }
p 7.divmod(fp), 7.div(fp), 7.modulo(fp), 7.remainder(fp)
p 7.ceildiv(fp)
p 7.div(2), 7.div(2.0), 7.modulo(3), -7.div(2), -7.div(2.0)
p 3.div(ip), 3.divmod(ip)
p 3 & ip, 3 | ip, 3 ^ ip
p 2.5.div(2), 2.5.div(0.5), 7.5.remainder(2)
p 2.5.divmod(fp), 2.5.div(fp)
begin; 3.div(0); rescue => e; p e.class; end
begin; 3.div(0.0); rescue => e; p e.class; end
begin; 3.divmod(nil); rescue => e; p e.class, e.message; end
begin; 3 & Cz.new { |o| nil }; rescue => e; p e.class, e.message; end
