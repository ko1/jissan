# Methods loaded at the first call of any of them (the stubs are in builtins.rs `late_stubs`).
module Enumerable
  def collect_concat(&b) = b ? flat_map(&b) : __enum(:collect_concat, :size)

end

class Array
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
