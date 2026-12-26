# ObjectSpace: finalizers and the weak maps (weak.rs has what the collector looks at).  Loaded at the first reference.
module ObjectSpace
  def self.define_finalizer(obj, callable = nil, &blk)
    callable ||= blk
    raise ArgumentError, "wrong type argument #{callable.class} (should be callable)" unless callable.respond_to?(:call)
    raise ArgumentError, "cannot define finalizer for #{obj.class}" if Integer === obj || Symbol === obj || Float === obj || obj.nil? || obj == true || obj == false
    raise FrozenError, "can't modify frozen #{obj.class}: #{obj.inspect}" if obj.frozen?
    old = __finalizers(obj).find { |f| f == callable }
    __finalizer(obj, obj.__id__, callable) unless old
    [0, old || callable].freeze
  end

  def self.undefine_finalizer(obj)
    raise FrozenError, "can't modify frozen #{obj.class}: #{obj.inspect}" if obj.frozen?
    __finalizer(obj, nil, nil)
    obj
  end

  # What the VM calls for an object that died, at a check or at the end of the program.
  def self.__finalize(callable, id)
    callable.call(id)
  rescue Exception => e
    warn "warning: Exception in finalizer #{callable.inspect}\n#{e.full_message(highlight: false)}" unless $VERBOSE.nil?
  end
  private_class_method :__finalize

  # Instances of Class, Module and the classes below them (a singleton class's, as Foo.singleton_class: Foo and its
  # subclasses) only: garuby does not walk the heap.  Anything else is NotImplementedError.
  def self.each_object(mod = nil)
    return to_enum(:each_object, *mod) unless block_given?
    unless Module === mod && (mod == Module || mod == Class || (mod.is_a?(Class) && mod <= Module) || mod.singleton_class?)
      raise NotImplementedError, "ObjectSpace.each_object(#{mod.inspect}) is not implemented (only classes and modules)"
    end
    n = 0
    __all_classes.each do |c|
      next unless mod === c
      yield c
      n += 1
    end
    n
  end

  def self.garbage_collect(full_mark: true, immediate_mark: true, immediate_sweep: true)
    GC.start
    nil
  end

  # Keys and values are held weakly, and compared by identity.
  class WeakMap
    include Enumerable
    NONE__ = Object.new
    private_constant :NONE__

    # (the entries are made at the first use, so also without `super` here)
    private def initialize = nil
    private def initialize_copy(o) = nil

    def []=(k, v)
      __weak_set(self, nil, k, v)
    end
    def [](k) = __weak_get(self, nil, k, nil)
    def key?(k) = !NONE__.equal?(__weak_get(self, nil, k, NONE__))
    alias include? key?
    alias member? key?

    def delete(k)
      v = __weak_delete(self, nil, k, NONE__)
      return v unless NONE__.equal?(v)
      yield k if block_given?
    end

    def size = __weak_size(self)
    alias length size
    def keys = __weak_keys(self, nil)
    def values = keys.map { |k| self[k] }

    # (one that the block deletes is not met any more)
    def each_key
      raise LocalJumpError, "no block given" unless block_given? || size == 0
      keys.each { |k| yield k if key?(k) }
      self
    end

    def each_value
      raise LocalJumpError, "no block given" unless block_given? || size == 0
      keys.each { |k| yield self[k] if key?(k) }
      self
    end

    def each
      raise LocalJumpError, "no block given" unless block_given? || size == 0
      keys.each { |k| yield k, self[k] if key?(k) }
      self
    end
    alias each_pair each

    def inspect
      s = Kernel.instance_method(:to_s).bind_call(self)
      return s if size == 0
      show = lambda do |x|
        case x
        when nil, true, false, Integer, Float, Symbol, Module then x.inspect
        else Kernel.instance_method(:to_s).bind_call(x)
        end
      end
      "#{s.chop}: #{keys.map { |k| "#{show[k]} => #{show[self[k]]}" }.join(", ")}>"
    end
  end

  # Keys are held weakly and compared with eql? / hash; the values are held.
  class WeakKeyMap
    NONE__ = Object.new
    private_constant :NONE__

    # (the entries are made at the first use, so also without `super` here)
    private def initialize = nil
    private def initialize_copy(o) = nil

    # (a small number, also of a `hash` that is not one)
    private def __hash_of(k) = Array.new(1, k.__send__(:hash)).pack("q").unpack1("q") & 0xfff_ffff_ffff_ffff

    private def __find(k, h) = __weak_keys(self, h).each { |x| return x if k.equal?(x) || k.eql?(x) }.then { NONE__ }

    def []=(k, v)
      case k
      when nil, true, false, Integer, Symbol, Float then raise ArgumentError, "WeakKeyMap keys must be garbage collectable"
      end
      h = __hash_of(k)
      x = __find(k, h)
      # (`eql?` may have deleted it)
      __weak_set(self, h, NONE__.equal?(x) || NONE__.equal?(__weak_get(self, h, x, NONE__)) ? k : x, v)
    end

    def [](k) = __weak_get(self, h = __hash_of(k), __find(k, h), nil)
    def key?(k) = !NONE__.equal?(__find(k, __hash_of(k)))
    def getkey(k) = NONE__.equal?(x = __find(k, __hash_of(k))) ? nil : x

    def delete(k)
      h = __hash_of(k)
      x = __find(k, h)
      return __weak_delete(self, h, x, nil) unless NONE__.equal?(x)
      yield k if block_given?
    end

    def clear
      __weak_clear(self)
      self
    end
    def inspect = "#{Kernel.instance_method(:to_s).bind_call(self).chop} size=#{__weak_size(self)}>"
  end
end
