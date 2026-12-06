# File.stat, File::Stat (mode, size, uid, gid and the kind only) and File.directory? / file? / exist? / writable?.
# Loaded at the first call of one of them (the stubs are in prelude.rb).  The errors are the Errno that File.binread knows.
class File
  class Stat
    def initialize(path)
      path = path.to_path if !path.is_a?(String) && path.respond_to?(:to_path)
      r = __file_stat(path)
      raise (Errno.__class_of(r) || SystemCallError).new(path, "rb_file_s_stat") if r.is_a?(Integer)
      @mode, @size, @uid, @gid = r
    end

    attr_reader :mode, :size, :uid, :gid

    def directory? = @mode & 0o170000 == 0o040000
    def file? = @mode & 0o170000 == 0o100000
    def sticky? = @mode & 0o1000 != 0
    def world_writable? = @mode & 0o002 != 0 ? @mode & 0o777 : nil
  end

  def self.stat(path) = Stat.new(path)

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
end
