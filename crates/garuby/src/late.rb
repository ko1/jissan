# Methods loaded at the first call of any of them (the stubs are in builtins.rs `late_stubs`).
module Enumerable
  # Integers / Rationals exactly, then Kahan-Babuska once a Float is seen (CRuby's enum_sum), `+` for the rest.
  # The Integer + Integer case stays in the loop (fast); everything else goes to __sum_step.
  def sum(init = 0, &b)
    v = init
    f = nil
    c = 0.0
    fast = Integer === v
    blk = block_given?
    if (Range === self || Array === self) && method(:each).owner.equal?(Range === self ? Range : Array)
      # one value per yield: no splat
      skip = 0
      if Array === self
        # native loop while the values are Integers / Floats: the sum, nil, or [state, consumed, the first other value, c, float mode]
        r = __sum_head(init, &b)
        return r unless Array === r || r.nil?
        if r
          v, skip, e, c, fm = r
          if fm
            v, f, c = __sum_step(0, v, c, e)
          else
            v, f, c = __sum_step(v, nil, 0.0, e)
          end
          fast = f.nil? && Integer === v
        end
      end
      each do |e|
        if skip > 0
          skip -= 1
          next
        end
        e = yield(e) if blk
        if fast && Integer === e
          v += e
        elsif f && (x = Float === e ? e : (Integer === e ? e.to_f : nil)) && (t = f + x) - t == 0.0
          # finite + finite in the compensated state
          c += f.abs >= x.abs ? (f - t) + x : (x - t) + f
          f = t
        else
          v, f, c = __sum_step(v, f, c, e)
          fast = f.nil? && Integer === v
        end
        nil # a kept block answers nil (like the C one)
      end
    else
      each do |__pv|
        e = __pv
        e = yield(e) if blk
        if fast && Integer === e
          v += e
        elsif f && (x = Float === e ? e : (Integer === e ? e.to_f : nil)) && (t = f + x) - t == 0.0
          # finite + finite in the compensated state
          c += f.abs >= x.abs ? (f - t) + x : (x - t) + f
          f = t
        else
          v, f, c = __sum_step(v, f, c, e)
          fast = f.nil? && Integer === v
        end
        nil
      end
    end
    f ? f + c : v
  end

  alias __enum_sum sum
  private :__enum_sum

  private def __sum_step(v, f, c, e)
    num = e.is_a?(Integer) || e.is_a?(Rational)
    if f.nil?
      if (v.is_a?(Integer) || v.is_a?(Rational)) && num
        return [v + e, f, c]
      elsif (e.is_a?(Float) && (v.is_a?(Integer) || v.is_a?(Rational) || v.is_a?(Float))) || (v.is_a?(Float) && num)
        f = v.to_f
        c = 0.0
      else
        return [v + e, f, c]
      end
    end
    return [(f + c) + e, nil, c] unless num || e.is_a?(Float)
    x = e.to_f
    if x.nan?
      f = x unless f.nan?
    elsif x.infinite?
      f = (f.infinite? && f != x) ? Float::NAN : x unless f.nan?
    elsif !f.nan? && !f.infinite?
      t = f + x
      c += f.abs >= x.abs ? (f - t) + x : (x - t) + f
      f = t
    end
    [v, f, c]
  end

  # rb_ary_zip's take_items: `max` elements by `each` (nil, not an Array's zip: read as it goes).
  def __zip_list(o, max)
    if o.is_a?(Enumerator)
      return [] if max == 0
      return o.to_enum(:each)
    end
    l = Array.try_convert(o)
    return l if l
    return [] if max == 0
    raise TypeError, "wrong argument type #{o.class} (must respond to :each)" unless o.respond_to?(:each)
    return o.to_enum(:each) unless max
    r = []
    o.each do |*x|
      r << (x.size > 1 ? x : x[0])
      break if r.size == max
    end
    r
  end

  def zip(*others)
    # An Enumerator is read with `next` of a new one (it may not end, as 1.step); nil after its end.
    max = is_a?(Array) ? size : nil
    lists = others.map { |o| __zip_list(o, max) }
    a = []
    i = 0
    each do |__pv|
      row = [__pv]
      lists.each do |l|
        if l.is_a?(Enumerator)
          v = nil
          begin
            v = l.next
          rescue StopIteration
          end
          row << v
        else
          row << l[i]
        end
      end
      block_given? ? yield(row) : a << row
      i += 1
    end
    block_given? ? nil : a
  end

  def collect_concat(&b) = b ? flat_map(&b) : __enum(:collect_concat, :size)

  def cycle(n = nil)
    unless block_given?
      sz = respond_to?(:size) && (n.nil? || n.is_a?(Integer)) ? size : nil
      sz = n.nil? ? (sz == 0 ? 0 : Float::INFINITY) : (n <= 0 ? 0 : sz * n) if sz
      return __enum(:cycle, sz, *(n.nil? ? [] : [n]))
    end
    unless n.nil? || n.is_a?(Integer)
      raise TypeError, "no implicit conversion of #{n.class} into Integer" unless n.respond_to?(:to_int)
      n = n.to_int
    end
    __long(n) if n
    a = is_a?(Array) ? self : to_a
    if n.nil?
      while !a.empty?
        i = 0
        while i < a.size
          yield a[i]
          i += 1
        end
      end
      return nil
    end
    return nil if a.empty?
    while n > 0
      i = 0
      while i < a.size
        yield a[i]
        i += 1
      end
      n -= 1
    end
    nil
  end

