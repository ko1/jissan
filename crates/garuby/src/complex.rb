# Complex, loaded at the first Complex made or asked of a Numeric (a `2i` literal, Kernel#Complex, Complex.rect / polar,
# Numeric#real / imaginary / conj / arg / polar / i, String#to_c; the stubs are builtins.rs `complex_stubs`).
# The parts are Integers, Floats or Rationals. Float math is `__fmath` (builtins.rs; there is no Math module here).
class Complex < Numeric
  class << self
    undef_method :new

    def __new(r, i)
      c = allocate
      c.__set(r, i)
    end

    # f_add / f_sub of complex.c: an exact 0 operand gives the other one unchanged (so -0.0 + 0 is -0.0).
    def __add(a, b) = b.equal?(0) ? a : (a.equal?(0) ? b : a + b)
    def __sub(a, b) = b.equal?(0) ? a : a - b

    def __real?(x) = x.is_a?(Integer) || x.is_a?(Float) || x.is_a?(Rational)

    def __check(x)
      return x if __real?(x)
      x = x.real if x.is_a?(Complex) && x.imaginary == 0
      return x if __real?(x)
      raise TypeError, "not a real" unless x.is_a?(Numeric) && x.real?
      x
    end

    def rect(r, i = 0)
      r = __check(r)
      i = __check(i)
      __new(r, i)
    end
    alias rectangular rect

    def polar(r, theta = 0)
      r = __check(r)
      theta = __check(theta)
      __polar(r, theta)
    end

    def __polar(r, theta)
      return __new(r, 0.0) if r == 0 || theta == 0
      if theta.is_a?(Float)
        if theta == 3.141592653589793
          return __new(-r, 0.0)
        elsif theta == 1.5707963267948966
          return __new(0.0, r)
        end
      end
      c = __fmath(2, theta.to_f, 0.0)
      s = __fmath(3, theta.to_f, 0.0)
      __new(r * c, r * s)
    end

    def __sign_neg?(x)
      x.is_a?(Float) ? (x < 0 || (x == 0 && 1.0 / x < 0)) : x < 0
    end

    def __quo(a, b)
      if a.is_a?(Float) || b.is_a?(Float)
        a.to_f / b
      elsif a.is_a?(Integer) && b.is_a?(Integer)
        q = a.quo(b)
        q.denominator == 1 ? q.numerator : q
      else
        q = a / b
        q.is_a?(Rational) && q.denominator == 1 ? q.numerator : q
      end
    end

    # Kernel#Complex of one value that is not a String.
    def __conv(a)
      case a
      when Complex then a
      when Integer, Float, Rational then __new(a, 0)
      when nil then raise TypeError, "can't convert nil into Complex"
      else
        if a.respond_to?(:to_c)
          a.to_c
        elsif a.respond_to?(:real?) && a.real?
          __new(a, 0)
        else
          raise TypeError, "can't convert #{a.class} into Complex"
        end
      end
    end

    # A number at s[i...]: [value, next index] or nil.
    def __scan_real(s, i)
      n = s.size
      j = i
      j += 1 if j < n && (s[j] == "+" || s[j] == "-")
      d0 = j
      j += 1 while j < n && (s[j] >= "0" && s[j] <= "9" || (s[j] == "_" && j > d0 && s[j + 1] && s[j + 1] >= "0" && s[j + 1] <= "9"))
      return nil if j == d0
      isf = false
      if j + 1 < n && s[j] == "." && s[j + 1] >= "0" && s[j + 1] <= "9"
        isf = true
        j += 1
        j += 1 while j < n && (s[j] >= "0" && s[j] <= "9" || s[j] == "_")
      end
      if j < n && (s[j] == "e" || s[j] == "E")
        k = j + 1
        k += 1 if k < n && (s[k] == "+" || s[k] == "-")
        if k < n && s[k] >= "0" && s[k] <= "9"
          k += 1 while k < n && s[k] >= "0" && s[k] <= "9"
          isf = true
          j = k
        end
      end
      txt = s[i...j].delete("_")
      if !isf && j + 1 < n && s[j] == "/" && s[j + 1] >= "0" && s[j + 1] <= "9"
        k = j + 1
        k += 1 while k < n && s[k] >= "0" && s[k] <= "9"
        return [Rational(txt.to_i, s[(j + 1)...k].to_i), k]
      end
      [isf ? txt.to_f : txt.to_i, j]
    end

    # String#to_c (strict: nil unless all of s is a Complex).
    def __parse(s, strict)
      s = s.strip if strict
      s = s.lstrip
      n = s.size
      i = 0
      re = 0
      im = 0
      if n > 0 && (s[0] == "i" || s[0] == "j")
        return strict && n != 1 ? nil : __new(0, 1)
      end
      if n > 1 && (s[0] == "+" || s[0] == "-") && (s[1] == "i" || s[1] == "j")
        return strict && n != 2 ? nil : __new(0, s[0] == "-" ? -1 : 1)
      end
      a = __scan_real(s, 0)
      return(strict ? nil : __new(0, 0)) unless a
      v, i = a
      if i < n && (s[i] == "i" || s[i] == "j")
        i += 1
        return nil if strict && i != n
        return __new(0, v)
      end
      re = v
      if i < n && (s[i] == "+" || s[i] == "-")
        if i + 1 < n && (s[i + 1] == "i" || s[i + 1] == "j")
          im = s[i] == "-" ? -1 : 1
          i += 2
        else
          b = __scan_real(s, i)
          if b && b[1] < n && (s[b[1]] == "i" || s[b[1]] == "j")
            im = b[0]
            i = b[1] + 1
          end
        end
      end
      return nil if strict && i != n
      __new(re, im)
    end
  end

  def __set(r, i)
    @real = r
    @image = i
    freeze
  end

  attr_reader :real
  def imaginary = @image
  alias imag imaginary
  def real? = false
  def rectangular = [@real, @image]
  alias rect rectangular

  # complex.c nucomp_abs: a zero part gives the other's abs as it is (a Float if the zero is one).
  def abs
    if @real == 0
      a = @image.abs
      return @real.is_a?(Float) && !@image.is_a?(Float) ? a.to_f : a
    end
    if @image == 0
      a = @real.abs
      return @image.is_a?(Float) && !@real.is_a?(Float) ? a.to_f : a
    end
    __fmath(0, @real.to_f, @image.to_f)
  end
  alias magnitude abs

  def abs2 = @real * @real + @image * @image

  def arg = __fmath(1, @image.to_f, @real.to_f)
  alias angle arg
  alias phase arg

  def polar = [abs, arg]
  def conjugate = Complex.__new(@real, -@image)
  alias conj conjugate

  def -@ = Complex.__new(-@real, -@image)
  def +@ = self

  def +(o)
    case o
    when Complex then Complex.__new(Complex.__add(@real, o.real), Complex.__add(@image, o.imag))
    when Integer, Float, Rational then Complex.__new(Complex.__add(@real, o), @image)
    else __coerced(:+, o)
    end
  end

  def -(o)
    case o
    when Complex then Complex.__new(Complex.__sub(@real, o.real), Complex.__sub(@image, o.imag))
    when Integer, Float, Rational then Complex.__new(Complex.__sub(@real, o), @image)
    else __coerced(:-, o)
    end
  end

  def *(o)
    case o
    when Complex then Complex.__new(@real * o.real - @image * o.imag, @real * o.imag + @image * o.real)
    when Integer, Float, Rational then Complex.__new(@real * o, @image * o)
    else __coerced(:*, o)
    end
  end

  def /(o)
    case o
    when Complex
      br = o.real
      bi = o.imag
      if @real.is_a?(Float) || @image.is_a?(Float) || br.is_a?(Float) || bi.is_a?(Float)
        if br.abs > bi.abs
          r = bi.to_f / br
          n = br * (1 + r * r)
          Complex.__new((@real + @image * r).to_f / n, (@image - @real * r).to_f / n)
        else
          r = br.to_f / bi
          n = bi * (1 + r * r)
          Complex.__new((@real * r + @image).to_f / n, (@image * r - @real).to_f / n)
        end
      else
        n = o.abs2
        t = self * o.conjugate
        Complex.__new(Complex.__quo(t.real, n), Complex.__quo(t.imag, n))
      end
    when Integer, Float, Rational
      Complex.__new(Complex.__quo(@real, o), Complex.__quo(@image, o))
    else __coerced(:/, o)
    end
  end
  alias quo /

  def fdiv(o)
    return Complex.__new(@real.to_f, @image.to_f) / o if o.is_a?(Complex)
    raise TypeError, "#{o.nil? || o == true || o == false ? o.inspect : o.class} can't be coerced into Complex" unless o.is_a?(Numeric)
    Complex.__new(@real.to_f / o, @image.to_f / o)
  end

  def **(o)
    o = o.real if o.is_a?(Complex) && o.imag.is_a?(Integer) && o.imag == 0
    o = o.numerator if o.is_a?(Rational) && o.denominator == 1
    return Complex.__new(1, 0) if o.is_a?(Integer) && o == 0
    return self if o.is_a?(Integer) && o == 1
    if o.is_a?(Integer)
      if o < 0
        if (real.is_a?(Integer) || real.is_a?(Rational)) && (imag.is_a?(Integer) || imag.is_a?(Rational))
          # exact parts: the reciprocal is made of Rationals (CRuby's (0/1)*i, not 0i)
          n = real * real + imag * imag
          raise ZeroDivisionError, "divided by 0" if n == 0
          return Complex.__new(Rational(real, 1) / n, Rational(-imag, 1) / n) ** -o
        end
        return (Complex.__new(1, 0) / self) ** -o
      end
      # A Bignum exponent: only 0 and the units stay finite (as CRuby's "exponent is too large").
      if (o >> 62) != 0 && !(real.is_a?(Integer) && imag.is_a?(Integer) && real.abs + imag.abs <= 1)
        raise ArgumentError, "exponent is too large"
      end
      x = self
      z = Complex.__new(1, 0)
      n = o
      while n > 0
        z *= x if n.odd?
        x *= x
        n >>= 1
      end
      return z
    end
    if o.is_a?(Complex)
      r, theta = polar
      r = r.to_f
      ore = o.real
      oim = o.imag
      nr = __fmath(5, ore * __fmath(6, r, 0.0) - oim * theta, 0.0)
      ntheta = theta * ore + oim * __fmath(6, r, 0.0)
      return Complex.__polar(nr, ntheta)
    end
    if Complex.__real?(o)
      r, theta = polar
      return Complex.__polar(r**o, theta * o)
    end
    __coerced(:**, o)
  end

  def ==(o)
    case o
    when Complex then @real == o.real && @image == o.imag
    when Integer, Float, Rational then @real == o && @image == 0
    else o == self
    end
  end

  def <=>(o)
    if o.is_a?(Complex)
      @image == 0 && o.imag == 0 ? @real <=> o.real : nil
    elsif Complex.__real?(o)
      @image == 0 ? @real <=> o : nil
    end
  end

  def coerce(o)
    case o
    when Integer, Float, Rational then [Complex.__new(o, 0), self]
    when Complex then [o, self]
    else raise TypeError, "#{o.class} can't be coerced into Complex"
    end
  end

  def __coerced(op, o)
    unless o.respond_to?(:coerce)
      name = (o.nil? || o == true || o == false || o.is_a?(Symbol)) ? o.inspect : o.class
      raise TypeError, "#{name} can't be coerced into Complex"
    end
    a, b = o.coerce(self)
    a.__send__(op, b)
  end

  def hash = [Complex, @real, @image].hash
  def eql?(o) = o.is_a?(Complex) && @real.class == o.real.class && @image.class == o.imag.class && self == o

  def zero? = @real == 0 && @image == 0
  def finite? = !(@real.is_a?(Float) && !@real.finite?) && !(@image.is_a?(Float) && !@image.finite?)
  def infinite? = ((@real.is_a?(Float) && @real.infinite?) || (@image.is_a?(Float) && @image.infinite?)) ? 1 : nil

  def __fmt(m)
    r = @real.__send__(m)
    i = @image
    neg = Complex.__sign_neg?(i)
    s = (neg ? -i : i).__send__(m)
    last = s[-1]
    star = (last >= "0" && last <= "9") ? "" : "*"
    "#{r}#{neg ? '-' : '+'}#{s}#{star}i"
  end

  def to_s = __fmt(:to_s)
  def inspect = "(#{__fmt(:inspect)})"

  def __exact_zero_imag(what)
    raise RangeError, "can't convert #{self} into #{what}" if @image.is_a?(Float) || @image != 0
  end

  def to_i
    raise RangeError, "can't convert #{self} into Integer" if @image.is_a?(Float) || @image != 0
    @real.to_i
  end

  def to_f
    raise RangeError, "can't convert #{self} into Float" if @image.is_a?(Float) || @image != 0
    @real.to_f
  end

  def to_r
    raise RangeError, "can't convert #{self} into Rational" if @image != 0
    @real.to_r
  end

  def rationalize(*a)
    __exact_zero_imag("Rational")
    @real.rationalize(*a)
  end

  def to_c = self
  def numerator
    cd = denominator
    Complex.__new(@real.numerator * cd.div(@real.denominator), @image.numerator * cd.div(@image.denominator))
  end
  def denominator = @real.denominator.lcm(@image.denominator)

  I = __new(0, 1)
