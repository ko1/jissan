# File's class methods on paths, File::Stat and FileTest (docs/io.md 8).  Loaded at the first call of one of them
# (File.method_missing in builtins.rs).  Their primitives (`__file_*`) are in io.rs and builtins.rs: nil or a value, or the errno.
class File
  class Stat
    include Comparable

    def self.__from(a)
      s = allocate
      s.__send__(:__set, a)
      s
    end

    def initialize(path, follow = true)
      r = follow ? __file_stat(IO.__path(path)) : __file_lstat(IO.__path(path))
      File.__fail(r, IO.__path(path), "rb_file_s_#{"l" unless follow}stat") if r.is_a?(Integer)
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
    def birthtime
      raise NotImplementedError, "birthtime is unimplemented on this filesystem" unless @a[16]
      Time.at(@a[16], @a[17], :nsec)
    end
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
    def owned? = @uid == __file_ids[2]
    def grpowned? = @gid == __file_ids[3] || __file_ids[4].include?(@gid)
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

    # As CRuby's rb_stat_r: the mode's bits (File.readable? asks the system).
    def __perm(bit, real)
      uid, gid, euid, egid, groups = __file_ids
      uid, gid = euid, egid unless real
      return bit == 1 ? @mode & 0o111 != 0 : true if uid == 0
      shift = @uid == uid ? 6 : @gid == gid || groups.include?(@gid) ? 3 : 0
      (@mode >> shift) & bit != 0
    end
    private :__perm, :__set

    def readable? = __perm(4, false)
    def writable? = __perm(2, false)
    def executable? = __perm(1, false)
    def readable_real? = __perm(4, true)
    def writable_real? = __perm(2, true)
    def executable_real? = __perm(1, true)

    def <=>(o) = Stat === o ? mtime <=> o.mtime : nil

    def inspect
      "#<File::Stat dev=0x#{dev.to_s(16)}, ino=#{ino}, mode=0#{mode.to_s(8)}, nlink=#{nlink}, uid=#{uid}, gid=#{gid}, rdev=0x#{rdev.to_s(16)}, size=#{size}, blksize=#{blksize}, blocks=#{blocks}, atime=#{atime.inspect}, mtime=#{mtime.inspect}, ctime=#{ctime.inspect}>"
    end
  end

  class << self
    def __loaded = nil

    def __fail(errno, what, func)
      raise (Errno.__class_of(errno) || SystemCallError).new(what, func)
    end

    # A file's Stat, or nil: of a path or an IO.
    def __st(x, follow = true)
      if !x.is_a?(String) && (io = x.respond_to?(:to_io, true) ? IO.__io(x) : nil)
        return Stat.__from(io.__send__(:__io_stat, io))
      end
      path = IO.__path(x)
      r = follow ? __file_stat(path) : __file_lstat(path)
      r.is_a?(Integer) ? nil : Stat.__from(r)
    end

    def path(path) = IO.__path(path).then { |s| s.instance_of?(String) ? s.dup : String.new(s) }
    def stat(path) = Stat.new(path)
    def lstat(path) = Stat.new(path, false)

    def expand_path(path, dir = nil) = __file_expand_path(IO.__path(path), dir.nil? ? nil : IO.__path(dir), true)
    def absolute_path(path, dir = nil) = __file_expand_path(IO.__path(path), dir.nil? ? nil : IO.__path(dir), false)
    def absolute_path?(path) = IO.__path(path).start_with?("/")

    def dirname(path, level = 1)
      level = IO.__int(level)
      raise ArgumentError, "negative level: #{level}" if level < 0
      __file_dirname(IO.__path(path), level)
    end

    def split(path)
      path = IO.__path(path)
      [__file_dirname(path, 1), basename(path)]
    end

    def join(*parts) = __file_join(__join_parts(parts, []))

    # The Strings of the arguments: an Array is joined by itself.
    def __join_parts(parts, seen)
      raise ArgumentError, "recursive array" if seen.any? { |x| x.equal?(parts) }
      seen.push(parts)
      r = parts.map do |x|
        next x if x.is_a?(String)
        next __file_join(__join_parts(x, seen)) if x.is_a?(Array)
        IO.__path(x)
      end
      seen.pop
      r
    end
    private :__join_parts

    def exist?(path) = !__st(path).nil?
    def directory?(path) = __st(path)&.directory? || false
    def file?(path) = __st(path)&.file? || false
    def symlink?(path) = __st(path, false)&.symlink? || false
    def pipe?(path) = __st(path)&.pipe? || false
    def socket?(path) = __st(path)&.socket? || false
    def blockdev?(path) = __st(path)&.blockdev? || false
    def chardev?(path) = __st(path)&.chardev? || false
    def zero?(path) = __st(path)&.zero? || false
    alias empty? zero?
    def size?(path) = __st(path)&.size?
    def owned?(path) = __st(path)&.owned? || false
    def grpowned?(path) = __st(path)&.grpowned? || false
    def setuid?(path) = __st(path)&.setuid? || false
    def setgid?(path) = __st(path)&.setgid? || false
    def sticky?(path) = __st(path)&.sticky? || false
    def readable?(path) = __file_access(IO.__path(path), 4, false)
    def writable?(path) = __file_access(IO.__path(path), 2, false)
    def executable?(path) = __file_access(IO.__path(path), 1, false)
    def readable_real?(path) = __file_access(IO.__path(path), 4, true)
    def writable_real?(path) = __file_access(IO.__path(path), 2, true)
    def executable_real?(path) = __file_access(IO.__path(path), 1, true)
    def world_readable?(path) = __st(path)&.world_readable?
    def world_writable?(path) = __st(path)&.world_writable?

    # The Stat of a path or an IO, else the error with `func`.
    def __stat!(x, func)
      return __st(x) if !x.is_a?(String) && x.respond_to?(:to_io, true)
      path = IO.__path(x)
      r = __file_stat(path)
      r.is_a?(Integer) ? __fail(r, path, func) : Stat.__from(r)
    end
    private :__stat!

    def size(path) = __stat!(path, "rb_file_s_size").size
    def mtime(path) = __stat!(path, "rb_file_s_mtime").mtime
    def atime(path) = __stat!(path, "rb_file_s_atime").atime
    def ctime(path) = __stat!(path, "rb_file_s_ctime").ctime
    def birthtime(path) = __stat!(path, "rb_file_s_birthtime").birthtime

    def ftype(path)
      path = IO.__path(path)
      r = __file_lstat(path)
      r.is_a?(Integer) ? __fail(r, path, "rb_file_s_ftype") : Stat.__from(r).ftype
    end

    def identical?(a, b)
      x = __st(a) or return false
      y = __st(b) or return false
      x.dev == y.dev && x.ino == y.ino
    end

    def __realpath(path, dir, strict)
      path = IO.__path(path)
      p = dir.nil? || path.start_with?("/") ? path : __file_join([IO.__path(dir), path])
      __fail(2, p, "rb_check_realpath_internal") if p.empty? && strict
      p = "." if p.empty?
      r = __file_realpath(__chop(p))
      return r unless r.is_a?(Integer)
      return __realdir(p) unless strict
      __fail(r, r == 20 ? expand_path(p) : p, r == 20 ? "realpath_rec" : "rb_check_realpath_internal")
    end

    def __chop(p)
      p = p[0...-1] while p.size > 1 && p.end_with?("/")
      p
    end
    private :__chop

    # All but the last part has to exist; links on the way are followed.
    def __realdir(path)
      todo = path.split("/").reject(&:empty?)
      at = path.start_with?("/") ? "/" : Dir.pwd
      links = 0
      until todo.empty?
        c = todo.shift
        next if c == "."
        next at = __file_dirname(at, 1) if c == ".."
        to = at == "/" ? "/#{c}" : "#{at}/#{c}"
        st = __file_lstat(to)
        if st.is_a?(Integer)
          return to if st == 2 && todo.empty?
          __fail(st, to, "realpath_rec")
        end
        if st[0] & 0o170000 == 0o120000
          __fail(40, to, "realpath_rec") if (links += 1) > 40
          l = __file_readlink(to)
          at = "/" if l.start_with?("/")
          todo.unshift(*l.split("/").reject(&:empty?))
        else
          at = to
        end
      end
      at
    end
    private :__realpath, :__realdir

    def realpath(path, dir = nil) = __realpath(path, dir, true)
    def realdirpath(path, dir = nil) = __realpath(path, dir, false)

    def readlink(path)
      path = IO.__path(path)
      r = __file_readlink(path)
      r.is_a?(Integer) ? __fail(r, path, "rb_readlink") : r
    end

    def __two(from, to, func)
      from = IO.__path(from)
      to = IO.__path(to)
      r = yield(from, to)
      return 0 unless r
      r == 17 && func != "rb_file_s_rename" ? __fail(r, to, "syserr_fail2_in") : __fail(r, "(#{from}, #{to})", func)
    end
    private :__two

    def rename(from, to) = __two(from, to, "rb_file_s_rename") { |a, b| __file_rename(a, b) }
    def symlink(old, new) = __two(old, new, "rb_file_s_symlink") { |a, b| __file_symlink(a, b) }
    def link(old, new) = __two(old, new, "rb_file_s_link") { |a, b| __file_link(a, b) }

    # Each path in turn, after all are Strings.
    def __each(paths)
      paths = paths.map { |x| IO.__path(x) }
      paths.each do |x|
        r = yield(x)
        __fail(r, x, "apply2files") if r
      end
      paths.size
    end
    private :__each

    def unlink(*paths) = __each(paths) { |x| __file_unlink(x) }
    alias delete unlink

    def chmod(mode, *paths)
      mode = IO.__int(mode)
      __each(paths) { |x| __file_chmod(mode, x) }
    end

    def lchmod(*) = raise(NotImplementedError, "lchmod() function is unimplemented on this machine")

    def __id(x) = x.nil? ? -1 : IO.__int(x)
    private :__id

    def chown(owner, group, *paths)
      u = __id(owner)
      g = __id(group)
      __each(paths) { |x| __file_chown(u, g, x, false) }
    end

    def lchown(owner, group, *paths)
      u = __id(owner)
      g = __id(group)
      __each(paths) { |x| __file_chown(u, g, x, true) }
    end

    # [seconds, nanoseconds] of a Time or a number.
    def __when(t)
      case t
      when Time then [t.to_i, t.nsec]
      when Integer then [t, 0]
      when Float
        raise FloatDomainError, t.to_s if t.nan? || t.infinite?
        s = t.floor
        [s, ((t - s) * 1_000_000_000).to_i]
      else
        raise TypeError, "can't convert #{t.class} into time" if t.is_a?(String) || !t.respond_to?(:divmod)
        s, f = t.divmod(1)
        [s, (f * 1_000_000_000).to_i]
      end.then do |s, n|
        raise RangeError, "bignum too big to convert into 'long'" if s.bit_length > 62
        [s, n]
      end
    end
    private :__when

    def __utime(atime, mtime, paths, follow)
      t = atime.nil? && mtime.nil? ? nil : [*__when(atime.nil? ? Time.now : atime), *__when(mtime.nil? ? Time.now : mtime)]
      __each(paths) { |x| __file_utime(x, t, follow) }
    end
    private :__utime

    def utime(atime, mtime, *paths) = __utime(atime, mtime, paths, true)
    def lutime(atime, mtime, *paths) = __utime(atime, mtime, paths, false)

    def truncate(path, len)
      path = IO.__path(path)
      r = __file_truncate(path, IO.__int(len))
      r ? __fail(r, path, "rb_file_s_truncate") : 0
    end

    def fnmatch(pattern, path, flags = 0) = __fnmatch(IO.__str(pattern), IO.__path(path), IO.__int(flags))
    alias fnmatch? fnmatch

    def umask(mask = (none = true; nil)) = __file_umask(none ? nil : IO.__int(mask) & 0o777)

    def mkfifo(path, mode = 0o666)
      path = IO.__path(path)
      mode = IO.__int(mode)
      r = __file_mkfifo(path, mode)
      r ? __fail(r, path, "rb_file_s_mkfifo") : 0
    end
  end
end

module FileTest
  %i[exist? file? directory? symlink? pipe? socket? blockdev? chardev? zero? empty? size size? owned? grpowned? setuid? setgid? sticky? readable? writable? executable? readable_real? writable_real? executable_real? world_readable? world_writable? identical?].each do |m|
    define_method(m) { |*a| File.__send__(m, *a) }
    module_function m
  end
end