end

class Array
  def product(*others)
    lists = [self] + others.map do |o|
      next o if o.is_a?(Array)
      raise TypeError, "no implicit conversion of #{o.nil? ? 'nil' : o.class} into Array" unless o.respond_to?(:to_ary)
      r = o.to_ary
      raise TypeError, "can't convert #{o.class} into Array (#{o.class}#to_ary gives #{r.class})" unless r.is_a?(Array)
      r
    end
    return(block_given? ? self : []) if lists.any?(&:empty?)
    if block_given?
      __product(lists, 0, []) { |c| yield c }
      return self
    end
    total = lists.inject(1.0) { |a, l| a * l.size }
    raise RangeError, "too big to product" if total > 4611686018427387903
    # CRuby fails the allocation of the result (8 bytes an element) here; NoMemoryError is not defined otherwise.
    raise(Object.const_defined?(:NoMemoryError) ? NoMemoryError : (Object.const_set(:NoMemoryError, Class.new(Exception))), "failed to allocate memory") if total > 268435456
    r = []
    __product(lists, 0, []) { |c| r << c }
    r
  end

  def __product(lists, i, cur, &b)
    return b.call(cur.dup) if i == lists.size
    lists[i].each do |x|
      cur.push(x)
      __product(lists, i + 1, cur, &b)
      cur.pop
    end
  end
  private :__product

  def values_at(*idx)
    n = size
    idx.flat_map do |i|
      next [self[i]] unless i.is_a?(Range)
      f = i.begin ? __long(i.begin.to_int) : 0
      l = i.end ? __long(i.end.to_int) : -1
      f += n if f < 0
      raise RangeError, "#{i.inspect} out of range" if f < 0
      l += n if l < 0
      l -= 1 if i.exclude_end? && i.end
      # (as CRuby's rb_range_component_beg_len: past the elements, the end is clamped to what can be filled)
      raise IndexError, "index #{l} too big" if l - f >= 0xffffffff
      (f..l).map { |k| self[k] }
    end
  end
end

module Kernel
  # An Integer that CRuby takes as a C long (NUM2LONG): a Bignum past 64 bits is a RangeError.
  def __long(n)
    raise RangeError, "bignum too big to convert into 'long'" if n.bit_length > 63
    n
  end
  private :__long

  # run_main calls __run_at_exit at the end (last registered first, as CRuby).
  def at_exit(&b)
    raise ArgumentError, "called without a block" unless b
    ($__at_exit ||= []) << b
    b
  end
  def __run_at_exit
    $__at_exit.pop.call until $__at_exit.empty?
  end
end

class Enumerator
  # Enumerable's, but the value is the each's (CRuby's enumerator_with_index).
  def each_with_index
    return __enum(:each_with_index, :size) unless block_given?
    i = -1
    each { |__pv| yield(__pv, i += 1) }
  end

  def with_object(memo, &b)
    return __enum(:with_object, :size, memo) unless b
    each_with_object(memo, &b)
  end

end

class MatchData
  def values_at(*idx) = idx.flat_map { |i| i.is_a?(Range) ? to_a.values_at(i) : [self[i]] }
end

class Integer
  def nonzero? = self == 0 ? nil : self
end

