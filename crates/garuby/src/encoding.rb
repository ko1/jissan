# Encoding, loaded at the first reference (builtins.rs `load_encoding`).  An Encoding is an index into
# the table of enc/table.rs; what looks at bytes is in encoding.rs and strings.rs (docs/encoding.md).
class EncodingError < StandardError; end

class Encoding
  class CompatibilityError < EncodingError; end

  class ConverterNotFoundError < EncodingError; end

  # What the two errors of a conversion know of it (`__set`: Encoding.__conversion_error).
  module ConversionErrorInfo
    attr_reader :source_encoding_name, :destination_encoding_name, :source_encoding, :destination_encoding

    def __set(from_name, to_name, from, to, bytes, again, incomplete)
      @source_encoding_name = from_name
      @destination_encoding_name = to_name
      @source_encoding = from
      @destination_encoding = to
      @bytes = bytes
      @again = again
      @incomplete = incomplete
      self
    end
  end

  class UndefinedConversionError < EncodingError
    include ConversionErrorInfo
    def error_char = @bytes
  end

  class InvalidByteSequenceError < EncodingError
    include ConversionErrorInfo
    def error_bytes = @bytes
    def readagain_bytes = @again
    def incomplete_input? = @incomplete
  end
  private_constant :ConversionErrorInfo

  attr_reader :__i
  protected :__i

  def initialize(i, name, names, ascii_compatible, dummy)
    @i = i
    @name = name.freeze
    @names = names
    @ascii_compatible = ascii_compatible
    @dummy = dummy
    freeze
  end

  def __i = @i
  private :initialize

  def name = @name
  def to_s = @name
  # (these read the encoding's file in CRuby, which `inspect` shows)
  def ascii_compatible? = (__load; @ascii_compatible)
  def dummy? = (__load; @dummy)
  def __load = Encoding.__send__(:__used, @i)
  private :__load

  def names
    __load
    r = [@name, *@names]
    r << "locale" << "external" << "filesystem" if equal?(Encoding.default_external)
    r << "internal" if equal?(Encoding.default_internal)
    r
  end

  def inspect = @i == 0 ? "#<Encoding:BINARY (ASCII-8BIT)>" : "#<Encoding:#{@name}#{" (dummy)" if @dummy}#{" (autoload)" if Encoding.__send__(:__unloaded?, @i)}>"
  def instance_variables = []

  UNICODE_VERSION = __unicode.freeze
  @list = []
  while (info = __info(@list.size))
    @list << new(@list.size, info[0], info[1].split(",").each(&:freeze), info[2], info[3])
  end
  # The constants of a name, as CRuby makes them (`set_encoding_const`).
  @list.each do |e|
    [e.name, *e.instance_variable_get(:@names)].each do |n|
      next if ("0".."9").include?(n[0])
      up = ("A".."Z").include?(n[0])
      const_set(n, e) if up && n.match?(/\A\w+\z/) && !const_defined?(n, false)
      next if up && n.match?(/\A\w+\z/) && !n.match?(/[a-z]/)
      c = n.gsub(/\W/, "_")
      if n.match?(/[A-Z]/)
        d = c[0].upcase + c[1..]
        const_set(d, e) unless const_defined?(d, false)
      end
      if n.match?(/[a-z]/)
        const_set(c.upcase, e) unless const_defined?(c.upcase, false)
      end
    end
  end
  # (a file of CRuby's enc/ that is read at the first use, which `inspect` shows)
  @unloaded = @list.filter_map { |e| e.__i if !e.instance_variable_get(:@dummy) && !%w[ASCII-8BIT UTF-8 US-ASCII UTF8-MAC Windows-1258 GB1988 UTF8-DoCoMo UTF8-KDDI UTF8-SoftBank].include?(e.name) && !e.name.match?(/\A(IBM|CP85|mac)/) }

  class << self
    undef_method :new, :allocate

    def list = @list.dup
    def aliases
      h = {}
      @list.each { |e| e.instance_variable_get(:@names).each { |n| h[n] = e.name } }
      h["locale"] = h["external"] = h["filesystem"] = default_external.name
      h["internal"] = default_internal.name if default_internal
      h
    end

    def name_list = @list.flat_map { |e| [e.name, *e.instance_variable_get(:@names)] } + %w[locale external filesystem internal]
    def default_external = @list[__external]
    def default_internal = (i = __internal) && @list[i]

    def default_external=(e)
      raise ArgumentError, "default external can not be nil" if e.nil?
      __set_external(__index(e))
    end

    def default_internal=(e)
      __set_internal(e.nil? ? nil : __index(e))
    end

    def find(name)
      return name if Encoding === name
      s = String.try_convert(name) or raise TypeError, "no implicit conversion of #{__shown(name)} into String"
      name = s
      raise ArgumentError, "invalid encoding name (non ASCII)" unless __enc_of(name).ascii_compatible?
      case name.downcase
      when "locale", "external", "filesystem" then return default_external
      when "internal" then return default_internal
      end
      i = __find(name) or raise ArgumentError, "unknown encoding name - #{name}"
      __used(i)
    end

    def compatible?(a, b)
      if Encoding === a || Encoding === b
        x = Encoding === a ? a.__send__(:__i) : __of(a)
        y = Encoding === b ? b.__send__(:__i) : __of(b)
        return nil unless x && y
        __used(x)
        __used(y)
        return @list[x] if x == y
        # (an Encoding is no String: only the bytes of the other one can be ASCII)
        s = String === a ? a : String === b ? b : nil
        return @list[x] if String === b && b.empty?
        return nil unless @list[x].ascii_compatible? && @list[y].ascii_compatible?
        return @list[x] if !(String === b) && y == 2
        return @list[y] if !(String === a) && x == 2
        return @list[y] if s && s.ascii_only?
        return nil
      end
      (i = __compatible(a, b)) && @list[i]
    end

    private

    def __shown(v) = NilClass === v ? "nil" : TrueClass === v ? "true" : FalseClass === v ? "false" : ::Kernel.instance_method(:class).bind_call(v)

    def __unloaded?(i) = @unloaded.include?(i)

    def __at(i) = @list[i]

    # The encoding of String `s` (the program may have its own `encoding`).
    def __enc_of(s) = @list[__of(s)]

    # The encoding `i`, which something has.
    def __used(i)
      @unloaded.delete(i) if i > 2
      @list[i]
    end

    # The number of what names an encoding, which is then loaded.
    def __index(e)
      e = find(e)
      raise ArgumentError, "unknown encoding name - internal" unless e
      i = e.__send__(:__i)
      @unloaded.delete(i)
      i
    end

    # The name in the messages of a conversion (the name of CRuby's converter).
    def __conv_name(i) = (n = @list[i].name).start_with?("Windows-125") ? n.upcase : n

    # The error of `__convert`'s `r` in the conversion of `from` to `to` (numbers).
    def __conversion_error(r, from, to)
      _, status, _, bytes, again = r
      f, t = __conv_name(from), __conv_name(to)
      pivot = from != 1 && to != 1
      if status == 3
        if from != 1 && (c = bytes.__send__(:__convert, from, 1, 0, false))[1] != 0
          # It has no character in Unicode.
          shown = bytes.b.inspect.sub(/\A"(.*)"\z/m, '"\1"')
          m = pivot ? "#{shown} to UTF-8 in conversion from #{f} to UTF-8 to #{t}" : "#{shown} from #{f} to #{t}"
          return UndefinedConversionError.new(m).__set(f, "UTF-8", @list[from], @list[1], bytes, nil, nil)
        end
        c = from == 1 ? bytes : c[0]
        u = "U+%04X" % c.ord
        m = pivot ? "#{u} to #{t} in conversion from #{f} to UTF-8 to #{t}" : "#{u} from #{f} to #{t}"
        return UndefinedConversionError.new(m).__set("UTF-8", t, @list[1], @list[to], c, nil, nil)
      end
      bytes = bytes.b
      m = status == 2 ? "incomplete #{bytes.inspect} on #{f}" : again.empty? ? "#{bytes.inspect} on #{f}" : "#{bytes.inspect} followed by #{again.b.inspect} on #{f}"
      t, to = "UTF-8", 1 if pivot
      InvalidByteSequenceError.new(m).__set(f, t, @list[from], @list[to], bytes, again.empty? ? nil : again.b, status == 2)
    end
  end
