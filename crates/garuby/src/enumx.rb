# Enumerator::Chain, Enumerator::ArithmeticSequence, next_values / peek_values and Numeric#step (loaded at the first call of any;
# the stubs are in structs.rs, natives `__fstep_size` come with the load).
class Enumerator
  def next
    v = peek
    @peeked = false
    v
  end

  # The fiber yields the Array of one yield's arguments (next_values, enumx.rb); the block
  # returns the `feed` value (enumx.rb), and the each's return value is StopIteration#result.
  def peek
    raise FrozenError, "can't modify frozen #{self.class}: #{inspect}" if frozen?
    unless @peeked
      unless @done
        @fiber ||= Fiber.new do
          @result = @recv.__send__(@meth, *@args) do |*xs|
            Fiber.yield(xs)
            f = @feed
            @feed = nil
            f && f[0]
          end
          @done = true
          nil
        end
        begin
          v = @fiber.resume
        rescue Exception
          @fiber = nil unless @fiber.alive? # CRuby starts over after an exception out of the each (not one of `resume`: another Thread's)
          raise
        end
      end
      if @done
        x = StopIteration.new("iteration reached an end")
        x.instance_variable_set(:@result, @result)
        raise x
      end
      @buffer = v
      @peeked = true
    end
    @buffer.size <= 1 ? @buffer[0] : @buffer
  end

  # (A fiber left suspended is not collected: docs/frames.md 8.7.)
  def rewind
    raise FrozenError, "can't modify frozen #{self.class}: #{inspect}" if frozen?
    @fiber = nil
    @done = false
    @feed = @result = nil
    @peeked = false
    self
  end

  def peek_values
    peek
    @buffer.dup
  end

  def next_values
    v = peek_values
    @peeked = false
    v
  end

  def +(other) = Chain.new(self, other)

  # The value the next `yield` of the each returns (the block's value: `map`, `select`...).
  def feed(v)
    raise FrozenError, "can't modify frozen #{self.class}: #{inspect}" if frozen?
    raise TypeError, "feed value already set" if @feed
    @feed = [v]
    nil
  end

  def initialize_copy(_)
    raise TypeError, "can't copy execution context" if @fiber && !@done
    super
    @fiber = @done = @peeked = @buffer = @feed = @result = nil
  end
  private :initialize_copy

  # Enumerator.produce([initial]) { |prev| next }: infinite, ends when the block raises StopIteration.
  def self.produce(*args, &blk)
    raise ArgumentError, "no block given" unless blk
    raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0..1)" if args.size > 1
    e = Enumerator.new(Float::INFINITY) do |y|
      v = args.empty? ? blk.call : args[0]
      loop do
        y << v
        v = blk.call(v)
      end
    end
    e.instance_variable_set(:@__producer, true)
    e
  end

  # each(*args): the same call with the arguments added.
  def __each_args(*args, &blk)
    e = Enumerator.new(@recv, @meth, @args + args, @size)
    blk ? e.each(&blk) : e
  end
  private :__each_args

  class Chain < Enumerator
    def initialize(*enums)
      @enums = enums
      @recv = self
      @meth = :each
      @args = []
      @size = nil
    end

    def each(*args, &blk)
      return to_enum(:each, *args) { size } unless blk
      @enums.each { |e| e.each(*args, &blk) }
      self
    end

    def size
      total = 0
      @enums.each do |e|
        return nil unless e.respond_to?(:size)
        s = e.size
        return s if s.nil? || (s.is_a?(Float) && s.infinite?)
        total += s
      end
      total
    end

    undef_method :next, :peek, :next_values, :peek_values, :feed
    # Not an enumerator inside (CRuby's enumerator_ptr): with a block these raise; without, they are of `to_enum(:each)` (Product too, ext.rb).
    # (one by one, as in ext.rb)
    def each_with_index(*a, &b) = b ? raise(TypeError, "wrong argument type chain (expected enumerator)") : to_enum(:each).each_with_index(*a)
    def each_with_object(*a, &b) = b ? raise(TypeError, "wrong argument type chain (expected enumerator)") : to_enum(:each).each_with_object(*a)
    def with_index(*a, &b) = b ? raise(TypeError, "wrong argument type chain (expected enumerator)") : to_enum(:each).with_index(*a)
    def with_object(*a, &b) = b ? raise(TypeError, "wrong argument type chain (expected enumerator)") : to_enum(:each).with_object(*a)

    def rewind
      @enums.reverse_each { |e| e.rewind if e.respond_to?(:rewind) }
      super
    end

    def inspect = "#<Enumerator::Chain: #{@enums.inspect}>"
    alias to_s inspect

    def +(other) = Chain.new(self, other)
  end

  class ArithmeticSequence < Enumerator
    class << self
      undef_method :new
    end

    def dup = raise(TypeError, "allocator undefined for Enumerator::ArithmeticSequence")
    def clone(freeze: nil) = dup
    # Kernel#clone (late.rb) copies with this: reached by `Kernel.instance_method(:clone).bind_call(aseq)` too.
    private def __copy0 = dup

    def __init(recv, meth, args, kw, b, e, st, excl)
      @aseq_recv = recv
      @aseq_meth = meth
      @aseq_args = args
      @aseq_kw = kw
      @begin = b
      @end = e
      @step = st
      @excl = excl
      @recv = self
      @meth = :each
      @args = []
      @size = nil
      self
    end

    attr_reader :begin, :end, :step
    def exclude_end? = @excl

    def __float? = @begin.is_a?(Float) || @end.is_a?(Float) || @step.is_a?(Float)

    def each
      return self unless block_given?
      b, e, st = @begin, @end, @step
      if __float?
        bf = b.to_f
        uf = st.to_f
        ef = e.nil? ? (uf < 0 ? -Float::INFINITY : Float::INFINITY) : e.to_f
        n = __fstep_size(bf, ef, uf, @excl)
        k = 0
        # an infinite unit: i * unit + beg is NaN, so only beg is yielded
        if uf.infinite?
          yield bf if n > 0
          return self
        end
        while k < n
          d = k * uf + bf
          d = ef if uf >= 0 ? ef < d : d < ef
          yield d
          k += 1
        end
      elsif e.nil?
        i = b
        while true
          yield i
          i += st
        end
      elsif st > 0
        i = b
        while @excl ? i < e : i <= e
          yield i
          i += st
        end
      else
        i = b
        while @excl ? i > e : i >= e
          yield i
          i += st
        end
      end
      self
    end

    def size
      b, e, st = @begin, @end, @step
      if __float?
        return Float::INFINITY if e.nil?
        return __fstep_size(b.to_f, e.to_f, st.to_f, @excl)
      end
      return Float::INFINITY if e.nil?
      n = (e - b).div(st)
      return 0 if n < 0
      n -= 1 if @excl && b + n * st == e
      n + 1
    end

    def last(*a)
      raise RangeError, "cannot get the last element of endless arithmetic sequence" if @end.nil?
      n = size
      if a.empty?
        return nil if n == 0
        return __nth(n - 1)
      end
      raise ArgumentError, "wrong number of arguments (given #{a.size}, expected 0..1)" if a.size > 1
      k = a[0]
      raise TypeError, "no implicit conversion of #{k.nil? ? 'nil' : k.class} into Integer" unless k.is_a?(Integer)
      raise ArgumentError, "negative array size" if k < 0
      k = n if k > n
      # (garuby's cap for an Array, as Array.new; CRuby fails to allocate)
      raise ArgumentError, "array size too big" if k >= 0x100000000
      (n - k...n).map { |i| __nth(i) }
    end

    def __nth(i)
      if __float?
        d = i * @step.to_f + @begin.to_f
        ef = @end.to_f
        d = ef if @step.to_f >= 0 ? ef < d : d < ef
        d
      else
        @begin + i * @step
      end
    end

    def ==(other)
      other.is_a?(ArithmeticSequence) && @begin == other.begin && @end == other.end && @step == other.step && @excl == other.exclude_end?
    end
    alias === ==
    alias eql? ==

    def hash = [@excl, @begin, @end, @step].hash

    def inspect
      r = @aseq_recv.is_a?(Range) ? "(#{@aseq_recv.inspect})" : @aseq_recv.inspect
      parts = @aseq_args.map(&:inspect)
      @aseq_kw.each { |k, v| parts << "#{k}: #{v.inspect}" }
      s = parts.empty? ? "" : "(#{parts.join(', ')})"
      "(#{r}.#{@aseq_meth}#{s})"
    end
  end
