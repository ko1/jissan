# IO and File over the primitives of io.rs (`__io_*`); docs/io.md.  Loaded at the first use of IO beyond
# write / puts / print / sync (stdio.rs load_full).  Every String read is UTF-8 until enc-1 (docs/todo.md).
class IO
  include Enumerable

  module WaitReadable; end
  module WaitWritable; end
  class TimeoutError < IOError; end
  class EAGAINWaitReadable < Errno::EAGAIN; include WaitReadable; end
  class EAGAINWaitWritable < Errno::EAGAIN; include WaitWritable; end
  EWOULDBLOCKWaitReadable = EAGAINWaitReadable
  EWOULDBLOCKWaitWritable = EAGAINWaitWritable

  # [open(2) flags, binmode, external encoding name, internal encoding name, bom] of a mode (String or Integer) and the options.
  def self.__mode(mode, opts = nil)
    mode = opts[:mode] if mode.nil? && opts && opts.key?(:mode)
    bin = false
    ext = int = nil
    bom = false
    if mode.nil?
      flags = 0
    elsif mode.is_a?(Integer)
      flags = mode
    else
      mode = IO.__str(mode) unless mode.is_a?(String)
      m, encs = mode.split(":", 2)
      flags = case m[0]
              when "r" then 0
              when "w" then 1 | 64 | 512
              when "a" then 1 | 64 | 1024
              else raise ArgumentError, "invalid access mode #{mode}"
              end
      plus = false
      m[1..].each_char do |c|
        case c
        when "+" then plus = true
        when "b" then bin = true
        when "t" then nil
        when "x"
          raise ArgumentError, "invalid access mode #{mode}" unless m[0] == "w"
          flags |= 128
        else raise ArgumentError, "invalid access mode #{mode}"
        end
      end
      flags = (flags & ~3) | 2 if plus
      if encs
        e, i = encs.split(":", 2)
        if e.downcase.start_with?("bom|")
          bom = true
          e = e[4..]
        end
        ext = e unless e.nil? || e.empty? || e == "-"
        int = i unless i.nil? || i.empty? || i == "-"
      end
    end
    flags |= IO.__int(opts[:flags]) if opts && opts[:flags]
    if opts
      bin = true if opts[:binmode]
      e = opts[:external_encoding] || opts[:encoding]
      if e
        e = e.to_s
        Encoding.find(e.split(":", 2)[0].delete_prefix("BOM|").delete_prefix("bom|")) unless e.empty?
        raise ArgumentError, "encoding specified twice" if ext
        e, i = e.split(":", 2)
        if e.downcase.start_with?("bom|")
          bom = true
          e = e[4..]
        end
        ext = e
        int = i if i
      end
    end
    ext = "ASCII-8BIT" if bin && ext.nil?
    [flags, bin, ext, int, bom]
  end

  def initialize(fd, mode = nil, **opts)
    fd = fd.to_int unless fd.is_a?(Integer)
    flags, bin, ext, = IO.__mode(mode, opts)
    __io_fdopen(self, fd, flags, opts.fetch(:autoclose, true), opts[:path])
    __io_setflag(self, 16, true) if bin
    __io_set_enc(self, ext) if ext
    self
  end

  def self.for_fd(*args, **opts) = new(*args, **opts)

  def self.__kopen(*args, **opts, &blk) # Kernel#open: not the (redefinable) File.open
    io = new(*args, **opts)
    return io unless blk
    begin
      blk.call(io)
    ensure
      io.close unless io.closed?
    end
  end

  def self.open(*args, **opts)
    io = new(*args, **opts)
    return io unless block_given?
    begin
      yield io
    ensure
      io.close unless io.closed?
    end
  end

  def self.try_convert(obj)
    return obj if obj.is_a?(IO)
    obj.respond_to?(:to_io) ? obj.to_io : nil
  end

  def self.sysopen(path, mode = nil, perm = nil)
    f = File.new(path, mode, perm)
    f.autoclose = false
    f.fileno
  end

  def self.pipe(*args, **opts)
    r = allocate
    w = allocate
    __io_pipe(r, w)
    return [r, w] unless block_given?
    begin
      yield r, w
    ensure
      r.close unless r.closed?
      w.close unless w.closed?
    end
  end

  META = "*?{}[]<>()~&|\\$;'`\"\n#=%"
  RESERVED = %w[. : break case continue do done elif else esac eval exec exit export fi for if in readonly return set shift then times trap unset until while]

  def self.popen(*args, **opts)
    env = args.first.is_a?(Hash) ? args.shift : nil
    cmd = args.shift
    mode = args.shift || opts[:mode] || "r"
    flags, = __mode(mode, opts)
    shell = false
    if cmd.is_a?(Array)
      argv = cmd.dup
      env = argv.shift if argv.first.is_a?(Hash)
      argv.pop if argv.last.is_a?(Hash)
      argv = argv.map { |x| x.is_a?(Array) ? x[0].to_str : x.to_str }
    else
      cmd = cmd.to_str
      words = cmd.split
      if words.empty? || cmd.each_char.any? { |c| META.include?(c) } || RESERVED.include?(words[0])
        argv = [cmd]
        shell = true
      else
        argv = words
      end
    end
    envarr = env ? env.flat_map { |k, v| [k.to_s, v&.to_s] } : []
    io = allocate
    __io_popen(io, argv, shell, flags, envarr)
    return io unless block_given?
    begin
      yield io
    ensure
      io.close unless io.closed?
    end
  end

  def self.select(r, w = nil, e = nil, timeout = nil)
    r ||= []
    w ||= []
    raise ArgumentError, "time interval must not be negative" if timeout && timeout < 0
    ms = timeout ? (timeout * 1000).ceil : -1
    io = ->(x) { x.is_a?(IO) ? x : (x.respond_to?(:to_io) ? x.to_io : raise(TypeError, "no implicit conversion of #{x.class} into IO")) }
    ri = r.map(&io)
    wi = w.map(&io)
    # One pass without waiting; if nothing is ready, wait on the first of them in slices.
    deadline = timeout ? Process.clock_gettime(Process::CLOCK_MONOTONIC) + timeout : nil
    loop do
      rr = r.select.with_index { |_, i| __io_ready(ri[i], 1, 0) }
      ww = w.select.with_index { |_, i| __io_ready(wi[i], 4, 0) }
      return [rr, ww, []] unless rr.empty? && ww.empty?
      left = deadline ? deadline - Process.clock_gettime(Process::CLOCK_MONOTONIC) : nil
      return nil if left && left <= 0
      sleep(left ? [left, 0.005].min : 0.005)
    end
  end

  def self.__int(x)
    return x if x.is_a?(Integer)
    raise TypeError, "no implicit conversion of #{x.nil? ? "nil" : x.class} into Integer" unless x.respond_to?(:to_int)
    x.to_int
  end

  def self.__str(x)
    return x if x.is_a?(String)
    if x.respond_to?(:to_str, true)
      r = x.to_str
      return r if r.is_a?(String)
      raise TypeError, "can't convert #{x.class} into String (#{x.class}#to_str gives #{r.nil? ? "NilClass" : r.class})"
    end
    raise TypeError, "no implicit conversion of #{x.nil? ? "nil" : x.class} into String"
  end

  def self.__path(path)
    return path if path.is_a?(String)
    return __str(path.to_path) if path.respond_to?(:to_path, true)
    __str(path)
  end

  def self.read(path, length = nil, offset = nil, mode: nil, **opts)
    path = IO.__path(path)
    raise ArgumentError, "negative length #{length} given" if length && length < 0
    raise ArgumentError, "negative offset #{offset} given" if offset && offset < 0
    File.open(path, mode || "r", **opts) do |f|
      f.seek(offset) if offset
      length ? f.read(length) : f.read
    end
  end

  def self.binread(path, length = nil, offset = nil)
    path = IO.__path(path)
    raise ArgumentError, "negative length #{length} given" if length && length < 0
    File.open(path, "rb") do |f|
      f.seek(offset) if offset
      length ? f.read(length) : f.read
    end
  end

  def self.write(path, data, offset = nil, mode: nil, perm: nil, **opts)
    path = IO.__path(path)
    mode ||= offset ? File::WRONLY | File::CREAT : "w"
    File.open(path, mode, perm, **opts) do |f|
      f.seek(offset) if offset
      f.write(data)
    end
  end

  def self.binwrite(path, data, offset = nil, **opts) = write(path, data, offset, **{mode: offset ? File::WRONLY | File::CREAT : "wb"}.merge(opts))

  def self.readlines(path, *args, chomp: false, **opts)
    path = IO.__path(path)
    File.open(path, "r", **opts) { |f| f.readlines(*args, chomp: chomp) }
  end

  def self.foreach(path, *args, chomp: false, **opts, &blk)
    return (chomp ? to_enum(:__foreach_chomp, path, *args, **opts) : to_enum(:foreach, path, *args, **opts)) unless blk
    File.open(path, "r", **opts) { |f| f.each_line(*args, chomp: chomp, &blk) }
    nil
  end

  def self.__foreach_chomp(path, *args, **opts, &blk) = foreach(path, *args, chomp: true, **opts, &blk)

  def self.copy_stream(src, dst, copy_length = nil, src_offset = nil)
    close_src = close_dst = false
    if src.is_a?(String) || src.respond_to?(:to_path)
      src = File.open(src, "rb")
      close_src = true
    end
    if dst.is_a?(String) || dst.respond_to?(:to_path)
      dst = File.open(dst, "wb")
      close_dst = true
    end
    begin
      src.seek(src_offset) if src_offset && src.respond_to?(:seek)
      total = 0
      while copy_length.nil? || total < copy_length
        n = copy_length ? [16384, copy_length - total].min : 16384
        s = src.respond_to?(:readpartial) ? (begin; src.readpartial(n); rescue EOFError; nil; end) : src.read(n)
        break if s.nil? || s.empty?
        dst.write(s)
        total += s.bytesize
      end
      total
    ensure
      src.close if close_src
      dst.close if close_dst
    end
  end

  # ---- instance

  def to_io = self
  def to_i = fileno
  def path = __io_path(self)
  alias to_path path

  def closed? = (__io_flags(self) & 64) != 0

  def close
    r = __io_close(self)
    __io_status(r) if r
    nil
  end

  def __io_status(r)
    return unless defined?(Process::Status) || (`true` && defined?(Process::Status))
    __set_status(Process::Status.new(r[0], r[1]))
  end

  def close_read
    f = __io_flags(self)
    return nil if f & 64 != 0
    raise IOError, "closing non-duplex IO for reading" if f & 1 == 0 && f & 2 != 0 || (f & 1 != 0 && f & 2 != 0 && __io_pid(self).nil?)
    if f & 2 != 0
      # a duplex popen: the read side is closed with the whole
      close
    else
      close
    end
    nil
  end

  def close_write
    f = __io_flags(self)
    return nil if f & 64 != 0
    if f & 1 != 0 && f & 2 != 0 && __io_pid(self)
      __io_close_write(self)
    elsif f & 1 != 0
      raise IOError, "closing non-duplex IO for writing"
    else
      close
    end
    nil
  end

  def binmode
    __io_fd(self)
    __io_setflag(self, 16, true)
    __io_set_enc(self, "ASCII-8BIT")
    self
  end

  def binmode? = (__io_fd(self); (__io_flags(self) & 16) != 0)
  def autoclose? = (__io_fd(self); (__io_flags(self) & 32) != 0)
  def autoclose=(v)
    __io_setflag(self, 32, v)
  end
  def close_on_exec? = true
  def close_on_exec=(v)
    v
  end
  def isatty = __io_isatty(self)
  alias tty? isatty
  def pid = __io_pid(self)
  def lineno = __io_lineno(self)
  def lineno=(n)
    __io_set_lineno(self, n)
  end

  def external_encoding
    __io_fd(self)
    n = __io_enc(self)
    if n
      Encoding.find(n)
    elsif (__io_flags(self) & 1) != 0
      Encoding.default_external
    end
  end

  def internal_encoding = nil

  def set_encoding(ext, int = nil, **)
    if ext.is_a?(String) && int.nil? && ext.include?(":")
      ext, = ext.split(":", 2)
    end
    ext = ext.to_s unless ext.nil?
    ext = ext[4..] if ext && ext.downcase.start_with?("bom|")
    __io_set_enc(self, ext)
    self
  end

  def set_encoding_by_bom
    raise ArgumentError, "ASCII incompatible encoding needs binmode" unless binmode?
    s = read(3)
    if s && s.bytes == [0xEF, 0xBB, 0xBF]
      __io_set_enc(self, "UTF-8")
      Encoding::UTF_8
    else
      ungetbyte(s) if s
      nil
    end
  end

  def fsync = (__io_fsync(self, false); 0)
  def fdatasync = (__io_fsync(self, true); 0)
  def fcntl(*) = raise(NotImplementedError, "fcntl() function is unimplemented on this machine")
  def ioctl(*) = raise(NotImplementedError, "ioctl() function is unimplemented on this machine")

  def stat = File::Stat.__from(__io_stat(self))

  def printf(fmt, *args)
    write(format(fmt, *args))
    nil
  end

  def syswrite(s) = write(s)
  def write_nonblock(s, exception: true)
    s = s.to_s
    unless __io_ready(self, 4, 0)
      return :wait_writable unless exception
      raise IO::EAGAINWaitWritable, "write would block"
    end
    # A pipe that polls writable has room for at least PIPE_BUF (4096) bytes.
    s = s.byteslice(0, 4096) if s.bytesize > 4096 && !stat.file?
    write(s)
  end

  def pos = __io_tell(self)
  alias tell pos

  def seek(offset, whence = 0)
    whence = case whence
             when :SET then 0
             when :CUR then 1
             when :END then 2
             when :DATA then 3
             when :HOLE then 4
             else whence
             end
    __io_seek(self, offset, whence)
    0
  end

  def sysseek(offset, whence = 0) = (seek(offset, whence); pos)

  def pos=(n)
    __io_seek(self, n, 0)
    n
  end

  def rewind
    __io_seek(self, 0, 0)
    __io_set_lineno(self, 0)
    0
  end

  def eof? = __io_eof(self)
  alias eof eof?

  def read(length = nil, outbuf = nil)
    if length
      length = length.to_int unless length.is_a?(Integer)
      s = __io_read(self, length)
    else
      s = __io_read(self, nil)
    end
    if outbuf
      outbuf.replace(s || "")
      return s ? outbuf : nil
    end
    s
  end

  def readpartial(maxlen, outbuf = nil)
    s = __io_readpartial(self, maxlen)
    if s.nil?
      outbuf&.clear
      raise EOFError, "end of file reached"
    end
    outbuf ? outbuf.replace(s) : s
  end

  def sysread(maxlen, outbuf = nil) = readpartial(maxlen, outbuf)

  def read_nonblock(maxlen, outbuf = nil, exception: true)
    raise ArgumentError, "negative length #{maxlen} given" if maxlen < 0
    if maxlen > 0 && !__io_ready(self, 1, 0)
      return :wait_readable unless exception
      raise IO::EAGAINWaitReadable, "read would block"
    end
    s = __io_readpartial(self, maxlen)
    if s.nil?
      return nil unless exception
      raise EOFError, "end of file reached"
    end
    outbuf ? outbuf.replace(s) : s
  end

  def pread(maxlen, offset, outbuf = nil)
    here = pos
    seek(offset)
    s = __io_read(self, maxlen)
    seek(here)
    raise EOFError, "end of file reached" if s.nil? && maxlen > 0
    outbuf ? outbuf.replace(s) : s
  end

  def pwrite(string, offset)
    here = pos
    seek(offset)
    n = write(string)
    seek(here)
    n
  end

  # [separator, limit] of gets(sep = $/, limit = nil)
  def __line_args(args)
    case args.size
    when 0 then [$/ || "\n", nil]
    when 1
      a = args[0]
      if a.nil? then [nil, nil]
      elsif a.is_a?(Integer) then [$/ || "\n", a]
      else [a.is_a?(String) ? a : a.to_str, nil]
      end
    when 2
      sep = args[0]
      sep = sep.to_str unless sep.nil? || sep.is_a?(String)
      [sep, args[1] && args[1].to_int]
    else
      raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0..2)"
    end
  end

  def gets(*args, chomp: false)
    sep, limit = __line_args(args)
    return (__io_fd(self); "") if limit == 0
    limit = nil if limit && limit < 0
    __io_gets(self, sep, limit, chomp)
  end

  def readline(*args, chomp: false)
    gets(*args, chomp: chomp) or raise EOFError, "end of file reached"
  end

  def each_line(*args, chomp: false)
    return (chomp ? to_enum(:__each_line_chomp, *args) : to_enum(:each_line, *args)) unless block_given?
    sep, limit = __line_args(args)
    raise ArgumentError, "invalid limit: 0 for each_line" if limit == 0
    while (line = __io_gets(self, sep, limit, chomp))
      yield line
    end
    self
  end
  alias each each_line
  def __each_line_chomp(*args, &blk) = each_line(*args, chomp: true, &blk)

  def readlines(*args, chomp: false)
    sep, limit = __line_args(args)
    raise ArgumentError, "invalid limit: 0 for readlines" if limit == 0
    r = []
    while (line = __io_gets(self, sep, limit, chomp))
      r << line
    end
    r
  end

  def getc = __io_getc(self)
  def getbyte = __io_getbyte(self)
  def readchar = getc || raise(EOFError, "end of file reached")
  def readbyte = getbyte || raise(EOFError, "end of file reached")

  def each_char
    return to_enum(:each_char) unless block_given?
    while (c = getc)
      yield c
    end
    self
  end

  def each_byte
    return to_enum(:each_byte) unless block_given?
    while (c = getbyte)
      yield c
    end
    self
  end

  def ungetc(c)
    return nil if c.nil?
    c = c.chr(Encoding::UTF_8) if c.is_a?(Integer)
    __io_unget(self, c)
    nil
  end

  def ungetbyte(c)
    return nil if c.nil?
    c = (c & 0xff).chr if c.is_a?(Integer)
    __io_unget(self, c)
    nil
  end

  def reopen(other, mode = nil, **opts)
    if other.is_a?(IO)
      raise NotImplementedError, "IO#reopen with an IO is not implemented"
    end
    flags, bin, ext, = IO.__mode(mode || (writable? ? "r+" : "r"), opts)
    __io_close(self)
    __io_open(self, IO.__path(other), flags, 0o666)
    self
  end

  def writable? = (__io_flags(self) & 2) != 0
  private :writable?

  def initialize_copy(other)
    fl = __io_flags(other)
    acc = (fl & 1) != 0 && (fl & 2) != 0 ? 2 : (fl & 2) != 0 ? 1 : 0
    __io_fdopen(self, __io_dupfd(other), acc, true, other.path)
    self
  end

  def wait_readable(timeout = nil) = __io_ready(self, 1, timeout ? (timeout * 1000).ceil : -1) ? self : nil
  def wait_writable(timeout = nil) = __io_ready(self, 4, timeout ? (timeout * 1000).ceil : -1) ? self : nil
  def wait(*) = self
