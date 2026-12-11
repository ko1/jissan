# Inputs whose last digit glibc 2.43's correctly rounded functions and the fdlibm port agree on (docs/todo.md lists the others).
[0.0, -0.0, 1.0, 2.0, 2.5, 3.0, 5.0, 10.0, 23.0, 30.5, 100.0, 172.0, -0.5, 1e-300, 0.1, 0.3, 7.7, Float::INFINITY, Float::NAN].each do |x|
  puts "gamma(#{x}) = #{Math.gamma(x)}"
end
[0.0, -0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.2, 5.0, 23.0, 24.0, 30.5, 171.0, 172.0, -0.5, 1e-10, 1e-300, 0.3, 1.2345, Float::INFINITY, Float::NAN].each do |x|
  puts "lgamma(#{x}) = #{Math.lgamma(x)}"
end
[-1.0, -2, -Float::INFINITY].each do |x|
  begin
    Math.gamma(x)
  rescue Math::DomainError => e
    puts e.message
  end
end
begin
  Math.lgamma(-Float::INFINITY)
rescue Math::DomainError => e
  puts e.message
end
[0.0, -0.0, 0.1, 0.5, 1.0, 1.5, 2.0, 3.0, 5.5, 6.0, 10.0, -0.5, -1.0, -3.7, 1e-5, 0.84375, 0.9, 2.8, 4.0, 7.0, 27.0, 28.0,
 Float::INFINITY, -Float::INFINITY, Float::NAN].each do |x|
  puts "erf(#{x}) = #{Math.erf(x)}"
end
[0.0, -0.0, 0.5, 1.0, 1.5, -0.5, -1.0, -3.7, 1e-5, 0.9, 2.8, 4.0, 5.5, 7.0, 27.0, 28.0, Float::INFINITY, -Float::INFINITY, Float::NAN].each do |x|
  puts "erfc(#{x}) = #{Math.erfc(x)}"
end
p Math.gamma(5), Math.erf(1), Math.lgamma(3), Math.erfc(1), Math.lgamma(-1), Math.lgamma(0), Math.gamma(0)
