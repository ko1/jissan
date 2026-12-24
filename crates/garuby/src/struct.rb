# Struct, all but the class creation proper (`__build` and the instance fast path are in structs.rs).
# `Struct.new` (structs.rs) loads this at its first call and sends `__create`.
class Struct
  include Enumerable

  @__guard = []

  def self.__create(*args, **kw, &blk)
    ki = nil
    kw.each do |k, v|
      raise ArgumentError, "unknown keyword: #{k.inspect}" unless k == :keyword_init
      ki = v
    end
    ki = ki ? true : false unless ki.nil?
    name = nil
    unless args.empty? || args[0].is_a?(Symbol)
      n = args.shift
      unless n.nil?
        unless n.is_a?(String)
          unless n.respond_to?(:to_str)
            raise TypeError, "no implicit conversion of #{n.nil? ? 'nil' : n.class} into String"
          end
          n = n.to_str
        end
        name = n
      end
    end
    ms = args.map do |m|
      raise TypeError, "#{m.inspect} is not a symbol nor a string" unless m.is_a?(Symbol) || m.is_a?(String)
      m = m.to_sym
      raise ArgumentError, "invalid struct member: #{m}" if m.to_s =~ /\A[A-Za-z_]\w*=\z/
      m
    end
    ms.each_with_index do |m, i|
      raise ArgumentError, "duplicate member: #{m}" if ms.index(m) != i
    end
    k = __build(ms, ki)
    if name
      if const_defined?(name, false)
        $stderr.puts("#{caller(2, 1)[0].split(":in ")[0]}: warning: redefining constant #{self}::#{name}")
        __send__(:remove_const, name)
      end
      const_set(name, k)
    end
    inherited(k)
    k.class_eval(&blk) if blk
    k
  end

  def self.inspect
    s = super
    keyword_init? == true ? "#{s}(keyword_init: true)" : s
  end

  # The members are ivars here; CRuby keeps them out of instance_variables.
  def instance_variables = super - members.map { |m| :"@#{m}" }

  def initialize(*args, **kw)
    ms = self.class.members
    ki = self.class.keyword_init?
    if ki && args.size == 1 && kw.empty? && args[0].is_a?(Hash)
      kw = args.shift
    end
    if ki || (ki.nil? && args.empty? && !kw.empty?)
      raise ArgumentError, "wrong number of arguments (given #{args.size + (kw.empty? ? 0 : 1)}, expected 0)" unless args.empty?
      kw = kw.to_h { |k, v| [k.is_a?(Integer) && k >= 0 && k < ms.size ? ms[k] : k, v] } if kw.keys.any?(Integer)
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
  def to_a = __vals(self, nil)
  alias deconstruct to_a
  alias values to_a
  def size = self.class.members.size
  alias length size

  def each
    return to_enum(:each) { size } unless block_given?
    self.class.members.each { |m| yield instance_variable_get("@#{m}") }
    self
  end

  # (Enumerable's would call an `each` the program redefined: CRuby's walks the members,
  # each as it is when its turn comes.)
  def select
    return to_enum(:select) { size } unless block_given?
    out = []
    self.class.members.each do |m|
      v = instance_variable_get("@#{m}")
      out << v if yield(v)
    end
    out
  end

  def filter(&blk) = blk ? select(&blk) : to_enum(:filter) { size }

  def each_pair
    return to_enum(:each_pair) { size } unless block_given?
    self.class.members.each { |m| yield [m, instance_variable_get("@#{m}")] }
    self
  end

  def to_h
    h = {}
    self.class.members.each do |m|
      if block_given?
        r = yield m, instance_variable_get("@#{m}")
        a = r.is_a?(Array) ? r : (r.respond_to?(:to_ary) ? r.to_ary : nil)
        raise TypeError, "wrong element type #{r.class} (expected array)" unless a.is_a?(Array)
        raise ArgumentError, "element has wrong array length (expected 2, was #{a.size})" unless a.size == 2
        h[a[0]] = a[1]
      else
        h[m] = instance_variable_get("@#{m}")
      end
    end
    h
  end

  def values_at(*idx)
    idx.flat_map do |i|
      if i.is_a?(Range)
        __vals(self, nil).values_at(i)
      else
        [self[i]]
      end
    end
  end

  def dig(key, *rest)
    v = begin
      self[key]
    rescue NameError, IndexError
      nil
    end
    return v if rest.empty? || v.nil?
    raise TypeError, "#{v.class} does not have #dig method" unless v.respond_to?(:dig)
    v.dig(*rest)
  end

  def deconstruct_keys(keys)
    return to_h if keys.nil?
    raise TypeError, "wrong argument type #{keys.class} (expected Array or nil)" unless keys.is_a?(Array)
    return {} if keys.size > self.class.members.size
    h = {}
    keys.each do |k|
      v = begin
        self[k]
      rescue NameError, IndexError, TypeError
        return h
      end
      h[k] = v
    end
    h
  end

  def __guarded(kind, other)
    g = Struct.instance_variable_get(:@__guard)
    return true if g.any? { |e| e[0] == kind && e[1].equal?(self) && e[2].equal?(other) }
    g << [kind, self, other]
    begin
      yield
    ensure
      g.pop
    end
  end

  def ==(other)
    return true if equal?(other)
    return false unless other.class == self.class
    __guarded(:eq, other) { __vals(self, nil) == __vals(other, nil) }
  end

  def eql?(other)
    return true if equal?(other)
    return false unless other.class == self.class
    __guarded(:eql, other) { __vals(self, nil).eql?(__vals(other, nil)) }
  end

  def hash
    g = Struct.instance_variable_get(:@__guard)
    return 0 if g.any? { |e| e[0] == :hash && e[1].equal?(self) }
    g << [:hash, self, nil]
    begin
      [self.class, __vals(self, nil)].hash
    ensure
      g.pop
    end
  end

  def [](k) = __vals(self, __index(k))

  def []=(k, v)
    instance_variable_set("@#{self.class.members[__index(k)]}", v)
  end

  def __index(k)
    ms = self.class.members
    if k.is_a?(Symbol) || k.is_a?(String)
      i = ms.index(k.to_sym)
      raise NameError, "no member '#{k}' in struct" unless i
      return i
    end
    unless k.is_a?(Integer)
      raise TypeError, "no implicit conversion of #{k.nil? ? 'nil' : k.class} into Integer" unless k.respond_to?(:to_int)
      k = k.to_int
    end
    n = ms.size
    raise IndexError, "offset #{k} too large for struct(size:#{n})" if k >= n
    raise IndexError, "offset #{k} too small for struct(size:#{n})" if k < -n
    k < 0 ? k + n : k
  end

  def inspect
    name = self.class.name
    g = Struct.instance_variable_get(:@__guard)
    return "#<struct #{name ? name + ':' : ''}...>" if g.any? { |e| e[0] == :inspect && e[1].equal?(self) }
    g << [:inspect, self, nil]
    begin
      fields = self.class.members.map { |m| "#{m}=#{instance_variable_get("@#{m}").inspect}" }.join(", ")
      "#<struct #{name ? name + ' ' : ''}#{fields}>"
    ensure
      g.pop
    end
  end
  alias to_s inspect
end