end

class File < IO
  def initialize(path, mode = nil, perm = nil, **opts)
    if path.is_a?(Integer)
      return super(path, mode, **opts)
    end
    path = IO.__path(path)
    flags, bin, ext, int, bom = IO.__mode(mode, opts)
    perm = IO.__int(perm || opts[:perm] || 0o666)
    __io_open(self, path, flags, perm)
    __io_setflag(self, 16, true) if bin
    __io_set_enc(self, ext) if ext
    if bom && (flags & 3) != 1
      if (s = read(3)) && s.bytes != [0xEF, 0xBB, 0xBF]
        ungetbyte(s) unless s.empty?
      end
    end
    self
  end

  def size = (flush; stat.size)
  def flock(op) = __io_flock(self, op)
  def truncate(n) = (flush; __io_truncate(self, n))
  def chmod(m) = File.chmod(m, path)
  def lstat = File.lstat(path)
  def mtime = stat.mtime
  def atime = stat.atime
  def ctime = stat.ctime
  def birthtime = stat.birthtime
end

module Kernel
  # Runs the command and waits: true if it exited 0, false if not, nil if it could not start.
  private def system(*args, exception: false, **opts)
    env = args.first.is_a?(Hash) ? args.shift : nil
    if args.size == 1 && !args[0].is_a?(Array)
      cmd = args[0].to_str
      words = cmd.split
      if words.empty? || cmd.each_char.any? { |c| IO::META.include?(c) } || IO::RESERVED.include?(words[0])
        argv = [cmd]
        shell = true
      else
        argv = words
        shell = false
      end
    else
      argv = args.map { |x| x.is_a?(Array) ? x[0].to_str : x.to_str }
      shell = false
    end
    envarr = env ? env.flat_map { |k, v| [k.to_s, v&.to_s] } : []
    r = __io_system(argv, shell, envarr)
    if r.is_a?(Integer)
      raise Errno.__class_of(r).new(argv[0]) if exception
      __set_status(Process::Status.new(0, 127 << 8)) if defined?(Process::Status)
      return nil
    end
    `true` unless defined?(Process::Status)
    st = Process::Status.new(r[0], r[1])
    __set_status(st)
    raise RuntimeError, "Command failed with #{st}: #{argv[0]}" if exception && !st.success?
    st.success?
  end

  private def gets(*args, **kw) = $stdin.gets(*args, **kw)
  private def readline(*args, **kw) = $stdin.readline(*args, **kw)
  private def readlines(*args, **kw) = $stdin.readlines(*args, **kw)

  private def open(path, *args, **opts, &blk)
    if path.respond_to?(:to_open)
      r = path.to_open(*args, **opts)
      return blk ? blk.call(r) : r
    end
    if path.is_a?(String) && path.start_with?("|")
      return IO.popen(path[1..], *args, **opts, &blk)
    end
    File.__kopen(path, *args, **opts, &blk)
  end
end
