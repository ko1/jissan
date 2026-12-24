# ObjectSpace::WeakMap only (weakref.rb); entries are held strongly, so nothing is ever recycled. Loaded at the first reference.
module ObjectSpace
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
