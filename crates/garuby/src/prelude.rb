# The part of the core library that is written in Ruby.  It is compiled with every script and
# runs before it.  Methods here call only methods that exist in Rust or are defined here.

module Comparable
  def ==(other)
    return true if equal?(other)
    c = (self <=> other)
    c == 0
  end

  def <(other)
    __compare(other) < 0
  end

  def <=(other)
    __compare(other) <= 0
  end

  def >(other)
    __compare(other) > 0
  end

  def >=(other)
    __compare(other) >= 0
  end

  def between?(min, max)
    self >= min && self <= max
  end

  def clamp(min, max)
    return min if self < min
    return max if self > max
    self
  end

  def __compare(other)
    c = (self <=> other)
    raise ArgumentError, "comparison of #{self.class} with #{other.inspect} failed" if c.nil?
    c
  end
end

module Enumerable
  def to_a
    a = []
    each { |x| a << x }
    a
  end

  def entries
    to_a
  end

  def map
    return __enum(:map, :size) unless block_given?
    a = []
    each { |x| a << yield(x) }
    a
  end

  def collect
    return __enum(:collect, :size) unless block_given?
    a = []
    each { |x| a << yield(x) }
    a
  end

  def flat_map
    return __enum(:flat_map, :size) unless block_given?
    a = []
    each do |x|
      r = yield(x)
      if r.is_a?(Array)
        a.concat(r)
      else
        a << r
      end
    end
    a
  end

  def select
    return __enum(:select, :size) unless block_given?
    a = []
    each { |x| a << x if yield(x) }
    a
  end

  def filter
    return __enum(:filter, :size) unless block_given?
    a = []
    each { |x| a << x if yield(x) }
    a
  end

  def reject
    return __enum(:reject, :size) unless block_given?
    a = []
    each { |x| a << x unless yield(x) }
    a
  end

  def partition
    return __enum(:partition, :size) unless block_given?
    t = []
    f = []
    each { |x| yield(x) ? t << x : f << x }
    [t, f]
  end

  def filter_map
    return __enum(:filter_map, :size) unless block_given?
    a = []
    each do |x|
      r = yield(x)
      a << r if r
    end
    a
  end

  def inject(*args)
    if args.size == 2
      acc = args[0]
      op = args[1]
      each { |x| acc = acc.send(op, x) }
      return acc
    end
    if args.size == 1 && !block_given?
      op = args[0]
      first = true
      acc = nil
      each do |x|
        if first
          acc = x
          first = false
        else
          acc = acc.send(op, x)
        end
      end
      return acc
    end
    first = args.empty?
    acc = args[0]
    each do |x|
      if first
        acc = x
        first = false
      else
        acc = yield(acc, x)
      end
    end
    acc
  end

  def reduce(*args)
    if block_given?
      inject(*args) { |acc, x| yield(acc, x) }
    else
      inject(*args)
    end
  end

  def sum(init = 0)
    acc = init
    if block_given?
      each { |x| acc += yield(x) }
    else
      each { |x| acc += x }
    end
    acc
  end

  def count(*args)
    n = 0
    if args.size == 1
      v = args[0]
      each { |x| n += 1 if x == v }
    elsif block_given?
      each { |x| n += 1 if yield(x) }
    else
      each { |x| n += 1 }
    end
    n
  end

  def each_with_index
    return __enum(:each_with_index, :size) unless block_given?
    i = 0
    each do |x|
      yield x, i
      i += 1
    end
    self
  end

  def each_with_object(memo)
    return __enum(:each_with_object, :size, memo) unless block_given?
    each { |x| yield x, memo }
    memo
  end

  def find
    return __enum(:find, nil) unless block_given?
    each { |x| return x if yield(x) }
    nil
  end

  def detect
    return __enum(:detect, nil) unless block_given?
    each { |x| return x if yield(x) }
    nil
  end

  def find_index(*args)
    i = 0
    if args.size == 1
      each do |x|
        return i if x == args[0]
        i += 1
      end
    else
      each do |x|
        return i if yield(x)
        i += 1
      end
    end
    nil
  end

  def any?(*args)
    if args.size == 1
      each { |x| return true if args[0] === x }
    elsif block_given?
      each { |x| return true if yield(x) }
    else
      each { |x| return true if x }
    end
    false
  end

  def all?(*args)
    if args.size == 1
      each { |x| return false unless args[0] === x }
    elsif block_given?
      each { |x| return false unless yield(x) }
    else
      each { |x| return false unless x }
    end
    true
  end

  def none?(*args)
    if args.size == 1
      each { |x| return false if args[0] === x }
    elsif block_given?
      each { |x| return false if yield(x) }
    else
      each { |x| return false if x }
    end
    true
  end

  def include?(v)
    each { |x| return true if x == v }
    false
  end

  def member?(v)
    include?(v)
  end

  def first(*args)
    if args.empty?
      each { |x| return x }
      return nil
    end
    take(args[0])
  end

  def take(n)
    a = []
    return a if n <= 0
    each do |x|
      a << x
      return a if a.size == n
    end
    a
  end

  def take_while
    a = []
    each do |x|
      return a unless yield(x)
      a << x
    end
    a
  end

  def drop(n)
    a = []
    i = 0
    each do |x|
      a << x if i >= n
      i += 1
    end
    a
  end

  def drop_while
    a = []
    dropping = true
    each do |x|
      dropping = false if dropping && !yield(x)
      a << x unless dropping
    end
    a
  end

  def min
    m = nil
    first = true
    each do |x|
      if first
        m = x
        first = false
      elsif block_given? ? yield(x, m) < 0 : (x <=> m) < 0
        m = x
      end
    end
    m
  end

  def max
    m = nil
    first = true
    each do |x|
      if first
        m = x
        first = false
      elsif block_given? ? yield(x, m) > 0 : (x <=> m) > 0
        m = x
      end
    end
    m
  end

  def min_by
    return __enum(:min_by, :size) unless block_given?
    m = nil
    mk = nil
    first = true
    each do |x|
      k = yield(x)
      if first || (k <=> mk) < 0
        m = x
        mk = k
        first = false
      end
    end
    m
  end

  def max_by
    return __enum(:max_by, :size) unless block_given?
    m = nil
    mk = nil
    first = true
    each do |x|
      k = yield(x)
      if first || (k <=> mk) > 0
        m = x
        mk = k
        first = false
      end
    end
    m
  end

  def minmax
    [min, max]
  end

  def sort
    if block_given?
      to_a.sort { |a, b| yield(a, b) }
    else
      to_a.sort
    end
  end

  def sort_by
    return __enum(:sort_by, :size) unless block_given?
    map { |x| [yield(x), x] }.sort { |a, b| a[0] <=> b[0] }.map { |pair| pair[1] }
  end

  def uniq
    to_a.uniq
  end

  def reverse_each
    return __enum(:reverse_each, :size) unless block_given?
    to_a.reverse.each { |x| yield x }
    self
  end

  def each_slice(n)
    return __enum(:each_slice, ->(k) { __slices(k) }, n) unless block_given?
    slice = []
    each do |x|
      slice << x
      if slice.size == n
        yield slice
        slice = []
      end
    end
    yield slice unless slice.empty?
    self
  end

  def each_cons(n)
    return __enum(:each_cons, ->(k) { __conses(k) }, n) unless block_given?
    window = []
    each do |x|
      window << x
      window.shift if window.size > n
      yield window.dup if window.size == n
    end
    self
  end

  def zip(*others)
    # An Enumerator is read with `next` of a new one (it may not end, as 1.step); nil after its end.
    lists = others.map { |o| o.is_a?(Enumerator) ? o.to_enum(:each) : o.to_a }
    a = []
    i = 0
    each do |x|
      row = [x]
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
      a << row
      i += 1
    end
    a
  end

  def cycle(n)
    n.times { each { |x| yield x } }
    nil
  end

  def group_by
    return __enum(:group_by, :size) unless block_given?
    h = {}
    each do |x|
      k = yield(x)
      if h.key?(k)
        h[k] << x
      else
        h[k] = [x]
      end
    end
    h
  end

  def tally
    h = {}
    each { |x| h[x] = h.fetch(x, 0) + 1 }
    h
  end

  def to_h
    h = {}
    if block_given?
      each do |x|
        pair = yield(x)
        h[pair[0]] = pair[1]
      end
    else
      each { |pair| h[pair[0]] = pair[1] }
    end
    h
  end

  def each_entry
    return __enum(:each_entry, :size) unless block_given?
    each { |x| yield x }
    self
  end

  # The sizes of the Enumerators of each_slice(n) and each_cons(n) (nil without a size).
  def __slices(n)
    respond_to?(:size) ? (size + n - 1) / n : nil
  end

  def __conses(n)
    return nil unless respond_to?(:size)
    s = size - n + 1
    s < 0 ? 0 : s
  end
