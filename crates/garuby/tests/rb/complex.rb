p 1i, 2.5i, 3ri, -1i, 1+2i, 1.0-0.0i, Complex(1, 2), Complex(1), Complex(1.5, -2), Complex(1r/2, 3)
puts Complex(1, 2), Complex(1.0, -0.0), Complex(1r/2, 3), Complex(1, Float::NAN), Complex(1, Float::INFINITY), Complex(1, -Float::INFINITY)
p Complex.rect(1, 2), Complex.rectangular(3), Complex.polar(2), Complex.polar(2, 0)
p Complex.polar(2, 3.141592653589793), Complex.polar(2, 1.5707963267948966)
c = Complex(3, 4)
p c.real, c.imaginary, c.imag, c.abs, c.abs2, c.arg, c.angle, c.conjugate, c.conj, c.rectangular, c.rect, c.real?
p c.polar
p c + 1, c - 1, c * 2, c + c, c - c, c * c, 1 + c, 1 - c, 2 * c, 2.0 * c, 1.5 + c, 1r/2 + c
p c / 2, c / 2.0, c / Complex(1, 2), c / Complex(1.0, 2), 1 / c, 1.0 / c
p c ** 0, c ** 1, c ** 2, c ** 3, c ** -1, c ** -2
p c == Complex(3, 4), c == 3, Complex(3, 0) == 3, 3 == Complex(3, 0), Complex(3, 0) == 3.0, c != Complex(3, 5)
p c.eql?(Complex(3, 4)), c.eql?(Complex(3.0, 4)), c.hash == Complex(3, 4).hash
p -c, +c, c.zero?, Complex(0, 0).zero?
p 5.real, 5.imaginary, 5.imag, 5.conj, 5.real?, 5.i, 2.5.i, 5.to_c, 2.5.to_c, 5.arg, -5.arg, 5.0.arg, -5.0.arg, 5.polar, -5.polar, 5.rect, 5.abs2, 2.5.abs2, (1r/2).to_c
p Complex(1, 0).to_i, Complex(1, 0).to_f, Complex(1, 0).to_r
begin; Complex(1, 2).to_i; rescue => e; p e.class, e.message; end
begin; Complex(1, 2) / 0; rescue => e; p e.class, e.message; end
begin; Complex(1, "a"); rescue => e; p e.class, e.message; end
begin; Complex(nil); rescue => e; p e.class, e.message; end
begin; Complex("x"); rescue => e; p e.class, e.message; end
p Complex("1+2i"), Complex("3"), Complex("-i"), Complex("2.5-1.5i"), Complex("1/2+3i"), Complex("x", exception: false)
p "1+2i".to_c, "3.5".to_c, "i".to_c, "abc".to_c, "1+2ix".to_c, " 4i".to_c
p Complex(1, 2) <=> Complex(1, 2), Complex(1, 0) <=> 2, Complex(3, 0) <=> Complex(2, 0)
p Complex::I, Complex::I * Complex::I
p Complex(1, 2).is_a?(Numeric), Complex(1, 2).class, Complex.ancestors.include?(Comparable)
p Complex(1, 2).frozen?, Complex(1, 2).to_c.equal?(nil)
p Complex(1.5, 2) * Complex(2, 1), Complex(1.5, 2) + Complex(2, 1.5), Complex(1, 2).fdiv(2)
p Complex(1, 2) ** 0.5
p Complex(1, 2) ** Complex(0, 1)
p c.finite?, c.infinite?, Complex(1, Float::INFINITY).infinite?