class Float
  def nonzero? = self == 0 ? nil : self
  # Float#round with `half:` or more than 14 digits: CRuby's rb_flo_round_by_rational.
  def __round_kw(nd = 0, half: nil)
    unless nd.is_a?(Integer)
      raise TypeError, "no implicit conversion of #{nd.nil? ? 'nil' : nd.class} into Integer" unless nd.respond_to?(:to_int)
      nd = nd.to_int
    end
    unless half.nil? || half == :up || half == :even || half == :down
      m = half.is_a?(String) ? half : (half.is_a?(Symbol) ? half.to_s : nil)
      m = m.to_sym if m
      raise ArgumentError, "invalid rounding mode: #{half}" unless m == :up || m == :even || m == :down
      half = m
    end
    if nd > 0
      return self if !finite? || self == 0
      return Rational(self).round(nd, half: half).to_f
    end
    raise FloatDomainError, (nan? ? "NaN" : (self > 0 ? "Infinity" : "-Infinity")) unless finite?
    Rational(self).round(nd, half: half)
  end
end

class Numeric
  def nonzero? = zero? ? nil : self
  def to_int = to_i
end

module Process
  class Status
    SIGNALS = {1 => "HUP", 2 => "INT", 3 => "QUIT", 4 => "ILL", 6 => "ABRT", 8 => "FPE", 9 => "KILL", 11 => "SEGV", 13 => "PIPE", 14 => "ALRM", 15 => "TERM", 10 => "USR1", 12 => "USR2"}
    attr_reader :pid
    def initialize(pid, raw) = (@pid = pid; @raw = raw)
    def to_i = @raw
    def exited? = (@raw & 0x7f) == 0
    def signaled? = (@raw & 0x7f) != 0 && (@raw & 0x7f) != 0x7f
    def exitstatus = exited? ? (@raw >> 8) & 0xff : nil
    def termsig = signaled? ? @raw & 0x7f : nil
    def success? = exited? ? exitstatus == 0 : nil
    def coredump? = signaled? && (@raw & 0x80) != 0
    def ==(o) = o.is_a?(Status) ? @raw == o.to_i : @raw == o
    def to_s
      s = "pid #{@pid}"
      if exited?
        s << " exit #{exitstatus}"
      elsif signaled?
        s << " SIG#{SIGNALS[termsig] || termsig} (signal #{termsig})"
        s << " (core dumped)" if coredump?
      end
      s
    end
    def inspect = "#<Process::Status: #{to_s}>"
  end
end

module Kernel
  private def `(cmd)
    r = __xsh(cmd)
    raise Errno.__class_of(r).new(cmd) if r.is_a?(Integer)
    __set_status(Process::Status.new(r[1], r[2]))
    r[0]
  end
end

module Kernel
  # clone(freeze: nil): keeps the frozen state unless freeze: says otherwise.
  def clone(freeze: nil)
    unless freeze.nil? || freeze == true || freeze == false
      raise ArgumentError, "unexpected value for freeze: #{freeze.class}"
    end
    if freeze == false && (Integer === self || Float === self || Symbol === self || nil == self || true == self || false == self || Rational === self || Complex === self)
      raise ArgumentError, "can't unfreeze #{self.class}"
    end
    c = __copy0
    freeze.nil? ? c.__send__(:initialize_clone, self) : c.__send__(:initialize_clone, self, freeze: freeze)
    c.freeze if freeze.nil? ? frozen? : freeze
    c
  end

  private def initialize_clone(orig, freeze: nil)
    initialize_copy(orig)
    self
  end
end

class Proc
  # (CRuby's takes no argument: no `freeze:`)
  def clone = super()
end

class Range
  # Range#step with a block over non-Integer / non-Float begin (CRuby's range_step generic part).
  def __step_generic(st, &blk)
    b = self.begin
    e = self.end
    if (String === b || Symbol === b) && Integer === st
      raise ArgumentError, "step can't be negative" if st < 0
      raise ArgumentError, "step can't be 0" if st == 0
      i = 0
      each do |x|
        blk.call(x) if i % st == 0
        i += 1
      end
      return self
    end
    raise ArgumentError, "step can't be 0" if st == 0
    neg = st < 0
    v = b
    if e.nil?
      loop do
        blk.call(v)
        v += st
      end
    end
    while true
      c = (v <=> e)
      break if c.nil?
      break if neg ? c < 0 : c > 0
      break if exclude_end? && c == 0
      blk.call(v)
      v += st
    end
    self
  end
end
