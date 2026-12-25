# Ractor with the main Ractor only (garuby has one thread of execution): the sharing rules (`shareable?`,
# `make_shareable`), the Ractor-local storage and the identity of the main Ractor.  There is no `Ractor.new` (it raises
# NotImplementedError) and no message passing.  Loaded at the first reference to `Ractor`.
class Ractor
  class Error < RuntimeError; end
  class RemoteError < Error
    attr_reader :ractor
  end
  class ClosedError < StopIteration; end
  class MovedError < Error; end
  class IsolationError < Error; end
  class UnsafeError < Error; end

  class MovedObject < BasicObject; end

  @main = allocate
  @storage = {}

  class << self
    def current = @main
    def main = @main
    def main? = true
    def count = 1

    def new(*, name: nil, &block)
      raise ArgumentError, "must be called with a block" unless block
      raise NotImplementedError, "Ractor.new is not implemented"
    end

    def [](key) = @storage[key.to_sym]

    def []=(key, value)
      @storage[key.to_sym] = value
    end

    def store_if_absent(key)
      key = key.to_sym
      return @storage[key] if @storage.key?(key)
      # (as CRuby: one Thread at a time, so that the block runs once)
      (@lock ||= Thread::Mutex.new).synchronize { @storage.key?(key) ? @storage[key] : (@storage[key] = yield(key)) }
    end

    def shareable?(obj) = __shareable?(obj, {}.compare_by_identity)

    def make_shareable(obj, copy: false)
      raise NotImplementedError, "Ractor.make_shareable(copy: true) is not implemented (no Marshal)" if copy
      __make_shareable(obj, {}.compare_by_identity)
      obj
    end

    def __shareable?(obj, seen)
      case obj
      when nil, true, false, Integer, Float, Symbol, Module, Ractor then return true
      end
      return true if seen[obj]
      return false unless obj.frozen?
      seen[obj] = true
      __children(obj).all? { |c| __shareable?(c, seen) }
    end

    def __make_shareable(obj, seen)
      case obj
      when nil, true, false, Integer, Float, Symbol, Module, Ractor then return
      end
      return if seen[obj]
      seen[obj] = true
      if Proc === obj
        raise IsolationError, "Proc's self is not shareable: #{obj.inspect}" unless shareable?(obj.binding.receiver)
      end
      __children(obj).each { |c| __make_shareable(c, seen) }
      obj.freeze
    end

    # what a frozen object holds
    def __children(obj)
      c = obj.instance_variables.map { |n| obj.instance_variable_get(n) }
      case obj
      when Array then c.concat(obj)
      when Hash then obj.each { |k, v| c << k << v }; c << obj.default
      when Struct then c.concat(obj.to_a)
      when Range then c << obj.begin << obj.end
      end
      c
    end
    private :__shareable?, :__make_shareable, :__children
  end

  def [](key) = Ractor[key]

  def []=(key, value)
    Ractor[key] = value
  end

  def name = nil
  def alive? = true
  def to_s = "#<Ractor:#1 running>"
  alias inspect to_s
end
