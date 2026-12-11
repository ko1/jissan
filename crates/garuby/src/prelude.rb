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
    __compare(min) >= 0 && __compare(max) <= 0
  end

  # (a Range as the only argument gives the bounds)
  def clamp(min, max = (r = min; min = __clamp_range(r); r.end))
    if !min.nil? && !max.nil? && min.__cmpint(min <=> max, max) > 0
      raise ArgumentError, "min argument must be less than or equal to max argument"
    end
    unless min.nil?
      c = __compare(min)
      return c == 0 ? self : min if c <= 0
    end
    return max if !max.nil? && __compare(max) > 0
    self
  end

  def __compare(other)
    __cmpint(self <=> other, other)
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

  def collect(&b) = b ? map(&b) : __enum(:collect, :size)

  def collect_concat(&b) = b ? flat_map(&b) : __enum(:collect_concat, :size)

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

  def filter(&b) = b ? select(&b) : __enum(:filter, :size)

  # Enumerable's select (an Array) even where Hash#select returns a Hash.
  alias find_all select

  def grep(pat, &b) = (r = select { |x| pat === x }; b ? r.map(&b) : r)

  def grep_v(pat, &b) = (r = reject { |x| pat === x }; b ? r.map(&b) : r)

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
    op = args.pop if args.size == 2 || !block_given?
    first = args.empty?
    acc = args[0]
    each do |x|
      if first
        acc = x
        first = false
      elsif op
        acc = acc.send(op, x)
      else
        acc = yield(acc, x)
      end
    end
    acc
  end

  def reduce(*args, &b)
    inject(*args, &b)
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

  def find(ifnone = nil)
    return __enum(:find, nil) unless block_given?
    each { |x| return x if yield(x) }
    ifnone&.call
  end

  def detect(ifnone = nil, &b) = b ? find(ifnone, &b) : __enum(:detect, nil)

  def find_index(*args)
    return __enum(:find_index, nil) if args.empty? && !block_given?
    i = -1
    each { |x| return i if (i += 1) && (args.empty? ? yield(x) : x == args[0]) }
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

  def one?(*args)
    n = 0
    if args.size == 1
      each { |x| n += 1 if args[0] === x; return false if n > 1 }
    elsif block_given?
      each { |x| n += 1 if yield(x); return false if n > 1 }
    else
      each { |x| n += 1 if x; return false if n > 1 }
    end
    n == 1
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
    return a if (n = __conv(n, 0)) == 0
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
    n = __conv(n, 1)
    each { |x| a << x if (n -= 1) < 0 }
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

  def min(n = nil, &b)
    return to_a.__nbest(n, 1, false, &b) if n
    m = nil
    first = true
    each do |x|
      if first
        m = x
        first = false
      elsif x.__cmpint(block_given? ? yield(x, m) : (x <=> m), m) < 0
        m = x
      end
    end
    m
  end

  def max(n = nil, &b)
    return to_a.__nbest(n, -1, false, &b) if n
    m = nil
    first = true
    each do |x|
      if first
        m = x
        first = false
      elsif x.__cmpint(block_given? ? yield(x, m) : (x <=> m), m) > 0
        m = x
      end
    end
    m
  end

  def min_by(n = nil, &b)
    return __enum(:min_by, :size) unless block_given?
    return to_a.__nbest(n, 1, true, &b) if n
    m = nil
    mk = nil
    first = true
    each do |x|
      k = yield(x)
      if first || k.__cmpint(k <=> mk, mk) < 0
        m = x
        mk = k
        first = false
      end
    end
    m
  end

  def max_by(n = nil, &b)
    return __enum(:max_by, :size) unless block_given?
    return to_a.__nbest(n, -1, true, &b) if n
    m = nil
    mk = nil
    first = true
    each do |x|
      k = yield(x)
      if first || k.__cmpint(k <=> mk, mk) > 0
        m = x
        mk = k
        first = false
      end
    end
    m
  end

  def minmax_by
    return __enum(:minmax_by, :size) unless block_given?
    xs = []
    ks = []
    each { |x| xs << x; ks << yield(x) }
    __minmax_by(xs, ks)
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
    map { |x| [yield(x), x] }.sort { |a, b| a[0].__cmpint(a[0] <=> b[0], b[0]) }.map { |pair| pair[1] }
  end

  # (with a block: walks #each; a huge Range whose block breaks must not be materialized)
  def uniq
    return to_a.uniq unless block_given?
    seen = {}
    select { |x| !seen.key?(k = yield(x)) && (seen[k] = true) }
  end

  def reverse_each
    return __enum(:reverse_each, :size) unless block_given?
    to_a.reverse.each { |x| yield x }
    self
  end

  def each_slice(n)
    n = __conv(n, 2)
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
    n = __conv(n, 3)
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

  def tally(h = {})
    each { |x| h[x] = h.fetch(x, 0) + 1 }
    h
  end

  def to_h(*args, &blk)
    h = {}
    i = 0
    each(*args) do |*x|
      h.__add_pair(blk ? blk.call(*x) : (x.size <= 1 ? x[0] : x), i)
      i += 1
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
      __conv(other, 4).each do |k, v|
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
    # Over a copy, as CRuby: the block may add keys to self.
    dup.each { |k, v| h[k] = v if yield(k, v) }
    h
  end

  def filter(&b) = b ? select(&b) : __enum(:filter, :size)

  def reject
    return __enum(:reject, :size) unless block_given?
    h = {}
    dup.each { |k, v| h[k] = v unless yield(k, v) }
    h
  end

  def delete_if
    return __enum(:delete_if, :size) unless block_given?
    each { |k, v| delete(k) if yield(k, v) }
    self
  end

  def keep_if
    return __enum(:keep_if, :size) unless block_given?
    each { |k, v| delete(k) unless yield(k, v) }
    self
  end

  def transform_values
    return __enum(:transform_values, :size) unless block_given?
    h = {}
    dup.each { |k, v| h[k] = yield(v) }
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

  def find(ifnone = nil)
    return __enum(:find, nil) unless block_given?
    each { |k, v| return [k, v] if yield(k, v) }
    ifnone&.call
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
end

