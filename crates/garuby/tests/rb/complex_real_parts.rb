# Complex.polar / rect / Complex() take a Complex whose imaginary part is zero as a real; Numeric#nonzero? / to_int.
a = Complex.polar(1.0 + 0.0i, Math::PI / 2 + 0.0i)
p a.real.round(10), a.imag.round(10)
p Complex.polar(2.0, 0.0), Complex.polar(3)
p Complex.rect(1 + 0i, 2.0 + 0i)
p((Complex.polar(1 + 1i) rescue $!.class))
p((Complex.polar("1") rescue $!.message))
p Rational(1, 3).nonzero?, Rational(0, 3).nonzero?, Rational(7, 2).to_int
p Complex(1, 0).nonzero?, Complex(0, 0).nonzero?
