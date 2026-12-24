# Kernel#Float, loaded at its first call (the stub is in float.rs).
module Kernel
  # Float(): decimal strings and 0x integers only (no hex fractions / exponents).
  def Float(x, exception: true)
    raise ArgumentError, "expected true or false as exception: #{exception.inspect}" unless exception == true || exception == false
    if x.is_a?(String)
      if x.__send__(:__number).b.include?("\0")
        return nil unless exception
        raise ArgumentError, "string for Float contains null byte"
      end
      s = x.ascii_only? ? x.strip : ""
      if s.match?(/\A[+-]?(?:\d+(?:_\d+)*)?(?:\.(?:\d+(?:_\d+)*)?)?(?:[eE][+-]?\d+(?:_\d+)*)?\z/) && s.match?(/\A[+-]?\.?\d/)
        return s.sub(/\.(?=\D|\z)/, ".0").to_f
      elsif s.match?(/\A[+-]?0[xX][0-9a-fA-F]+(?:_[0-9a-fA-F]+)*\z/)
        return s.to_i(16).to_f
      elsif (m = s.match(/\A([+-]?)0[xX]([0-9a-fA-F]+)(?:\.([0-9a-fA-F]+))?[pP]([+-]?\d+)\z/))
        f = m[2].to_i(16) + (m[3] ? m[3].to_i(16).to_f / (16 ** m[3].size) : 0)
        f = f * (2.0 ** m[4].to_i)
        return m[1] == "-" ? -f : f
      end
      return nil unless exception
      raise ArgumentError, "invalid value for Float(): #{x.inspect}"
    end
    return x if x.is_a?(Float)
    return x.to_f if x.is_a?(Integer)
    return nil if !exception && (x.nil? || !x.respond_to?(:to_f))
    raise TypeError, "can't convert #{x.nil? ? 'nil' : x == true ? 'true' : x == false ? 'false' : x.class} into Float" if x.nil? || x == true || x == false || !x.respond_to?(:to_f)
    r = x.to_f
    raise TypeError, "can't convert #{x.class} to Float (#{x.class}#to_f gives #{r.class})" unless r.is_a?(Float)
    r
  end

end
