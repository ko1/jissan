def e
  r = yield
  p r
rescue Exception => ex
  puts "#{ex.class}: #{ex.message}"
end
e { :b.clamp(:a, :c) }
e { :z.clamp(:a, :c) }
e { :b.clamp(:a..:c) }
e { :b.between?(:a, :c) }
e { :b < :c }
e { :b >= :c }
e { :b == :b }
e { :b.clamp(:c, :a) }
e { 65.chr("UTF-8") }
e { 0x20ac.chr("UTF-8") }
e { 0x20ac.chr(Encoding::UTF_8).bytes }
e { 0x20ac.chr("UTF-8").encoding }
e { 65.chr(Encoding::UTF_8) }
e { 256.chr }
e { 0x20ac.chr }
e { -1.chr("UTF-8") }
e { 0x110000.chr("UTF-8") }
e { 0xd800.chr("UTF-8") }
e { 65.chr("US-ASCII") }
e { 200.chr("US-ASCII") }
e { 65.chr("foo") }
e { 65.chr(1) }
e { autoload?(:Foo) }
e { Object.autoload?(:Foo) }
e { Complex(0, 0) == 0 }
e { Complex(1, 0) == 1 }
e { Complex(1, 1) == 1 }
e { Complex(0, 0) <=> 0 }
e { Complex(1, 0) <=> 0 }
e { Complex(1, 1) <=> 0 }
e { Complex(1, 0) <=> Complex(2, 0) }
e { Complex(1, 0) <=> Rational(1, 2) }
e { Complex(1, 0) <=> 1.5 }
e { 0 == Complex(0, 0) }
e { 1 <=> Complex(1, 0) }
e { 1.0 <=> Complex(1, 0) }
e { Rational(1, 2) <=> Complex(1, 0) }
e { Rational(1, 2) == Complex(Rational(1, 2), 0) }
e { Complex(1, 0) == 1.0 }
e { 1.0 == Complex(1, 0) }
e { Complex(1, 0) + Rational(1, 2) }
e { Rational(1, 2) + Complex(1, 2) }
e { Complex(1, 2) * Rational(1, 2) }
e { Rational(1, 2) * Complex(1, 2) }
e { Complex(1, 2) / Rational(1, 2) }
e { Rational(1, 2) / Complex(1, 2) }
e { Rational(1, 2) ** Complex(1, 0) }
e { Complex(1, 2) - 1.5 }
e { 1.5 - Complex(1, 2) }
e { Complex(1, 0).to_r }
e { Complex(1, 0).to_i }
e { Complex(1, 1).to_i }
e { Complex(1.5, 0).rationalize }
e { Complex(1, 2).real? }
e { Complex(1, 2).coerce(1) }
e { Complex(3, 4).abs }
e { Complex(3, 4).abs2 }
e { Complex(3, 4).arg }
e { Complex(3, 4).polar }
e { Complex(3, 4).conj }
e { Complex(1, 2) ** 2 }
e { Complex(1, 2) ** Rational(1, 2) }
e { Complex("1+2i") }
e { Complex(1, 2).finite? }
e { Complex(1, 2).hash == Complex(1, 2).hash }
e { Complex(1, 2).eql?(Complex(1, 2)) }
e { Complex::I * Complex::I }
e { Complex(1, 2).fdiv(2) }
e { Complex(1, 2).quo(2) }
e { Complex(1, 2).numerator }
e { Complex(Rational(1, 2), 2).denominator }
