# Math's functions over inputs, with the bits of each result.  Left out: the inputs where glibc
# 2.43 and garuby's functions differ in the last bit (docs/todo.md; math_special.rb has the others).
def show(v)
  case v
  when Float then "#{v} #{[v].pack('E').unpack1('Q').to_s(16)}"
  when Array then "[" + v.map { |x| show(x) }.join(", ") + "]"
  else v.inspect
  end
end

X = [0, 1, -1, 2, 3, 10, 100, 0.0, -0.0, 0.5, -0.5, 1.5, 2.5, -2.5, 0.1, 0.3, 7.7, 1e-10, 1e-300, 5e-324, 1e300, 1e308,
     -1e300, 30.5, 171.0, -3.7, 22, 2**62, 2**64, 2**64 + 1, 2**1000, 2**1000 + 12345, 3**700, -(2**1000), 2**1023, 2**1024, 2**2000,
     Float::INFINITY, -Float::INFINITY, Float::NAN, Rational(1, 3), Rational(-7, 2), Float::MAX, Float::MIN, -Float::MIN]
SKIP = { atanh: [0.5, -0.5, 0.3], cbrt: [22] }
%i[sin cos tan asin acos atan sinh cosh tanh asinh acosh atanh exp expm1 log log2 log10 log1p sqrt cbrt frexp erf].each do |f|
  X.each do |x|
    next if SKIP.fetch(f, []).any? { |s| s.eql?(x) }
    r = begin
      show(Math.send(f, x))
    rescue => e
      "#{e.class}: #{e.message}"
    end
    puts "#{f}(#{x.inspect}) = #{r}"
  end
end
Y = [0, 1, -1, 2, 0.0, -0.0, 0.5, -2.5, 10, 2**1000, Float::INFINITY, -Float::INFINITY, Float::NAN, Rational(1, 3)]
%i[atan2 hypot log].each do |f|
  Y.each do |x|
    Y.each do |y|
      r = begin
        show(Math.send(f, x, y))
      rescue => e
        "#{e.class}: #{e.message}"
      end
      puts "#{f}(#{x.inspect}, #{y.inspect}) = #{r}"
    end
  end
end
[0, 1, -1, 1023, 1024, -1022, -1074, -1075, -1076, 2000, -2000].each do |n|
  [1.0, 0.75, -0.0, 3, 1.5, 5e-324, 1e308, 2.2250738585072014e-308].each do |x|
    puts "ldexp(#{x.inspect}, #{n}) = #{show(Math.ldexp(x, n))}"
  end
end