end

class Hash
  include Enumerable

  def update(*others)
    others.each do |other|
      other.each do |k, v|
        if block_given? && key?(k)
          self[k] = yield(k, self[k], v)
        else
          self[k] = v
        end
      end
    end
    self
  end

  def merge!(*others)
    if block_given?
      update(*others) { |k, a, b| yield(k, a, b) }
    else
      update(*others)
    end
  end

  def merge(*others)
    if block_given?
      dup.update(*others) { |k, a, b| yield(k, a, b) }
    else
      dup.update(*others)
    end
  end

  def select
    return __enum(:select, :size) unless block_given?
    h = {}
    each { |k, v| h[k] = v if yield(k, v) }
    h
  end

  def filter
    return __enum(:filter, :size) unless block_given?
    h = {}
    each { |k, v| h[k] = v if yield(k, v) }
    h
  end

  def reject
    return __enum(:reject, :size) unless block_given?
    h = {}
    each { |k, v| h[k] = v unless yield(k, v) }
    h
  end

  def delete_if
    return __enum(:delete_if, :size) unless block_given?
    keys.each { |k| delete(k) if yield(k, self[k]) }
    self
  end

  def keep_if
    return __enum(:keep_if, :size) unless block_given?
    keys.each { |k| delete(k) unless yield(k, self[k]) }
    self
  end

  def transform_values
    return __enum(:transform_values, :size) unless block_given?
    h = {}
    each { |k, v| h[k] = yield(v) }
    h
  end

  def transform_keys
    return __enum(:transform_keys, :size) unless block_given?
    h = {}
    each { |k, v| h[yield(k)] = v }
    h
  end

  def filter_map
    return __enum(:filter_map, :size) unless block_given?
    a = []
    each do |k, v|
      r = yield(k, v)
      a << r if r
    end
    a
  end

  def key(value)
    each { |k, v| return k if v == value }
    nil
  end

  def invert
    h = {}
    each { |k, v| h[v] = k }
    h
  end

  def values_at(*keys)
    keys.map { |k| self[k] }
  end

  def fetch_values(*keys)
    keys.map { |k| fetch(k) }
  end

  def dig(key, *rest)
    v = self[key]
    return v if rest.empty? || v.nil?
    v.dig(*rest)
  end

  def compact
    reject { |k, v| v.nil? }
  end

  def any?
    if block_given?
      each { |k, v| return true if yield(k, v) }
      false
    else
      !empty?
    end
  end

  def count
    return size unless block_given?
    n = 0
    each { |k, v| n += 1 if yield(k, v) }
    n
  end

  def sum(init = 0)
    acc = init
    each { |k, v| acc += yield(k, v) }
    acc
  end

  def sort_by
    return __enum(:sort_by, :size) unless block_given?
    to_a.sort_by { |pair| yield(pair[0], pair[1]) }
  end

  def min_by
    return __enum(:min_by, :size) unless block_given?
    to_a.min_by { |pair| yield(pair[0], pair[1]) }
  end

  def max_by
    return __enum(:max_by, :size) unless block_given?
    to_a.max_by { |pair| yield(pair[0], pair[1]) }
  end

  def find
    return __enum(:find, nil) unless block_given?
    each { |k, v| return [k, v] if yield(k, v) }
    nil
  end

  def each_with_index
    return __enum(:each_with_index, :size) unless block_given?
    i = 0
    each do |k, v|
      yield [k, v], i
      i += 1
    end
    self
  end
