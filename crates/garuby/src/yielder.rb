# Enumerator.new { |y| } and Enumerator::Yielder, loaded at the first use (the stubs are in structs.rs).
class Enumerator
  # The stub only loaded this file.
  def __gen_init(a, &gen)
    raise ArgumentError, "wrong number of arguments (given #{a.size}, expected 0..1)" if a.size > 1
    @gen = gen
    @recv = self
    @meth = :__gen
    @args = []
    @size = a[0]
  end

  def __gen(&b) = @gen.call(Yielder.new(&b))

  alias __inspect inspect
  def inspect
    return __inspect unless @gen
    "#<Enumerator: #<Enumerator::#{@__producer ? "Producer" : "Generator"}:0x#{'%016x' % (object_id * 8)}>:each>"
  end

  class Yielder
    class << self
      remove_method :new
    end

    def initialize(&blk)
      raise LocalJumpError, "no block given" unless blk
      @blk = blk
    end

    def inspect = "#<Enumerator::Yielder:0x#{'%016x' % (object_id * 8)}>"

    def <<(v)
      @blk.call(v)
      self
    end

    def yield(*a) = @blk.call(*a)

    def to_proc
      y = self
      proc { |*a| y.yield(*a) }
    end
  end
end
