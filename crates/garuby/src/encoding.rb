# Encoding, loaded at the first reference (builtins.rs `encoding_load`).  There is no per-String encoding:
# every String is UTF-8, and a conversion to anything else raises NotImplementedError (docs/todo.md "Encoding").
class EncodingError < StandardError; end

class Encoding
  class CompatibilityError < EncodingError; end
  class UndefinedConversionError < EncodingError; end
  class InvalidByteSequenceError < EncodingError; end
  class ConverterNotFoundError < EncodingError; end

  # name, constant names, other names, ASCII compatible, dummy
  TABLE = [
    ["UTF-8", [:UTF_8, :CP65001], ["CP65001", "locale", "external", "filesystem"], true, false],
    ["US-ASCII", [:US_ASCII, :ASCII, :ANSI_X3_4_1968, :ISO646_US], ["ASCII", "ANSI_X3.4-1968", "646"], true, false],
    ["ASCII-8BIT", [:ASCII_8BIT, :BINARY], ["BINARY"], true, false],
    ["UTF-16LE", [:UTF_16LE], [], false, false],
    ["UTF-16BE", [:UTF_16BE, :UCS_2BE], ["UCS-2BE"], false, false],
    ["UTF-32LE", [:UTF_32LE, :UCS_4LE], ["UCS-4LE"], false, false],
    ["UTF-32BE", [:UTF_32BE, :UCS_4BE], ["UCS-4BE"], false, false],
    ["UTF-16", [:UTF_16], [], false, true],
    ["UTF-32", [:UTF_32], [], false, true],
    ["ISO-8859-1", [:ISO_8859_1, :ISO8859_1], ["ISO8859-1"], true, false],
    ["Shift_JIS", [:Shift_JIS, :SHIFT_JIS], [], true, false],
    ["EUC-JP", [:EUC_JP, :EucJP, :EUCJP], ["eucJP"], true, false],
    ["Windows-31J", [:Windows_31J, :WINDOWS_31J, :CP932, :CsWindows31J, :SJIS, :PCK], ["CP932", "csWindows31J", "SJIS", "PCK"], true, false],
  ]

  def initialize(name, names, ascii_compatible, dummy)
    @name = name.freeze
    @names = ([name] + names).freeze
    @ascii_compatible = ascii_compatible
    @dummy = dummy
    freeze
  end

  LIST = TABLE.map do |name, consts, names, ac, dummy|
    e = new(name, names, ac, dummy)
    consts.each { |c| const_set(c, e) }
    e
  end.freeze

  class << self
    def new(*) = raise(NoMethodError, "undefined method 'new' for class Encoding")
  end

  attr_reader :name, :names

  def to_s = @name
  def inspect = (self == BINARY ? "#<Encoding:BINARY (ASCII-8BIT)>" : "#<Encoding:#{@name}#{@dummy ? ' (dummy)' : ''}>")
  def ascii_compatible? = @ascii_compatible
  def dummy? = @dummy

  @default_external = UTF_8
  @default_internal = nil

  class << self
    attr_reader :default_external, :default_internal

    def default_external=(e)
      raise ArgumentError, "default external can not be nil" if e.nil?
      @default_external = find(e)
    end

    def default_internal=(e)
      @default_internal = e.nil? ? nil : find(e)
    end

    def list = LIST.dup

    def name_list = LIST.flat_map(&:names).uniq

    def find(name)
      return name if name.is_a?(Encoding)
      name = name.to_str if !name.is_a?(String) && name.respond_to?(:to_str)
      raise TypeError, "no implicit conversion of #{name.nil? ? 'nil' : name.class} into String" unless name.is_a?(String)
      case name.downcase
      when "locale", "external", "filesystem" then return default_external
      when "internal" then return default_internal
      end
      LIST.each { |e| return e if e.names.any? { |n| n.downcase == name.downcase } }
      raise ArgumentError, "unknown encoding name - #{name}"
    end

    # Every String is UTF-8, so two Strings are compatible; two Encodings only when equal.
    def compatible?(a, b)
      return (a.equal?(b) ? a : nil) if a.is_a?(Encoding) && b.is_a?(Encoding)
      UTF_8
    end
  end
end

class String
  def encoding = Encoding::UTF_8

  def force_encoding(enc)
    e = Encoding.find(enc)
    return self if e == Encoding::UTF_8 || e == Encoding::US_ASCII
    raise NotImplementedError, "String#force_encoding(#{e.name}): no per-String encoding yet"
  end

  def encode(dst = nil, src = nil, **opts)
    return dup if dst.nil?
    d = Encoding.find(dst)
    s = Encoding.find(src) if src
    if (d != Encoding::UTF_8 && d != Encoding::US_ASCII) || (s && s != Encoding::UTF_8 && s != Encoding::US_ASCII)
      raise NotImplementedError, "String#encode(#{(s && d == Encoding::UTF_8 ? s : d).name}): no per-String encoding yet"
    end
    r = dup
    r = r.scrub(opts[:replace] || "�") if opts[:invalid] == :replace
    if d == Encoding::US_ASCII && !r.ascii_only?
      c = r.each_char.find { |x| !x.ascii_only? }
      if opts[:undef] == :replace
        r = r.each_char.map { |x| x.ascii_only? ? x : (opts[:replace] || "?") }.join
      else
        raise Encoding::UndefinedConversionError, "U+%04X from UTF-8 to US-ASCII" % __cp(c)
      end
    end
    r
  end

  private def __cp(c)
    b = c.bytes
    case b.size
    when 2 then ((b[0] & 0x1f) << 6) | (b[1] & 0x3f)
    when 3 then ((b[0] & 0x0f) << 12) | ((b[1] & 0x3f) << 6) | (b[2] & 0x3f)
    else ((b[0] & 0x07) << 18) | ((b[1] & 0x3f) << 12) | ((b[2] & 0x3f) << 6) | (b[3] & 0x3f)
    end
  end

  def encode!(*a, **o) = replace(encode(*a, **o))

  def scrub(repl = nil, &blk)
    r = __invalid_ranges
    return dup if r.empty?
    out = "".dup
    pos = 0
    i = 0
    while i < r.size
      out << byteslice(pos, r[i] - pos)
      bad = byteslice(r[i], r[i + 1])
      out << (blk ? blk.call(bad) : (repl || "�"))
      pos = r[i] + r[i + 1]
      i += 2
    end
    out << byteslice(pos, bytesize - pos)
  end

  def scrub!(repl = nil, &blk) = replace(scrub(repl, &blk))
end

module Kernel
  private def __encoding = Encoding::UTF_8
end
