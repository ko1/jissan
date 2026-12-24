# IO and File over the primitives of io.rs (`__io_*`, `__fd_*`); docs/io.md.  Loaded, with process.rb, at the first use of
# IO beyond write / puts / print / sync (stdio.rs load_full).
class IO
  include Enumerable

  module WaitReadable; end
  module WaitWritable; end
  class TimeoutError < IOError; end
  class EAGAINWaitReadable < Errno::EAGAIN; include WaitReadable; end
  class EAGAINWaitWritable < Errno::EAGAIN; include WaitWritable; end
  EWOULDBLOCKWaitReadable = EAGAINWaitReadable
  EWOULDBLOCKWaitWritable = EAGAINWaitWritable
  class EINPROGRESSWaitReadable < Errno::EINPROGRESS; include WaitReadable; end
  class EINPROGRESSWaitWritable < Errno::EINPROGRESS; include WaitWritable; end

  # What opening needs of a mode and the options (CRuby's rb_io_extract_modeenc).
  class Mode__ # :nodoc:
    attr_reader :flags, :perm, :bin, :ext, :int, :bom, :newline, :crlf, :autoclose, :path, :given

    OPTS = %i[mode flags perm external_encoding internal_encoding encoding textmode binmode autoclose path newline
              universal_newline crlf_newline cr_newline lf_newline invalid undef replace fallback xml].freeze

    # (a keyword that it does not know is no matter, as in CRuby)
    def initialize(mode, perm, opts)
      @given = !mode.nil?
      if opts
        if opts.key?(:mode) && !opts[:mode].nil?
          raise ArgumentError, "mode specified twice" unless mode.nil?
          mode = opts[:mode]
          @given = true
        end
        if opts.key?(:perm) && !opts[:perm].nil?
          raise ArgumentError, "perm specified twice" unless perm.nil?
          perm = opts[:perm]
        end
      end
      @perm = perm.nil? ? 0o666 : IO.__int(perm)
      text = false
      if mode.nil?
        @flags = 0
      elsif !mode.is_a?(String) && !(i = IO.__try_int(mode)).nil?
        @flags = i
      else
        text = parse(IO.__str(mode))
      end
      @newline = text
      options(opts, text) if opts && !opts.empty?
      if @bin && @ext.nil? && @int.nil? && !@encs
        @ext = Encoding::BINARY
      end
      raise ArgumentError, "ASCII incompatible encoding needs binmode" if @ext && @int.nil? && !@bin && (@flags & 3) != 1 && !@ext.ascii_compatible?
      if @int.nil? && !@encs_int && !@bin && (@flags & 3) != 1 && (d = Encoding.default_internal)
        @ext ||= Encoding.default_external
        @int = d unless @ext == Encoding::BINARY
      end
    end

    def parse(mode)
      m, encs = mode.split(":", 2)
      bad = -> { raise ArgumentError, "invalid access mode #{mode}" }
      m ||= ""
      @flags = case m[0]
               when "r" then 0
               when "w" then 0o1101
               when "a" then 0o2101
               else bad.()
               end
      text = false
      m[1..].each_char do |c|
        case c
        when "+" then @flags = @flags & ~3 | 2
        when "b" then @bin = true
        when "t" then text = true
        when "x"
          bad.() unless m[0] == "w"
          @flags |= 0o200
        else bad.()
        end
      end
      bad.() if @bin && text
      encodings(encs) if encs
      text
    end

    # "ext:int", with "BOM|" before it.
    def encodings(s)
      @encs = true
      e, i = s.split(":", 2)
      e ||= ""
      if e.downcase.start_with?("bom|")
        e = e[4..]
        if e.downcase.start_with?("utf")
          @bom = true
        else
          warn("BOM with non-UTF encoding #{e} is nonsense", uplevel: 0)
        end
      end
      @ext = Mode__.find(e) if e != "-"
      if i
        @encs_int = true
        @int = Mode__.find(i) if i != "-"
        @int = nil if @int && @int == (@ext || Encoding.default_external)
        @ext ||= Encoding.default_external if @int
      end
    end

    def self.find(n)
      return n if n.is_a?(Encoding)
      Encoding.find(n)
    rescue ArgumentError
      warn("Unsupported encoding #{n} ignored", uplevel: 0)
      nil
    end

    def options(opts, text)
      @flags |= IO.__int(opts[:flags]) if opts[:flags]
      t, b = opts[:textmode], opts[:binmode]
      if t
        raise ArgumentError, "textmode specified twice" if text
        raise ArgumentError, "both textmode and binmode specified" if @bin
        text = true
      end
      if b
        raise ArgumentError, "binmode specified twice" if @bin
        raise ArgumentError, "both textmode and binmode specified" if text
        @bin = true
      end
      @autoclose = opts.fetch(:autoclose, true)
      @path = opts[:path]
      e = opts[:encoding]
      x, i = opts[:external_encoding], opts[:internal_encoding]
      if e && (x || opts.key?(:internal_encoding) && i)
        warn("Ignoring encoding parameter '#{e}': #{x ? "external" : "internal"}_encoding is used", uplevel: 0)
        e = nil
      end
      if e || x || i || opts.key?(:external_encoding) && !x.nil?
        raise ArgumentError, "encoding specified twice" if @encs
      end
      if e
        e.is_a?(Encoding) ? (@ext = e; @encs = true) : encodings(IO.__str(e))
      else
        if x
          @encs = true
          @ext = x.is_a?(Encoding) ? x : Encoding.find(IO.__str(x))
        end
        if opts.key?(:internal_encoding)
          @encs_int = true
          if i && i != "-"
            @int = i.is_a?(Encoding) ? i : Encoding.find(IO.__str(i))
            @ext ||= Encoding.default_external
            @int = nil if @int == @ext
          end
        end
      end
      %i[cr_newline invalid undef replace fallback xml].each { |k| raise NotImplementedError, "the option #{k}: of an IO is not implemented" if opts[k] }
      nl = opts[:newline]
      nl = nl.to_sym if nl.is_a?(String)
      unless nl.nil? || %i[universal crlf cr lf].include?(nl)
        raise ArgumentError, nl.is_a?(Symbol) ? "unexpected value for newline option: #{nl}" : "unexpected value for newline option"
      end
      nl = :universal if opts[:universal_newline]
      nl = :crlf if opts[:crlf_newline]
      nl = :lf if opts[:lf_newline]
      raise NotImplementedError, "the option newline: :cr of an IO is not implemented" if nl == :cr
      raise ArgumentError, "ASCII-8BIT with newline conversion" if nl && nl != :lf && @bin && false
      @newline = nl == :universal || text && nl.nil?
      @crlf = nl == :crlf
    end
    private :parse, :encodings, :options

    # [external, internal] of "ext:int"
    def self.pair(s)
      m = allocate
      m.__send__(:encodings, s)
      [m.ext, m.int]
    end

    def autoclose? = @autoclose.nil? || @autoclose ? true : false

    # The rest of what the mode says, of an IO that is open now.
    def __finish(io)
      io.__send__(:__io_setflag, io, 16, true) if @bin
      io.__send__(:__io_setflag, io, 2048, true) if @newline
      io.__send__(:__io_setflag, io, 4096, true) if @crlf
      io.__send__(:__encs=, @ext, @int) if @ext || @int
      io.__send__(:__skip_bom) if @bom && (@flags & 3) != 1
    end
  end
  private_constant :Mode__

  def self.__mode(mode, perm, opts) = Mode__.new(mode, perm, opts)

  def self.__name(x) = x.nil? ? "nil" : x == true ? "true" : x == false ? "false" : x.class

  # nil: `x` has no `to_int`.
  def self.__try_int(x)
    return x if x.is_a?(Integer)
    return nil unless x.respond_to?(:to_int, true)
    r = x.to_int
    raise TypeError, "can't convert #{x.class} to Integer (#{x.class}#to_int gives #{r.class})" unless r.is_a?(Integer)
    r
  end

  def self.__int(x)
    r = __try_int(x)
    raise TypeError, "no implicit conversion of #{__name(x)} into Integer" if r.nil?
    raise RangeError, "bignum too big to convert into 'long'" unless r.bit_length < 64
    r
  end

  def self.__str(x)
    return x if x.is_a?(String)
    if x.respond_to?(:to_str, true)
      r = x.__send__(:to_str)
      return r if r.is_a?(String)
      raise TypeError, "can't convert #{x.class} to String (#{x.class}#to_str gives #{r.class})"
    end
    raise TypeError, "no implicit conversion of #{__name(x)} into String"
  end

  # The String of a path (CRuby's rb_get_path): no NUL in it.
  def self.__path(path)
    unless path.is_a?(String)
      path = path.__send__(:to_path) if path.respond_to?(:to_path, true)
      path = __str(path)
    end
    raise Encoding::CompatibilityError, "path name must be ASCII-compatible string (#{path.encoding}): #{path.inspect}" unless path.encoding.ascii_compatible?
    raise ArgumentError, "path name contains null byte" if path.include?("\0")
    path
  end

  def self.__io(x)
    return x if x.is_a?(IO)
    raise TypeError, "no implicit conversion of #{__name(x)} into IO" unless x.respond_to?(:to_io, true)
    r = x.__send__(:to_io)
    raise TypeError, "can't convert #{x.class} to IO (#{x.class}#to_io gives #{r.class})" unless r.is_a?(IO)
    r
  end

  # Seconds, or nil.
  def self.__time(t)
    return nil if t.nil?
    raise TypeError, "can't convert #{t.class} into time interval" unless t.is_a?(Numeric)
    raise ArgumentError, "time interval must not be negative" if t < 0
    t.is_a?(Integer) ? t : t.to_f
  end

  def initialize(fd, mode = nil, **opts)
    fd = IO.__int(fd)
    m = IO.__mode(mode, nil, opts)
    path = m.path.nil? ? nil : IO.__path(m.path)
    __io_fdopen(self, fd, m.given || opts[:flags] ? m.flags : nil, m.autoclose?, path)
    m.__finish(self)
  end

  def self.for_fd(...) = new(...)

  def self.open(*args, **opts)
    io = new(*args, **opts)
    return io unless block_given?
    begin
      yield io
    ensure
      io.__send__(:__close_quietly)
    end
  end

  def self.try_convert(obj) = obj.is_a?(IO) ? obj : obj.respond_to?(:to_io) ? __io(obj) : nil

  def self.sysopen(path, mode = nil, perm = nil)
    m = __mode(mode, perm, nil)
    __fd_open(__path(path), m.flags, m.perm)
  end

  def self.pipe(ext = nil, int = nil, **opts)
    a, b = __fd_pipe
    r = allocate
    w = allocate
    __io_pipe_end(r, a, false)
    __io_pipe_end(w, b, true)
    begin
      if opts[:binmode]
        r.binmode
        w.binmode
      end
      r.set_encoding(ext, int) unless ext.nil?
    rescue Exception
      r.close
      w.close
      raise
    end
    return [r, w] unless block_given?
    begin
      yield r, w
    ensure
      r.__send__(:__close_quietly)
      w.__send__(:__close_quietly)
    end
  end

  def self.select(r, w = nil, e = nil, timeout = nil)
    timeout = __time(timeout)
    all = []
    lists = [[r, 1], [w, 4], [e, 2]].map do |list, ev|
      next [] if list.nil?
      raise TypeError, "wrong argument type #{__name(list)} (expected Array)" unless list.is_a?(Array)
      list.each do |x|
        io = __io(x)
        raise IOError, "closed stream" if io.closed?
        all << io << ev
      end
      list.dup
    end
    got = __io_select(all, timeout) or return nil
    lists.map { |list| list.select { got.shift == 1 } }
  end

  def self.__reading(path, mode, opts, &blk)
    path = __path(path)
    raise ArgumentError, "both mode and external/internal encoding" if false
    if (a = opts.delete(:open_args))
      return File.open(path, *a, &blk)
    end
    File.__kopen(path, mode, **opts, &blk)
  end

  def self.read(path, length = nil, offset = nil, mode: nil, **opts)
    __check_span(length, offset)
    __reading(path, mode, opts) do |f|
      f.seek(offset) if offset
      f.read(length)
    end
  end

  def self.__check_span(length, offset)
    raise ArgumentError, "negative length #{length} given" if !length.nil? && __int(length) < 0
    raise ArgumentError, "negative offset #{offset} given" if !offset.nil? && __int(offset) < 0
  end

  def self.binread(path, length = nil, offset = nil)
    path = __path(path)
    __check_span(length, nil)
    File.__kopen(path, "rb:ASCII-8BIT") do |f|
      f.seek(offset) if offset
      f.read(length)
    end
  end

  def self.__writing(path, data, offset, bin, mode: nil, perm: nil, open_args: nil, **opts)
    path = __path(path)
    unless mode || open_args
      mode = File::WRONLY | File::CREAT
      mode |= File::TRUNC if offset.nil?
      opts[:binmode] = true if bin
    end
    File.__kopen(path, mode, perm, **opts) do |f|
      f.seek(offset) unless offset.nil?
      f.write(data)
    end
  end

  def self.write(path, data, offset = nil, **opts) = __writing(path, data, offset, false, **opts)
  def self.binwrite(path, data, offset = nil, **opts) = __writing(path, data, offset, true, **opts)

  def self.readlines(path, *args, chomp: false, mode: nil, **opts)
    __check_lines(args, "readlines")
    __reading(path, mode, opts) { |f| f.readlines(*args, chomp: chomp) }
  end

  def self.foreach(path, *args, chomp: false, mode: nil, **opts, &blk)
    unless blk
      kw = opts
      kw = kw.merge(chomp: chomp) if chomp
      kw = kw.merge(mode: mode) if mode
      return kw.empty? ? to_enum(:foreach, path, *args) : to_enum(:foreach, path, *args, **kw)
    end
    __check_lines(args, "foreach")
    __reading(path, mode, opts) { |f| f.each_line(*args, chomp: chomp, &blk) }
    nil
  end

  def self.__check_lines(args, name)
    raise ArgumentError, "invalid limit: 0 for #{name}" if args.last.is_a?(Integer) && args.last == 0
  end

  # Of an IO, a path, or what has `read` / `readpartial` (`write`).
  def self.copy_stream(src, dst, copy_length = nil, src_offset = nil)
    n = copy_length.nil? ? nil : __int(copy_length)
    n = nil if n && n < 0
    offset = src_offset.nil? ? nil : __int(src_offset)
    mine = []
    begin
      s = __copy_end(src, "rb", mine, :readpartial, :read)
      d = __copy_end(dst, "wb", mine, :write)
      __copy(s, d, n, offset)
    ensure
      mine.reverse_each(&:close)
    end
  end

  def self.__copy_end(x, mode, mine, *names)
    return x if x.is_a?(IO)
    if x.respond_to?(:to_io, true) && !x.is_a?(String)
      io = x.__send__(:to_io)
      return io if io.is_a?(IO)
    end
    return x if !x.is_a?(String) && !x.respond_to?(:to_path, true)
    f = File.new(x, mode)
    mine << f
    f
  end

  def self.__copy(s, d, n, offset)
    total = 0
    if offset && !s.is_a?(IO)
      raise ArgumentError, "cannot specify src_offset for non-IO"
    end
    while n.nil? || total < n
      want = n ? [16384, n - total].min : 16384
      if offset
        b = __io_pread(s, want, offset + total)
      elsif s.is_a?(IO)
        b = __io_read_some(s, want, 0)
      elsif s.respond_to?(:readpartial, true)
        b = begin
          s.__send__(:readpartial, want, +"")
        rescue EOFError
          nil
        end
      else
        b = s.__send__(:read, want, +"")
      end
      break if b.nil? || b.empty?
      k = d.write(b)
      total += d.is_a?(IO) ? b.bytesize : IO.__int(k)
    end
    d.flush if d.is_a?(IO) && d.respond_to?(:flush)
    total
  end
  private_class_method :__copy, :__copy_end, :__writing, :__reading, :__check_lines, :__check_span

  # ---- instance

  def to_io = self
  alias to_i fileno
  def path = __io_path(self)
  alias to_path path

  def closed?
    f = __io_flags(self)
    raise IOError, "uninitialized stream" if f & 128 == 0
    f & 64 != 0
  end

  def close
    r = __io_close(self)
    __set_status(r) if r
    nil
  end

  private def __close_quietly
    close unless closed?
  rescue IOError => e
    raise unless e.message == "closed stream"
  end

  def close_read = __close_half(false, 1, "closing non-duplex IO for reading")
  def close_write = __close_half(true, 2, "closing non-duplex IO for writing")

  private def __close_half(write, only, msg)
    f = __io_flags(self)
    return nil if f & 64 != 0
    return nil if __io_close_half(self, write)
    # (a popen that has one direction is closed by either)
    raise IOError, msg if f & 3 != only && !__io_pid(self)
    close
  end

  def binmode
    __io_fd(self)
    __io_setflag(self, 16, true)
    __io_setflag(self, 2048, false)
    __io_setflag(self, 4096, false)
    __io_set_encs(self, 0, nil)
    self
  end

  def binmode? = (__io_fd(self); (__io_flags(self) & 16) != 0)
  def autoclose? = (__io_fd(self); (__io_flags(self) & 32) != 0)
  def autoclose=(v)
    __io_setflag(self, 32, v ? true : false)
  end
  def close_on_exec? = __io_cloexec(self, nil)
  def close_on_exec=(v)
    __io_cloexec(self, v ? true : false)
  end
  def isatty = __io_isatty(self)
  alias tty? isatty
  def pid = __io_pid(self)
  def lineno = __io_lineno(self)
  def lineno=(n)
    __io_set_lineno(self, IO.__int(n))
  end
  def timeout = __io_timeout(self)
  def timeout=(t)
    raise ArgumentError, "time interval must not be negative" if t && t < 0
    __io_set_timeout(self, t && (t.is_a?(Integer) ? t : t.to_f))
    t
  end

  def external_encoding
    return Encoding.default_external if closed?
    e, = __io_encs(self)
    return Encoding.list[e] if e
    (__io_flags(self) & 2) != 0 ? nil : Encoding.default_external
  end

  def internal_encoding
    return nil if closed?
    _, i = __io_encs(self)
    i && Encoding.list[i]
  end

  private def __encs=(ext, int = nil)
    __io_set_encs(self, ext && Encoding.list.index(ext), int && Encoding.list.index(int))
  end

  def set_encoding(ext, int = nil, **opts)
    __io_fd(self)
    if int.nil? && !ext.nil? && !ext.is_a?(Encoding)
      ext, int = Mode__.pair(IO.__str(ext))
    else
      ext = Mode__.find(ext) unless ext.nil?
      int = int == "-" ? nil : Mode__.find(int) unless int.nil?
      int = nil if int == ext || ext == Encoding::BINARY
    end
    __check_encs(ext) if int.nil?
    __send__(:__encs=, ext, int)
    self
  end

  # (the lines and characters of such a text are not those of its bytes)
  private def __check_encs(ext)
    raise ArgumentError, "ASCII incompatible encoding needs binmode" if ext && !ext.ascii_compatible? && __io_flags(self) & 17 == 1
  end

  private def __skip_bom
    s = read(3)
    return if s.nil?
    if s == "\xEF\xBB\xBF".b
      __send__(:__encs=, Encoding::UTF_8, internal_encoding)
      return Encoding::UTF_8
    end
    ungetbyte(s)
    s = read(4)
    e, n = case s
           when /\A\xFF\xFE\0\0/n then [Encoding::UTF_32LE, 4]
           when /\A\0\0\xFE\xFF/n then [Encoding::UTF_32BE, 4]
           when /\A\xFF\xFE/n then [Encoding::UTF_16LE, 2]
           when /\A\xFE\xFF/n then [Encoding::UTF_16BE, 2]
           else [nil, 0]
           end
    rest = s.byteslice(n..)
    ungetbyte(rest) unless rest.empty?
    __check_encs(e) if internal_encoding.nil?
    __send__(:__encs=, e, internal_encoding) if e
    e
  end

  def set_encoding_by_bom
    raise ArgumentError, "ASCII incompatible encoding needs binmode" unless binmode?
    raise ArgumentError, "encoding conversion is set" if internal_encoding
    e, = __io_encs(self)
    raise ArgumentError, "encoding is set to #{Encoding.list[e]} already" if e && e != 0
    __skip_bom
  end

  def fsync = __io_fsync(self, false)
  def fdatasync = __io_fsync(self, true)

  def fcntl(cmd, arg = 0)
    arg = arg.nil? || arg == false ? 0 : arg == true ? 1 : arg
    raise NotImplementedError, "fcntl with a buffer is not implemented" if arg.is_a?(String)
    __io_fcntl(self, IO.__int(cmd), IO.__int(arg))
  end

  def ioctl(cmd, arg = 0)
    arg = arg.nil? || arg == false ? 0 : arg == true ? 1 : arg
    n, buf = __io_ioctl(self, IO.__int(cmd), arg)
    arg.replace(buf) if arg.is_a?(String)
    n
  end

  def advise(advice, offset = 0, len = 0)
    raise TypeError, "no implicit conversion of #{IO.__name(advice)} into Symbol" unless advice.is_a?(Symbol)
    IO.__int(offset)
    IO.__int(len)
    raise NotImplementedError, "Unsupported advice: #{advice.inspect}" unless %i[normal sequential random willneed dontneed noreuse].include?(advice)
    __io_fd(self)
    nil
  end

  def stat = File::Stat.__from(__io_stat(self))

  def printf(*args)
    return nil if args.empty?
    write(format(*args))
    nil
  end

  def syswrite(s)
    s = s.to_s
    warn("syswrite for buffered IO", uplevel: 0) if __io_waiting(self)
    __io_write_some(self, s, true)
  end

  def write_nonblock(s, exception: true)
    r = __io_write_some(self, s.to_s, false)
    return r if r
    return :wait_writable unless exception
    raise IO::EAGAINWaitWritable, "write would block"
  end

  def pos = __io_tell(self)
  alias tell pos

  def self.__whence(w)
    case w
    when :SET then 0
    when :CUR then 1
    when :END then 2
    when :DATA then 3
    when :HOLE then 4
    else __int(w)
    end
  end

  def seek(offset, whence = 0)
    whence = IO.__whence(whence)
    __io_seek(self, IO.__int(offset), whence, false)
    0
  end

  def sysseek(offset, whence = 0)
    whence = IO.__whence(whence)
    __io_seek(self, IO.__int(offset), whence, true)
  end

  def pos=(n)
    __io_seek(self, IO.__int(n), 0, false)
  end

  def rewind
    __io_seek(self, 0, 0, false)
    __io_set_lineno(self, 0) if __io_flags(self) & 1 != 0
    0
  end

  def eof? = __io_eof(self)
  alias eof eof?

  # `s` in the program's buffer, whose encoding stays.
  private def __into(buf, s)
    buf.replace((s || "").dup.force_encoding(buf.encoding))
    s && buf
  end

  private def __buf(b)
    return nil if b.nil?
    b = IO.__str(b)
    raise FrozenError, "can't modify frozen String: #{b.inspect}" if b.frozen?
    b
  end

  private def __len(n)
    n = IO.__int(n)
    raise ArgumentError, "negative length #{n} given" if n < 0
    n
  end

  def read(length = nil, outbuf = nil)
    length = __len(length) unless length.nil?
    outbuf = __buf(outbuf)
    s = __io_read(self, length)
    return s unless outbuf
    return __into(outbuf, s) if length
    outbuf.replace(s)
  end

  def readpartial(maxlen, outbuf = nil)
    maxlen = __len(maxlen)
    outbuf = __buf(outbuf)
    s = __io_read_some(self, maxlen, 0)
    __into(outbuf, s) if outbuf
    raise EOFError, "end of file reached" if s.nil?
    outbuf || s
  end

  def sysread(maxlen, outbuf = nil)
    maxlen = __len(maxlen)
    outbuf = __buf(outbuf)
    s = __io_read_some(self, maxlen, 2)
    __into(outbuf, s) if outbuf
    raise EOFError, "end of file reached" if s.nil?
    outbuf || s
  end

  def read_nonblock(maxlen, outbuf = nil, exception: true)
    maxlen = __len(maxlen)
    outbuf = __buf(outbuf)
    s = __io_read_some(self, maxlen, 1)
    if s == false
      return :wait_readable unless exception
      raise IO::EAGAINWaitReadable, "read would block"
    end
    __into(outbuf, s) if outbuf
    if s.nil?
      return nil unless exception
      raise EOFError, "end of file reached"
    end
    outbuf || s
  end

  def pread(maxlen, offset, outbuf = nil)
    maxlen = __len(maxlen)
    offset = IO.__int(offset)
    outbuf = __buf(outbuf)
    s = __io_pread(self, maxlen, offset)
    __into(outbuf, s) if outbuf
    raise EOFError, "end of file reached" if s.nil?
    outbuf || s
  end

  def pwrite(string, offset) = __io_pwrite(self, string.to_s, IO.__int(offset))

  # [separator, limit (nil: none)] of gets(sep = $/, limit = nil)
  private def __line_args(args)
    case args.size
    when 0 then [$/, nil]
    when 1
      a = args[0]
      if a.nil? then [nil, nil]
      elsif a.is_a?(String) then [a, nil]
      elsif a.respond_to?(:to_str, true) then [IO.__str(a), nil]
      else __limit($/, a)
      end
    when 2
      sep = args[0]
      sep = IO.__str(sep) unless sep.nil?
      args[1].nil? ? [sep, nil] : __limit(sep, args[1])
    else
      raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0..2)"
    end
  end

  private def __limit(sep, n)
    n = IO.__int(n)
    [sep, n < 0 ? nil : n]
  end

  def gets(*args, chomp: false, **)
    sep, limit = __line_args(args)
    l = if limit == 0
          raise IOError, "not opened for reading" if (__io_fd(self); __io_flags(self) & 1 == 0)
          "".dup.force_encoding(external_encoding)
        else
          __io_gets(self, sep, limit, chomp)
        end
    __set_last_line(l)
    l
  end

  def readline(*args, chomp: false, **)
    sep, limit = __line_args(args)
    l = limit == 0 ? (__io_fd(self); +"") : __io_gets(self, sep, limit, chomp)
    __set_last_line(l)
    raise EOFError, "end of file reached" if l.nil?
    l
  end

  def each_line(*args, chomp: false, **)
    return (chomp ? to_enum(:each_line, *args, chomp: chomp) : to_enum(:each_line, *args)) unless block_given?
    sep, limit = __line_args(args)
    raise ArgumentError, "invalid limit: 0 for each_line" if limit == 0
    while (line = __io_gets(self, sep, limit, chomp))
      yield line
    end
    self
  end
  alias each each_line

  def readlines(*args, chomp: false, **)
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
    while (c = __io_getc(self))
      yield c
    end
    self
  end

  def each_byte
    return to_enum(:each_byte) unless block_given?
    while (c = __io_getbyte(self))
      yield c
    end
    self
  end

  def each_codepoint
    return to_enum(:each_codepoint) unless block_given?
    while (c = __io_getc(self))
      yield c.ord
    end
    self
  end

  def ungetc(c)
    raise IOError, "not opened for reading" if (__io_fd(self); __io_flags(self) & 1 == 0)
    c = c.is_a?(Integer) ? c.chr(internal_encoding || external_encoding || Encoding.default_external) : IO.__str(c)
    __io_unget(self, c, true)
    nil
  end

  def ungetbyte(c)
    raise IOError, "not opened for reading" if (__io_fd(self); __io_flags(self) & 1 == 0)
    return nil if c.nil?
    c = c.is_a?(Integer) ? [c & 0xff].pack("C") : IO.__str(c)
    __io_unget(self, c, false)
    nil
  end

  def reopen(other, mode = nil, **opts)
    io = other.is_a?(String) ? nil : other.is_a?(IO) ? other : (other.respond_to?(:to_io, true) ? IO.__io(other) : nil)
    if io && mode.nil? && opts.empty?
      __io_reopen_io(self, io)
      return self
    end
    m = IO.__mode(mode, nil, opts)
    __io_reopen(self, IO.__path(other), m.given || !opts.empty? ? m.flags : nil, m.perm)
    m.__finish(self)
    self
  end

  def initialize_copy(other)
    __io_copy(self, other)
    self
  end

  def wait_readable(timeout = nil) = (__readable!; __io_wait(self, 1, IO.__time(timeout)) && self)
  def wait_writable(timeout = nil) = (__writable!; __io_wait(self, 4, IO.__time(timeout)) && self)
  def wait_priority(timeout = nil) = (__readable!; __io_wait(self, 2, IO.__time(timeout)) && self)

  private def __readable! = (__io_fd(self); __io_flags(self) & 1 == 0 and raise IOError, "not opened for reading")
  private def __writable! = (__io_fd(self); __io_flags(self) & 2 == 0 and raise IOError, "not opened for writing")

  # wait(events, timeout) -> events or nil; wait(timeout = nil, mode = :read) -> self or nil
  def wait(*args)
    if args.size == 2 && args[0].is_a?(Integer) && !args[1].is_a?(Symbol)
      raise ArgumentError, "Events must be positive integer!" if args[0] <= 0
      return __io_wait(self, args[0], IO.__time(args[1]))
    end
    time = nil
    ev = 0
    args.each do |a|
      case a
      when Symbol
        ev |= case a
              when :r, :read, :readable then 1
              when :w, :write, :writable then 4
              when :rw, :read_write, :readable_writable then 5
              else raise ArgumentError, "unsupported mode: #{a}"
              end
      else time = a
      end
    end
    __io_wait(self, ev == 0 ? 1 : ev, IO.__time(time)) && self
  end

  # (io/nonblock, io/wait)
  def nonblock? = __io_fcntl(self, 3, 0) & 0o4000 != 0
  def nonblock=(on)
    f = __io_fcntl(self, 3, 0)
    __io_fcntl(self, 4, on ? f | 0o4000 : f & ~0o4000)
  end
  def nonblock(on = true)
    was = nonblock?
    self.nonblock = on
    yield self
  ensure
    self.nonblock = was
  end
