# StringScanner, loaded by `require "strscan"`.  Positions are bytes.  A pattern is matched
# against the rest of the string, so \A and ^ match at the scan pointer, but with fixed_anchor.
# The MatchData `@m` has the text from `@base` to the end of the match (regexp/mod.rs `__scan`).
class ScanError < StandardError; end

class StringScanner
  Error = ScanError
  Version = "3.1.6"
  Id = "$Id$"

  def self.must_C_version = self

  def initialize(string, dup = false, fixed_anchor: false)
    @string = string.is_a?(String) ? string : string.to_str
    @fixed_anchor = fixed_anchor
    @pos = 0
    @prev = 0
    @m = nil
  end

  def fixed_anchor? = @fixed_anchor
  def string = @string

  def string=(s)
    @string = s.is_a?(String) ? s : s.to_str
    @pos = 0
    @m = nil
    s
  end

  def concat(s)
    @string << s
    self
  end
  alias << concat

  def pos = @pos
  alias pointer pos

  def pos=(n)
    n = n.to_int unless n.is_a?(Integer)
    n += @string.bytesize if n < 0
    raise RangeError, "index out of range" if n < 0 || n > @string.bytesize
    @pos = n
  end
  alias pointer= pos=

  def charpos = @string.byteslice(0, @pos).length

  def reset
    @pos = 0
    @m = nil
    self
  end

  def terminate
    @pos = @string.bytesize
    @m = nil
    self
  end
  alias clear terminate

  def eos? = @pos >= @string.bytesize
  def empty? = eos?
  def rest? = !eos?
  def rest = @string.byteslice(@pos, @string.bytesize - @pos) || ""
  def rest_size = eos? ? 0 : @string.bytesize - @pos
  alias restsize rest_size

  def beginning_of_line? = @pos == 0 || @string.getbyte(@pos - 1) == 10
  alias bol? beginning_of_line?

  def scan(re) = __do(re, true, true, true, true)
  def match?(re) = __do(re, false, false, true, true)
  def skip(re) = __do(re, true, false, true, true)
  def check(re) = __do(re, false, true, true, true)
  def scan_until(re) = __do(re, true, true, false, true)
  def exist?(re) = __do(re, false, false, false, true)
  def skip_until(re) = __do(re, true, false, false, true)
  def check_until(re) = __do(re, false, true, false, true)
  def scan_full(re, advance, ret) = __do(re, advance, ret, true, true)
  def search_full(re, advance, ret) = __do(re, advance, ret, false, true)

  def getch
    return (@m = nil) if eos?
    # (by bytes: the character at the position, or the byte that is of none)
    c = @string.__send__(:__piece, @pos)
    __set_literal(c)
    @pos += c.bytesize
    c
  end

  def get_byte
    return (@m = nil) if eos?
    c = @string.byteslice(@pos, 1)
    __set_literal(c)
    @pos += 1
    c
  end
  alias getbyte get_byte

  def scan_byte
    return (@m = nil) if eos?
    b = @string.getbyte(@pos)
    __set_literal(@string.byteslice(@pos, 1))
    @pos += 1
    b
  end

  def peek_byte = @string.getbyte(@pos)

  def peek(n) = @string.byteslice(@pos, n) || ""
  alias peep peek

  def scan_integer(base: 10)
    case base
    when 10 then s = scan(/[+-]?\d+/)
    when 16 then s = scan(/[+-]?(0x)?[0-9a-fA-F]+/)
    else raise ArgumentError, "Unsupported integer base: #{base.inspect}, expected 10 or 16"
    end
    s && s.to_i(base)
  end

  def unscan
    raise ScanError, "unscan error: previous match record not exist" unless @m
    @pos = @prev
    @m = nil
    self
  end

  def matched? = !@m.nil?
  def matched = @m && @m[0]
  def matched_size = @m && @m.byteend(0) - @m.bytebegin(0)

  def pre_match = @m && @string.byteslice(0, @base + @m.bytebegin(0))
  def post_match = @m && @string.byteslice(@base + @m.byteend(0)..)

  def [](i)
    return nil unless @m
    case i
    when Integer
      @m[i]
    when String, Symbol
      raise IndexError, "undefined group name reference: #{i}" unless @m.names.include?(i.to_s)
      @m[i]
    else
      raise TypeError, "no implicit conversion of #{i.class} into Integer" unless i.is_a?(Numeric) || i.respond_to?(:to_int)
      @m[i.is_a?(Numeric) ? i.to_i : i.to_int]
    end
  end

  def size = @m && @m.size
  def captures = @m && @m.captures
  def values_at(*idx) = @m && idx.map { |i| self[i] }
  def named_captures = @m ? @m.named_captures : {}

  def inspect
    return "#<StringScanner fin>" if eos?
    len = @string.bytesize
    after = @string.byteslice(@pos, 5)
    after += "..." if len - @pos > 5
    if @pos == 0
      "#<StringScanner #{@pos}/#{len} @ #{after.inspect}>"
    else
      s = @pos > 5 ? "..." + @string.byteslice(@pos - 5, 5) : @string.byteslice(0, @pos)
      "#<StringScanner #{@pos}/#{len} #{s.inspect} @ #{after.inspect}>"
    end
  end

  private

  # A MatchData of a literal piece (getch, get_byte) for matched / pre_match / [].
  def __set_literal(c)
    @prev = @base = @pos
    @m = c.__send__(:__whole_match)
  end

  def __do(re, advance, ret_str, head, _)
    re = re.to_str if !re.is_a?(String) && !re.is_a?(Regexp) && re.respond_to?(:to_str)
    if re.is_a?(String)
      i = head ? (@string.byteslice(@pos, re.bytesize) == re ? @pos : nil) : @string.byteindex(re, @pos)
      return (@m = nil) unless i
      @prev = @pos
      @base = i
      @m = re.__send__(:__whole_match)
      len = i + re.bytesize - @pos
      s = @string.byteslice(@pos, len) if ret_str
      @pos += len if advance
      return ret_str ? s : len
    elsif !re.is_a?(Regexp)
      raise TypeError, "wrong argument type #{re.class} (expected Regexp)"
    end
    m = re.__send__(:__scan, @string, @pos > @string.bytesize ? (return @m = nil) : @pos, head, @fixed_anchor)
    unless m
      @m = nil
      return nil
    end
    @prev = @pos
    @m = m
    @base = @fixed_anchor ? 0 : @pos
    len = @base + m.byteend(0) - @pos
    s = @string.byteslice(@pos, len) if ret_str
    @pos += len if advance
    ret_str ? s : len
  end
end
