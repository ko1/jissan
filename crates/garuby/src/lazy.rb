# Enumerator::Lazy (minimal), loaded at the first Enumerable#lazy (the stub is in structs.rs).
# Each stage is an Enumerator.new-style generator over its parent's #each; the stages stream one element at a time.
class Enumerator
  class Lazy < Enumerator
    def self.new(obj, size = nil, &blk)
      raise ArgumentError, "tried to call lazy new without a block" unless blk
      l = allocate
      l.__lazy_init(obj, nil, [], size, proc { |y| obj.each { |*v| blk.call(y, *v) } })
      l
    end

    def __lazy_init(src, name, args, size, gen)
      __gen_init([], &gen)
      @lsrc = src
      @lname = name
      @largs = args
      @lsize = size
    end

    def __op(name, args = [], size = nil, &body)
      raise TypeError, "can't copy execution context" if @fiber && !@done
      src = self
      l = Lazy.allocate
      l.__lazy_init(src, name, args, size, proc { |y| body.call(y, src); nil })
      l
    end

    # CRuby aliases the eager Enumerable methods before defining the lazy ones; to_enum(:map) etc. use them.
    SUPER_METHODS = {}
    %i[map collect flat_map collect_concat select find_all filter filter_map reject grep grep_v zip take
       take_while drop drop_while uniq with_index each_with_index].each do |n|
      next unless method_defined?(n)
      s = :"_enumerable_#{n}"
      alias_method s, n
      private s
      SUPER_METHODS[n] = s
    end

    def to_enum(meth = :each, *args, &size)
      raise TypeError, "#{meth.inspect} is not a symbol nor a string" unless meth.is_a?(Symbol) || meth.is_a?(String)
      meth = meth.to_sym
      meth = SUPER_METHODS.fetch(meth, meth)
      src = self
      l = Lazy.allocate
      l.__lazy_init(src, meth, args, size && proc { size.call(*args) }, proc { |y| src.__send__(meth, *args) { |*v| y.yield(*v) } })
      l
    end
    alias enum_for to_enum

    # An Enumerable method without a block (each_slice...) gives a Lazy (CRuby's rb_enumeratorize_with_size).
    def __enum(meth, size, *args)
      to_enum(meth, *args) { size == :size ? self.size : (size.is_a?(Proc) ? size.call(*args) : size) }
    end

    def __pack(v) = v.size <= 1 ? v[0] : v
    # The values of one yield as they came (CRuby's lazyenum_yield_values); none is one nil.
    def __vcall(blk, v) = v.empty? ? blk.call(nil) : blk.call(*v)

    def __need(name, blk)
      raise ArgumentError, "tried to call lazy #{name} without a block" unless blk
    end

    def inspect
      return "#<Enumerator::Lazy: #{@lsrc.inspect}>" unless @lname
      a = @largs.empty? ? "" : "(#{@largs.map(&:inspect).join(', ')})"
      "#<Enumerator::Lazy: #{@lsrc.inspect}:#{@lname}#{a}>"
    end

    def size
      case @lsize
      when :keep then @lsrc.size
      when Proc then @lsize.call
      else @lsize
      end
    end

    def lazy = self
    def chain(*others) = Enumerator::Chain.new(self, *others).lazy
    def +(other) = chain(other)
    def eager = Kernel.instance_method(:to_enum).bind(self).call(:each)
    def force(*a) = to_a(*a)

    def first(*a)
      return super if a.empty?
      n = Integer(a[0])
      raise ArgumentError, "attempt to take negative size" if n < 0
      r = []
      return r if n == 0
      each { |*v| r << __pack(v); break if r.size >= n }
      r
    end

    %i[map collect].each do |n|
      define_method(n) do |&blk|
        __need(n, blk)
        __op(n, [], :keep) { |y, src| src.each { |*v| y << __vcall(blk, v) } }
      end
    end

    %i[select filter find_all].each do |n|
      define_method(n) do |&blk|
        __need(n, blk)
        __op(n) { |y, src| src.each { |*v| x = __pack(v); y << x if blk.call(x) } }
      end
    end

    def reject(&blk)
      __need(:reject, blk)
      __op(:reject) { |y, src| src.each { |*v| x = __pack(v); y << x unless blk.call(x) } }
    end

    def filter_map(&blk)
      __need(:filter_map, blk)
      __op(:filter_map) { |y, src| src.each { |*v| r = __vcall(blk, v); y << r if r } }
    end

    %i[flat_map collect_concat].each do |n|
      define_method(n) do |&blk|
        __need(n, blk)
        __op(n) do |y, src|
          src.each do |*v|
            r = __vcall(blk, v)
            if r.is_a?(Array) || (r.respond_to?(:force) && r.respond_to?(:each))
              r.each { |e| y << e }
            elsif (t = __conv(r, 5))
              t.each { |e| y << e }
            else
              y << r
            end
          end
        end
      end
    end

    def take_while(&blk)
      __need(:take_while, blk)
      __op(:take_while) { |y, src| src.each { |*v| break unless __vcall(blk, v); y << __pack(v) } }
    end

    def drop_while(&blk)
      __need(:drop_while, blk)
      __op(:drop_while) do |y, src|
        dropping = true
        src.each do |*v|
          dropping = false if dropping && !__vcall(blk, v)
          y << __pack(v) unless dropping
        end
      end
    end

    def take(n)
      n = Integer(n)
      raise ArgumentError, "attempt to take negative size" if n < 0
      __op(:take, [n], proc { (s = size) && [s, n].min }) do |y, src|
        next if n == 0
        c = 0
        src.each { |*v| y << __pack(v); c += 1; break if c >= n }
      end
    end

    def drop(n)
      n = Integer(n)
      raise ArgumentError, "attempt to drop negative size" if n < 0
      __op(:drop, [n]) do |y, src|
        c = 0
        src.each { |*v| c < n ? c += 1 : y << __pack(v) }
      end
    end

    def compact
      __op(:compact) { |y, src| src.each { |*v| x = __pack(v); y << x unless x.nil? } }
    end

    def uniq(&blk)
      __op(:uniq) do |y, src|
        seen = {}
        src.each do |*v|
          x = __pack(v)
          k = blk ? blk.call(x) : x
          next if seen.key?(k)
          seen[k] = true
          y << x
        end
      end
    end

    def grep(pat, &blk)
      __op(:grep, [pat]) { |y, src| src.each { |*v| x = __pack(v); y << (blk ? blk.call(x) : x) if pat === x } }
    end

    def grep_v(pat, &blk)
      __op(:grep_v, [pat]) { |y, src| src.each { |*v| x = __pack(v); y << (blk ? blk.call(x) : x) unless pat === x } }
    end

    def zip(*others, &blk)
      return super if blk
      __op(:zip, others, :keep) do |y, src|
        srcs = others.map { |o| o.is_a?(Array) ? o : o.each_entry }
        i = 0
        src.each do |*v|
          row = [__pack(v)]
          srcs.each do |s|
            if s.is_a?(Array)
              row << s[i]
            else
              row << (begin; s.next; rescue StopIteration; nil; end)
            end
          end
          i += 1
          y << row
        end
      end
    end

    %i[with_index each_with_index].each do |n|
      define_method(n) do |off = 0, &blk|
        # each_with_index with a block is Enumerator's (eager); only with_index is lazy then.
        return super(&blk) if blk && n == :each_with_index
        off = off.nil? ? 0 : Integer(off)
        __op(n, [off], :keep) do |y, src|
          i = off
          src.each do |*v|
            x = __pack(v)
            if blk
              blk.call(x, i)
              y << x
            else
              y.yield(x, i)
            end
            i += 1
          end
        end
      end
    end
  end
end

module Enumerable
  def lazy
    src = self
    sz = proc { src.respond_to?(:size) ? src.size : nil }
    l = Enumerator::Lazy.allocate
    l.__lazy_init(src, nil, [], sz, proc { |y| src.each { |*v| y.yield(*v) } })
    l
  end
end
