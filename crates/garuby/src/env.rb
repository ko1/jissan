# ENV (minimal), loaded at the first call (the stubs are in env.rs).  A copy of the process
# environment: nothing here changes the process's own.
class << ENV
  def __s(x, what)
    unless String === x
      unless x.respond_to?(:to_str)
        raise TypeError, "no implicit conversion of #{x.nil? ? 'nil' : x == true ? 'true' : x == false ? 'false' : x.class} into String"
      end
      x = x.to_str
    end
    raise ArgumentError, "bad environment variable #{what}: contains null byte" if x.include?("\0")
    # (the bytes are the name: the encoding is the environment's)
    x.ascii_only? ? x : "".dup.__send__(:__bput, 0, x)
  end

  def [](name)
    v = @h[__s(name, "name")]
    v && v.dup.freeze
  end

  def []=(name, value)
    name = __s(name, "name")
    if value.nil?
      delete(name)
      return nil
    end
    value = __s(value, "value")
    @h[name.dup.freeze] = value.dup.freeze
    value
  end
  alias store []=

  def fetch(name, *default)
    raise ArgumentError, "wrong number of arguments (given #{default.size + 1}, expected 1..2)" if default.size > 1
    n = __s(name, "name")
    if @h.key?(n)
      @h[n].dup.freeze
    elsif block_given?
      yield n
    elsif default.size == 1
      default[0]
    else
      raise KeyError, "key not found: #{n.inspect}"
    end
  end

  def key?(name) = @h.key?(__s(name, "name"))
  alias has_key? key?
  alias include? key?
  alias member? key?

  def delete(name)
    n = __s(name, "name")
    return @h.delete(n) if @h.key?(n)
    block_given? ? yield(n) : nil
  end

  def keys = @h.keys.map { |x| x.dup.freeze }
  def values = @h.values.map { |x| x.dup.freeze }
  def size = @h.size
  alias length size
  def empty? = @h.empty?
  def to_a = @h.to_a.map { |k, v| [k.dup.freeze, v.dup.freeze] }
  def to_hash = to_a.to_h
  def to_h(&blk) = blk ? to_hash.to_h(&blk) : to_hash
  def to_s = "ENV"
  def inspect = @h.inspect

  def each
    return to_enum(:each) { @h.size } unless block_given?
    to_a.each { |pair| yield pair }
    self
  end
  alias each_pair each

  def each_key
    return to_enum(:each_key) { @h.size } unless block_given?
    keys.each { |k| yield k }
    self
  end

  def each_value
    return to_enum(:each_value) { @h.size } unless block_given?
    values.each { |v| yield v }
    self
  end

  def value?(value)
    return nil unless String === value
    @h.values.include?(value)
  end
  alias has_value? value?

  def key(value)
    value = __s(value, "value")
    __key_of(value)
  end

  def __key_of(value)
    @h.each { |k, v| return k.dup.freeze if v == value }
    nil
  end

  def assoc(name)
    n = __s(name, "name")
    @h.key?(n) ? [n.dup.freeze, @h[n].dup.freeze] : nil
  end

  def rassoc(value)
    return nil unless String === value
    k = __key_of(value)
    k ? [k, value.dup.freeze] : nil
  end

  def update(*hashes)
    hashes.each do |h|
      __conv(h, 4).each do |k, v|
        n = __s(k, "name")
        if block_given? && @h.key?(n) && !v.nil?
          v = yield(n, @h[n].dup.freeze, v)
        end
        self[n] = v
      end
    end
    self
  end
  alias merge! update

  def replace(hash)
    hash = __conv(hash, 4)
    hash.each { |k, v| self[k] = v }
    names = hash.keys.map { |k| __s(k, "name") }
    @h.keys.each { |k| @h.delete(k) unless names.include?(k) }
    self
  end

  def clear
    @h.clear
    self
  end

  def freeze
    raise TypeError, "cannot freeze ENV"
  end
end
