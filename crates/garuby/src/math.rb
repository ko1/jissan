# Math, made at the first reference to the constant (vm.rs lazy_const).  Float functions are `__math(op, x, y)`.
module Math
  PI = 3.141592653589793
  E = 2.718281828459045
  class DomainError < ArgumentError; end

  def self.__f(x)
    return x if x.is_a?(Float)
    return x.to_f if x.is_a?(Numeric)
    d = x.nil? ? "nil" : x == true ? "true" : x == false ? "false" : x.class.to_s
    raise TypeError, "can't convert #{d} into Float"
  end

  def self.__dom(name)
    raise DomainError, "Numerical argument is out of domain - #{name}"
  end

  OPS = %i[sin cos tan asin acos atan sinh cosh tanh asinh acosh atanh exp log log2 log10 sqrt cbrt hypot atan2]
  OPS.each_with_index do |name, op|
    if op >= 18
      define_method(name) { |x, y| __math(op, Math.__f(x), Math.__f(y)) }
    else
      define_method(name) do |x|
        f = Math.__f(x)
        case name
        when :asin, :acos then Math.__dom(name) if f > 1.0 || f < -1.0
        when :acosh then Math.__dom(name) if f < 1.0
        when :atanh then Math.__dom(name) if f > 1.0 || f < -1.0
        when :log, :log2, :log10, :sqrt then Math.__dom(name) if f < 0.0
        end
        __math(op, f, 0.0)
      end
    end
    module_function name
  end

  def log(x, base = nil)
    r = Math.__log1(x)
    return r unless base
    r / Math.__log1(base)
  end

  def self.__log1(x)
    f = Math.__f(x)
    Math.__dom("log") if f < 0.0
    __math(13, f, 0.0)
  end

  def ldexp(x, n)
    Math.__f(x) * (2.0**Integer(n))
  end

  def frexp(x)
    f = Math.__f(x)
    return [f, 0] if f == 0.0 || f.nan? || f.infinite?
    e = Math.log2(f.abs).floor + 1
    m = f / (2.0**e)
    if m.abs >= 1.0
      m /= 2.0
      e += 1
    elsif m.abs < 0.5
      m *= 2.0
      e -= 1
    end
    [m, e]
  end

  module_function :log, :ldexp, :frexp
end