class Array
  include Enumerable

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

class Range
  include Enumerable
end

class String
  include Comparable
end

class Numeric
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
  def errno
    self.class == SystemCallError ? @errno : self.class::Errno
  end

  # As CRuby: ENOENT.new("path", "rb_sysopen") is "No such file or directory @ rb_sysopen - path".
  # (SystemCallError.new(msg, errno) is in builtins.rs: it gives the Errno class.)
  def initialize(message = nil, func = nil)
    super(__syscall_message(errno, message, func))
  end
end

# The classes (9 at startup, the others at the first use) and Errno.__class_of are in builtins.rs (errno_classes).

class IO
end

# Only basename, extname and binread (user, 2026-11-27: no other File or IO methods).
class File < IO
  module Constants
    RDONLY = 0; WRONLY = 1; RDWR = 2; APPEND = 1024; CREAT = 64; EXCL = 128; NONBLOCK = 2048; TRUNC = 512; NOCTTY = 256; BINARY = 0; SHARE_DELETE = 0; SYNC = 1052672; DSYNC = 4096; NOFOLLOW = 131072; DIRECTORY = 65536; TMPFILE = 4259840; NOATIME = 262144
    LOCK_SH = 1; LOCK_EX = 2; LOCK_NB = 4; LOCK_UN = 8; NULL = "/dev/null"
    FNM_SYSCASE = 0; FNM_NOESCAPE = 1; FNM_PATHNAME = 2; FNM_DOTMATCH = 4; FNM_CASEFOLD = 8; FNM_EXTGLOB = 16; FNM_SHORTNAME = 0
  end
  include Constants
  SEPARATOR = Separator = "/"
  ALT_SEPARATOR = nil
  PATH_SEPARATOR = ":"

  def self.basename(path, suffix = nil)
    __file_basename(path, suffix)
  end

  def self.extname(path)
    __file_extname(path)
  end

  # expand_path, absolute_path, stat, exist?, directory?, file? and writable? are in fileext.rb, loaded at the
  # first call by File.method_missing (builtins.rs `file_stub`, defined after the prelude: a line here costs ~40K).

  def self.binread(path)
    r = __file_binread(path)
    return r if r.is_a?(String)
    # EISDIR comes from the read, as CRuby (io_fread); the others from the open.
    raise (Errno.__class_of(r[0]) || SystemCallError).new(path, r[0] == 21 ? "io_fread" : "rb_sysopen")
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
  # Float(): decimal strings and 0x integers only (no hex fractions / exponents).
  def Float(x, exception: true)
    if x.is_a?(String)
      s = x.strip
      if s.match?(/\A[+-]?(?:\d+(?:_\d+)*)?(?:\.(?:\d+(?:_\d+)*)?)?(?:[eE][+-]?\d+(?:_\d+)*)?\z/) && s.match?(/\A[+-]?\.?\d/)
        return s.sub(/\.(?=\D|\z)/, ".0").to_f
      elsif s.match?(/\A[+-]?0[xX][0-9a-fA-F]+(?:_[0-9a-fA-F]+)*\z/)
        return s.to_i(16).to_f
      end
      return nil unless exception
      raise ArgumentError, "invalid value for Float(): #{x.inspect}"
    end
    return x if x.is_a?(Float)
    return x.to_f if x.is_a?(Integer)
    return nil if !exception && (x.nil? || !x.respond_to?(:to_f))
    raise TypeError, "can't convert #{x.nil? ? 'nil' : x == true ? 'true' : x == false ? 'false' : x.class} into Float" if x.nil? || x == true || x == false || !x.respond_to?(:to_f)
    r = x.to_f
    raise TypeError, "can't convert #{x.class} to Float (#{x.class}#to_f gives #{r.class})" unless r.is_a?(Float)
    r
  end

  # run_main calls __run_at_exit at the end (last registered first, as CRuby).
  def at_exit(&b)
    raise ArgumentError, "called without a block" unless b
    ($__at_exit ||= []) << b
    b
  end
  def __run_at_exit
    $__at_exit.pop.call until $__at_exit.empty?
  end
  # rb_cmpint's nil check: the error rb_cmperr raises (`other` by inspect when immediate or Float).
  def __cmpint(c, other)
    if c.nil?
      o = (other.nil? || other == true || other == false || Integer === other || Symbol === other || Float === other) ? other.inspect : other.class
      raise ArgumentError, "comparison of #{self.class} with #{o} failed: comparator returned nil"
    end
    c
  end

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
    return __gen_init(a, &gen) if gen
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

  def with_object(memo, &b)
    return __enum(:with_object, :size, memo) unless b
    each_with_object(memo, &b)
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

