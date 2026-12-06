# Dir.mkdir (Dir.rmdir is the next one).  Loaded at the first call of a class method of Dir (Dir.method_missing).
class Dir
  def self.mkdir(path, mode = 0o777)
    path = File.path(path)
    r = __dir_mkdir(path, mode)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "dir_s_mkdir") if r
    0
  end

  def self.rmdir(path)
    path = File.path(path)
    r = __dir_rmdir(path)
    raise (Errno.__class_of(r) || SystemCallError).new(path, "dir_s_rmdir") if r
    0
  end
end
