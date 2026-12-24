# File.expand_path, File.absolute_path, File.stat, File::Stat (mode, size, uid, gid and the kind only) and File.directory? / file? / exist? / writable?.
# Loaded at the first call of one of them (File.method_missing in prelude.rb).  The errors are the Errno that File.binread knows.
class File
  class Stat
    def initialize(path, follow = true)
      path = path.to_path if !path.is_a?(String) && path.respond_to?(:to_path)
      r = follow ? __file_stat(path) : __file_lstat(path)
      raise (Errno.__class_of(r) || SystemCallError).new(path, follow ? "rb_file_s_stat" : "rb_file_s_lstat") if r.is_a?(Integer)
      @mode, @size, @uid, @gid = r
    end

    attr_reader :mode, :size, :uid, :gid

    def directory? = @mode & 0o170000 == 0o040000
    def file? = @mode & 0o170000 == 0o100000
    def symlink? = @mode & 0o170000 == 0o120000
    def sticky? = @mode & 0o1000 != 0
    def world_writable? = @mode & 0o002 != 0 ? @mode & 0o777 : nil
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

  # Only the whole-file forms: write(path, data, mode: "a" or nil) and read(path).
  def self.write(path, data, mode: nil)
    path = path(path)
    data = data.to_s
    r = __file_write(path, data, mode.to_s.start_with?("a"))
    raise (Errno.__class_of(r) || SystemCallError).new(path, "rb_sysopen") if r
    data.bytesize
  end

  def self.binwrite(path, data, mode: nil) = write(path, data, mode: mode)
  def self.read(path) = binread(path(path)).force_encoding(Encoding.default_external)
end