end

module Kernel
  def Complex(a, b = (missing = true), exception: true)
    raise ArgumentError, "expected true or false as exception: #{exception.inspect}" unless exception == true || exception == false
    begin
      raise TypeError, "can't convert nil into Complex" if !missing && b.nil?
      if a.is_a?(String)
        c = Complex.__parse(a, true)
        raise ArgumentError, "invalid value for convert(): #{a.inspect}" unless c || !exception
        a = c
        return nil unless a
      end
      return Complex.__conv(a) if missing
      if b.is_a?(String)
        c = Complex.__parse(b, true)
        raise ArgumentError, "invalid value for convert(): #{b.inspect}" unless c || !exception
        b = c
        return nil unless b
      end
      if a.is_a?(Complex) || b.is_a?(Complex)
        return Complex.__conv(a) + Complex.__conv(b) * Complex::I
      end
      a = Complex.__check(a)
      b = Complex.__check(b)
      Complex.__new(a, b)
    rescue TypeError, ArgumentError
      raise if exception
      nil
    end
  end
  private :Complex

  # A `2i` literal (compile.rs).
  def __imaginary(n) = Complex.__new(0, n)
  private :__imaginary
end

class Numeric
  def real = self
  def imaginary = 0
  alias imag imaginary
  def real? = true
  def conj = self
  alias conjugate conj
  def abs2 = self * self
  def arg = (is_a?(Float) && nan?) ? self : (Complex.__sign_neg?(self) ? 3.141592653589793 : 0)
  alias angle arg
  alias phase arg
  def polar = [abs, arg]
  def rect = [self, 0]
  alias rectangular rect
  def i = Complex.__new(0, self)
  def to_c = Complex.__new(self, 0)
  def integer? = false
end

class Complex
  undef_method :i, :<, :<=, :>, :>=, :between?, :clamp
end

class String
  def to_c = Complex.__parse(self, false) || Complex.__new(0, 0)
end
