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
end
