# Dir.mkdir (Dir.rmdir is the next one).  Loaded at the first call of a class method of Dir (Dir.method_missing).
class Dir
  include Enumerable

  def self.__chk(r, path, func)
    raise (Errno.__class_of(r) || SystemCallError).new(path, func) if r.is_a?(Integer)
    r
  end

  def self.entries(path, **) = [".", ".."] + children(path)

  def self.each_child(path, **, &blk)
    return to_enum(:each_child, path) unless blk
    children(path).each(&blk)
    nil
  end

  def self.foreach(path, **, &blk)
    return to_enum(:foreach, path) unless blk
    entries(path).each(&blk)
    nil
  end

  def self.open(path, **opts)
    d = new(path, **opts)
    return d unless block_given?
    begin
      yield d
    ensure
      d.close
    end
  end

  def self.home(user = nil) = user ? raise(ArgumentError, "user #{user} doesn't exist") : (ENV["HOME"] || raise(ArgumentError, "couldn't find HOME environment -- expanding '~'"))
  def self.unlink(path) = rmdir(path)
  def self.delete(path) = rmdir(path)

  def self.glob(pattern, flags = 0, base: nil, sort: true)
    base = File.path(base) if base && !base.is_a?(String)
    base = nil if base && base.empty?
    patterns = pattern.is_a?(Array) ? pattern : [pattern]
    r = []
    patterns.each do |pat|
      pat = pat.to_path if !pat.is_a?(String) && pat.respond_to?(:to_path)
      pat = pat.to_str unless pat.is_a?(String)
      r.concat(__dir_glob(pat, flags, base))
    end
    return r unless block_given?
    r.each { |x| yield x }
    nil
  end

  def self.[](*patterns, base: nil, sort: true) = glob(patterns, 0, base: base)

  def initialize(path, **)
    @path = File.path(path)
    r = Dir.__chk(__dir_children(@path), @path, "dir_initialize")
    @entries = [".", ".."] + r
    @pos = 0
    @closed = false
  end

  def __open = (raise IOError, "closed directory" if @closed)
  def path = @path
  alias to_path path
  def inspect = "#<Dir:#{@path}>"
  def children = (__open; @entries[2..])
  def read = (__open; e = @entries[@pos]; @pos += 1 if e; e)
  def tell = (__open; @pos)
  alias pos tell
  def pos=(n)
    __open
    @pos = n
  end
  def seek(n) = (__open; @pos = n; self)
  def rewind = (__open; @pos = 0; self)
  def close = (@closed = true; nil)
  def fileno = (__open; raise NotImplementedError, "Dir#fileno is not implemented")
  def chdir(&blk) = Dir.chdir(@path, &blk)

  def each
    return to_enum(:each) unless block_given?
    __open
    @pos = 0
    while (e = read)
      yield e
    end
    self
  end

  def each_child
    return to_enum(:each_child) unless block_given?
    __open
    @pos = 0
    children.each { |c| yield c }
    self
  end
  def self.mkdir(path, mode = 0o777)
    path = File.path(path)
    r = __dir_mkdir(path, mode)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "dir_s_mkdir") if r
    0
  end

  # The encoding: option is ignored.
  def self.children(path, **)
    path = File.path(path)
    r = __dir_children(path)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "dir_initialize") if r.is_a?(Integer)
    r
  end

  def self.pwd
    r = __dir_pwd
    raise (Errno.__class_of(r) || SystemCallError).new("getcwd") if r.is_a?(Integer)
    r
  end

  def self.getwd = pwd

  # With a block: chdir, yield the path, chdir back (the value is the block's).
  def self.chdir(path = ENV["HOME"])
    path = File.path(path)
    old = block_given? ? pwd : nil
    r = __dir_chdir(path)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "chdir_path") if r
    return 0 unless block_given?
    begin
      yield path
    ensure
      __dir_chdir(old)
    end
  end

  def self.exist?(path) = File.directory?(path)

  def self.empty?(path)
    path = File.path(path)
    raise Errno::ENOENT.new(path, "rb_dir_s_empty_p") unless File.exist?(path)
    File.directory?(path) && children(path).empty?
  end

  def self.rmdir(path)
    path = File.path(path)
    r = __dir_rmdir(path)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "dir_s_rmdir") if r
    0
  end
end