end

class File < IO
  def initialize(path, mode = nil, perm = nil, **opts)
    unless path.is_a?(String)
      if (fd = path.respond_to?(:to_path, true) ? nil : IO.__try_int(path))
        raise ArgumentError, "wrong number of arguments (given 3, expected 1..2)" unless perm.nil?
        return super(fd, mode, **opts)
      end
    end
    m = IO.__mode(mode, perm, opts)
    __io_open(self, IO.__path(path), m.flags, m.perm)
    m.__finish(self)
  end

  # Kernel#open and the class methods that open: not the program's `File.open`.
  def self.__kopen(*args, **opts)
    io = File.new(*args, **opts)
    return io unless block_given?
    begin
      yield io
    ensure
      io.__send__(:__close_quietly)
    end
  end

  def size
    flush if __io_flags(self) & 2 != 0
    stat.size
  end

  def flock(op) = __io_flock(self, IO.__int(op))
  def truncate(n) = __io_truncate(self, IO.__int(n))
  def chmod(m) = __io_chmod(self, IO.__int(m))
  def chown(u, g) = __io_chown(self, u.nil? ? -1 : IO.__int(u), g.nil? ? -1 : IO.__int(g))
  def lstat = File.lstat(__own_path)
  def mtime = stat.mtime
  def atime = stat.atime
  def ctime = stat.ctime
  def birthtime = File.birthtime(__own_path)
  private def __own_path = (__io_fd(self); path)
end

module Kernel
  private def gets(*args, **kw) = __argf? ? ARGF.gets(*args, **kw) : __kgets(*args, **kw)
  private def readline(*args, **kw)
    l = gets(*args, **kw)
    __set_last_line(l)
    raise EOFError, "end of file reached" if l.nil?
    l
  end
  private def readlines(*args, **kw) = __argf? ? ARGF.readlines(*args, **kw) : $stdin.readlines(*args, **kw)
  private def __argf? = !ARGV.empty? || (defined?(ARGF.__started) && ARGF.__started)
  private def __kgets(*args, **kw)
    l = $stdin.gets(*args, **kw)
    __set_last_line(l)
    l
  end

  private def open(path, *args, **opts, &blk)
    if !path.is_a?(String) && path.respond_to?(:to_open, true)
      r = path.__send__(:to_open, *args, **opts)
      return blk ? blk.call(r) : r
    end
    File.__kopen(path, *args, **opts, &blk)
  end
end
