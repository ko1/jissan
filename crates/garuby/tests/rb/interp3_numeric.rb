# The rational constructor and arithmetic use the Integer primitives.
class Integer
  def %(o) = raise("Integer#% called")
  def /(o) = raise("Integer#/ called")
  def +(o) = raise("Integer#+ called")
  def -(o) = raise("Integer#- called")
  def *(o) = raise("Integer#* called")
  def -@ = raise("Integer#-@ called")
  def <(o) = raise("Integer#< called")
  def <=>(o) = raise("Integer#<=> called")
  def ==(o) = raise("Integer#== called")
end
p Rational(9, 4), Rational(12, -8)
a = Rational(9, 4)
b = Rational(-1, 2)
p a + b, a - b, a * b, a / b, -a
p a <=> b, a == Rational(9, 4), b.negative?, a.positive?
p Rational(2**80, 2**72), Rational(0, 2**65).zero?
p Complex.rect(1, b).inspect
p Complex.rect(1, -0.0).inspect
p Complex.rect(1, b).conjugate, -Complex.rect(1, 2)
p Complex.rect(Rational(0), -0.0).zero?
p Complex.rect(1, 2) == Complex.rect(1, 2)
p Complex.rect(1, 2) <=> Complex.rect(1, 2)
begin
  p Complex.rect(1, 0) <=> Complex.rect(2, 0)
rescue RuntimeError => e
  p e.message
end

# A Numeric outside the built-in classes still handles its own sign and operations.
class Real < Numeric
  def <(o)
    puts "Real#<"
    false
  end
  def abs = 7
end
p Complex.rect(1, Real.new).inspect
