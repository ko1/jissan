# Dir.mkdir (Dir.rmdir is the next one).  Loaded at the first call of a class method of Dir (Dir.method_missing).
class Dir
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

  def self.rmdir(path)
    path = File.path(path)
    r = __dir_rmdir(path)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "dir_s_rmdir") if r
    0
  end
end

# There is no Encoding class: FileUtils::Entry_#entries only passes `path.encoding` on to Dir.children (which ignores it).
class String
  def encoding = nil
end
