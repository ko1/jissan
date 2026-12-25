# ObjectSpace::WeakMap only (weakref.rb); entries are held strongly, so nothing is ever recycled. Loaded at the first reference.
module ObjectSpace
  # A finalizer runs at the end of the program (not when its object is collected).
  def self.define_finalizer(obj, callable = nil, &blk)
    callable ||= blk
    raise ArgumentError, "wrong type argument #{callable.class} (should be callable)" unless callable.respond_to?(:call)
    raise ArgumentError, "cannot define finalizer for #{obj.class}" if Integer === obj || Symbol === obj || Float === obj || obj.nil? || obj == true || obj == false
    raise FrozenError, "can't modify frozen #{obj.class}: #{obj.inspect}" if obj.frozen?
    unless @finalizers
      @finalizers = {}
      at_exit { ObjectSpace.__send__(:__finalize) }
    end
    (@finalizers[obj.__id__] ||= []) << callable
    [0, callable]
  end

  def self.undefine_finalizer(obj)
    @finalizers&.delete(obj.__id__)
    obj
  end

  def self.__finalize
    until @finalizers.empty?
      id, list = @finalizers.shift
      list.each do |f|
        f.call(id)
      rescue StandardError
        nil
      end
    end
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

  class WeakMap
    include Enumerable
    def initialize
      @h = {}.compare_by_identity
    end

    def []=(k, v)
      @h[k] = v
    end

    def [](k)
      @h[k]
    end

    def key?(k)
      @h.key?(k)
    end
    alias include? key?
    alias member? key?

    def delete(k)
      if @h.key?(k)
        @h.delete(k)
      elsif block_given?
        yield k
      end
    end

    def size
      @h.size
    end
    alias length size

    def keys
      @h.keys
    end

    def values
      @h.values
    end

    def each(&b)
      @h.each(&b)
      self
    end
    alias each_pair each
  end

  # Entries are held strongly (as WeakMap above); keys compare with eql? / hash, not identity.
  class WeakKeyMap
    def initialize
      @h = {}
    end

    def []=(k, v)
      raise ArgumentError, "WeakKeyMap keys must be garbage collectable" if k.is_a?(Integer) || k.is_a?(Symbol) || k.nil? || k == true || k == false || k.is_a?(Float)
      @h.delete(k)
      @h[k] = [k, v]
      v
    end

    def [](k) = @h[k]&.last
    def key?(k) = @h.key?(k)
    def getkey(k) = @h[k]&.first

    def delete(k)
      return @h.delete(k).last if @h.key?(k)
      yield k if block_given?
    end

    def clear = (@h.clear; self)
    def inspect = "#<ObjectSpace::WeakKeyMap:0x#{object_id.to_s(16).rjust(16, "0")} size=#{@h.size}>"
  end
end