end

class Array
  def dig(i, *rest)
    v = self[i]
    return v if rest.empty? || v.nil?
    v.dig(*rest)
  end
end

class Array
  include Enumerable
end

class Range
  include Enumerable
end

class String
  include Comparable
end

# What a hash pattern of `=>` (or of a `case/in` with one clause) raises for a missing key.
class NoMatchingPatternKeyError
  # (`key:` and `matchee:` not given are not nil: #key and #matchee raise)
  def initialize(message = nil, matchee: (no_matchee = true), key: (no_key = true))
    super(message)
    @matchee = matchee unless no_matchee
    @key = key unless no_key
  end

  def matchee
    raise ArgumentError, "no matchee is available" unless defined?(@matchee)
    @matchee
  end

  def key
    raise ArgumentError, "no key is available" unless defined?(@key)
    @key
  end
end

class SystemCallError < StandardError
end

module Errno
  class ENOENT < SystemCallError
    Errno = 2

    # As CRuby: ENOENT.new("path", "rb_sysopen") is "No such file or directory @ rb_sysopen - path".
    def initialize(message = nil, func = nil)
      m = "No such file or directory"
      m += " @ #{func}" if func
      m += " - #{message}" if message
      super(m)
    end
  end
end

class IO
end

# Only basename, extname and binread (user, 2026-11-27: no other File or IO methods).
class File < IO
  SEPARATOR = Separator = "/"
  ALT_SEPARATOR = nil
  PATH_SEPARATOR = ":"

  def self.basename(path, suffix = nil)
    __file_basename(path, suffix)
  end

  def self.extname(path)
    __file_extname(path)
  end

  def self.binread(path)
    r = __file_binread(path)
    return r if r.is_a?(String)
    raise Errno::ENOENT.new(path, "rb_sysopen") if r[0] == 2
    raise SystemCallError, "#{r[1]} @ rb_sysopen - #{path}"
  end
