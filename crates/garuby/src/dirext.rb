# Dir (docs/io.md 8).  Loaded at the first call of a class method of Dir (Dir.method_missing in builtins.rs).
class Dir
  include Enumerable

  class << self
    def __fail(errno, what, func)
      raise (Errno.__class_of(errno) || SystemCallError).new(what, func)
    end

    # The names in the directory, but "." and "..".
    def __names(path, encoding = nil)
      r = __dir_children(path)
      __fail(r, path, "dir_initialize") if Integer === r
      r.each { |x| x.force_encoding(encoding) } if encoding
      r
    end

    def children(path, encoding: nil) = __names(IO.__path(path), encoding)
    def entries(path, encoding: nil) = [".", ".."] + __names(IO.__path(path), encoding)

    def each_child(path, encoding: nil, &blk)
      return to_enum(:each_child, path) unless blk
      __names(IO.__path(path), encoding).each(&blk)
      nil
    end

    def foreach(path, encoding: nil, &blk)
      return to_enum(:foreach, path) unless blk
      entries(path, encoding: encoding).each(&blk)
      nil
    end

    # [name, type] of each.
    def scan(path, encoding: nil, &blk)
      path = IO.__path(path)
      r = __types(path, __names(path, encoding))
      return r unless blk
      r.each { |n, t| yield n, t }
      nil
    end

    def __types(path, names)
      names.map do |n|
        [n, File.lstat("#{path}/#{n}").ftype.to_sym]
      rescue Errno::ENOENT
        [n, :unknown]
      end
    end

    def fchdir(fd, &blk) = chdir("/proc/self/fd/#{IO.__int(fd)}", &blk)

    def for_fd(fd)
      d = allocate
      d.__send__(:__on, IO.for_fd(fd, "r"))
      d
    end

    def open(path, **opts)
      d = new(path, **opts)
      return d unless block_given?
      begin
        yield d
      ensure
        d.close
      end
    end

    def home(user = nil) = __file_expand_path(user.nil? || IO.__str(user).empty? ? "~" : "~#{user}", nil, true)

    def __one(path, func)
      path = IO.__path(path)
      r = yield(path)
      r ? __fail(r, path, func) : 0
    end
    private :__one

    def mkdir(path, mode = 0o777)
      mode = IO.__int(mode)
      __one(path, "dir_s_mkdir") { |x| __dir_mkdir(x, mode) }
    end
    def rmdir(path) = __one(path, "dir_s_rmdir") { |x| __dir_rmdir(x) }
    alias unlink rmdir
    alias delete rmdir

    def glob(pattern, flags = 0, base: nil, sort: true)
      raise ArgumentError, "expected true or false as sort: #{sort.inspect}" unless sort == true || sort == false
      flags = IO.__int(flags)
      base = base.is_a?(Dir) ? base.path : IO.__path(base) unless base.nil?
      base = nil if base && base.empty?
      patterns = Array === pattern || !(String === pattern) && IO.__has?(pattern, :to_ary) ? pattern.to_ary : [pattern]
      r = []
      patterns.each do |pat|
        raise ArgumentError, "nul-separated glob pattern is deprecated" if String === pat && pat.include?("\0")
        r.concat(__dir_glob(IO.__path(pat), flags, base, sort))
      end
      return r unless block_given?
      r.each { |x| yield x }
      nil
    end

    def [](*patterns, base: nil, sort: true) = glob(patterns, 0, base: base, sort: sort)

    def pwd
      r = __dir_pwd
      raise (Errno.__class_of(r) || SystemCallError).new("getcwd") if Integer === r
      r
    end
    alias getwd pwd

    # With a block: chdir, yield the path, chdir back (the value is the block's).
    def chdir(path = ENV["HOME"] || ENV["LOGDIR"] || raise(ArgumentError, "HOME/LOGDIR not set"))
      path = IO.__path(path)
      if (@inside ||= 0) > 0
        raise RuntimeError, "conflicting chdir during another chdir block" unless @thread.equal?(Thread.current)
        warn("conflicting chdir during another chdir block", uplevel: 0) unless block_given?
      end
      old = block_given? ? pwd : nil
      r = __dir_chdir(path)
      __fail(r, path, "chdir_path") if r
      return 0 unless block_given?
      @inside += 1
      @thread = Thread.current
      begin
        yield path
      ensure
        @inside -= 1
        r = __dir_chdir(old)
        __fail(r, old, "chdir_path") if r
      end
    end

    def exist?(path) = File.directory?(path)

    def empty?(path)
      path = IO.__path(path)
      r = __dir_children(path)
      return r.empty? unless Integer === r
      r == 20 ? false : __fail(r, path, "rb_dir_s_empty_p")
    end
  end

  def initialize(path, encoding: nil)
    @path = IO.__path(path).dup
    @encoding = encoding
    begin
      @io = File.new(@path, 0o200000)
    rescue SystemCallError => e
      Dir.__fail(e.errno, @path, "dir_initialize")
    end
    @pos = 0
  end

  private def __on(io)
    @io = io
    @pos = 0
  end

  def scan
    r = Dir.__types("/proc/self/fd/#{fileno}", children)
    return r unless block_given?
    r.each { |n, t| yield n, t }
    self
  end

  private def __open = @io.nil? || @io.closed? ? raise(IOError, @io.nil? ? "uninitialized Dir" : "closed directory") : @io

  # What is there now.
  private def __now
    __open
    Dir.__names("/proc/self/fd/#{@io.fileno}", @encoding)
  end

  private def __entries = (__open; @entries ||= [".", ".."] + __now)

  def path = @path
  alias to_path path
  def inspect = @path ? "#<#{self.class}:#{@path}>" : @io ? "#<#{self.class}:fd #{@io.fileno}>" : super
  def instance_variables = []
  # (after them `read` has nothing, as in CRuby)
  def children
    rewind
    r = __entries
    @pos = r.size
    r - [".", ".."]
  end
  def fileno = __open.fileno

  def read
    __open
    e = __entries[@pos]
    @pos += 1 if e
    e
  end

  def tell = (__open; @pos)
  alias pos tell

  def seek(n)
    __open
    @pos = IO.__int(n)
    self
  end

  def pos=(n)
    seek(n)
    n
  end

  def rewind
    __open
    @entries = nil
    @pos = 0
    self
  end

  def close
    @io.close
    @entries = nil
  end

  def chdir(&blk)
    __open
    @path ? Dir.chdir(@path, &blk) : Dir.fchdir(fileno, &blk)
  end

  def each
    return to_enum(:each) unless block_given?
    __open
    rewind
    while (e = read)
      yield e
    end
    self
  end

  def each_child
    return to_enum(:each_child) unless block_given?
    __open
    children.each { |c| yield c }
    self
  end
end
