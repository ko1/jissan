# Methods of Regexp and MatchData that few programs call: loaded at the first call of one (regexp/mod.rs `late`).
class Regexp
  def self.try_convert(o)
    return o if Regexp === o
    return nil unless o.respond_to?(:to_regexp, true)
    r = o.__send__(:to_regexp)
    return r if r.nil? || Regexp === r
    raise TypeError, "can't convert #{o.class} into Regexp (#{o.class}#to_regexp gives #{r.class})"
  end

  def named_captures = __named.to_h
end

class MatchData
  # `[]` of a Range, of a start and a length, or of what has to_int.
  private def __aref(i, len = (one = true; nil))
    return to_a[i, len] unless one || len.nil?
    to_a[i]
  end

  def values_at(*idx)
    idx.flat_map { |i| Range === i ? to_a.values_at(i) : [self[i]] }
  end

  def named_captures(symbolize_names: false)
    h = {}
    names.each { |n| h[symbolize_names ? n.to_sym : n] = self[n] }
    h
  end

  def deconstruct_keys(keys)
    return named_captures(symbolize_names: true) if keys.nil?
    raise TypeError, "wrong argument type #{keys.class} (expected Array)" unless Array === keys
    ns = names
    h = {}
    return h if ns.size < keys.size
    keys.each do |k|
      raise TypeError, "wrong argument type #{k.class} (expected Symbol)" unless Symbol === k
      return h unless ns.include?(k.name)
      h[k] = self[k]
    end
    h
  end

  def match_length(n) = match(n)&.length

  def integer_at(n, base = 10)
    base = base.to_int
    raise ArgumentError, "invalid radix #{base}" if base < 0
    s = self[n]
    s && s.to_i(base)
  end
end