end

module Enumerable
  def chain(*others) = Enumerator::Chain.new(self, *others)
end

module Kernel
  private

  # What a Range / Numeric `step` without a block returns: an ArithmeticSequence when the bounds are numbers, else an Enumerator.
  def __aseq(meth, *args, **kw)
    if is_a?(Range)
      b = self.begin
      e = self.end
      st = args[0]
      if (b.nil? || b.is_a?(Numeric)) && (e.nil? || e.is_a?(Numeric)) && st.is_a?(Numeric)
        raise ArgumentError, "step can't be 0" if st == 0
        return Enumerator::ArithmeticSequence.allocate.__init(self, meth, args, kw, b, e, st, exclude_end?)
      end
    else
      limit, st = __nstep_parse(args, kw)
      st = 1 if st.nil?
      if (limit.nil? || limit.is_a?(Numeric)) && st.is_a?(Numeric)
        return Enumerator::ArithmeticSequence.allocate.__init(self, meth, args, kw, self, limit, st, false)
      end
      unless kw.empty?
        # by: / to: are not carried by an Enumerator (no keyword flag): the same call with positional arguments
        raise TypeError, "0 can't be coerced into #{st.class}" if kw.key?(:by) && !st.is_a?(Numeric)
        return __enum(meth, nil, limit, st)
      end
    end
    __enum(meth, nil, *args)
  end
