# An Integer literal compared with a Float: the machine code compares with the literal's double, and an
# exit between the literal and the comparison must still give the interpreter the literal.
#   actual (garuby 864ffd9 --jit): NoMethodError or the wrong answer after the exit
#   expected (CRuby):              the answers below
class Num
  def initialize(f) = @f = f
  def to_f = @f
  def inspect = "num"
  def +(x) = @f + x
end

def lt(x) = 255 < x.to_f
def ge(x) = 255 >= x.to_f
def eq(x) = 255 == x.to_f
def arg(x, y) = [y, (300 > x.to_f)]
def two(x, y) = [7 < x.to_f, 9 <= y.to_f, x.class]
# (the second comparison needs no guard of its own: these are the ones that went wrong)
def twice(x, y) = [12 < x.to_f, 255 < y.to_f]
def thrice(x, y)
  a = 12.0 < x.to_f
  b = 255 < y.to_f ? 300 < x.to_f : 7 < y.to_f
  [a, b]
end
def loop4(x, y)
  k = n = 0
  while k < 4
    n += 1 if 12 < x.to_f
    n += 10 if 255 < y.to_f
    k += 1
  end
  n
end

# (leaves something else in the registers)
def fill(a, b, c, d, e, f, g, h) = [h, g, f, e, d, c, b, a].size

900.times do |i|
  x = i % 90 == 89 ? Num.new(i * 1.0) : i
  r = %i[lt ge eq].map do |m|
    fill(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0)
    send(m, x)
  end
  %i[arg two twice thrice loop4].each do |m|
    [[x, i], [i, x]].each do |a, b|
      fill(nil, nil, nil, nil, nil, nil, nil, nil)
      r << send(m, a, b)
    end
  end
  p r if i % 90 == 89 || i % 100 == 55
end
