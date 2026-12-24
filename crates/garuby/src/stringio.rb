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

  def initialize(string = nil, mode = nil)
    string = String.new if string.nil?
    @string = string
    @pos = 0
    @lineno = 0
    @closed_read = false
    @closed_write = false
    if mode.nil?
      @readable = true
      @writable = !string.frozen?
    else
      m = mode.to_s
      @readable = m.start_with?("r") || m.include?("+")
      @writable = !m.start_with?("r") || m.include?("+")
      raise Errno::EACCES if @writable && string.frozen?
      string.replace("") if m.start_with?("w")
      @append = m.start_with?("a")
    end
  end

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
  def set_encoding(*) = self
  def internal_encoding = nil

  def truncate(len)
    check_writable
    raise Errno::EINVAL, "negative length" if len < 0
    if len < @string.bytesize
      @string.replace(bs(0, len))
    else
      @string << "\0" * (len - @string.bytesize)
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
      if @pos == @string.bytesize
        @string << s
      else
        @string << "\0" * (@pos - @string.bytesize) if @pos > @string.bytesize
        head = bs(0, @pos)
        tail = bs(@pos + s.bytesize, @string.bytesize)
        @string.replace(head + s + tail)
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
      raise ArgumentError, "negative length #{len} given" if len < 0
      if len == 0
        s = ""
      elsif @pos >= @string.bytesize
        outbuf&.replace("")
        return nil
      else
        s = bs(@pos, len)
        @pos += s.bytesize
      end
    end
    outbuf ? outbuf.replace(s) : s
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
    b = @string.bytes[@pos]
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
      @string.replace(bs(0, @pos) + c + bs(@pos + n, @string.bytesize))
    else
      @string.replace(c + bs(@pos, @string.bytesize))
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
      $_ = nil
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
    line = lb.pack("C*")
    @pos += lb.size
    para = sep && sep.empty?
    @pos += 1 while para && all[@pos] == 10 # (the newlines after it are read, but not given)
    @lineno += 1
    if chomp && sep && !(para && (cut || !i))
      if sep.empty?
        line = line.chomp while line.end_with?("\n")
      elsif sep == "\n"
        line = line.chomp
      elsif line.end_with?(sep)
        line = line[0, line.size - sep.size]
      end
    end
    $_ = line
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

  # No byteslice / index on String yet: slices of the byte array.
  def bs(from, len) = @string.bytes[from, len].to_a.pack("C*")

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