end

class Numeric
  def __nstep_parse(args, kw)
    raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0..2)" if args.size > 2
    bad = kw.keys - [:by, :to]
    raise ArgumentError, "unknown keyword#{bad.size > 1 ? 's' : ''}: #{bad.map(&:inspect).join(', ')}" unless bad.empty?
    if kw.key?(:to)
      raise ArgumentError, "to is given twice" if args.size >= 1
      limit = kw[:to]
    else
      limit = args[0]
    end
    if kw.key?(:by)
      raise ArgumentError, "step is given twice" if args.size >= 2
      st = kw[:by]
    elsif args.size >= 2
      st = args[1]
    else
      st = 1
    end
    raise ArgumentError, "step can't be 0" if st == 0
    [limit, st]
  end
  private :__nstep_parse

  def __nstep(*args, **kw, &blk)
    limit, st = __nstep_parse(args, kw)
    return __aseq(:step, *args, **kw) unless blk
    raise TypeError, "step must be numeric" if st.nil?
    if is_a?(Integer) && st.is_a?(Integer) && limit.is_a?(Float) && limit.infinite?
      return self unless (limit > 0) == (st > 0)
      limit = nil
    end
    if is_a?(Float) || limit.is_a?(Float) || st.is_a?(Float)
      uf = st.to_f
      ef = limit.nil? ? (uf < 0 ? -Float::INFINITY : Float::INFINITY) : limit.to_f
      bf = to_f
      st > 0 unless st.is_a?(Numeric)
      n = __fstep_size(bf, ef, uf, false)
      k = 0
      if uf.infinite?
        yield bf if n > 0
        return self
      end
      while k < n
        d = k * uf + bf
        d = ef if uf >= 0 ? ef < d : d < ef
        yield d
        k += 1
      end
    else
      i = self
      if limit.nil?
        while true
          yield i
          i += st
        end
      elsif st > 0
        while i <= limit
          yield i
          i += st
        end
      else
        while i >= limit
          yield i
          i += st
        end
      end
    end
    self
  end
  private :__nstep

  def step(*args, **kw, &blk) = __nstep(*args, **kw, &blk)
end
