# The C half of Pathname (CRuby's pathname.c: <=>, sub, sub_ext, root?, absolute? and the private helpers), in Ruby.
# Loaded by the first `require "pathname"` (require.rs) before pathname_builtin.rb, which is CRuby's file as it is
# (Ruby License / BSD-2-Clause, Tanaka Akira, the pathname gem).  Unix only (no drive letters, no `\` separator).
class Pathname
  def <=>(other)
    return nil unless Pathname === other
    # '/' sorts before every other byte: "a/b" < "a.b"
    __strpath.b.tr("/", "\0") <=> other.__strpath.b.tr("/", "\0")
  end

  def sub(*args, &block)
    str = __strpath
    str = block ? str.sub(*args, &block) : str.sub(*args)
    self.class.new(str)
  end

  def sub_ext(repl)
    path = __strpath
    ext = File.extname(path)
    unless ext.empty?
      # the extension of the name without its trailing separators
      path = path.byteslice(0, path.sub(%r{/+\z}, "").bytesize - ext.bytesize)
    else
      path = path.dup
    end
    path << repl
    self.class.new(path)
  end

  def root?
    path = __strpath
    return false if path.empty?
    path.delete("/").empty?
  end

  def absolute?
    __strpath.getbyte(0) == 47
  end

  def __strpath
    s = @path
    raise TypeError, "unexpected @path" unless String === s
    __check_path(s)
  end
  # (public: <=> asks the other pathname; a name with `__` is not listed by reflection)

  def __check_path(s)
    raise ArgumentError, "path name contains null byte" if s.include?("\0")
    raise Encoding::CompatibilityError, "path name must be ASCII-compatible (#{s.encoding}): #{s.inspect}" unless s.encoding.ascii_compatible?
    s
  end

  def __check_strpath(s)
    raise TypeError, "wrong argument type #{s.nil? ? "nil" : s == true ? "true" : s == false ? "false" : s.class} (expected String)" unless String === s
    __check_path(s)
  end

  def same_paths?(a, b)
    __check_strpath(a)
    __check_strpath(b)
    a == b
  end

  def has_separator?(path)
    __check_strpath(path).include?("/")
  end

  # [the part before the last name, the last name], or nil for "" and a root
  def chop_basename(path)
    __check_strpath(path)
    return nil if path.empty?
    base = File.basename(path)
    return nil if base.empty? || base == "/"
    [path.byteslice(0, path.byterindex(base)), base]
  end

  # [the leading separators, [the names]]
  def split_names(path)
    __check_strpath(path)
    pre = path[%r{\A/*}]
    names = path.byteslice(pre.bytesize, path.bytesize - pre.bytesize).split("/").reject(&:empty?)
    [pre, names]
  end

  def has_trailing_separator?(path)
    __check_strpath(path)
    return false if path.empty?
    base = File.basename(path)
    return false if base.empty? || base == "/"
    path.getbyte(-1) == 47
  end

  def add_trailing_separator(path)
    __check_strpath(path)
    return path if path.empty? || path.getbyte(-1) == 47
    path.dup << "/"
  end

  def del_trailing_separator(path)
    __check_strpath(path)
    n = path.bytesize
    return path if n == 0 || path.getbyte(n - 1) != 47
    t = n - 1
    t -= 1 while t > 0 && path.getbyte(t - 1) == 47
    t = 1 if t == 0
    t == n ? path : path.byteslice(0, t)
  end

  private :same_paths?, :has_separator?, :chop_basename, :split_names, :has_trailing_separator?, :add_trailing_separator, :del_trailing_separator
end