end

# Only CLOCK_MONOTONIC in Float seconds (user, 2026-11-27); its zero is the boot of garuby.
module Process
  CLOCK_MONOTONIC = 1

  def self.clock_gettime(id, unit = :float_second)
    unless id == CLOCK_MONOTONIC && unit == :float_second
      raise NotImplementedError, "Process.clock_gettime(#{id.inspect}, #{unit.inspect}) is not implemented"
    end
    __clock_monotonic
  end
end

module Kernel
  def to_enum(meth = :each, *args, &size)
    Enumerator.new(self, meth, args, size)
  end

  def enum_for(meth = :each, *args, &size)
    Enumerator.new(self, meth, args, size)
  end

  # What an iterator called without a block returns (builtins.rs `enumerator`): `size` is an
  # Integer, nil, a Proc of the arguments, or :size (the receiver's size when asked).
  def __enum(meth, size, *args)
    Enumerator.new(self, meth, args, size)
  end
end

# An external iterator over `recv.meth(*args)`.  Only the form `to_enum` makes (not
# `Enumerator.new { |y| ... }`); `next` / `peek` run `each` in a Fiber.
class Enumerator
  include Enumerable

  def initialize(*a, &gen)
    raise NotImplementedError, "Enumerator.new with a block (Enumerator::Yielder) is not implemented" if gen
    raise ArgumentError, "wrong number of arguments (given #{a.size}, expected 0)" unless a.size == 4
    @recv, @meth, @args, @size = a
  end

  # Several values yielded at once are one Array to the block (as CRuby's Enumerable sees
  # them; a block of several parameters takes it apart).
  def each
    return self unless block_given?
    @recv.__send__(@meth, *@args) { |*xs| yield(xs.size <= 1 ? xs[0] : xs) }
  end

  def size
    s = @size
    return(@recv.respond_to?(:size) ? @recv.size : nil) if s == :size
    s.is_a?(Proc) ? s.call(*@args) : s
  end

  def with_index(offset = 0)
    return __enum(:with_index, :size, offset) unless block_given?
    i = offset - 1
    each do |*xs|
      i += 1
      yield(xs.size <= 1 ? xs[0] : xs, i)
    end
  end

  def next
    v = peek
    @peeked = false
    v
  end

  def peek
    return @buffer if @peeked
    raise StopIteration, "iteration reached an end" if @done
    @fiber ||= Fiber.new do
      each { |*xs| Fiber.yield(xs.size <= 1 ? xs[0] : xs) }
      @done = true
      nil
    end
    v = @fiber.resume
    raise StopIteration, "iteration reached an end" if @done
    @buffer = v
    @peeked = true
    v
  end

  # (A fiber left suspended is not collected: docs/frames.md 8.7.)
  def rewind
    @fiber = nil
    @done = false
    @peeked = false
    self
  end

  def inspect
    a = @args.empty? ? "" : "(#{@args.map(&:inspect).join(", ")})"
    "#<Enumerator: #{@recv.inspect}:#{@meth}#{a}>"
  end
