# Math's module functions (math.c): argument conversion, domain errors, arity, the Method objects.
def t(label)
  r = yield
  puts "#{label}: #{r.inspect}"
rescue Exception => e
  puts "#{label}: #{e.class}: #{e.message}"
end

p defined?(Math)
class N1 < Numeric; def to_f = 2.25; end
class N2 < Numeric; end
class N3 < Numeric; def to_f = 3; end
class N4 < Numeric; def to_f = nil; end
class N5 < Numeric; def to_f = raise(ZeroDivisionError, "boom"); end
class O1; def to_f = 4.0; end
[nil, true, false, "1", :a, [1], {}, O1.new, N1.new, N2.new, N3.new, N4.new, N5.new, 1..2,
 Complex(1, 2), Complex(4, 0), Complex(-4, 0), Complex(1.5, 0.0), Rational(9, 4), 2**70].each do |x|
  t("sqrt(#{x.class})") { Math.sqrt(x) }
  t("sin(#{x.class})") { Math.sin(x) }
  t("log(4, #{x.class})") { Math.log(4, x) }
  t("atan2(#{x.class}, nil)") { Math.atan2(x, nil) }
  t("hypot(nil, #{x.class})") { Math.hypot(nil, x) }
  t("ldexp(#{x.class}, nil)") { Math.ldexp(x, nil) }
  t("frexp(#{x.class})") { Math.frexp(x) }
  t("lgamma(#{x.class})") { Math.lgamma(x) }
end
t("arity0") { Math.sqrt }
t("arity2") { Math.sqrt(1, 2) }
t("log0") { Math.log }
t("log3") { Math.log(1, 2, 3) }
t("atan2_1") { Math.atan2(1) }
t("hypot_3") { Math.hypot(1, 2, 3) }
t("kw") { Math.sqrt(x: 1) }
t("block") { Math.sqrt(4) { 1 } }
t("splat") { Math.sqrt(*[9]) }
[0, 1, -1, 1.5, 2.9, -2.9, 1023, 1024, -1074, -1075, 2**31 - 1, 2**31, -2**31, -2**40, 2**64, 3e9, 1e20, -1e20,
 Float::NAN, Float::INFINITY, -Float::INFINITY, Rational(3, 2), nil, "1", :a, Object.new.class].each do |n|
  t("ldexp(0.75, #{n.inspect})") { Math.ldexp(0.75, n) }
end
[0.0, -0.0, 1.0, 1234.0, -5.5, 5e-324, 2.2250738585072014e-308, 1e308, Float::INFINITY, Float::NAN, 7, 2**80].each do |x|
  t("frexp(#{x.inspect})") { Math.frexp(x) }
end
t("ldexp(5e-324, 1)") { Math.ldexp(5e-324, 1) }
t("ldexp(1.5, -1074)") { Math.ldexp(1.5, -1074) }
t("ldexp(0.75, -1074)") { Math.ldexp(0.75, -1074) }
t("ldexp(1e308, -2098)") { Math.ldexp(1e308, -2098) }
t("ldexp(1e-308, 2000)") { Math.ldexp(1e-308, 2000) }
%i[acos asin acosh atanh log log2 log10 log1p sqrt gamma lgamma].each do |f|
  t("#{f}(-2)") { Math.send(f, -2) }
