# ARGF: the files of ARGV one after the other, or STDIN.  Loaded at the first reference, with `gets` when ARGV has names.
ARGF = Object.new
class << ARGF
  include Enumerable

  def __started = @started
  def argv = ARGV
  def inspect = "ARGF"
  alias to_s inspect

  # The file being read, or nil after the last.
  def __io
    return @io if @io
    if !@started
      @started = true
      if ARGV.empty?
        @name = "-"
        return @io = $stdin
      end
    end
    return nil if ARGV.empty?
    @name = ARGV.shift
    @io = @name == "-" ? $stdin : File.open(@name)
  end

  def __next
    @io.close unless @io.nil? || @io.equal?($stdin)
    @io = nil
    __io unless ARGV.empty?
  end

  def filename = (__io; @name || "-")
  alias path filename
  def file = __io
  def lineno = @lineno || 0
  def lineno=(n)
    @lineno = n
  end
  def fileno = __io.fileno
  def to_io = __io
  def binmode = self

  def gets(*args, **kw)
    while (io = __io)
      if (l = io.gets(*args, **kw))
        $. = @lineno = lineno + 1
        __set_last_line(l)
        return l
      end
      __next
    end
    __set_last_line(nil)
    nil
  end

  def readline(...) = gets(...) || raise(EOFError, "end of file reached")

  def readlines(...)
    r = []
    while (l = gets(...))
      r << l
    end
    r
  end
  alias to_a readlines

  def each_line(*args, **kw)
    return to_enum(:each_line, *args, **kw) unless block_given?
    while (l = gets(*args, **kw))
      yield l
    end
    self
  end
  alias each each_line

  def read(len = nil, buf = nil)
    r = +""
    while (io = __io)
      s = io.read(len && len - r.bytesize)
      r << s if s
      break if len && r.bytesize >= len
      __next
    end
    r = nil if r.empty? && len && len > 0
    buf ? buf.replace(r || "") : r
  end

  %i[getc getbyte].each do |m|
    define_method(m) do
      while (io = __io)
        c = io.__send__(m)
        return c if c
        __next
      end
      nil
    end
  end
  def readchar = getc || raise(EOFError, "end of file reached")
  def readbyte = getbyte || raise(EOFError, "end of file reached")

  def eof?
    raise IOError, "ARGF is not opened for reading" unless @io
    @io.eof?
  end
  alias eof eof?

  def skip
    __next if @io
    self
  end

  def close
    @io&.close unless @io.equal?($stdin)
    @io = nil
    self
  end

  def closed? = @io.nil? && ARGV.empty? && !!@started
end
