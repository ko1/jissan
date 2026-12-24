# File.expand_path, File.absolute_path, File.stat, File::Stat (mode, size, uid, gid and the kind only) and File.directory? / file? / exist? / writable?.
# Loaded at the first call of one of them (File.method_missing in prelude.rb).  The errors are the Errno that File.binread knows.
class File
  class Stat
    include Comparable

    def self.__from(a)
      s = allocate
      s.__set(a)
      s
    end

    def initialize(path, follow = true)
      path = path.to_path if !path.is_a?(String) && path.respond_to?(:to_path)
      r = follow ? __file_stat(path) : __file_lstat(path)
      raise (Errno.__class_of(r) || SystemCallError).new(path, follow ? "rb_file_s_stat" : "rb_file_s_lstat") if r.is_a?(Integer)
      __set(r)
    end

    def __set(a)
      @a = a
      @mode, @size, @uid, @gid = a
    end

    attr_reader :mode, :size, :uid, :gid

    def mtime = Time.at(@a[4], @a[5], :nsec)
    def atime = Time.at(@a[6], @a[7], :nsec)
    def ctime = Time.at(@a[8], @a[9], :nsec)
    def birthtime = raise(NotImplementedError, "birthtime() function is unimplemented on this machine")
    def ino = @a[10]
    def dev = @a[11]
    def dev_major = (@a[11] >> 8) & 0xfff
    def dev_minor = (@a[11] & 0xff) | ((@a[11] >> 12) & 0xfff00)
    def nlink = @a[12]
    def blksize = @a[13]
    def blocks = @a[14]
    def rdev = @a[15]
    def rdev_major = (@a[15] >> 8) & 0xfff
    def rdev_minor = (@a[15] & 0xff) | ((@a[15] >> 12) & 0xfff00)

    def directory? = @mode & 0o170000 == 0o040000
    def file? = @mode & 0o170000 == 0o100000
    def symlink? = @mode & 0o170000 == 0o120000
    def pipe? = @mode & 0o170000 == 0o010000
    def socket? = @mode & 0o170000 == 0o140000
    def blockdev? = @mode & 0o170000 == 0o060000
    def chardev? = @mode & 0o170000 == 0o020000
    def sticky? = @mode & 0o1000 != 0
    def setuid? = @mode & 0o4000 != 0
    def setgid? = @mode & 0o2000 != 0
    def zero? = @size == 0
    def size? = @size == 0 ? nil : @size
    def owned? = @uid == __file_ids[0]
    def grpowned? = @gid == __file_ids[1]
    def world_readable? = @mode & 0o004 != 0 ? @mode & 0o777 : nil
    def world_writable? = @mode & 0o002 != 0 ? @mode & 0o777 : nil

    def ftype
      if file? then "file"
      elsif directory? then "directory"
      elsif symlink? then "link"
      elsif chardev? then "characterSpecial"
      elsif blockdev? then "blockSpecial"
      elsif pipe? then "fifo"
      elsif socket? then "socket"
      else "unknown"
      end
    end

    def __perm(bit)
      uid, gid = __file_ids
      return bit == 1 ? @mode & 0o111 != 0 : true if uid == 0
      shift = @uid == uid ? 6 : @gid == gid ? 3 : 0
      (@mode >> shift) & bit != 0
    end

    def readable? = __perm(4)
    def writable? = __perm(2)
    def executable? = __perm(1)
    def readable_real? = readable?
    def writable_real? = writable?
    def executable_real? = executable?

    def <=>(o) = o.is_a?(Stat) ? mtime <=> o.mtime : nil

    def inspect
      "#<File::Stat dev=0x#{dev.to_s(16)}, ino=#{ino}, mode=0#{mode.to_s(8)}, nlink=#{nlink}, uid=#{uid}, gid=#{gid}, rdev=0x#{rdev.to_s(16)}, size=#{size}, blksize=#{blksize}, blocks=#{blocks}, atime=#{atime.inspect}, mtime=#{mtime.inspect}, ctime=#{ctime.inspect}>"
    end
  end

  def self.expand_path(path, dir = nil)
    path = path.to_path if !path.is_a?(String) && path.respond_to?(:to_path)
    dir = dir.to_path if dir && !dir.is_a?(String) && dir.respond_to?(:to_path)
    __file_expand_path(path, dir)
  end

  def self.path(path)
    return path if path.is_a?(String)
    path = path.to_path if path.respond_to?(:to_path)
    String.try_convert(path) or raise TypeError, "no implicit conversion of #{path.nil? ? "nil" : path.class} into String"
  end

  def self.dirname(path, level = 1)
    raise ArgumentError, "negative level: #{level}" if level < 0
    p = path(path)
    level.times do
      s = p
      s = s[0...-1] while s.size > 1 && s.end_with?("/")
      i = s.size - 1
      i -= 1 while i >= 0 && s[i] != "/"
      return(s.start_with?("/") ? "/" : ".") if i < 0 || (i == 0 && s.size == 1)
      s = s[0...i]
      s = s[0...-1] while s.size > 1 && s.end_with?("/")
      p = s.empty? ? "/" : s
    end
    p.dup
  end

  # Arrays are joined recursively; one separator between two parts (the extra ones in the next part are dropped).
  def self.join(*parts)
    r = +""
    first = true
    parts.each do |p|
      if p.is_a?(Array)
        s = join(*p)
      else
        s = path(p)
      end
      if first
        r << s
        first = false
        next
      end
      s = s[1..] while s.start_with?("/")
      r << "/" unless r.end_with?("/")
      r << s
    end
    r
  end

  def self.absolute_path(path, dir = nil)
    path = path.to_path if !path.is_a?(String) && path.respond_to?(:to_path)
    dir = dir.to_path if dir && !dir.is_a?(String) && dir.respond_to?(:to_path)
    return __file_expand_path(path, dir) unless path.start_with?("~")
    __file_expand_path("./" + path, dir)
  end

  # stat.rb is loaded at the first of these.
  def self.stat(path) = (__load_stat; stat(path))
  def self.exist?(path) = (__load_stat; exist?(path))
  def self.directory?(path) = (__load_stat; directory?(path))
  def self.file?(path) = (__load_stat; file?(path))
  def self.writable?(path) = (__load_stat; writable?(path))

  def self.stat(path) = Stat.new(path)
  def self.lstat(path) = Stat.new(path, false)

  def self.unlink(*paths)
    paths.each do |path|
      path = path(path)
      r = __file_unlink(path)
      raise (Errno.__class_of(r) || SystemCallError).new(path, "apply2files") if r
    end
    paths.size
  end
  def self.delete(*paths) = unlink(*paths)

  def self.__stat_or_nil(path)
    path = path.to_path if !path.is_a?(String) && path.respond_to?(:to_path)
    r = __file_stat(path)
    r.is_a?(Integer) ? nil : Stat.new(path)
  end

  def self.exist?(path) = !__stat_or_nil(path).nil?
  def self.directory?(path) = __stat_or_nil(path)&.directory? || false
  def self.file?(path) = __stat_or_nil(path)&.file? || false

  # Owner / group / other mode bits for the process's uid and gid (no supplementary groups, no ACLs).
  def self.writable?(path)
    s = __stat_or_nil(path) or return false
    uid, gid = __file_ids
    return true if uid == 0
    m = s.mode
    (s.uid == uid ? m & 0o200 : s.gid == gid ? m & 0o020 : m & 0o002) != 0
  end

  def self.__chk(r, path, func)
    raise (Errno.__class_of(r) || SystemCallError).new(path, func) if r.is_a?(Integer)
    r
  end

  def self.split(path) = [dirname(path), basename(path)]

  def self.__st(path, follow = true)
    path = path(path)
    r = follow ? __file_stat(path) : __file_lstat(path)
    r.is_a?(Integer) ? nil : Stat.__from(r)
  end

  def self.symlink?(path) = __st(path, false)&.symlink? || false
  def self.pipe?(path) = __st(path)&.pipe? || false
  def self.socket?(path) = __st(path)&.socket? || false
  def self.blockdev?(path) = __st(path)&.blockdev? || false
  def self.chardev?(path) = __st(path)&.chardev? || false
  def self.zero?(path) = __st(path)&.zero? || false
  def self.empty?(path) = zero?(path)
  def self.size?(path) = __st(path)&.size?
  def self.owned?(path) = __st(path)&.owned? || false
  def self.grpowned?(path) = __st(path)&.grpowned? || false
  def self.setuid?(path) = __st(path)&.setuid? || false
  def self.setgid?(path) = __st(path)&.setgid? || false
  def self.sticky?(path) = __st(path)&.sticky? || false
  def self.readable?(path) = __st(path)&.readable? || false
  def self.executable?(path) = __st(path)&.executable? || false
  def self.readable_real?(path) = readable?(path)
  def self.writable_real?(path) = writable?(path)
  def self.executable_real?(path) = executable?(path)
  def self.world_readable?(path) = __st(path)&.world_readable?
  def self.world_writable?(path) = __st(path)&.world_writable?

  def self.size(path)
    s = __st(path) or raise Errno::ENOENT.new(path(path), "rb_file_s_size")
    s.size
  end

  def self.__time(path, which)
    stat(path).__send__(which)
  rescue Errno::ENOENT => e
    raise Errno::ENOENT.new(e.message[/ - (.*)\z/m, 1], "rb_file_s_#{which}")
  end

  def self.mtime(path) = __time(path, :mtime)
  def self.atime(path) = __time(path, :atime)
  def self.ctime(path) = __time(path, :ctime)

  def self.ftype(path)
    lstat(path).ftype
  rescue Errno::ENOENT => e
    raise Errno::ENOENT.new(e.message[/ - (.*)\z/m, 1], "rb_file_s_ftype")
  end

  def self.birthtime(path)
    raise Errno::ENOENT.new(IO.__path(path), "rb_file_s_birthtime") unless File.exist?(path)
    raise NotImplementedError, "birthtime() function is unimplemented on this machine"
  end

  def self.identical?(a, b)
    x = __st(a)
    y = __st(b)
    !x.nil? && !y.nil? && x.dev == y.dev && x.ino == y.ino
  end

  def self.realpath(path, dir = nil)
    p = expand_path(path(path), dir && path(dir))
    __chk(__file_realpath(p), p, "rb_check_realpath_internal")
  end

  def self.realdirpath(path, dir = nil)
    p = expand_path(path(path), dir && path(dir))
    r = __file_realpath(p)
    return r unless r.is_a?(Integer)
    acc = +""
    p.split("/").each do |c|
      next if c.empty?
      acc << "/" << c
      break if acc == p
      raise Errno::ENOENT.new(acc, "realpath_rec") unless File.exist?(acc) || File.symlink?(acc)
    end
    base = __file_realpath(dirname(p))
    __chk(base, p, "rb_check_realpath_internal")
    join(base, basename(p))
  end

  def self.readlink(path)
    path = path(path)
    __chk(__file_readlink(path), path, "rb_readlink")
  end

  def self.rename(from, to)
    from = path(from)
    to = path(to)
    r = __file_rename(from, to)
    raise (Errno.__class_of(r) || SystemCallError).new("(#{from}, #{to})", "rb_file_s_rename") if r
    0
  end

  def self.symlink(old, new)
    old = path(old)
    new = path(new)
    r = __file_symlink(old, new)
    raise (Errno.__class_of(r) || SystemCallError).new("(#{old}, #{new})", "rb_file_s_symlink") if r
    0
  end

  def self.link(old, new)
    old = path(old)
    new = path(new)
    r = __file_link(old, new)
    raise (Errno.__class_of(r) || SystemCallError).new("(#{old}, #{new})", "rb_file_s_link") if r
    0
  end

  def self.chmod(mode, *paths)
    paths.each do |p|
      p = path(p)
      r = __file_chmod(mode, p)
      raise (Errno.__class_of(r) || SystemCallError).new(p, "apply2files") if r
    end
    paths.size
  end

  def self.lchmod(*) = raise(NotImplementedError, "lchmod() function is unimplemented on this machine")

  def self.chown(owner, group, *paths)
    paths.each do |x|
      path = IO.__path(x)
      raise Errno::ENOENT.new(path, "apply2files") unless File.exist?(path)
    end
    paths.size
  end

  def self.lchown(owner, group, *paths)
    paths.each do |x|
      path = IO.__path(x)
      raise Errno::ENOENT.new(path, "apply2files") unless File.symlink?(path) || File.exist?(path)
    end
    paths.size
  end

  def self.lutime(atime, mtime, *paths) = utime(atime, mtime, *paths)

  def self.utime(atime, mtime, *paths)
    paths.each do |p|
      p = path(p)
      r = __file_utime(p, atime.nil? ? nil : atime.to_f, mtime.nil? ? nil : mtime.to_f)
      raise (Errno.__class_of(r) || SystemCallError).new(p, "apply2files") if r
    end
    paths.size
  end

  def self.truncate(path, len)
    path = path(path)
    r = __file_truncate(path, len)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "rb_file_s_truncate") if r
    0
  end

  def self.fnmatch(pattern, path, flags = 0)
    pattern = pattern.to_str unless pattern.is_a?(String)
    path = path(path)
    __fnmatch(pattern, path, flags)
  end

  class << self
    alias fnmatch? fnmatch
  end

  def self.umask(*) = 0o022
  def self.mkfifo(path, mode = 0o666)
    path = IO.__path(path)
    r = __file_mkfifo(path, mode)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "rb_file_s_mkfifo") if r
    0
  end
end

module FileTest
  %i[exist? file? directory? symlink? pipe? socket? blockdev? chardev? zero? empty? size size? owned? grpowned? setuid? setgid? sticky? readable? writable? executable? readable_real? writable_real? executable_real? world_readable? world_writable? identical?].each do |m|
    define_method(m) { |*a| File.__send__(m, *a) }
    module_function m
  end
end