end

class String
  def encoding = Encoding.__send__(:__used, Encoding.__send__(:__of, self))

  def force_encoding(enc) = __force(Encoding.__send__(:__index, enc))

  def encode(*args, **opts)
    r = __encode(args, opts)
    r.equal?(self) ? dup : r
  end

  def encode!(*args, **opts)
    __check_frozen
    r = __encode(args, opts)
    r.equal?(self) ? self : replace(r)
  end

  # Self if there is nothing to do (`str_transcode0`).
  private def __encode(args, opts)
    raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0..2)" if args.size > 2
    invalid, undef_, xml = opts[:invalid], opts[:undef], opts[:xml]
    raise ArgumentError, "unknown value for invalid character option" unless invalid.nil? || invalid == :replace
    raise ArgumentError, "unknown value for undefined character option" unless undef_.nil? || undef_ == :replace
    raise ArgumentError, "unexpected value for xml option: #{xml}" unless xml.nil? || xml == :text || xml == :attr
    newline = opts[:universal_newline] ? :universal : opts[:crlf_newline] ? :crlf : opts[:cr_newline] ? :cr : opts[:lf_newline] ? :lf : opts[:newline]
    raise Encoding::ConverterNotFoundError, "code converter not found (#{args[1] || Encoding.__send__(:__enc_of, self)} to #{args[0]} with universal_newline,crlf_newline)" if opts[:universal_newline] && opts[:crlf_newline]
    raise ArgumentError, "unexpected value for newline option: #{newline}" unless [nil, :universal, :crlf, :cr, :lf].include?(newline)
    decorated = newline || xml
    enc = Encoding
    if args.empty?
      dst = enc.default_internal
      return self if dst.nil? && !decorated && !invalid
      dst ||= Encoding.__send__(:__enc_of, self)
    else
      dst = args[0]
    end
    src = args[1] || Encoding.__send__(:__enc_of, self)
    begin
      from = enc.__send__(:__index, src)
      to = enc.__send__(:__index, dst)
    rescue ArgumentError
      raise Encoding::ConverterNotFoundError, "code converter not found (#{src} to #{dst})"
    end
    if !decorated && (from == to || ascii_only? && enc.list[from].ascii_compatible? && enc.list[to].ascii_compatible?)
      # The bytes stay: only `invalid: :replace` looks at them, when the encoding stays.
      return self if from == to && Encoding.__send__(:__enc_of, self) == enc.list[to] && !invalid
      r = dup.force_encoding(enc.list[to])
      return invalid && from == to && !args.empty? || invalid && args.empty? ? r.scrub(opts[:replace]) : r
    end
    # UTF-16 and UTF-32: the big endian one after a byte order mark, or what the mark says.
    if %w[UTF-16 UTF-32].include?(enc.list[from].name)
      name = enc.list[from].name
      big, little = name == "UTF-16" ? ["\xFE\xFF".b, "\xFF\xFE".b] : ["\0\0\xFE\xFF".b, "\xFF\xFE\0\0".b]
      r = b
      return __encode_from(r.byteslice(big.size..), "#{name}BE", to, opts) if r.start_with?(big)
      return __encode_from(r.byteslice(little.size..), "#{name}LE", to, opts) if r.start_with?(little)
      return "".dup.force_encoding(enc.list[to]) if r.empty?
      n = big.size
      head = r.byteslice(0, n)
      kind = [nil, r.size < n ? 2 : 1, 0, head, ""]
      raise enc.__send__(:__conversion_error, kind, from, to)
    end
    if %w[UTF-16 UTF-32].include?(enc.list[to].name)
      name = enc.list[to].name
      r = __encode(["#{name}BE", src], opts).b
      return (r.empty? ? r : (name == "UTF-16" ? "\xFE\xFF".b : "\0\0\xFE\xFF".b) << r).force_encoding(name)
    end
    s = self
    # (by bytes: what is broken is the conversion's to say)
    own = Encoding.__send__(:__enc_of, self)
    if decorated && !(own.ascii_compatible? && enc.list[from].ascii_compatible?)
      # By UTF-8, where the text is ASCII compatible.
      plain = opts.reject { |k, _| %i[universal_newline crlf_newline cr_newline lf_newline newline xml].include?(k) }
      s = __encode([Encoding::UTF_8, src], plain)
      s = s.__encode([Encoding::UTF_8], { newline: newline, xml: xml }.compact)
      plain[:fallback] = ->(c) { "&#x#{c.ord.to_s(16).upcase};" } if xml
      return s.__encode([enc.list[to]], plain)
    end
    if own.ascii_compatible?
      s = s.b.gsub(/\r\n?/, "\n").force_encoding(own) if newline == :universal || newline == :lf
      s = s.__xml(xml) if xml
      s = s.b.gsub("\n", newline == :cr ? "\r" : "\r\n").force_encoding(own) if newline == :crlf || newline == :cr
    end
    s = s.dup.force_encoding(src) unless Encoding.__send__(:__enc_of, s) == enc.list[from]
    if from == to
      return s.valid_encoding? || !invalid ? s : s.scrub(opts[:replace])
    end
    fallback = opts[:fallback]
    repl = opts[:replace]
    out = dup.clear.force_encoding(enc.list[to])
    pos = 0
    loop do
      r = s.__convert(from, to, pos, false)
      raise Encoding::ConverterNotFoundError, "code converter not found (#{enc.__send__(:__conv_name, from)} to #{enc.__send__(:__conv_name, to)})" if r[1] == 4
      out << r[0]
      return out if r[1] == 0
      pos = r[2]
      if r[1] == 3 && xml
        c = r[3].__convert(from, 1, 0, false)
        raise enc.__send__(:__conversion_error, r, from, to) if c[1] != 0
        out << "&#x#{c[0].__send__(:__ord).to_s(16).upcase};".encode(enc.list[to])
      elsif r[1] == 3 && fallback && !undef_
        e = enc.__send__(:__conversion_error, r, from, to)
        c = e.error_char
        v = Proc === fallback || Method === fallback ? fallback.call(c) : Hash === fallback || fallback.respond_to?(:[]) ? fallback[c] : nil
        raise e if v.nil?
        raise TypeError, "no implicit conversion of #{enc.__send__(:__shown, v)} into String" unless String === v
        begin
          v = v.encode(enc.list[to]) unless Encoding.__send__(:__enc_of, v) == enc.list[to]
        rescue Encoding::UndefinedConversionError
          raise ArgumentError, "too big fallback string"
        end
        out << v
      elsif r[1] == 3 ? undef_ : invalid
        begin
          out << (repl ? repl.encode(enc.list[to]) : (enc.list[to].name.start_with?("UTF-") ? "\uFFFD" : "?").encode(enc.list[to]))
        rescue Encoding::UndefinedConversionError
          raise Encoding::ConverterNotFoundError, "code converter not found (UTF-8 to #{enc.__send__(:__conv_name, to)})"
        end
      else
        raise enc.__send__(:__conversion_error, r, from, to)
      end
    end
  end

  private def __encode_from(s, name, to, opts) = s.force_encoding(name).__encode([Encoding.list[to]], opts)

  def __xml(how)
    # (by bytes: a broken String is escaped too)
    r = b.gsub(/[&<>]/, "&" => "&amp;", "<" => "&lt;", ">" => "&gt;")
    r = "\"".b << r.gsub("\"", "&quot;") << "\"" if how == :attr
    r.force_encoding(Encoding.__send__(:__enc_of, self))
  end
  protected :__xml, :__convert, :__encode

  def scrub(repl = nil, &blk)
    raise ArgumentError, "both of block and replacement given" if blk && !repl.nil?
    r = __invalid_ranges
    return String.new(self) if r.empty?
    e = Encoding.__send__(:__enc_of, self)
    unless repl.nil?
      repl = __scrub_with(repl, e)
    end
    repl ||= (e.name.start_with?("UTF") ? "�".encode(e) : "?".encode(e)) unless blk
    out = "".dup.force_encoding(e)
    pos = 0
    i = 0
    while i < r.size
      out << byteslice(pos, r[i] - pos)
      out << (blk ? __scrub_with(blk.call(byteslice(r[i], r[i + 1])), e) : repl)
      pos = r[i] + r[i + 1]
      i += 2
    end
    out << byteslice(pos, bytesize - pos)
  end

  def scrub!(repl = nil, &blk)
    __check_frozen
    valid_encoding? ? self : replace(scrub(repl, &blk))
  end

  # The replacement `r` for a String of the encoding `e` (`str_compat_and_valid`).
  private def __scrub_with(r, e)
    s = String.try_convert(r) or raise TypeError, "no implicit conversion of #{Encoding.__send__(:__shown, r)} into String"
    r = s
    raise ArgumentError, "replacement must be valid byte sequence '#{r.inspect}'" unless r.valid_encoding?
    if r.ascii_only? ? !e.ascii_compatible? : e != Encoding.__send__(:__enc_of, r)
      raise Encoding::CompatibilityError, "incompatible character encodings: #{Encoding.__send__(:__shown_enc, e)} and #{Encoding.__send__(:__shown_enc, Encoding.__send__(:__enc_of, r))}"
    end
    r
  end
end

class << Encoding
  private def __shown_enc(e) = e.name == "ASCII-8BIT" ? "BINARY (ASCII-8BIT)" : e.name
end

class Symbol
  def encoding = Encoding.__send__(:__used, Encoding.__send__(:__of, self))
end

class Regexp
  def encoding = Encoding.__send__(:__used, Encoding.__send__(:__of, self))
end

module Kernel
  private def __encoding(i) = Encoding.__send__(:__at, i)
end
