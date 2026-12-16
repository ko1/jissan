# Rational, loaded at the first Rational made (Kernel#Rational, a `3r` literal, #to_r, #rationalize; the stubs are
# builtins.rs `rational_stubs`). A numerator or denominator past a Fixnum is a Bignum (docs/bignum.md).
class Rational < Numeric
  class << self
    undef_method :new

    # Already in lowest terms, `d` > 0.
    def __new(n, d)
      r = allocate
      r.__set(n, d)
    end

    def __reduce(n, d)
      raise ZeroDivisionError, "divided by 0" if d == 0
      if d < 0
        n = -n
        d = -d
      end
      g = __gcd(n, d)
      __new(n / g, d / g)
    end

    def __gcd(a, b)
      a = -a if a < 0
      while b != 0
        a, b = b, a % b
      end
      a
    end

    # Kernel#Rational's conversion of one argument: an Integer or a Rational.
    def __conv(a, single)
      case a
      when Integer, Rational then a
      when Float then a.to_r
      when String then __parse(a, true)
      when nil then raise TypeError, "can't convert nil into Rational"
      else
        if a.respond_to?(:to_r)
          r = a.to_r
          raise TypeError, "can't convert #{a.class} into Rational (#{a.class}#to_r gives #{r.class})" unless r.is_a?(Rational)
          return r
        end
        return a.to_int if a.respond_to?(:to_int)
        raise TypeError, single ? "can't convert #{a.class} into Rational" : "not an integer"
      end
    end

    # CRuby's read_rat: [sign] num [/ num], num = digits [. digits] [e [sign] digits]; `strict` (Kernel#Rational)
    # takes surrounding white space only, else (String#to_r) the longest valid prefix (0 if none).
    def __parse(s, strict)
      i = 0
      i += 1 while i < s.size && " \t\n\v\f\r".include?(s[i])
      neg = false
      if s[i] == "-" || s[i] == "+"
        neg = s[i] == "-"
        i += 1
      end
      n = __num(s, i)
      if n
        i = n[2]
        if s[i] == "/" && (d = __num(s, i + 1))
          i = d[2]
          r = __reduce(n[0] * d[1], n[1] * d[0])
        else
          r = __reduce(n[0], n[1])
        end
      end
      if strict
        i += 1 while i < s.size && " \t\n\v\f\r".include?(s[i])
        raise ArgumentError, "invalid value for convert(): #{s.inspect}" if n.nil? || i < s.size
      end
      return __new(0, 1) unless r
      neg ? -r : r
    end

    # [numerator, denominator, the index after] or nil.
    def __num(s, i)
      ip = __digits(s, i)
      i = ip[1] if ip
      n = ip ? ip[0] : 0
      d = 1
      if s[i] == "." && (fp = __digits(s, i + 1))
        (fp[1] - i - 1 - fp[2]).times { n *= 10; d *= 10 }
        n += fp[0]
        i = fp[1]
      elsif !ip
        return nil
      elsif s[i] == "."
        i += 1
      end
      if s[i] == "e" || s[i] == "E"
        j = i + 1
        eneg = s[j] == "-"
        j += 1 if s[j] == "-" || s[j] == "+"
        if (e = __digits(s, j))
          p10 = 10**e[0]   # (ArgumentError "exponent is too large" past CRuby's limit, as CRuby)
          eneg ? d *= p10 : n *= p10
          i = e[1]
        end
      end
      [n, d, i]
    end

    # [value, the index after, the number of underscores] of digits with single underscores between, or nil.
    def __digits(s, i)
      v = nil
      us = 0
      while i < s.size
        c = s[i]
        if c >= "0" && c <= "9"
          v = (v || 0) * 10 + c.to_i
        elsif c == "_" && v && s[i + 1] && s[i + 1] >= "0" && s[i + 1] <= "9"
          us += 1
        else
          break
        end
        i += 1
      end
      v && [v, i, us]
    end

    # CRuby's nurat_rationalize_internal: the simplest rational in (a, b).
    def __simplest(a, b)
      p0, p1, q0, q1 = 0, 1, 1, 0
      c = nil
      loop do
        c = a.ceil
        break if c < b
        k = c - 1
        p2 = k * p1 + p0
        q2 = k * q1 + q0
        t = 1 / (b - k)
        b = 1 / (a - k)
        a = t
        p0, q0, p1, q1 = p1, q1, p2, q2
      end
      __reduce(c * p1 + p0, c * q1 + q0)
    end
  end

  def __set(n, d)
    @numerator = n
    @denominator = d
    freeze
  end

  attr_reader :numerator, :denominator

  def +(o)
    case o
    when Rational then Rational.__reduce(@numerator * o.denominator + o.numerator * @denominator, @denominator * o.denominator)
    when Integer then Rational.__new(@numerator + o * @denominator, @denominator)
    when Float then to_f + o
    else __coerced(:+, o)
    end
  end

  def -(o)
    case o
    when Rational then Rational.__reduce(@numerator * o.denominator - o.numerator * @denominator, @denominator * o.denominator)
    when Integer then Rational.__new(@numerator - o * @denominator, @denominator)
    when Float then to_f - o
    else __coerced(:-, o)
    end
  end

  def *(o)
    case o
    when Rational, Integer then __muldiv(o.numerator, o.denominator)
    when Float then to_f * o
    else __coerced(:*, o)
    end
  end

  def /(o)
    case o
    when Rational, Integer
      raise ZeroDivisionError, "divided by 0" if o == 0
      o.numerator < 0 ? __muldiv(-o.denominator, -o.numerator) : __muldiv(o.denominator, o.numerator)
    when Float then to_f / o
    else __coerced(:/, o)
    end
  end
  alias quo /

  # self * (n/d), crossing the gcds first (CRuby's f_muldiv) to keep the products small.
  def __muldiv(n, d)
    g1 = Rational.__gcd(@numerator, d)
    g2 = Rational.__gcd(n, @denominator)
    Rational.__new((@numerator / g1) * (n / g2), (@denominator / g2) * (d / g1))
  end

  def **(o)
    o = o.numerator if o.is_a?(Rational) && o.denominator == 1
    if o.is_a?(Integer)
      return Rational.__new(1, 1) if o == 0 || self == 1
      return Rational.__new(o.even? ? 1 : -1, 1) if self == -1
      if @numerator == 0
        raise ZeroDivisionError, "divided by 0" if o < 0
        return self
      end
      return Rational.__new(@numerator**o, @denominator**o) if o > 0
      k = -o
      n = @denominator**k
      d = @numerator**k
      return d < 0 ? Rational.__new(-n, -d) : Rational.__new(n, d)
    end
    if @numerator == 0 && @denominator == 1 && o.is_a?(Numeric) && !o.is_a?(Float)
      raise ArgumentError, "comparison of Complex with 0 failed: unable to compare with zero" if o.is_a?(Complex)
      raise ZeroDivisionError, "divided by 0" if o < 0
      return self
    end
    case o
    when Float, Rational then to_f**o.to_f
    else __coerced(:**, o)
    end
  end

  def -@ = Rational.__new(-@numerator, @denominator)
  def +@ = self

  def <=>(o)
    case o
    when Rational, Integer then (@numerator * o.denominator) <=> (o.numerator * @denominator)
    when Float then to_f <=> o
    else
      return nil unless o.respond_to?(:coerce)
      a, b = o.coerce(self)
      a <=> b
    end
  end

  def ==(o)
    case o
    when Rational then @numerator == o.numerator && @denominator == o.denominator
    when Integer then @denominator == 1 && @numerator == o
    when Float then to_f == o
    else o == self
    end
  end

  def coerce(o)
    case o
    when Integer then [Rational.__new(o, 1), self]
    when Float then [o, to_f]
    when Rational then [o, self]
    when Complex then [o, Complex.rect(self, 0)]
    else raise TypeError, "#{o.class} can't be coerced into Rational"
    end
  end

  # rb_num_coerce_bin.
  def __coerced(op, o)
    unless o.respond_to?(:coerce)
      name = (o.nil? || o == true || o == false || o.is_a?(Symbol)) ? o.inspect : o.class
      raise TypeError, "#{name} can't be coerced into Rational"
    end
    a, b = o.coerce(self)
    a.__send__(op, b)
  end

  def hash = [Rational, @numerator, @denominator].hash
  def eql?(o) = o.is_a?(Rational) && self == o
  def to_s = "#{@numerator}/#{@denominator}"
  def inspect = "(#{@numerator}/#{@denominator})"
  def to_f = @numerator.fdiv(@denominator)
  def to_r = self
  def to_i = truncate
  def zero? = @numerator == 0
  def positive? = @numerator > 0
  def negative? = @numerator < 0
  def integer? = false
  def real? = true
  def finite? = true
  def infinite? = nil
  def abs = @numerator < 0 ? -self : self
  alias magnitude abs
  def fdiv(o) = o.is_a?(Complex) ? (self / o).to_f : o.is_a?(Numeric) ? to_f / o : __coerced(:fdiv, o)
  def div(o) = (self / o).floor
  def modulo(o) = self - o * div(o)
  alias % modulo
  def divmod(o) = [div(o), modulo(o)]

  def remainder(o)
    m = self % o
    m != 0 && (negative? ? o > 0 : o < 0) ? m - o : m
  end

  def floor(digits = :__none) = __round(digits) { |n, d| n / d }
  def ceil(digits = :__none) = __round(digits) { |n, d| -(-n / d) }
  def truncate(digits = :__none) = __round(digits) { |n, d| n < 0 ? -(-n / d) : n / d }

  def round(digits = :__none, half: nil)
    half = half.to_sym if half.is_a?(String)
    unless half.nil? || half == :up || half == :even || half == :down
      raise ArgumentError, "invalid rounding mode: #{half}"
    end
    __round(digits) do |n, d|
      neg = n < 0
      n = -n if neg
      n = n * 2 + d
      d *= 2
      if half == :even
        q = n / d
        q &= ~1 if n % d == 0
      else
        n -= 1 if half == :down
        q = n / d
      end
      neg ? -q : q
    end
  end

  # CRuby's f_round_common: no digits gives an Integer; with digits the result is self * 10**digits rounded
  # by the block, divided back (an Integer for digits < 1).
  def __round(digits)
    return yield(@numerator, @denominator) if digits == :__none
    raise TypeError, "not an integer" unless digits.is_a?(Integer)
    b = 10**digits.abs
    b = Rational.__new(1, b) if digits < 0
    s = self * b
    s = Rational.__new(yield(s.numerator, s.denominator), 1) / b
    digits < 1 ? s.truncate : s
  end

  def rationalize(eps = :__none)
    return self if eps == :__none
    e = eps.abs
    r = negative? ? -self : self
    a = r - e
    b = r + e
    return self if a == b
    s = Rational.__simplest(a, b)
    negative? ? -s : s
  end
