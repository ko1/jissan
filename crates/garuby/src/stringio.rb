# StringIO for `require "stringio"`: the common subset (a String as a file), loaded only then.
# garuby has no IOError / EOFError yet; they are defined here, with this library.
IOError = Class.new(StandardError) unless defined?(IOError)
EOFError = Class.new(IOError) unless defined?(EOFError)

class StringIO
  include Enumerable

  attr_accessor :lineno

  def self.open(*args, **kw)
    io = new(*args, **kw)
    return io unless block_given?
    begin
      yield io
    ensure
      io.close unless io.closed?
    end
  end

  def initialize(string = nil, mode = nil, **opts)
    string = +"" if string.nil?
    @string = string
    @pos = 0
    @lineno = 0
    @closed_read = false
    @closed_write = false
    if mode.nil?
      @readable = true
      @writable = !string.frozen?
    else
      m, given = mode.to_s.split(":", 2)
      m ||= ""
      @readable = m.start_with?("r") || m.include?("+")
      @writable = !m.start_with?("r") || m.include?("+")
      raise Errno::EACCES if @writable && string.frozen?
      string.replace("") if m.start_with?("w")
      @append = m.start_with?("a")
      __set_mode_encoding(given, m.include?("b"), opts) if given || m.include?("b") || !opts.empty?
    end
  end

  # What the mode ("r:ISO-8859-1") and the options say of the encoding of what is read and written.
  def __set_mode_encoding(given, bin, opts)
    named = opts[:encoding] || opts[:external_encoding]
    raise ArgumentError, "encoding specified twice" if given && named
    e = given || named
    bin ||= opts[:binmode]
    if e.is_a?(String)
      e = e.split(":").last.to_s.delete_prefix("BOM|")
      begin
        e = Encoding.find(e)
      rescue ArgumentError
        warn "warning: Unsupported encoding #{e} ignored"
        e = nil
      end
    end
    raise ArgumentError, "ASCII incompatible encoding needs binmode" if e && @readable && !bin && !e.ascii_compatible?
    @enc = e || (bin ? Encoding::BINARY : nil)
  end
  private :__set_mode_encoding

  def string = @string

  def string=(s)
    @string = s
    @writable = !s.frozen?
    @pos = 0
    @lineno = 0
    s
  end

  def pos = @pos
  alias tell pos

  def pos=(n)
    raise Errno::EINVAL, "Invalid argument" if n < 0
    @pos = n
  end

  def rewind
    @pos = 0
    @lineno = 0
    0
  end

  def seek(off, whence = 0)
    base = case whence
           when 0, :SET then 0
           when 1, :CUR then @pos
           when 2, :END then @string.bytesize
           else raise Errno::EINVAL, "Invalid argument - invalid whence"
           end
    raise Errno::EINVAL, "Invalid argument" if base + off < 0
    @pos = base + off
    0
  end

  def eof? = (check_readable; @pos >= @string.bytesize)
  alias eof eof?

  def size = @string.bytesize
  alias length size

  def close = (@closed_read = @closed_write = true; nil)
  def close_read = (raise IOError, "closing non-duplex IO for reading" unless @readable; @closed_read = true; nil)
  def close_write = (raise IOError, "closing non-duplex IO for writing" unless @writable; @closed_write = true; nil)
  def closed? = (!@readable || @closed_read) && (!@writable || @closed_write)
  def closed_read? = !@readable || @closed_read
  def closed_write? = !@writable || @closed_write

  def sync = true
  def sync=(v)
    v
  end
  def flush = self
  def fsync = 0
  def tty? = false
  alias isatty tty?
  def fileno = nil
  def binmode = self
  def internal_encoding = nil
  def external_encoding = @enc || @string.encoding

  def set_encoding(ext, *)
    ext = ext.to_s.split(":")[0] if ext.is_a?(String)
    ext ||= Encoding.default_external
    @enc = ext.is_a?(String) ? Encoding.find(ext) : ext
    @string.force_encoding(ext) unless @string.frozen?
    self
  end

  def truncate(len)
    check_writable
    raise Errno::EINVAL, "negative length" if len < 0
    if len < @string.bytesize
      @string.replace(bs(0, len))
    else
      @string.__send__(:__bput, len, "")
    end
    0
  end

  def write(*objs)
    check_writable
    total = 0
    objs.each do |o|
      s = o.to_s
      next if s.empty?
      @pos = @string.bytesize if @append
      # (converted, unless one of the two is only bytes)
      unless s.ascii_only? || (e = external_encoding) == s.encoding || e == Encoding::BINARY || s.encoding == Encoding::BINARY || e == Encoding::US_ASCII
        begin
          s = s.encode(e)
        rescue EncodingError
          # (not converted: a US-ASCII one goes as it is)
          raise Encoding::CompatibilityError, "incompatible character encodings: #{e} and #{s.encoding}" unless s.encoding == Encoding::US_ASCII
        end
      end
      @string.force_encoding(@enc) if @enc && @string.empty?
      if @pos == @string.bytesize && (@enc.nil? || @enc == @string.encoding) && @string.encoding != Encoding::BINARY && s.encoding != Encoding::BINARY
        @string << s
      else
        @string.__send__(:__bput, @pos, s)
      end
      @pos += s.bytesize
      total += s.bytesize
    end
    total
  end

  def <<(o)
    write(o)
    self
  end

  def syswrite(s) = write(s)
  def write_nonblock(s, *) = write(s)

  def print(*args)
    args = [$_] if args.empty?
    args.each_with_index do |a, i|
      write($,) if i > 0 && $,
      write(a)
    end
    write($\) if $\
    nil
  end

  def puts(*args)
    if args.empty?
      write("\n")
      return nil
    end
    args.each do |a|
      if a.is_a?(Array)
        a.flatten.each { |x| puts(x) }
        next
      end
      s = a.to_s
      write(s)
      write("\n") unless s.end_with?("\n")
    end
    nil
  end

  def printf(fmt, *args)
    write(format(fmt, *args))
    nil
  end

  def putc(c)
    write(c.is_a?(Integer) ? (c & 0xff).chr : c.to_s[0])
    c
  end

  def read(len = nil, outbuf = nil)
    check_readable
    if len.nil?
      s = bs(@pos, @string.bytesize)
      @pos = @string.bytesize if @pos < @string.bytesize
    else
      len = Integer(len)
      raise ArgumentError, "negative length #{len} given" if len < 0
      if len == 0
        s = ""
      elsif @pos >= @string.bytesize
        outbuf&.clear
        return nil
      else
        s = bs(@pos, len).b
        @pos += s.bytesize
      end
    end
    # (a buffer given keeps its encoding)
    outbuf ? outbuf.replace(s.force_encoding(outbuf.encoding)) : s
  end

  def sysread(*a)
    r = read(*a)
    raise EOFError, "end of file reached" if r.nil? || (r.empty? && a[0] && a[0] > 0)
    r
  end
  alias readpartial sysread
  alias read_nonblock sysread

  def getc
    check_readable
    return nil if @pos >= @string.bytesize
    c = bs(@pos, 4)[0]
    @pos += c.bytesize
    c
  end

  def getbyte
    check_readable
    return nil if @pos >= @string.bytesize
    b = @string.getbyte(@pos)
    @pos += 1
    b
  end

  def readchar = getc || raise(EOFError, "end of file reached")
  def readbyte = getbyte || raise(EOFError, "end of file reached")

  def ungetc(c)
    check_readable
    return nil if c.nil?
    c = c.chr if c.is_a?(Integer)
    n = c.bytesize
    if @pos >= n
      @pos -= n
      @string.__send__(:__bput, @pos, c)
    else
      rest = bs(@pos, @string.bytesize)
      @string.replace(c.dup.force_encoding(@string.encoding).__send__(:__bput, c.bytesize, rest))
      @pos = 0
    end
    nil
  end

  def each_char
    return to_enum(:each_char) unless block_given?
    while (c = getc)
      yield c
    end
    self
  end

  def each_byte
    return to_enum(:each_byte) unless block_given?
    while (b = getbyte)
      yield b
    end
    self
  end

  def each_codepoint
    return to_enum(:each_codepoint) unless block_given?
    each_char { |c| yield c.ord }
    self
  end

  def gets(*args, chomp: false)
    check_readable
    sep, limit = $/ || "\n", nil # garuby's `$/` starts as nil
    case args.size
    when 0
    when 1
      if args[0].nil? || args[0].is_a?(String)
        sep = args[0]
      else
        limit = args[0]
      end
    else
      sep, limit = args
    end
    return "" if limit == 0
    if @pos >= @string.bytesize
      __set_last_line(nil)
      return nil
    end
    all = @string.bytes
    rest = all[@pos, all.size]
    sepb = sep && sep.bytes
    i = nil
    lb = if sep.nil?
           rest
         elsif sep.empty?
           lead = 0
           lead += 1 while rest[lead] == 10
           @pos += lead
           rest = rest[lead, rest.size]
           return nil if rest.empty?
           i = find(rest, [10, 10])
           i ? rest[0, i + 2] : rest
         else
           i = find(rest, sepb)
           i ? rest[0, i + sepb.size] : rest
         end
    cut = limit && limit > 0 && lb.size > limit
    lb = lb[0, limit] if cut
    line = bs(@pos, lb.size)
    # (a limit does not cut a character)
    3.times { cut && !line.valid_encoding? && (more = bs(@pos, line.bytesize + 1)).bytesize > line.bytesize ? line = more : break }
    @pos += line.bytesize
    para = sep && sep.empty?
    @pos += 1 while para && all[@pos] == 10 # (the newlines after it are read, but not given)
    @lineno += 1
    if chomp && sep && !(para && (cut || !i))
      if sep.empty?
        line = line.chomp while line.end_with?("\n")
      elsif sep == "\n"
        line = line.chomp
      elsif line.end_with?(sep)
        line = line.delete_suffix(sep)
      end
    end
    __set_last_line(line)
  end

  def readline(*args, **kw) = gets(*args, **kw) || raise(EOFError, "end of file reached")

  def each_line(*args, chomp: false, &blk)
    # to_enum does not carry keywords through __send__ yet: positional helper
    return to_enum(:each_line_args, args, chomp) unless blk
    each_line_args(args, chomp, &blk)
  end
  alias each each_line

  def readlines(*args, **kw)
    raise ArgumentError, "invalid limit: 0 for readlines" if args.last == 0
    r = []
    while (l = gets(*args, **kw))
      r << l
    end
    r
  end

  def inspect = "#<StringIO:0x#{'%016x' % (object_id * 8)}>"

  private

  def each_line_args(args, chomp)
    raise ArgumentError, "invalid limit: 0 for each_line" if args.last == 0
    while (l = gets(*args, chomp: chomp))
      yield l
    end
    self
  end

  # The bytes from `from` on (`len` at the most), in the String's encoding.
  def bs(from, len)
    s = @string.byteslice(from, len) || @string.byteslice(0, 0)
    @enc ? s.force_encoding(@enc) : s
  end

  def find(bytes, pat)
    last = bytes.size - pat.size
    i = 0
    while i <= last
      return i if bytes[i, pat.size] == pat
      i += 1
    end
    nil
  end

  def check_readable
    raise IOError, "not opened for reading" if !@readable || @closed_read
  end

  def check_writable
    raise IOError, "not opened for writing" if !@writable || @closed_write
  end
end
