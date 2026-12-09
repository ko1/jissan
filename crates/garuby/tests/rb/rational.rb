# Rational (rational.rb, loaded at the first one) and Integer / Float operators with a Rational or a coerce-able operand.
p defined?(Rational), Rational.ancestors.include?(Numeric)
p 3r, 1.5r, 1/3r, -2/4r, 0r, 3r.class, 1r.frozen?
%w[.5 1. 5e2 1/3 1.5/3 1/-3 1_000 1__0 0x10 1e-2 1.5e1/3 +2/4 -2/4 1/3.0 1/ 1e 3/0 -0 1/3x].push(" 1/3 ", "").each do |s|
  r = begin; Rational(s).inspect; rescue => e; "#{e.class}: #{e.message}"; end
  t = begin; s.to_r.inspect; rescue => e; "#{e.class}: #{e.message}"; end
  puts "#{s.inspect} #{r} #{t}"
end
[0.1, -0.1, 1.5, -2.75, 0.333, 3.0, 100.0, 1e15].each { |f| p [f, f.rationalize, f.rationalize(0.01), f.rationalize(1/100r), f.to_r] }
p (1/3r).rationalize(1/100r), (-1/3r).rationalize(1/100r), (0.1r).rationalize(1/3r), 0.5r.rationalize
p((Rational(nil) rescue $!), (Rational(Object.new) rescue $!), (Rational(:a) rescue $!))
p Rational("x", exception: false), Rational(nil, exception: false), (Rational(1, 0, exception: false) rescue $!)
p Rational(1, 2.5), Rational(1.5), Rational(1.5, 2), Rational(1r, 3), Rational("1/3", "2"), Rational(3), Rational(-6, 4), Rational(6, -4)
p((1r + :a rescue $!), (1r + nil rescue $!), (1r + "1" rescue $!), (1r < "a" rescue $!.class))
p 1 < 1r, 1 <=> 1r, 1r <=> "a", 1 == 1r, 1.0 == 1r, 1r == 1.0, 1.5 <=> 3/2r, 2 > 3/2r, 1.0 >= 3/2r, 1 == 1/2r
p 2 ** -2, (0 ** -1 rescue $!), 2 ** (1/2r), 4 ** 2r, 2r ** 0.5, (1/2r) ** -3, (-2r) ** 3, (0r ** -1 rescue $!), (-1r) ** 3, 1r ** 100
p 1.5r.round, 2.5r.round, -2.5r.round, 2.5r.round(half: :even), 2.5r.round(half: :down), (1/3r).round(2), (1/3r).floor(2), (-1/3r).ceil(1), 1234r.round(-2), 1234r.truncate(-2), (-7/2r).truncate, (-7/2r).floor, (-7/2r).ceil, (7/3r).to_i
p((2.5r.round(half: :foo) rescue $!))
p 1r.hash == Rational(1).hash, 1r.eql?(1), 1r.eql?(1r), (1/3r).to_f, -3/4r, (3/4r).abs, (-3/4r).abs, 7r % 2, -7r % 2, (7/2r).divmod(1/3r), 7r.div(2), (-7r).remainder(2)
p 1r.dup.equal?(1r), (Rational.new(1) rescue $!)
p 3r.zero?, 0r.zero?, (-1r).negative?, 1r.positive?, 1r.integer?, 1r.finite?, 1r.infinite?, 1r.to_r, 3.to_r, 3.rationalize, 3.numerator, 3.denominator, 1.5.numerator, 1.5.denominator
p 1 / 3r, 1.0 / 3r, 3r / 1.5, (1r / 0 rescue $!), 1 + 1/2r, 1 - 1/2r, 2 * (1/3r), 1 % (2/3r), 1.5 + 1/2r, 1.5 * (2/3r), 1.5 - 1/2r
p 1r / 0.0, 1.quo(3), 1.quo(2.0), 1.fdiv(3r), (1/2r).fdiv(2), (1/2r).coerce(2), (1/2r).coerce(1.5), ((1/2r).coerce("a") rescue $!)
p nil.to_r, [3/2r, 1, 0.5, 1/3r].sort, [3/2r, 1/2r].max, [1/2r, 1/3r].sum(0r), (1..3).map { |i| i / 2r }, Rational === 2r, 2r.is_a?(Comparable)
p({ 1/2r => :half }[Rational(1, 2)], (1/2r).to_s, "#{1/3r}", 10r.to_i, (10/3r).to_f.round(3))
# A coerce-able operand of Integer and Float operators (rb_num_coerce_bin / relop / cmp).
class Meters
  def initialize(v) = @v = v
  def coerce(n) = [Meters.new(n), self]
  def +(o) = "M+#{o.inspect}"
  def <(o) = nil
  def <=>(o) = 0
  def ==(o) = :yes
  def inspect = "M"
end
p 1 + Meters.new(2), 1.5 + Meters.new(2), 1 <=> Meters.new(2), 1.0 <=> Meters.new(2), 1 == Meters.new(2), 2.0 == Meters.new(2)
p((1 < Meters.new(2) rescue $!), (1 + Object.new rescue $!.class), (1.0 < Object.new rescue $!.class), 1 <=> Object.new, 1 == Object.new)
# flo_cmp: an infinite Float against an object answering infinite? (no coerce needed)
inf = Class.new(Numeric) { def initialize(s) = @s = s; def infinite? = @s; def coerce(o) = [o, 0.0] }
p [1, -1, nil, 0].map { |s| [Float::INFINITY <=> inf.new(s), -Float::INFINITY <=> inf.new(s)] }, 1.0 <=> inf.new(1)
