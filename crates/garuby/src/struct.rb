# The instance side of Struct (the class side, `Struct.new`, is structs.rs).
class Struct
  include Enumerable

  def initialize(*args, **kw)
    ms = self.class.members
    ki = self.class.keyword_init?
    if ki || (ki.nil? && args.empty? && !kw.empty?)
      raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0)" unless args.empty?
      bad = kw.keys - ms
      raise ArgumentError, "unknown keywords: #{bad.join(', ')}" unless bad.empty?
      ms.each { |m| instance_variable_set("@#{m}", kw[m]) }
    else
      args << kw unless kw.empty?
      raise ArgumentError, "struct size differs" if args.size > ms.size
      ms.each_with_index { |m, i| instance_variable_set("@#{m}", args[i]) }
    end
  end

  def members = self.class.members
  def to_a = self.class.members.map { |m| send(m) }
  alias deconstruct to_a
  alias values to_a
  def size = self.class.members.size
  alias length size

  def each
    return to_enum(:each) unless block_given?
    to_a.each { |v| yield v }
    self
  end

  def ==(other)
    other.class == self.class && to_a == other.to_a
  end

  def [](k) = send(self.class.members[__index(k)])

  def []=(k, v)
    send("#{self.class.members[__index(k)]}=", v)
  end

  def __index(k)
    ms = self.class.members
    if k.is_a?(Symbol) || k.is_a?(String)
      i = ms.index(k.to_sym)
      raise NameError, "no member '#{k}' in struct" unless i
      return i
    end
    n = ms.size
    raise IndexError, "offset #{k} too large for struct(size:#{n})" if k >= n
    raise IndexError, "offset #{k} too small for struct(size:#{n})" if k < -n
    k < 0 ? k + n : k
  end

  def inspect
    name = self.class.name
    fields = self.class.members.map { |m| "#{m}=#{send(m).inspect}" }.join(", ")
    "#<struct #{name ? name + ' ' : ''}#{fields}>"
  end
  alias to_s inspect
end
