# The Ruby side of Data (the stub `Data.define` that loads this is in structs.rs).
# The values are kept in `@__v` (a Hash by member), so that a member like `a?` needs no ivar name.
class Data
  def self.define(*syms, &blk)
    ms = syms.map do |s|
      raise TypeError, "#{s.inspect} is not a symbol nor a string" unless s.is_a?(Symbol) || s.is_a?(String)
      s.to_sym
    end
    ms.each_with_index do |m, i|
      raise ArgumentError, "invalid data member: #{m}" if m.to_s[-1] == "="
      raise ArgumentError, "duplicate member: #{m}" if ms.index(m) != i
    end
    k = Class.new(self)
    k.instance_variable_set(:@__members, ms.freeze)
    ms.each { |m| k.define_method(m) { @__v[m] } }
    k.class_eval(&blk) if blk
    k
  end

  def self.members
    ms = self
    ms = ms.superclass while ms && ms.instance_variable_get(:@__members).nil?
    raise NoMethodError, "undefined method 'members' for class #{self}" unless ms
    ms.instance_variable_get(:@__members).dup
  end

  def self.new(*args, **kw)
    raise NoMethodError, "undefined method 'new' for class Data" if equal?(Data)
    unless args.empty?
      ms = members
      raise ArgumentError, "wrong number of arguments (given #{args.size + 1}, expected 0)" unless kw.empty?
      raise ArgumentError, "wrong number of arguments (given #{args.size}, expected #{ms.empty? ? 0 : "0..#{ms.size}"})" if args.size > ms.size
      kw = {}
      args.each_with_index { |v, i| kw[ms[i]] = v }
    end
    super(**kw)
  end

  class << self
    alias [] new
  end

  def initialize(**kw)
    ms = self.class.members
    h = {}
    unknown = []
    kw.each do |k, v|
      key = k.is_a?(String) ? k.to_sym : k
      if ms.include?(key) then h[key] = v else unknown << k end
    end
    missing = ms - h.keys
    unless missing.empty?
      raise ArgumentError, "missing keyword#{missing.size > 1 ? 's' : ''}: #{missing.map(&:inspect).join(', ')}"
    end
    unless unknown.empty?
      raise ArgumentError, "unknown keyword#{unknown.size > 1 ? 's' : ''}: #{unknown.map(&:inspect).join(', ')}"
    end
    @__v = ms.to_h { |m| [m, h[m]] }
  end

  def members = self.class.members

  # Objects have no frozen state yet (Kernel#freeze is a no-op): a Data is always frozen after `new`.
  def frozen? = true

  # The values live in `@__v`, which is not a user-visible ivar.
  def instance_variables = super - [:@__v]

  def to_h(&blk)
    return @__v.dup unless blk
    h = {}
    @__v.each do |k, v|
      r = blk.call(k, v)
      a = r.is_a?(Array) ? r : (r.respond_to?(:to_ary) ? r.to_ary : nil)
      raise TypeError, "wrong element type #{r.class} (expected array)" unless a.is_a?(Array)
      raise ArgumentError, "element has wrong array length (expected 2, was #{a.size})" unless a.size == 2
      h[a[0]] = a[1]
    end
    h
  end

  def with(*args, **kw)
    raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0)" unless args.empty?
    return self if kw.empty?
    self.class.new(**@__v, **kw)
  end

  def deconstruct = @__v.values

  def deconstruct_keys(keys)
    return @__v.dup if keys.nil?
    raise TypeError, "wrong argument type #{keys.class} (expected Array or nil)" unless keys.is_a?(Array)
    return {} if keys.size > @__v.size
    h = {}
    keys.each do |k|
      return h unless k.is_a?(Symbol) && @__v.key?(k)
      h[k] = @__v[k]
    end
    h
  end

  def ==(other)
    other.class == self.class && @__v == other.to_h
  end

  def eql?(other)
    other.class == self.class && @__v.values.eql?(other.deconstruct)
  end

  def hash = [self.class, @__v.values].hash

  def inspect
    name = self.class.name
    fields = @__v.map { |m, v| "#{m.to_s =~ /\A[A-Za-z_]\w*\z/ ? m : m.inspect}=#{v.inspect}" }.join(", ")
    s = +"#<data"
    s << " " << name if name
    s << " " << fields unless fields.empty?
    s << ">"
  end
  alias to_s inspect

  # The stubs in structs.rs call these, so that a subclass's own `define` calling `super` is not called again.
  class << self
    alias __define define
    alias __new new
    alias __members members
  end
end
