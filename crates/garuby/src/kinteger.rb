# Kernel#Integer with a base, `exception:`, or a string the native fast path refused; loaded at the first such call.
module Kernel
  def __integer_slow(*args, exception: true)
    unless exception == true || exception == false
      raise ArgumentError, "expected true or false as exception: #{exception.inspect}"
    end
    unless (1..2).cover?(args.size)
      raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 1..2)"
    end
    x = args[0]
    if args.size == 2
      base = args[1]
      unless base.is_a?(Integer)
        unless !base.nil? && base.respond_to?(:to_int)
          raise TypeError, "no implicit conversion of #{base.nil? ? 'nil' : base.class} into Integer"
        end
        base = base.to_int
      end
      str = x.is_a?(String) ? x : (x.respond_to?(:to_str) ? x.to_str : nil)
      if str.nil?
        raise ArgumentError, "base specified for non string value" if exception
        return nil
      end
      return __integer_parse(str, base, exception)
    end
    return __integer_parse(x, 0, exception) if x.is_a?(String)
    if !x.is_a?(Integer) && x.respond_to?(:to_str)
      s = x.to_str
      return __integer_parse(s, 0, exception) if s.is_a?(String)
    end
    if x.nil?
      raise TypeError, "can't convert nil into Integer" if exception
      return nil
    end
    return x if x.is_a?(Integer)
    if x.is_a?(Float) && !exception
      return nil if x.nan? || x.infinite?
    end
    [:to_int, :to_i].each do |m|
      next unless x.respond_to?(m, true)
      r = x.__send__(m)
      return r if r.is_a?(Integer)
      if exception
        raise TypeError, "can't convert #{x.class} to Integer (#{x.class}##{m} gives #{r.nil? ? 'NilClass' : r.class})"
      end
      return nil
    end
    return nil unless exception
    name = x == true ? "true" : x == false ? "false" : x.class
    raise TypeError, "can't convert #{name} into Integer"
  end

  def __integer_try(str) = __integer_parse(str, 0, false)

  def __integer_parse(str, base, exception)
    if base == 1 || base > 36 || base < -36
      raise ArgumentError, "invalid radix #{base}"
    end
    fail = lambda do
      raise ArgumentError, "invalid value for Integer(): #{str.inspect}" if exception
      nil
    end
    # (by bytes: one that is broken is no number)
    m = /\A[ \t\n\v\f\r]*([+-]?)(.*?)[ \t\n\v\f\r]*\z/m.match(str.__send__(:__number).b)
    return fail.call unless m
    neg = m[1] == "-"
    rest = m[2]
    if (pm = /\A0([xXbBoOdD])/.match(rest))
      pbase = { "x" => 16, "b" => 2, "o" => 8, "d" => 10 }[pm[1].downcase]
      if base <= 0
        base = pbase
        rest = pm.post_match
      elsif base == pbase
        rest = pm.post_match
      end
    elsif base <= 0
      if rest.size > 1 && rest.start_with?("0")
        base = 8
      else
        base = base < -1 ? -base : 10
      end
    end
    valid = base <= 10 ? "0-#{base - 1}" : "0-9a-#{(86 + base).chr}"
    return fail.call unless /\A[#{valid}]+(?:_[#{valid}]+)*\z/i.match?(rest)
    n = rest.delete("_").to_i(base)
    neg ? -n : n
  end
  private :__integer_slow, :__integer_parse, :__integer_try
end