class Proc
  def >>(g)
    raise TypeError, "callable object is expected" unless g.respond_to?(:call)
    f = self
    if lambda?
      lambda { |*a, **kw, &b| g.call(f.call(*a, **kw, &b)) }
    else
      proc { |*a, **kw, &b| g.call(f.call(*a, **kw, &b)) }
    end
  end

  def <<(g)
    raise TypeError, "callable object is expected" unless g.respond_to?(:call)
    f = self
    if g.respond_to?(:lambda?) ? g.lambda? : true
      lambda { |*a, **kw, &b| f.call(g.call(*a, **kw, &b)) }
    else
      proc { |*a, **kw, &b| f.call(g.call(*a, **kw, &b)) }
    end
  end

  def curry(n = nil)
    arity = self.arity
    if lambda?
      req = arity < 0 ? -arity - 1 : arity
      if n
        raise ArgumentError, "wrong number of arguments (given #{n}, expected #{req})" if arity >= 0 ? n != arity : n < req
      end
    else
      req = arity < 0 ? -arity - 1 : arity
    end
    n ||= req
    __curry(n, [])
  end

  def __curry(n, acc)
    f = self
    lam = lambda?
    body = proc { |*a|
      all = acc + a
      all.size >= n ? f.call(*all) : f.__curry(n, all)
    }
    lam ? lambda(&body) : body
  end
end

class Method
  def >>(g)
    to_proc >> g
  end

  def <<(g)
    to_proc << g
  end

  def curry(n = nil)
    to_proc.curry(n)
  end
end

class Module
  def ruby2_keywords(*) = nil
end

class Hash
  def to_proc
    h = self
    lambda { |k| h[k] }
  end
end

class Hash
  # Enumerable#grep goes through Hash#select, which yields (k, v) separately.
  def grep(pat, &b) = to_a.grep(pat, &b)

  def grep_v(pat, &b) = to_a.grep_v(pat, &b)
end

# The compiler's `/(?<x>..)/ =~ s` assigns x with these.
class NilClass
  def __match_capture(_) = nil
end

class MatchData
  def __match_capture(name) = self[name]
end