end

class Method
  # A lambda that calls the method (its arity is -1, not the method's as in CRuby).
  def to_proc
    m = self
    lambda { |*a, **kw, &b| m.call(*a, **kw, &b) }
  end
end

module Warning
  @string, @symbol = String, Symbol # the program may set String = 1
  @categories = { deprecated: false, experimental: true, performance: false, strict_unused_block: false }

  def self.__category(c)
    unless c.is_a?(@symbol)
      raise TypeError, "wrong argument type #{c.nil? || c == true || c == false ? c.inspect : c.class} (expected Symbol)"
    end
    raise ArgumentError, "unknown category: #{c}" unless @categories.key?(c)
    c
  end

  def self.__string?(s) = s.is_a?(@string)

  def self.categories
    @categories.keys
  end

  def self.[](c)
    @categories[__category(c)]
  end

  def self.[]=(c, v)
    @categories[__category(c)] = v ? true : false
    v
  end

  def warn(*args, category: nil) # arity -1 as CRuby's
    raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 1)" unless args.size == 1
    msg = args[0]
    raise TypeError, "wrong argument type #{msg.nil? || msg == true || msg == false ? msg.inspect : msg.class} (expected String)" unless Warning.__string?(msg)
    return nil if category && !Warning[category]
    __warn_write(msg)
  end
  extend self

  # `Warning.warn(str)` if the category is on; with `category:` only if `warn` takes it.
  def self.__cat_warn(str, cat)
    return nil if cat && !@categories[cat]
    if cat
      begin
        warn(str, category: cat)
      rescue ArgumentError => e # no Method#parameters: a `warn(msg)` of the program takes no category:
        raise unless e.message == "wrong number of arguments (given 2, expected 1)"
        warn(str)
      end
    else
      warn(str)
    end
    nil
  end

  # `puts`'s text of `a` appended to `out`.
  def self.__puts(a, out)
    a.each do |x|
      if x.is_a?(Array)
        __puts(x, out)
      else
        s = x.to_s
        s = "#<#{x.class}>" unless s.is_a?(@string)
        out << s
        out << "\n" unless s.end_with?("\n")
      end
    end
  end
end

module Kernel
  def warn(*msgs, uplevel: nil, category: nil)
    return nil if msgs.empty? || $VERBOSE.nil?
    str = ""
    if uplevel
      uplevel = uplevel.to_i if uplevel.is_a?(Float)
      raise ArgumentError, "negative level (#{uplevel})" if uplevel.is_a?(Integer) && uplevel < 0
      place = __warn_place(uplevel)
      str << (place ? "#{place}: warning: " : "warning: ")
    end
    Warning.__puts(msgs, str)
    if category
      category = category.to_sym if category.is_a?(String)
      raise TypeError, "no implicit conversion of #{category == true || category == false ? category : category.class} into Symbol" unless category.is_a?(Symbol)
      Warning.__category(category)
    end
    Warning.__cat_warn(str, category)
  end
  module_function :warn
end
