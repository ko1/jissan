# Methods loaded at the first call of any of them (the stubs are in builtins.rs `late_stubs`).
module Enumerable
  def collect_concat(&b) = b ? flat_map(&b) : __enum(:collect_concat, :size)

  def cycle(n = nil)
    return __enum(:cycle, nil, n) unless block_given?
    a = to_a
    if n.nil?
      return nil if a.empty?
      while true
        a.each { |x| yield x }
      end
    end
    n.times { a.each { |x| yield x } }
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
    raise RangeError, "too big to product" if lists.inject(1.0) { |a, l| a * l.size } > 4611686018427387903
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
      f = i.begin ? i.begin.to_int : 0
      l = i.end ? i.end.to_int : -1
      f += n if f < 0
      raise RangeError, "#{i.inspect} out of range" if f < 0
      l += n if l < 0
      l -= 1 if i.exclude_end? && i.end
      (f..l).map { |k| self[k] }
    end
  end
end

module Kernel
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