end

class Integer
  def to_r = Rational.__new(self, 1)
  def rationalize(eps = nil) = Rational.__new(self, 1)
  def numerator = self
  def denominator = 1
  def quo(o) = o.is_a?(Float) ? fdiv(o) : Rational.__new(self, 1) / o
end

class Float
  def to_r
    raise FloatDomainError, (nan? ? "NaN" : (self > 0 ? "Infinity" : "-Infinity")) unless finite?
    f = self
    d = 1
    while f % 1 != 0
      f *= 2
      d *= 2
    end
    Rational.__reduce(f.to_i, d)
  end

  # CRuby's rb_flt_rationalize: the simplest rational within half a unit in the last place.
  def rationalize(eps = nil)
    if eps
      e = eps.abs
      a = self - e
      b = self + e
      return to_r if a == b
      return Rational.__simplest(a, b) if self >= 0
      return -Rational.__simplest(-b, -a)
    end
    return to_r if self == 0 || !finite?
    f = abs
    n = 0
    while f >= 9007199254740992.0
      f /= 2
      n += 1
    end
    while f < 4503599627370496.0
      f *= 2
      n -= 1
    end
    m = f.to_i
    return to_r if n >= 0
    den = 2**(1 - n)
    r = Rational.__simplest(Rational.__reduce(2 * m - 1, den), Rational.__reduce(2 * m + 1, den))
    self < 0 ? -r : r
  end

  def numerator = finite? ? to_r.numerator : self
  def denominator = finite? ? to_r.denominator : 1
end

class String
  def to_r = Rational.__parse(self, false)
end

class NilClass
  def to_r = Rational.__new(0, 1)
  def rationalize(eps = nil) = Rational.__new(0, 1)
end

module Kernel
  def Rational(a, b = (no_b = true), exception: true)
    raise ArgumentError, "expected true or false as exception: #{exception.inspect}" unless exception == true || exception == false
    begin
      raise TypeError, "can't convert nil into Rational" if a.nil? || (!no_b && b.nil?)
      x = Rational.__conv(a, no_b)
      return (x.is_a?(Integer) ? Rational.__new(x, 1) : x) if no_b
      y = Rational.__conv(b, false)
    rescue ArgumentError, TypeError
      raise if exception
      return nil
    end
    x = Rational.__new(x, 1) if x.is_a?(Integer)
    x / y
  end

  def __rational(n, d) = Rational.__reduce(n, d)

  private :Rational, :__rational
end