end
t("gamma(-Inf)") { Math.gamma(-Float::INFINITY) }
t("lgamma(-Inf)") { Math.lgamma(-Float::INFINITY) }
t("log(1, -1)") { Math.log(1, -1) }
t("log(-1, nil)") { Math.log(-1, nil) }
t("log(nil, -1)") { Math.log(nil, -1) }
p Math.sqrt(-0.0), Math.sqrt(Float::NAN), Math.sqrt(Float::INFINITY), Math.sqrt(4), Math.sqrt(2**1000), Math.sqrt(10**400)
p Math.log(0), Math.log(0, 2), Math.log(0, 0), Math.log(2, 0), Math.log(1, 1), Math.log(8, 2), Math.log(-0.0)
p Math.log(2**1000), Math.log(10**400), Math.log(10**400, 10), Math.log(2**1000, 2**10), Math.log(2**1100, 2)
p Math.log2(2**5000), Math.log10(10**500), Math.log1p(10**400), Math.log1p(-1), Math.log2(0), Math.log10(0)
p Math.atanh(1), Math.atanh(-1), Math.atan2(0.0, -0.0), Math.atan2(-0.0, -0.0), Math.atan2(-0.0, 0.0), Math.atan2(0, 0)
p Math.cbrt(-27), Math.cbrt(-0.0), Math.cbrt(27), Math.cbrt(64.0), Math.cbrt(Float::INFINITY)
p Math.gamma(1), Math.gamma(23), Math.gamma(-0.0), Math.gamma(Float::NAN), Math.lgamma(-1), Math.lgamma(-0.0), Math.lgamma(Float::NAN)
p Math.expm1(1e-10), Math.log1p(1e-10), Math.expm1(0), Math.log1p(0)
p Math.gamma(24), Math.gamma(30), Math.gamma(100), Math.gamma(171), Math.gamma(172), Math.gamma(24.5)
p Math::PI, Math::E, Math.constants.sort, Math::DomainError.superclass, Math::DomainError.new.message
begin
  Math.sqrt(-1)
rescue Math::DomainError => e
  p e.message, e.backtrace[0..1].map { |l| File.basename(l) }, e.backtrace_locations[0].label
end
def deep = Math.atan2(nil, 1)
begin
  deep
rescue TypeError => e
  p e.message, e.backtrace[0..2].map { |l| File.basename(l) }
end
%i[sqrt log atan2 ldexp frexp lgamma].each do |m|
  mm = Math.method(m)
  puts "#{mm.inspect} #{mm.arity} #{mm.owner.inspect} #{mm.parameters.inspect} #{mm.source_location.inspect}"
  puts "  #{Math.instance_method(m).inspect} #{mm.unbind.inspect}"
end
p Math.method(:sqrt).call(16), Math.method(:sqrt).to_proc.call(25), [1, 4, 9].map(&Math.method(:sqrt))
p Math.respond_to?(:sqrt), Math.respond_to?(:__f), Math.respond_to?(:__math), Math.respond_to?(:expm1)
p Math.singleton_methods.sort, Math.private_instance_methods(false).sort, Math.instance_methods(false)
p Math.frozen?, Math.class, Math.ancestors, defined?(Math.sqrt), defined?(Math::PI)
p Math.method_defined?(:sqrt), Math.private_method_defined?(:sqrt), Math.singleton_class.method_defined?(:sqrt)
p Object.new.respond_to?(:sqrt), Kernel.private_method_defined?(:__math)
t("Object#sqrt") { Object.new.sqrt(4) }
class IncM
  include Math
  def go = [sqrt(4), log(8, 2), atan2(1, 1), hypot(3, 4), frexp(8.0), cbrt(27), PI]
end
p IncM.new.go
t("IncM.new.sqrt") { IncM.new.sqrt(4) }
p IncM.new.send(:sqrt, 9), Math::sqrt(64)
$calls = 0
class N6 < Numeric; def to_f; $calls += 1; 9.0; end; end
Math.sqrt(N6.new); Math.hypot(N6.new, N6.new); Math.log(N6.new, N6.new)
p $calls
class Integer
  alias __orig_to_f to_f
  def to_f = 100.0
end
t("Integer#to_f sqrt(4)") { Math.sqrt(4) }
t("Integer#to_f sqrt(2**70)") { Math.sqrt(2**70) }
t("Integer#to_f log(2**1100)") { Math.log(2**1100) }
t("Integer#to_f ldexp(4, 1)") { Math.ldexp(4, 1) }
class Integer
  alias to_f __orig_to_f
end
t("restored") { Math.sqrt(4) }
class Float
  def to_f = 8.0
end
t("Float#to_f") { Math.sqrt(4.0) }
